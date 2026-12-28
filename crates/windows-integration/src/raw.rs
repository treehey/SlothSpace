//! Minimal Win32 FFI used by the safe read-only adapters in this crate.
//!
//! Unsafe code is confined to this module. Handles are immediately owned by `File`, native
//! directory records are copied into owned Rust values, and no pointer escapes a wrapper.

use std::ffi::{c_char, c_void, CStr, OsStr, OsString};
use std::fs::File;
use std::io;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::io::{AsRawHandle, FromRawHandle};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

#[cfg(feature = "cleanup-adapter")]
use windows::core::PCWSTR;
#[cfg(feature = "cleanup-adapter")]
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
#[cfg(feature = "cleanup-adapter")]
use windows::Win32::UI::Shell::{
    FileOperation, IFileOperation, IShellItem, SHCreateItemFromParsingName, FOFX_RECYCLEONDELETE,
    FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_SILENT,
};
use windows_sys::Win32::Foundation::{
    GetLastError, ERROR_INVALID_FUNCTION, ERROR_INVALID_LEVEL, ERROR_INVALID_PARAMETER,
    ERROR_NOT_FOUND, ERROR_NOT_SUPPORTED, ERROR_NO_MORE_FILES, HANDLE, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Globalization::{CompareStringOrdinal, CSTR_EQUAL};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FileAttributeTagInfo, FileBasicInfo, FileIdBothDirectoryInfo,
    FileIdBothDirectoryRestartInfo, FileIdExtdDirectoryInfo, FileIdExtdDirectoryRestartInfo,
    FileIdInfo, FileStandardInfo, GetDiskFreeSpaceExW, GetDriveTypeW, GetFileInformationByHandle,
    GetFileInformationByHandleEx, GetFinalPathNameByHandleW, GetLogicalDriveStringsW,
    GetVolumeInformationW, BY_HANDLE_FILE_INFORMATION, FILE_ATTRIBUTE_REPARSE_POINT,
    FILE_ATTRIBUTE_TAG_INFO, FILE_BASIC_INFO, FILE_FLAG_BACKUP_SEMANTICS,
    FILE_FLAG_OPEN_REPARSE_POINT, FILE_ID_BOTH_DIR_INFO, FILE_ID_EXTD_DIR_INFO, FILE_ID_INFO,
    FILE_LIST_DIRECTORY, FILE_NAME_NORMALIZED, FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE,
    FILE_SHARE_READ, FILE_SHARE_WRITE, FILE_STANDARD_INFO, OPEN_EXISTING, VOLUME_NAME_DOS,
};
#[cfg(feature = "cleanup-adapter")]
use windows_sys::Win32::Storage::FileSystem::{GetVolumeInformationByHandleW, DELETE};
use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows_sys::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows_sys::Win32::System::SystemInformation::GetWindowsDirectoryW;
use windows_sys::Win32::System::Threading::GetCurrentProcess;

mod application_registry;
pub(crate) use application_registry::read_uninstall_view;
mod app_paths;
pub(crate) use app_paths::read_app_paths_view;
mod shortcuts;
#[cfg(test)]
pub(crate) use shortcuts::{
    create_owned_app_id_link, create_owned_test_window, owned_test_process_has_visible_window,
    read_shortcut_cached_target, resolve_owned_shell_fixture,
};
pub(crate) use shortcuts::{read_shortcut_contents, start_menu_root};
#[cfg(test)]
mod test_junction;
#[cfg(test)]
pub(crate) use test_junction::create_owned_same_identity_junction;
mod msix;
pub(crate) use msix::read_current_user_packages;
mod msix_app_entries;
pub(crate) use msix_app_entries::read_package_app_entries;
mod msix_dependencies;
pub(crate) use msix_dependencies::read_package_dependencies;
mod process_snapshot;
pub(crate) use process_snapshot::NativeProcessImageSource;
mod signature_probe;
pub(crate) use signature_probe::OpenedSignatureFile;

pub(crate) fn catalog_mapping_roots() -> io::Result<(String, Vec<String>)> {
    use windows_sys::Win32::UI::Shell::{
        FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_LocalAppData,
        FOLDERID_Pictures, FOLDERID_Profile, FOLDERID_RoamingAppData, FOLDERID_UserProfiles,
        FOLDERID_Videos,
    };
    let roots = [
        FOLDERID_ProgramFiles,
        FOLDERID_ProgramFilesX86,
        FOLDERID_ProgramData,
        FOLDERID_Profile,
        FOLDERID_UserProfiles,
        FOLDERID_LocalAppData,
        FOLDERID_RoamingAppData,
        FOLDERID_Desktop,
        FOLDERID_Documents,
        FOLDERID_Downloads,
        FOLDERID_Pictures,
        FOLDERID_Videos,
    ]
    .iter()
    .map(known_folder_path)
    .collect::<io::Result<Vec<_>>>()?;
    Ok((windows_directory()?, roots))
}
use windows_sys::Win32::System::IO::CancelIoEx;
use windows_sys::Win32::UI::Shell::{
    Common::ITEMIDLIST, FOLDERID_ProgramData, FOLDERID_ProgramFiles, FOLDERID_ProgramFilesX86,
    ILClone, ILCreateFromPathW, ILFindLastID, ILFree, ILRemoveLastID, SHGetKnownFolderPath,
    SHOpenFolderAndSelectItems,
};

/// O6: 目录枚举缓冲区从 64KB 增至 256KB，减少大目录的 kernel round-trip 次数。
const DIRECTORY_BUFFER_BYTES: usize = 256 * 1024;

const SQLITE_OK: i32 = 0;
const SQLITE_ROW: i32 = 100;
const SQLITE_DONE: i32 = 101;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct RawFileIdentity {
    pub(crate) volume_serial: u64,
    pub(crate) file_index: Option<u128>,
    pub(crate) hard_link_count: Option<u32>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct RawFileStandardInfo {
    pub(crate) logical_size: Option<u64>,
    pub(crate) allocated_size: Option<u64>,
    pub(crate) hard_link_count: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct RawAttributeTag {
    pub(crate) attributes: u32,
    pub(crate) reparse_tag: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct RawBasicInfo {
    pub(crate) creation_time: i64,
    pub(crate) last_write_time: i64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct RawDirectoryEntry {
    pub(crate) name: OsString,
    pub(crate) attributes: u32,
    pub(crate) reparse_tag: Option<u32>,
    pub(crate) logical_size: Option<u64>,
    pub(crate) allocated_size: Option<u64>,
    pub(crate) creation_time: i64,
    pub(crate) last_write_time: i64,
    pub(crate) file_index: Option<u128>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct RawVolume {
    pub(crate) root: String,
    pub(crate) drive_type: u32,
    pub(crate) label: Option<String>,
    pub(crate) filesystem: Option<String>,
    pub(crate) serial_number: Option<u32>,
    pub(crate) total_bytes: Option<u64>,
    pub(crate) available_bytes: Option<u64>,
    pub(crate) platform_error: Option<u32>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct RawProcessMemory {
    pub(crate) working_set_bytes: u64,
    pub(crate) peak_working_set_bytes: u64,
}

pub(crate) fn current_process_memory() -> io::Result<RawProcessMemory> {
    let mut counters = PROCESS_MEMORY_COUNTERS {
        cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
        ..PROCESS_MEMORY_COUNTERS::default()
    };
    // SAFETY: GetCurrentProcess returns a pseudo-handle valid in this process. `counters` is exact
    // writable storage for the supplied size and is read only after the API reports success.
    let succeeded = unsafe {
        GetProcessMemoryInfo(
            GetCurrentProcess(),
            &mut counters,
            std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
        )
    };
    if succeeded == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(RawProcessMemory {
        working_set_bytes: u64::try_from(counters.WorkingSetSize).unwrap_or(u64::MAX),
        peak_working_set_bytes: u64::try_from(counters.PeakWorkingSetSize).unwrap_or(u64::MAX),
    })
}

/// Read Windows-owned locations from the OS rather than the process environment or registry.
pub(crate) fn protected_locations() -> io::Result<crate::protection::WindowsProtectedLocations> {
    Ok(crate::protection::WindowsProtectedLocations {
        windows: windows_directory()?,
        program_files: known_folder_path(&FOLDERID_ProgramFiles)?,
        program_files_x86: known_folder_path(&FOLDERID_ProgramFilesX86)?,
        program_data: known_folder_path(&FOLDERID_ProgramData)?,
    })
}

fn windows_directory() -> io::Result<String> {
    let mut buffer = vec![0_u16; 260];
    loop {
        // SAFETY: `buffer` is live writable UTF-16 storage with the supplied capacity.
        let written = unsafe { GetWindowsDirectoryW(buffer.as_mut_ptr(), buffer.len() as u32) };
        if written == 0 {
            return Err(io::Error::last_os_error());
        }
        if written as usize >= buffer.len() {
            let next = usize::try_from(written)
                .ok()
                .and_then(|value| value.checked_add(1))
                .filter(|value| *value <= 32_768)
                .ok_or_else(|| {
                    io::Error::new(io::ErrorKind::InvalidData, "Windows path is too long")
                })?;
            buffer.resize(next, 0);
            continue;
        }
        return String::from_utf16(&buffer[..written as usize]).map_err(|_| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                "Windows path was invalid UTF-16",
            )
        });
    }
}

fn known_folder_path(folder: &windows_sys::core::GUID) -> io::Result<String> {
    known_folder_path_with_flags(folder, 0)
}

fn known_folder_path_with_flags(
    folder: &windows_sys::core::GUID,
    flags: u32,
) -> io::Result<String> {
    let mut raw_path = std::ptr::null_mut();
    // SAFETY: `folder` is a valid static GUID and Shell allocates the output with CoTaskMem.
    let result =
        unsafe { SHGetKnownFolderPath(folder, flags, std::ptr::null_mut(), &mut raw_path) };
    if result < 0 {
        return Err(io::Error::from_raw_os_error(result));
    }
    if raw_path.is_null() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Shell returned an empty known-folder pointer",
        ));
    }
    let mut length = 0_usize;
    // SAFETY: Shell returns a NUL-terminated buffer. The bound prevents an invalid provider from
    // causing an unbounded scan before its allocation is released.
    unsafe {
        while length < 32_768 && *raw_path.add(length) != 0 {
            length += 1;
        }
    }
    if length == 32_768 {
        // SAFETY: `raw_path` came from SHGetKnownFolderPath and is released exactly once.
        unsafe { CoTaskMemFree(raw_path.cast()) };
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "known-folder path exceeded the supported bound",
        ));
    }
    // SAFETY: the bounded loop above established `length` initialized UTF-16 code units.
    let text = unsafe { std::slice::from_raw_parts(raw_path, length) };
    let value = String::from_utf16(text).map_err(|_| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "known-folder path was invalid UTF-16",
        )
    });
    // SAFETY: `raw_path` came from SHGetKnownFolderPath and is released exactly once.
    unsafe { CoTaskMemFree(raw_path.cast()) };
    value
}

type SqliteOpen16 = unsafe extern "system" fn(*const c_void, *mut *mut c_void) -> i32;
type SqliteCloseV2 = unsafe extern "system" fn(*mut c_void) -> i32;
type SqliteExec = unsafe extern "system" fn(
    *mut c_void,
    *const c_char,
    Option<unsafe extern "system" fn(*mut c_void, i32, *mut *mut c_char, *mut *mut c_char) -> i32>,
    *mut c_void,
    *mut *mut c_char,
) -> i32;
type SqliteFree = unsafe extern "system" fn(*mut c_void);
type SqlitePrepareV2 = unsafe extern "system" fn(
    *mut c_void,
    *const c_char,
    i32,
    *mut *mut c_void,
    *mut *const c_char,
) -> i32;
type SqliteStep = unsafe extern "system" fn(*mut c_void) -> i32;
type SqliteColumnInt64 = unsafe extern "system" fn(*mut c_void, i32) -> i64;
type SqliteFinalize = unsafe extern "system" fn(*mut c_void) -> i32;
type SqliteErrmsg = unsafe extern "system" fn(*mut c_void) -> *const c_char;
type SqliteExtendedErrcode = unsafe extern "system" fn(*mut c_void) -> i32;

struct SqliteApi {
    _module: windows_sys::Win32::Foundation::HMODULE,
    open16: SqliteOpen16,
    close_v2: SqliteCloseV2,
    exec: SqliteExec,
    free: SqliteFree,
    prepare_v2: SqlitePrepareV2,
    step: SqliteStep,
    column_int64: SqliteColumnInt64,
    finalize: SqliteFinalize,
    errmsg: SqliteErrmsg,
    extended_errcode: SqliteExtendedErrcode,
}

// The module handle is deliberately never freed, and all function pointers refer to immutable
// process-wide exports. Sharing this dispatch table cannot invalidate a native SQLite handle.
unsafe impl Send for SqliteApi {}
unsafe impl Sync for SqliteApi {}

static SQLITE_API: OnceLock<SqliteApi> = OnceLock::new();
static SQLITE_API_LOAD_LOCK: Mutex<()> = Mutex::new(());

/// Owned native SQLite handle used exclusively behind the serialized safe adapter.
pub(crate) struct RawSqliteConnection {
    database: *mut c_void,
}

// SQLite is opened in full-mutex mode and the public wrapper adds a Rust mutex; no raw pointer or
// callback escapes this module, so moving the owned handle to that mutex is safe.
unsafe impl Send for RawSqliteConnection {}

impl RawSqliteConnection {
    pub(crate) fn execute(&mut self, sql: &str) -> io::Result<()> {
        self.execute_with_stage(sql, "execute")
    }

    fn execute_with_stage(&mut self, sql: &str, stage: &str) -> io::Result<()> {
        let sql = c_sql(sql)?;
        let mut error_message = std::ptr::null_mut();
        // SAFETY: the connection is live, SQL is NUL-terminated, callbacks are disabled, and the
        // error pointer is freed below whenever SQLite allocates it.
        let result = unsafe {
            (sqlite_api()?.exec)(
                self.database,
                sql.as_ptr(),
                None,
                std::ptr::null_mut(),
                &mut error_message,
            )
        };
        let error = (result != SQLITE_OK)
            .then(|| sqlite_error(self.database, stage, result, error_message.cast_const()));
        if !error_message.is_null() {
            // SAFETY: SQLite returned this allocation for this exact exec call.
            unsafe { (sqlite_api()?.free)(error_message.cast()) };
        }
        error.map_or(Ok(()), Err)
    }

    pub(crate) fn query_i64(&mut self, sql: &str) -> io::Result<i64> {
        let sql = c_sql(sql)?;
        let mut statement = std::ptr::null_mut();
        // SAFETY: output statement storage is valid; SQL is NUL-terminated and remains live for
        // prepare. SQLite owns no borrowed Rust data after this call.
        let prepared = unsafe {
            (sqlite_api()?.prepare_v2)(
                self.database,
                sql.as_ptr(),
                -1,
                &mut statement,
                std::ptr::null_mut(),
            )
        };
        if prepared != SQLITE_OK {
            return Err(sqlite_error(
                self.database,
                "prepare",
                prepared,
                std::ptr::null(),
            ));
        }
        if statement.is_null() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "SQLite returned no statement",
            ));
        }
        // SAFETY: `statement` is live after successful prepare and is finalized before return.
        let stepped = unsafe { (sqlite_api()?.step)(statement) };
        if stepped != SQLITE_ROW {
            // SAFETY: `statement` is still live and must be finalized exactly once.
            unsafe { (sqlite_api()?.finalize)(statement) };
            if stepped != SQLITE_DONE {
                return Err(sqlite_error(
                    self.database,
                    "step",
                    stepped,
                    std::ptr::null(),
                ));
            }
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "SQLite query returned no row",
            ));
        }
        // SAFETY: SQLITE_ROW guarantees column zero is available for this simple scalar query.
        let value = unsafe { (sqlite_api()?.column_int64)(statement, 0) };
        // SAFETY: `statement` is finalized exactly once after all reads are complete.
        let finalized = unsafe { (sqlite_api()?.finalize)(statement) };
        if finalized != SQLITE_OK {
            return Err(sqlite_error(
                self.database,
                "finalize",
                finalized,
                std::ptr::null(),
            ));
        }
        Ok(value)
    }
}

impl Drop for RawSqliteConnection {
    fn drop(&mut self) {
        if !self.database.is_null() {
            if let Ok(api) = sqlite_api() {
                // SAFETY: the handle was created by this API and is dropped once here.
                unsafe { (api.close_v2)(self.database) };
            }
            self.database = std::ptr::null_mut();
        }
    }
}

pub(crate) fn open_sqlite(path: &Path) -> io::Result<RawSqliteConnection> {
    let path = wide_nul(path.as_os_str());
    let mut database = std::ptr::null_mut();
    // SAFETY: `path` is live NUL-terminated UTF-16 data and `database` is writable output.
    let opened = unsafe { (sqlite_api()?.open16)(path.as_ptr().cast(), &mut database) };
    if opened != SQLITE_OK {
        let error = sqlite_error(database, "open", opened, std::ptr::null());
        if !database.is_null() {
            // SAFETY: SQLite may return a handle on open failure; close it exactly once.
            unsafe { (sqlite_api()?.close_v2)(database) };
        }
        return Err(error);
    }
    if database.is_null() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "SQLite returned an empty database handle",
        ));
    }
    let mut connection = RawSqliteConnection { database };
    connection.execute_with_stage(
        "PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON; PRAGMA busy_timeout=5000; PRAGMA locking_mode=NORMAL;",
        "configure",
    )?;
    Ok(connection)
}

fn sqlite_api() -> io::Result<&'static SqliteApi> {
    if let Some(api) = SQLITE_API.get() {
        return Ok(api);
    }
    let _guard = SQLITE_API_LOAD_LOCK
        .lock()
        .map_err(|_| io::Error::other("SQLite loader lock is poisoned"))?;
    if let Some(api) = SQLITE_API.get() {
        return Ok(api);
    }
    let api = load_sqlite_api()?;
    let _ = SQLITE_API.set(api);
    SQLITE_API
        .get()
        .ok_or_else(|| io::Error::other("SQLite system component did not initialize"))
}

fn load_sqlite_api() -> io::Result<SqliteApi> {
    let library = wide_nul(OsStr::new("winsqlite3.dll"));
    // SAFETY: `library` is a live NUL-terminated system component name.
    let module = unsafe { LoadLibraryW(library.as_ptr()) };
    if module.is_null() {
        return Err(io::Error::last_os_error());
    }
    macro_rules! sqlite_proc {
        ($name:literal, $ty:ty) => {{
            let name = concat!($name, "\0").as_bytes();
            // SAFETY: module is live and every name is an ASCII NUL-terminated export lookup.
            let procedure = unsafe { GetProcAddress(module, name.as_ptr()) }.ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::NotFound,
                    "Windows SQLite export is unavailable",
                )
            })?;
            // SAFETY: the system DLL's documented export has the exact SQLite C signature used
            // here. The loaded module remains pinned in the process for the API lifetime.
            unsafe { std::mem::transmute::<unsafe extern "system" fn() -> isize, $ty>(procedure) }
        }};
    }
    Ok(SqliteApi {
        _module: module,
        open16: sqlite_proc!("sqlite3_open16", SqliteOpen16),
        close_v2: sqlite_proc!("sqlite3_close_v2", SqliteCloseV2),
        exec: sqlite_proc!("sqlite3_exec", SqliteExec),
        free: sqlite_proc!("sqlite3_free", SqliteFree),
        prepare_v2: sqlite_proc!("sqlite3_prepare_v2", SqlitePrepareV2),
        step: sqlite_proc!("sqlite3_step", SqliteStep),
        column_int64: sqlite_proc!("sqlite3_column_int64", SqliteColumnInt64),
        finalize: sqlite_proc!("sqlite3_finalize", SqliteFinalize),
        errmsg: sqlite_proc!("sqlite3_errmsg", SqliteErrmsg),
        extended_errcode: sqlite_proc!("sqlite3_extended_errcode", SqliteExtendedErrcode),
    })
}

fn c_sql(sql: &str) -> io::Result<Vec<c_char>> {
    if sql.as_bytes().contains(&0) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "SQL text may not contain an embedded NUL",
        ));
    }
    let mut value = sql.bytes().map(|byte| byte as c_char).collect::<Vec<_>>();
    value.push(0);
    Ok(value)
}

fn sqlite_error(
    database: *mut c_void,
    stage: &str,
    code: i32,
    exec_error_message: *const c_char,
) -> io::Error {
    let (extended, message) = if database.is_null() {
        (None, None)
    } else if let Ok(api) = sqlite_api() {
        // SAFETY: `database` is a live SQLite handle for the duration of the failing call.
        let extended = unsafe { (api.extended_errcode)(database) };
        let message = (!exec_error_message.is_null())
            .then_some(exec_error_message)
            // SAFETY: SQLite owns a NUL-terminated error message while the database is live.
            .or_else(|| Some(unsafe { (api.errmsg)(database) }))
            .filter(|message| !message.is_null())
            // SAFETY: SQLite guarantees its error-message pointers are NUL-terminated strings.
            .map(|message| {
                unsafe { CStr::from_ptr(message) }
                    .to_string_lossy()
                    .into_owned()
            });
        (Some(extended), message)
    } else {
        (None, None)
    };
    let extended = extended
        .map(|value| format!(", extended {value}"))
        .unwrap_or_else(|| ", extended unavailable".to_string());
    let message = message
        .map(|value| format!(": {value}"))
        .unwrap_or_default();
    io::Error::other(format!(
        "Windows SQLite {stage} failed (code {code}{extended}){message}"
    ))
}

/// An owned path handle opened without following its final component when it is a reparse point.
#[derive(Clone, Debug)]
pub(crate) struct RawOpenedPath {
    file: Arc<File>,
}

/// Cloneable access to the exact native handle used by a pending directory query.
#[derive(Clone, Debug)]
pub(crate) struct RawCancelHandle {
    file: Arc<File>,
}

#[derive(Debug, PartialEq, Eq)]
enum RelativeOpenStatus {
    Success,
    Missing,
    Unknown,
}

fn relative_open_status(code: i32, io_status: i32) -> RelativeOpenStatus {
    use windows_sys::Win32::Foundation::STATUS_OBJECT_NAME_NOT_FOUND;
    if code == 0 && io_status == 0 {
        RelativeOpenStatus::Success
    } else if code == STATUS_OBJECT_NAME_NOT_FOUND
        && (io_status == 0 || io_status == STATUS_OBJECT_NAME_NOT_FOUND)
    {
        RelativeOpenStatus::Missing
    } else {
        RelativeOpenStatus::Unknown
    }
}

impl RawOpenedPath {
    #[cfg(test)]
    pub(crate) fn weak_file(&self) -> std::sync::Weak<File> {
        Arc::downgrade(&self.file)
    }

    /// Probe exactly one child relative to this directory handle without following a reparse point.
    pub(crate) fn probe_child(
        &self,
        name: &OsStr,
    ) -> crate::application_catalog::registry::RegistryLocationProbe {
        use crate::application_catalog::registry::RegistryLocationProbe;
        match self.open_relative_child(name) {
            Ok(Some(_)) => RegistryLocationProbe::Present,
            Ok(None) => RegistryLocationProbe::NotFound,
            Err(_) => RegistryLocationProbe::Indeterminate,
        }
    }

    /// Open one existing component relative to this handle, without following a reparse point.
    pub(crate) fn open_relative_child(&self, name: &OsStr) -> io::Result<Option<RawOpenedPath>> {
        use windows_sys::Wdk::Foundation::OBJECT_ATTRIBUTES;
        use windows_sys::Wdk::Storage::FileSystem::{
            NtCreateFile, FILE_OPEN, FILE_OPEN_REPARSE_POINT, FILE_SYNCHRONOUS_IO_NONALERT,
        };
        use windows_sys::Win32::Foundation::{OBJ_CASE_INSENSITIVE, UNICODE_STRING};
        use windows_sys::Win32::Storage::FileSystem::SYNCHRONIZE;
        use windows_sys::Win32::System::IO::IO_STATUS_BLOCK;

        let mut wide: Vec<u16> = name.encode_wide().collect();
        if wide.is_empty()
            || wide.len() > 255
            || wide
                .iter()
                .any(|&c| c == 0 || c == b'\\' as u16 || c == b'/' as u16 || c == b':' as u16)
            || name == OsStr::new(".")
            || name == OsStr::new("..")
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid child name",
            ));
        }
        let length = (wide.len() * 2) as u16;
        let unicode = UNICODE_STRING {
            Length: length,
            MaximumLength: length,
            Buffer: wide.as_mut_ptr(),
        };
        let attributes = OBJECT_ATTRIBUTES {
            Length: std::mem::size_of::<OBJECT_ATTRIBUTES>() as u32,
            RootDirectory: self.file.as_raw_handle() as HANDLE,
            ObjectName: &unicode,
            Attributes: OBJ_CASE_INSENSITIVE,
            SecurityDescriptor: std::ptr::null(),
            SecurityQualityOfService: std::ptr::null(),
        };
        let mut result: HANDLE = std::ptr::null_mut();
        let mut status = IO_STATUS_BLOCK::default();
        // SAFETY: the root handle and name buffer live for the synchronous call. The name is a
        // single component, FILE_OPEN cannot create, and the final reparse point is not followed.
        let code = unsafe {
            NtCreateFile(
                &mut result,
                FILE_READ_ATTRIBUTES | SYNCHRONIZE,
                &attributes,
                &mut status,
                std::ptr::null(),
                0,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                FILE_OPEN,
                FILE_OPEN_REPARSE_POINT | FILE_SYNCHRONOUS_IO_NONALERT,
                std::ptr::null(),
                0,
            )
        };
        // SAFETY: this union was initialized as zero and NtCreateFile writes its status field.
        let io_status = unsafe { status.Anonymous.Status };
        if code >= 0 && !result.is_null() && result != INVALID_HANDLE_VALUE {
            // SAFETY: successful NtCreateFile returns a uniquely owned handle.
            let file = unsafe { File::from_raw_handle(result as _) };
            if relative_open_status(code, io_status) == RelativeOpenStatus::Success {
                Ok(Some(RawOpenedPath {
                    file: Arc::new(file),
                }))
            } else {
                Err(io::Error::other(
                    "relative metadata open did not complete normally",
                ))
            }
        } else if relative_open_status(code, io_status) == RelativeOpenStatus::Missing {
            Ok(None)
        } else {
            Err(io::Error::other("relative metadata open failed"))
        }
    }
    pub(crate) fn final_path(&self) -> io::Result<PathBuf> {
        final_path(&self.file)
    }

    pub(crate) fn attribute_tag(&self) -> io::Result<RawAttributeTag> {
        attribute_tag(&self.file)
    }

    pub(crate) fn basic_info(&self) -> io::Result<RawBasicInfo> {
        basic_info(&self.file)
    }

    pub(crate) fn file_identity(&self) -> io::Result<RawFileIdentity> {
        file_identity(&self.file)
    }

    pub(crate) fn standard_info(&self) -> io::Result<RawFileStandardInfo> {
        file_standard_info(&self.file)
    }

    #[cfg(feature = "cleanup-adapter")]
    pub(crate) fn volume_filesystem_name(&self) -> io::Result<String> {
        volume_filesystem_name(&self.file)
    }

    pub(crate) fn cancel_handle(&self) -> RawCancelHandle {
        RawCancelHandle {
            file: Arc::clone(&self.file),
        }
    }

    pub(crate) fn into_directory_reader(self) -> RawDirectoryReader {
        RawDirectoryReader {
            file: self.file,
            restart: true,
            finished: false,
            information_class: DirectoryInformationClass::Extended128,
        }
    }
}

#[cfg(feature = "cleanup-adapter")]
fn volume_filesystem_name(file: &File) -> io::Result<String> {
    let handle = file.as_raw_handle() as HANDLE;
    let mut filesystem = vec![0_u16; 64];
    // SAFETY: the opened object handle is live, unused optional outputs are null, and the
    // filesystem buffer is writable for the exact supplied number of UTF-16 units.
    let succeeded = unsafe {
        GetVolumeInformationByHandleW(
            handle,
            std::ptr::null_mut(),
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            filesystem.as_mut_ptr(),
            filesystem.len() as u32,
        )
    };
    if succeeded == 0 {
        return Err(io::Error::last_os_error());
    }
    let value = utf16_buffer(&filesystem);
    if value.is_empty() {
        Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "filesystem name was empty",
        ))
    } else {
        Ok(value)
    }
}

impl RawCancelHandle {
    /// Best-effort cancellation of I/O currently pending on this exact handle.
    ///
    /// Some filesystem drivers complete the synchronous metadata query before cancellation can be
    /// observed. `ERROR_NOT_FOUND` therefore means there was no cancellable request, not failure.
    pub(crate) fn cancel_pending_io(&self) -> io::Result<()> {
        let handle = self.file.as_raw_handle() as HANDLE;
        // SAFETY: `handle` is kept live by the Arc and a null OVERLAPPED requests cancellation of
        // every cancellable request associated with this exact handle.
        let cancelled = unsafe { CancelIoEx(handle, std::ptr::null()) };
        if cancelled != 0 {
            return Ok(());
        }
        let error = io::Error::last_os_error();
        if error.raw_os_error() == Some(ERROR_NOT_FOUND as i32) {
            Ok(())
        } else {
            Err(error)
        }
    }
}

/// A handle-bound directory reader. Each call performs one fixed-size native query.
pub(crate) struct RawDirectoryReader {
    file: Arc<File>,
    restart: bool,
    finished: bool,
    information_class: DirectoryInformationClass,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum DirectoryInformationClass {
    Extended128,
    Compatible64,
}

impl RawDirectoryReader {
    pub(crate) fn final_path(&self) -> io::Result<PathBuf> {
        final_path(&self.file)
    }

    pub(crate) fn next_batch(&mut self) -> io::Result<Option<Vec<RawDirectoryEntry>>> {
        if self.finished {
            return Ok(None);
        }

        loop {
            // u64 backing guarantees the documented 8-byte alignment for both native record
            // classes. The allocation is deliberately zero-initialized: this API does not return
            // a byte count, so the parser may only trust each validated header/name/offset and
            // never uninitialized spare capacity.
            let mut words = vec![0_u64; DIRECTORY_BUFFER_BYTES / std::mem::size_of::<u64>()];
            let info_class = match (self.information_class, self.restart) {
                (DirectoryInformationClass::Extended128, true) => FileIdExtdDirectoryRestartInfo,
                (DirectoryInformationClass::Extended128, false) => FileIdExtdDirectoryInfo,
                (DirectoryInformationClass::Compatible64, true) => FileIdBothDirectoryRestartInfo,
                (DirectoryInformationClass::Compatible64, false) => FileIdBothDirectoryInfo,
            };

            let handle = self.file.as_raw_handle() as HANDLE;
            // SAFETY: the handle is live, `words` is writable for the exact supplied byte count,
            // and the buffer is not read until the API reports success.
            let succeeded = unsafe {
                GetFileInformationByHandleEx(
                    handle,
                    info_class,
                    words.as_mut_ptr().cast(),
                    DIRECTORY_BUFFER_BYTES as u32,
                )
            };
            if succeeded == 0 {
                // SAFETY: GetLastError has no preconditions and is read immediately after failure.
                let code = unsafe { GetLastError() };
                if code == ERROR_NO_MORE_FILES {
                    self.finished = true;
                    return Ok(None);
                }
                if self.restart
                    && self.information_class == DirectoryInformationClass::Extended128
                    && unsupported_directory_information_class(code)
                {
                    // Windows Vista-compatible 64-bit IDs are still volume-scoped. This fallback
                    // remains on the exact same directory handle and restarts before any result
                    // was accepted. Its structure has no reparse-tag field, so tags stay unknown.
                    self.information_class = DirectoryInformationClass::Compatible64;
                    continue;
                }
                return Err(io::Error::from_raw_os_error(code as i32));
            }

            self.restart = false;
            // SAFETY: the successful call populated a documented linked sequence of the selected
            // record class. Both parsers bounds-check every header, name, and offset and copy all
            // fields/UTF-16 units before the buffer is dropped.
            let entries = unsafe {
                match self.information_class {
                    DirectoryInformationClass::Extended128 => parse_extended_directory_batch(
                        words.as_ptr().cast(),
                        DIRECTORY_BUFFER_BYTES,
                    ),
                    DirectoryInformationClass::Compatible64 => parse_compatible_directory_batch(
                        words.as_ptr().cast(),
                        DIRECTORY_BUFFER_BYTES,
                    ),
                }
            }?;
            return Ok(Some(entries));
        }
    }
}

pub(crate) fn unsupported_directory_information_class(code: u32) -> bool {
    matches!(
        code,
        ERROR_INVALID_FUNCTION
            | ERROR_INVALID_LEVEL
            | ERROR_INVALID_PARAMETER
            | ERROR_NOT_SUPPORTED
    )
}

/// Open one object for metadata queries without granting file-content read access.
pub(crate) fn open_metadata_no_follow(path: &Path) -> io::Result<RawOpenedPath> {
    open_path_no_follow_with_access(
        path,
        FILE_READ_ATTRIBUTES,
        FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
    )
}

/// Open metadata without allowing rename/delete handles while this handle is live.
pub(crate) fn open_metadata_pinned_no_follow(path: &Path) -> io::Result<RawOpenedPath> {
    open_path_no_follow_with_access(
        path,
        FILE_READ_ATTRIBUTES,
        FILE_SHARE_READ | FILE_SHARE_WRITE,
    )
}

/// Open one object with the exact access required by a later Recycle Bin operation.
///
/// Requesting `DELETE` is non-mutating, but it fails before any Shell call when ACLs or an
/// existing handle do not permit removal. The no-follow flag keeps reparse points observable.
#[cfg(feature = "cleanup-adapter")]
pub(crate) fn open_recycle_preflight_no_follow(path: &Path) -> io::Result<RawOpenedPath> {
    open_path_no_follow_with_access(
        path,
        FILE_READ_ATTRIBUTES | DELETE,
        FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
    )
}

/// Open one directory for metadata queries and scan-root authorization.
pub(crate) fn open_directory_no_follow(path: &Path) -> io::Result<RawOpenedPath> {
    open_path_no_follow_with_access(
        path,
        FILE_READ_ATTRIBUTES | FILE_LIST_DIRECTORY,
        FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
    )
}

/// Pin a directory's location while its enumeration handle is live. Existing or new
/// delete/rename handles conflict; access remains read-only and is released on drop.
pub(crate) fn open_directory_for_enumeration(path: &Path) -> io::Result<RawOpenedPath> {
    open_path_no_follow_with_access(
        path,
        FILE_READ_ATTRIBUTES | FILE_LIST_DIRECTORY,
        FILE_SHARE_READ | FILE_SHARE_WRITE,
    )
}

fn open_path_no_follow_with_access(
    path: &Path,
    desired_access: u32,
    share_mode: u32,
) -> io::Result<RawOpenedPath> {
    let wide = wide_path(path)?;
    // SAFETY: `wide` is NUL-terminated and alive for the call. No security attributes or template
    // handle are supplied. A successful raw handle is immediately transferred to `File`.
    let handle = unsafe {
        CreateFileW(
            wide.as_ptr(),
            desired_access,
            share_mode,
            std::ptr::null(),
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
            std::ptr::null_mut(),
        )
    };
    if handle == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }

    // SAFETY: `handle` is newly owned by this function and is transferred exactly once. `File`
    // closes it on every subsequent return path.
    let file = unsafe { File::from_raw_handle(handle) };
    Ok(RawOpenedPath {
        file: Arc::new(file),
    })
}

pub(crate) fn drive_type(path: &Path) -> io::Result<u32> {
    let root = drive_root(path).ok_or_else(|| {
        io::Error::new(io::ErrorKind::InvalidInput, "path has no local drive root")
    })?;
    let wide = wide_nul(root.as_os_str());
    // SAFETY: `wide` is a live NUL-terminated drive-root string.
    Ok(unsafe { GetDriveTypeW(wide.as_ptr()) })
}

pub(crate) fn path_component_eq(left: &OsStr, right: &OsStr) -> bool {
    let left: Vec<u16> = left.encode_wide().collect();
    let right: Vec<u16> = right.encode_wide().collect();
    let Ok(left_len) = i32::try_from(left.len()) else {
        return false;
    };
    let Ok(right_len) = i32::try_from(right.len()) else {
        return false;
    };
    // SAFETY: both slices remain alive, their lengths are exact and fit i32, and the API only
    // reads the provided UTF-16 units. Empty slices are accepted with a zero length.
    unsafe {
        CompareStringOrdinal(
            left.as_ptr(),
            left_len,
            right.as_ptr(),
            right_len,
            true.into(),
        ) == CSTR_EQUAL
    }
}

/// Compare canonical Windows paths using ordinal case-insensitive component comparison.
pub(crate) fn paths_equal(left: &Path, right: &Path) -> bool {
    let left_components = left.components().collect::<Vec<_>>();
    let right_components = right.components().collect::<Vec<_>>();
    left_components.len() == right_components.len()
        && left_components
            .iter()
            .zip(right_components.iter())
            .all(|(left, right)| path_component_eq(left.as_os_str(), right.as_os_str()))
}

/// Use the Shell's Recycle Bin implementation from an isolated single-threaded COM apartment.
#[cfg(feature = "cleanup-adapter")]
pub(crate) fn recycle_via_shell(path: &Path) -> io::Result<crate::recycle::RecycleBinOutcome> {
    let path = shell_parsing_path(path)?;
    let (sender, receiver) = std::sync::mpsc::sync_channel(1);
    std::thread::Builder::new()
        .name("slothspace-recycle-sta".into())
        .spawn(move || {
            let _ = sender.send(recycle_on_sta(&path));
        })
        .map_err(io::Error::other)?;
    receiver
        .recv()
        .map_err(|_| io::Error::new(io::ErrorKind::Interrupted, "Recycle Bin worker stopped"))?
}

/// Reveal one already reviewed filesystem object from an isolated Shell STA.
pub(crate) fn reveal_via_shell(path: &Path) -> io::Result<()> {
    let path = shell_parsing_path(path)?;
    let (sender, receiver) = std::sync::mpsc::sync_channel(1);
    std::thread::Builder::new()
        .name("slothspace-reveal-sta".into())
        .spawn(move || {
            let _ = sender.send(reveal_on_sta(&path));
        })
        .map_err(io::Error::other)?;
    receiver
        .recv()
        .map_err(|_| io::Error::new(io::ErrorKind::Interrupted, "Explorer worker stopped"))?
}

fn shell_parsing_path(path: &Path) -> io::Result<Vec<u16>> {
    let mut value: Vec<u16> = path.as_os_str().encode_wide().collect();
    if value.contains(&0) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Windows paths may not contain an embedded NUL",
        ));
    }
    // `SHCreateItemFromParsingName` rejects a verbatim DOS prefix with E_INVALIDARG. The target
    // has already passed no-follow identity/final-path verification, and IFileOperation receives
    // a local parsing name rather than an arbitrary Shell namespace string. The Shell APIs used
    // here support normal long DOS paths on Windows 10/11 when long paths are enabled.
    let verbatim_prefix: Vec<u16> = OsStr::new(r"\\?\").encode_wide().collect();
    if value.starts_with(&verbatim_prefix) {
        value.drain(..verbatim_prefix.len());
    }
    value.push(0);
    Ok(value)
}

#[cfg(feature = "cleanup-adapter")]
fn recycle_on_sta(path: &[u16]) -> io::Result<crate::recycle::RecycleBinOutcome> {
    // SAFETY: this worker owns its STA lifetime and no COM object crosses thread boundaries.
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok() }.map_err(com_error)?;
    let apartment = ComApartment;
    let result = (|| {
        // SAFETY: `path` is live NUL-terminated UTF-16 data created by `wide_path`.
        let item: IShellItem = unsafe { SHCreateItemFromParsingName(PCWSTR(path.as_ptr()), None) }
            .map_err(com_error)?;
        // SAFETY: FileOperation is an in-proc Shell COM class used only in this STA.
        let operation: IFileOperation =
            unsafe { CoCreateInstance(&FileOperation, None, CLSCTX_INPROC_SERVER) }
                .map_err(com_error)?;
        // SAFETY: the operation and shell item are live on the same STA. The flags explicitly
        // request the Recycle Bin; no permanent-delete or command fallback is available here.
        unsafe {
            operation
                .SetOperationFlags(
                    FOF_ALLOWUNDO | FOFX_RECYCLEONDELETE | FOF_NOCONFIRMATION | FOF_SILENT,
                )
                .map_err(com_error)?;
            operation.DeleteItem(&item, None).map_err(com_error)?;
            operation.PerformOperations().map_err(com_error)?;
            if operation
                .GetAnyOperationsAborted()
                .map_err(com_error)?
                .as_bool()
            {
                return Ok(crate::recycle::RecycleBinOutcome::Aborted);
            }
        }
        Ok(crate::recycle::RecycleBinOutcome::Recycled)
    })();
    drop(apartment);
    result
}

fn reveal_on_sta(path: &[u16]) -> io::Result<()> {
    // SAFETY: this worker owns its STA lifetime and no PIDL crosses thread boundaries.
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok() }.map_err(com_error)?;
    let apartment = ComApartment;
    let result = (|| {
        // SAFETY: `path` is live NUL-terminated UTF-16 produced by `shell_parsing_path`.
        let full = unsafe { ILCreateFromPathW(path.as_ptr()) };
        if full.is_null() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "Explorer could not resolve the reviewed item",
            ));
        }
        let full = OwnedPidl(full);
        // SAFETY: `full` is a live absolute PIDL and remains alive through the Shell call.
        let parent = unsafe { ILClone(full.0) };
        if parent.is_null() {
            return Err(io::Error::other(
                "Explorer could not clone the reviewed location",
            ));
        }
        let parent = OwnedPidl(parent);
        // SAFETY: `full` is non-null and points to a terminated PIDL owned above.
        let child = unsafe { ILFindLastID(full.0) };
        if child.is_null() {
            return Err(io::Error::other(
                "Explorer could not identify the reviewed item",
            ));
        }
        // SAFETY: `parent` is a mutable clone owned on this STA.
        if unsafe { ILRemoveLastID(parent.0) } == 0 {
            return Err(io::Error::other(
                "Explorer could not identify the parent folder",
            ));
        }
        let children = [child.cast_const()];
        // SAFETY: `parent`, `full`, and the one-element child array remain live for this call.
        let opened = unsafe { SHOpenFolderAndSelectItems(parent.0, 1, children.as_ptr(), 0) };
        if opened < 0 {
            return Err(io::Error::from_raw_os_error(opened));
        }
        Ok(())
    })();
    drop(apartment);
    result
}

struct OwnedPidl(*mut ITEMIDLIST);

impl Drop for OwnedPidl {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: this PIDL was allocated by the Shell and is released exactly once here.
            unsafe { ILFree(self.0) };
        }
    }
}

struct ComApartment;

impl Drop for ComApartment {
    fn drop(&mut self) {
        // SAFETY: this guard is created only after successful CoInitializeEx on this worker.
        unsafe { CoUninitialize() };
    }
}

fn com_error(error: windows::core::Error) -> io::Error {
    io::Error::from_raw_os_error(error.code().0)
}

fn file_identity(file: &File) -> io::Result<RawFileIdentity> {
    let handle = file.as_raw_handle() as HANDLE;
    let mut identity = FILE_ID_INFO::default();

    // SAFETY: `handle` belongs to the live borrowed `File`; `identity` is correctly sized writable
    // storage and is not read until success.
    let succeeded = unsafe {
        GetFileInformationByHandleEx(
            handle,
            FileIdInfo,
            (&mut identity as *mut FILE_ID_INFO).cast(),
            std::mem::size_of::<FILE_ID_INFO>() as u32,
        )
    };

    let standard = file_standard_info(file).ok();
    if succeeded != 0 {
        return Ok(RawFileIdentity {
            volume_serial: identity.VolumeSerialNumber,
            file_index: {
                let value = u128::from_le_bytes(identity.FileId.Identifier);
                (value != 0).then_some(value)
            },
            hard_link_count: standard.map(|value| value.hard_link_count),
        });
    }

    let mut legacy = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: `handle` is live and `legacy` is valid writable storage.
    let legacy_succeeded = unsafe { GetFileInformationByHandle(handle, &mut legacy) };
    if legacy_succeeded == 0 {
        return Err(io::Error::last_os_error());
    }

    Ok(RawFileIdentity {
        volume_serial: u64::from(legacy.dwVolumeSerialNumber),
        file_index: {
            let value = (u64::from(legacy.nFileIndexHigh) << 32) | u64::from(legacy.nFileIndexLow);
            (value != 0).then_some(u128::from(value))
        },
        hard_link_count: Some(legacy.nNumberOfLinks),
    })
}

fn file_standard_info(file: &File) -> io::Result<RawFileStandardInfo> {
    let handle = file.as_raw_handle() as HANDLE;
    let mut standard = FILE_STANDARD_INFO::default();
    // SAFETY: `standard` is exact writable storage for FileStandardInfo.
    let succeeded = unsafe {
        GetFileInformationByHandleEx(
            handle,
            FileStandardInfo,
            (&mut standard as *mut FILE_STANDARD_INFO).cast(),
            std::mem::size_of::<FILE_STANDARD_INFO>() as u32,
        )
    };
    if succeeded == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(RawFileStandardInfo {
        logical_size: u64::try_from(standard.EndOfFile).ok(),
        allocated_size: u64::try_from(standard.AllocationSize).ok(),
        hard_link_count: standard.NumberOfLinks,
    })
}

fn attribute_tag(file: &File) -> io::Result<RawAttributeTag> {
    let handle = file.as_raw_handle() as HANDLE;
    let mut tag = FILE_ATTRIBUTE_TAG_INFO::default();
    // SAFETY: `tag` is exact writable storage for FileAttributeTagInfo.
    let succeeded = unsafe {
        GetFileInformationByHandleEx(
            handle,
            FileAttributeTagInfo,
            (&mut tag as *mut FILE_ATTRIBUTE_TAG_INFO).cast(),
            std::mem::size_of::<FILE_ATTRIBUTE_TAG_INFO>() as u32,
        )
    };
    if succeeded != 0 {
        return Ok(RawAttributeTag {
            attributes: tag.FileAttributes,
            reparse_tag: tag.ReparseTag,
        });
    }

    // Some compatible filesystems (including the reviewed exFAT VHDX fixture) reject the newer
    // FileAttributeTagInfo class. Preserve no-follow safety: use the handle-bound legacy
    // attributes only when they prove this object is not a reparse point. If the fallback cannot
    // establish that fact, leave the caller fail-closed with the original platform error.
    let attribute_tag_error = io::Error::last_os_error();
    let Some(code) = attribute_tag_error.raw_os_error() else {
        return Err(attribute_tag_error);
    };
    if !unsupported_directory_information_class(code as u32) {
        return Err(attribute_tag_error);
    }

    let mut legacy = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: `handle` is live and `legacy` is valid writable storage.
    let legacy_succeeded = unsafe { GetFileInformationByHandle(handle, &mut legacy) };
    if legacy_succeeded == 0 || legacy.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Err(attribute_tag_error);
    }

    Ok(RawAttributeTag {
        attributes: legacy.dwFileAttributes,
        reparse_tag: 0,
    })
}

fn basic_info(file: &File) -> io::Result<RawBasicInfo> {
    let handle = file.as_raw_handle() as HANDLE;
    let mut basic = FILE_BASIC_INFO::default();
    // SAFETY: `basic` is exact writable storage for FileBasicInfo.
    let succeeded = unsafe {
        GetFileInformationByHandleEx(
            handle,
            FileBasicInfo,
            (&mut basic as *mut FILE_BASIC_INFO).cast(),
            std::mem::size_of::<FILE_BASIC_INFO>() as u32,
        )
    };
    if succeeded == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(RawBasicInfo {
        creation_time: basic.CreationTime,
        last_write_time: basic.LastWriteTime,
    })
}

fn final_path(file: &File) -> io::Result<PathBuf> {
    let handle = file.as_raw_handle() as HANDLE;
    let flags = FILE_NAME_NORMALIZED | VOLUME_NAME_DOS;
    // SAFETY: a zero-length size query permits a null output pointer.
    let required = unsafe { GetFinalPathNameByHandleW(handle, std::ptr::null_mut(), 0, flags) };
    if required == 0 {
        return Err(io::Error::last_os_error());
    }

    let mut buffer = vec![0_u16; required as usize + 1];
    // SAFETY: `buffer` is writable for its advertised length and the handle is live.
    let written = unsafe {
        GetFinalPathNameByHandleW(handle, buffer.as_mut_ptr(), buffer.len() as u32, flags)
    };
    if written == 0 {
        return Err(io::Error::last_os_error());
    }
    if written as usize >= buffer.len() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "final path changed while it was queried",
        ));
    }
    buffer.truncate(written as usize);
    Ok(PathBuf::from(OsString::from_wide(&buffer)))
}

#[derive(Clone, Copy)]
struct DirectoryRecordLayout {
    fixed_size: usize,
    name_offset: usize,
    alignment: usize,
    read_fields: unsafe fn(*const u8) -> DirectoryRecordFields,
}

#[derive(Clone, Copy)]
struct DirectoryRecordFields {
    next_offset: u32,
    attributes: u32,
    reparse_tag: Option<u32>,
    logical_size: Option<u64>,
    allocated_size: Option<u64>,
    creation_time: i64,
    last_write_time: i64,
    file_index: Option<u128>,
    name_bytes: u32,
}

unsafe fn parse_extended_directory_batch(
    buffer: *const u8,
    capacity: usize,
) -> io::Result<Vec<RawDirectoryEntry>> {
    unsafe fn read_fields(buffer: *const u8) -> DirectoryRecordFields {
        // SAFETY: the shared parser checks the fixed record header before invoking this function.
        let record = unsafe { std::ptr::read_unaligned(buffer.cast::<FILE_ID_EXTD_DIR_INFO>()) };
        let raw_file_id = u128::from_le_bytes(record.FileId.Identifier);
        DirectoryRecordFields {
            next_offset: record.NextEntryOffset,
            attributes: record.FileAttributes,
            reparse_tag: (record.FileAttributes
                & windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT
                != 0)
                .then_some(record.ReparsePointTag)
                .filter(|tag| *tag != 0),
            logical_size: u64::try_from(record.EndOfFile).ok(),
            allocated_size: u64::try_from(record.AllocationSize).ok(),
            creation_time: record.CreationTime,
            last_write_time: record.LastWriteTime,
            file_index: (raw_file_id != 0).then_some(raw_file_id),
            name_bytes: record.FileNameLength,
        }
    }

    // SAFETY: the caller guarantees a successful extended-class native record buffer; the shared
    // parser applies this exact structure's fixed header, filename offset, and alignment.
    unsafe {
        parse_directory_batch(
            buffer,
            capacity,
            DirectoryRecordLayout {
                fixed_size: std::mem::size_of::<FILE_ID_EXTD_DIR_INFO>(),
                name_offset: std::mem::offset_of!(FILE_ID_EXTD_DIR_INFO, FileName),
                alignment: std::mem::align_of::<FILE_ID_EXTD_DIR_INFO>(),
                read_fields,
            },
        )
    }
}

unsafe fn parse_compatible_directory_batch(
    buffer: *const u8,
    capacity: usize,
) -> io::Result<Vec<RawDirectoryEntry>> {
    unsafe fn read_fields(buffer: *const u8) -> DirectoryRecordFields {
        // SAFETY: the shared parser checks the fixed record header before invoking this function.
        let record = unsafe { std::ptr::read_unaligned(buffer.cast::<FILE_ID_BOTH_DIR_INFO>()) };
        let raw_file_id = u64::from_le_bytes(record.FileId.to_le_bytes());
        DirectoryRecordFields {
            next_offset: record.NextEntryOffset,
            attributes: record.FileAttributes,
            // FILE_ID_BOTH_DIR_INFO exposes EA size, not a reparse tag. Guessing would make the
            // result actively misleading; the reparse attribute still prevents traversal.
            reparse_tag: None,
            logical_size: u64::try_from(record.EndOfFile).ok(),
            allocated_size: u64::try_from(record.AllocationSize).ok(),
            creation_time: record.CreationTime,
            last_write_time: record.LastWriteTime,
            file_index: (raw_file_id != 0).then_some(u128::from(raw_file_id)),
            name_bytes: record.FileNameLength,
        }
    }

    // SAFETY: the caller guarantees a successful compatible-class native record buffer; the
    // shared parser applies this exact structure's fixed header, filename offset, and alignment.
    unsafe {
        parse_directory_batch(
            buffer,
            capacity,
            DirectoryRecordLayout {
                fixed_size: std::mem::size_of::<FILE_ID_BOTH_DIR_INFO>(),
                name_offset: std::mem::offset_of!(FILE_ID_BOTH_DIR_INFO, FileName),
                alignment: std::mem::align_of::<FILE_ID_BOTH_DIR_INFO>(),
                read_fields,
            },
        )
    }
}

unsafe fn parse_directory_batch(
    buffer: *const u8,
    capacity: usize,
    layout: DirectoryRecordLayout,
) -> io::Result<Vec<RawDirectoryEntry>> {
    if layout.fixed_size == 0 || layout.name_offset >= layout.fixed_size || layout.alignment == 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid native directory record layout",
        ));
    }
    let mut entries = Vec::new();
    let mut offset = 0_usize;

    loop {
        if capacity < layout.fixed_size || offset > capacity - layout.fixed_size {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "directory record header exceeded native buffer",
            ));
        }
        // SAFETY: the caller guarantees a successful native record buffer; the bounds check above
        // covers the selected structure's fixed header and its reader uses unaligned loads.
        let fields = unsafe { (layout.read_fields)(buffer.add(offset)) };
        let name_bytes = usize::try_from(fields.name_bytes).map_err(|_| {
            io::Error::new(io::ErrorKind::InvalidData, "directory name length overflow")
        })?;
        let name_start = offset.checked_add(layout.name_offset).ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidData, "directory name offset overflow")
        })?;
        if name_bytes == 0
            || name_bytes % std::mem::size_of::<u16>() != 0
            || name_bytes > capacity.saturating_sub(name_start)
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "directory name exceeded native record",
            ));
        }
        let name_units = name_bytes / std::mem::size_of::<u16>();
        let mut name = Vec::with_capacity(name_units);
        for index in 0..name_units {
            // SAFETY: name_bytes was checked against the buffer. UTF-16 loads may be unaligned.
            let unit = unsafe {
                std::ptr::read_unaligned(
                    buffer
                        .add(name_start + index * std::mem::size_of::<u16>())
                        .cast::<u16>(),
                )
            };
            if unit == 0 {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "directory name contained an embedded NUL",
                ));
            }
            name.push(unit);
        }
        let name = OsString::from_wide(&name);
        if name != OsStr::new(".") && name != OsStr::new("..") {
            entries.push(RawDirectoryEntry {
                name,
                attributes: fields.attributes,
                reparse_tag: fields.reparse_tag,
                logical_size: fields.logical_size,
                allocated_size: fields.allocated_size,
                creation_time: fields.creation_time,
                last_write_time: fields.last_write_time,
                file_index: fields.file_index,
            });
        }

        if fields.next_offset == 0 {
            break;
        }
        let next = usize::try_from(fields.next_offset).map_err(|_| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                "directory record offset overflow",
            )
        })?;
        let record_bytes = layout.name_offset.checked_add(name_bytes).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                "directory record length overflow",
            )
        })?;
        if next < record_bytes
            || next % layout.alignment != 0
            || next > capacity.saturating_sub(offset)
            || offset + next > capacity.saturating_sub(layout.fixed_size)
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "invalid native directory record offset",
            ));
        }
        offset += next;
    }
    Ok(entries)
}

pub(crate) fn local_volumes() -> io::Result<Vec<RawVolume>> {
    // SAFETY: a zero-sized query permits a null output pointer by API contract.
    let required = unsafe { GetLogicalDriveStringsW(0, std::ptr::null_mut()) };
    if required == 0 {
        return Err(io::Error::last_os_error());
    }

    let mut buffer = vec![0_u16; required as usize + 1];
    // SAFETY: `buffer` has at least the advertised number of writable units.
    let written = unsafe { GetLogicalDriveStringsW(buffer.len() as u32, buffer.as_mut_ptr()) };
    if written == 0 || written as usize >= buffer.len() {
        return Err(io::Error::last_os_error());
    }

    let mut volumes = Vec::new();
    let mut offset = 0_usize;
    while offset < written as usize {
        let remaining = &buffer[offset..written as usize];
        let Some(length) = remaining.iter().position(|unit| *unit == 0) else {
            break;
        };
        if length == 0 {
            break;
        }
        let root_wide = &remaining[..length];
        let root = String::from_utf16_lossy(root_wide);
        let mut root_nul = root_wide.to_vec();
        root_nul.push(0);
        // SAFETY: `root_nul` is a live NUL-terminated drive-root string.
        let drive_type = unsafe { GetDriveTypeW(root_nul.as_ptr()) };
        volumes.push(read_volume(root, root_nul, drive_type));
        offset = offset.saturating_add(length + 1);
    }
    Ok(volumes)
}

pub(crate) fn volume_available_bytes(path: &Path) -> io::Result<u64> {
    let path = wide_path(path)?;
    let mut available = 0_u64;
    // SAFETY: `path` is a live NUL-terminated absolute directory path and `available` is writable.
    let succeeded = unsafe {
        GetDiskFreeSpaceExW(
            path.as_ptr(),
            &mut available,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    if succeeded == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(available)
}

fn read_volume(root: String, root_nul: Vec<u16>, drive_type: u32) -> RawVolume {
    let mut label = vec![0_u16; 261];
    let mut filesystem = vec![0_u16; 64];
    let mut serial_number = 0_u32;
    // SAFETY: every output buffer is writable for its advertised length.
    let info_ok = unsafe {
        GetVolumeInformationW(
            root_nul.as_ptr(),
            label.as_mut_ptr(),
            label.len() as u32,
            &mut serial_number,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            filesystem.as_mut_ptr(),
            filesystem.len() as u32,
        )
    };
    // SAFETY: read immediately after the failed call.
    let info_error = (info_ok == 0).then(|| unsafe { GetLastError() });

    let mut available = 0_u64;
    let mut total = 0_u64;
    // SAFETY: root is NUL-terminated and requested outputs are writable u64s.
    let space_ok = unsafe {
        GetDiskFreeSpaceExW(
            root_nul.as_ptr(),
            &mut available,
            &mut total,
            std::ptr::null_mut(),
        )
    };
    // SAFETY: read immediately after the failed call.
    let space_error = (space_ok == 0).then(|| unsafe { GetLastError() });

    RawVolume {
        root,
        drive_type,
        label: (info_ok != 0)
            .then(|| utf16_buffer(&label))
            .filter(|value| !value.is_empty()),
        filesystem: (info_ok != 0)
            .then(|| utf16_buffer(&filesystem))
            .filter(|value| !value.is_empty()),
        serial_number: (info_ok != 0).then_some(serial_number),
        total_bytes: (space_ok != 0).then_some(total),
        available_bytes: (space_ok != 0).then_some(available),
        platform_error: info_error.or(space_error),
    }
}

fn drive_root(path: &Path) -> Option<PathBuf> {
    use std::path::{Component, Prefix};

    let prefix = match path.components().next()? {
        Component::Prefix(prefix) => match prefix.kind() {
            Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => letter,
            _ => return None,
        },
        _ => return None,
    };
    Some(PathBuf::from(format!("{}:\\", char::from(prefix))))
}

fn utf16_buffer(buffer: &[u16]) -> String {
    let length = buffer
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..length])
}

fn wide_nul(value: &OsStr) -> Vec<u16> {
    value.encode_wide().chain(std::iter::once(0)).collect()
}

fn wide_path(path: &Path) -> io::Result<Vec<u16>> {
    let original: Vec<u16> = path.as_os_str().encode_wide().collect();
    if original.contains(&0) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Windows paths may not contain an embedded NUL",
        ));
    }
    let extended_prefix: Vec<u16> = OsStr::new(r"\\?\").encode_wide().collect();
    let device_prefix: Vec<u16> = OsStr::new(r"\??\").encode_wide().collect();
    let unc_prefix: Vec<u16> = OsStr::new(r"\\").encode_wide().collect();

    let mut wide = if original.starts_with(&extended_prefix) || original.starts_with(&device_prefix)
    {
        original
    } else if original.starts_with(&unc_prefix) {
        let mut value: Vec<u16> = OsStr::new(r"\\?\UNC\").encode_wide().collect();
        value.extend_from_slice(&original[2..]);
        value
    } else if path.is_absolute() {
        let mut value = extended_prefix;
        value.extend_from_slice(&original);
        value
    } else {
        original
    };
    wide.push(0);
    Ok(wide)
}

#[cfg(test)]
mod tests {
    use std::ffi::{OsStr, OsString};
    use std::os::windows::ffi::OsStringExt;
    use std::path::PathBuf;

    use windows_sys::Win32::Foundation::{
        ERROR_ACCESS_DENIED, ERROR_INVALID_LEVEL, ERROR_INVALID_PARAMETER, ERROR_NOT_SUPPORTED,
    };
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_ATTRIBUTE_REPARSE_POINT, FILE_ID_BOTH_DIR_INFO, FILE_ID_EXTD_DIR_INFO,
    };

    use super::{
        parse_compatible_directory_batch, parse_extended_directory_batch, path_component_eq,
        unsupported_directory_information_class, wide_path,
    };

    #[test]
    fn relative_open_rejects_inconsistent_or_unexpected_statuses() {
        use super::{relative_open_status, RelativeOpenStatus};
        use windows_sys::Win32::Foundation::{STATUS_ACCESS_DENIED, STATUS_OBJECT_NAME_NOT_FOUND};
        assert_eq!(relative_open_status(0, 0), RelativeOpenStatus::Success);
        assert_eq!(
            relative_open_status(STATUS_OBJECT_NAME_NOT_FOUND, 0),
            RelativeOpenStatus::Missing
        );
        assert_eq!(
            relative_open_status(STATUS_OBJECT_NAME_NOT_FOUND, STATUS_OBJECT_NAME_NOT_FOUND),
            RelativeOpenStatus::Missing
        );
        assert_eq!(
            relative_open_status(0, STATUS_ACCESS_DENIED),
            RelativeOpenStatus::Unknown
        );
        assert_eq!(
            relative_open_status(STATUS_OBJECT_NAME_NOT_FOUND, STATUS_ACCESS_DENIED),
            RelativeOpenStatus::Unknown
        );
        assert_eq!(
            relative_open_status(STATUS_ACCESS_DENIED, STATUS_OBJECT_NAME_NOT_FOUND),
            RelativeOpenStatus::Unknown
        );
    }

    #[test]
    fn absolute_drive_paths_receive_the_extended_prefix() {
        let wide = wide_path(&PathBuf::from(r"C:\folder\file.txt")).expect("valid path");
        let value = String::from_utf16(&wide[..wide.len() - 1]).expect("valid fixture");
        assert_eq!(value, r"\\?\C:\folder\file.txt");
    }

    #[test]
    fn path_component_comparison_uses_windows_ordinal_case_rules() {
        assert!(path_component_eq(
            OsStr::new("Folder"),
            OsStr::new("folder")
        ));
        assert!(!path_component_eq(
            OsStr::new("Folder"),
            OsStr::new("other")
        ));
    }

    #[test]
    fn embedded_nul_is_rejected_before_create_file() {
        let path = PathBuf::from(OsString::from_wide(&[
            b'C' as u16,
            b':' as u16,
            b'\\' as u16,
            b'a' as u16,
            0,
            b'b' as u16,
        ]));
        let error = wide_path(&path).expect_err("embedded NUL must never truncate a native path");
        assert_eq!(error.kind(), std::io::ErrorKind::InvalidInput);
    }

    #[test]
    fn directory_parser_rejects_an_untouched_zero_tail_as_a_record() {
        let words = vec![0_u64; 128];
        // SAFETY: `words` is fully initialized and remains live for the parser call.
        let error = unsafe {
            parse_extended_directory_batch(
                words.as_ptr().cast(),
                words.len() * std::mem::size_of::<u64>(),
            )
        }
        .expect_err("zeroed spare buffer space is not a directory record");
        assert!(error.to_string().contains("name"));
    }

    #[test]
    fn directory_parser_rejects_a_buffer_smaller_than_its_fixed_header() {
        let word = 0_u64;
        // SAFETY: the single initialized word remains live; the parser must reject its advertised
        // capacity before attempting a fixed native-record load.
        let error = unsafe {
            parse_extended_directory_batch(
                std::ptr::from_ref(&word).cast(),
                std::mem::size_of::<u64>(),
            )
        }
        .expect_err("short native buffers must fail before reading a header");
        assert!(error.to_string().contains("header"));
    }

    #[test]
    fn directory_parser_rejects_a_next_offset_inside_the_current_name() {
        let mut words = vec![0_u64; 128];
        let mut record = FILE_ID_EXTD_DIR_INFO {
            FileNameLength: 2,
            FileName: [b'x' as u16],
            ..FILE_ID_EXTD_DIR_INFO::default()
        };
        record.NextEntryOffset = std::mem::offset_of!(FILE_ID_EXTD_DIR_INFO, FileName) as u32;
        // SAFETY: the destination is aligned and large enough for the copied test record.
        unsafe {
            std::ptr::write_unaligned(words.as_mut_ptr().cast::<FILE_ID_EXTD_DIR_INFO>(), record);
        }
        // SAFETY: `words` is fully initialized and remains live for the parser call.
        let error = unsafe {
            parse_extended_directory_batch(
                words.as_ptr().cast(),
                words.len() * std::mem::size_of::<u64>(),
            )
        }
        .expect_err("the next record may not overlap the current filename");
        assert!(error.to_string().contains("offset"));
    }

    #[test]
    fn directory_parser_rejects_an_embedded_nul_filename() {
        let mut words = vec![0_u64; 128];
        let record = FILE_ID_EXTD_DIR_INFO {
            FileNameLength: 2,
            FileName: [0],
            ..FILE_ID_EXTD_DIR_INFO::default()
        };
        // SAFETY: the destination is aligned and large enough for the copied test record.
        unsafe {
            std::ptr::write_unaligned(words.as_mut_ptr().cast::<FILE_ID_EXTD_DIR_INFO>(), record);
        }
        // SAFETY: `words` is fully initialized and remains live for the parser call.
        let error = unsafe {
            parse_extended_directory_batch(
                words.as_ptr().cast(),
                words.len() * std::mem::size_of::<u64>(),
            )
        }
        .expect_err("kernel directory names may not smuggle a path terminator");
        assert!(error.to_string().contains("NUL"));
    }

    #[test]
    fn compatible_directory_parser_preserves_a_64_bit_file_identity() {
        let mut words = vec![0_u64; 128];
        let record = FILE_ID_BOTH_DIR_INFO {
            EndOfFile: 7,
            AllocationSize: 4096,
            FileAttributes: FILE_ATTRIBUTE_REPARSE_POINT,
            FileNameLength: 2,
            FileId: 42,
            FileName: [b'x' as u16],
            ..FILE_ID_BOTH_DIR_INFO::default()
        };
        // SAFETY: the destination is aligned and large enough for the copied test record.
        unsafe {
            std::ptr::write_unaligned(words.as_mut_ptr().cast::<FILE_ID_BOTH_DIR_INFO>(), record);
        }
        // SAFETY: `words` is fully initialized and remains live for the parser call.
        let entries = unsafe {
            parse_compatible_directory_batch(
                words.as_ptr().cast(),
                words.len() * std::mem::size_of::<u64>(),
            )
        }
        .expect("parse compatible native record");
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].name, OsStr::new("x"));
        assert_eq!(entries[0].logical_size, Some(7));
        assert_eq!(entries[0].allocated_size, Some(4096));
        assert_eq!(entries[0].file_index, Some(42));
        assert_eq!(entries[0].reparse_tag, None);
    }

    #[test]
    fn only_unsupported_information_class_errors_trigger_the_fallback() {
        assert!(unsupported_directory_information_class(
            ERROR_INVALID_PARAMETER
        ));
        assert!(unsupported_directory_information_class(ERROR_INVALID_LEVEL));
        assert!(unsupported_directory_information_class(ERROR_NOT_SUPPORTED));
        assert!(!unsupported_directory_information_class(
            ERROR_ACCESS_DENIED
        ));
    }
}
