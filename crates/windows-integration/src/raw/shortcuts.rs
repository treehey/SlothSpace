//! Fixed-scope, handle-validated read-only shortcut access. No Shell COM is involved.

use std::fs::File;
use std::io;
use std::os::windows::io::FromRawHandle;
use std::path::PathBuf;

use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT,
    FILE_FLAG_OPEN_REPARSE_POINT, FILE_READ_ATTRIBUTES, FILE_READ_DATA, FILE_SHARE_READ,
    OPEN_EXISTING,
};
use windows_sys::Win32::UI::Shell::{
    FOLDERID_CommonStartMenu, FOLDERID_StartMenu, KF_FLAG_DONT_VERIFY,
};

use crate::application_catalog::registry::local_path_comparison_key;
use crate::application_catalog::shortcuts::{
    read_cached_target, read_shortcut_app_id, read_shortcut_context, ControlledReader, ReadControl,
    ShortcutCollectionMetrics, ShortcutContents, StartMenuScope,
};

pub(crate) fn start_menu_root(scope: StartMenuScope) -> io::Result<PathBuf> {
    super::known_folder_path_with_flags(
        match scope {
            StartMenuScope::User => &FOLDERID_StartMenu,
            StartMenuScope::Public => &FOLDERID_CommonStartMenu,
        },
        KF_FLAG_DONT_VERIFY as u32,
    )
    .map(PathBuf::from)
}

fn open_verified_shortcut(
    node: &fs_model::FileSystemNode,
    control: &ReadControl<'_>,
    metrics: &mut ShortcutCollectionMetrics,
) -> io::Result<File> {
    control.check(metrics)?;
    let invalid = || io::Error::other("shortcut identity unavailable or changed");
    let expected = node.file_id.as_ref().ok_or_else(invalid)?;
    let wide = super::wide_path(&node.path)?;
    // SAFETY: NUL-terminated path and null optional pointers. Only content/attribute
    // read rights; no write/delete sharing, so the opened file cannot change mid-read.
    let handle = unsafe {
        CreateFileW(
            wide.as_ptr(),
            FILE_READ_ATTRIBUTES | FILE_READ_DATA,
            FILE_SHARE_READ,
            std::ptr::null(),
            OPEN_EXISTING,
            FILE_FLAG_OPEN_REPARSE_POINT,
            std::ptr::null_mut(),
        )
    };
    if handle == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: transfer newly owned handle exactly once; File closes on every return.
    let file = unsafe { File::from_raw_handle(handle) };
    let tag = super::attribute_tag(&file)?;
    let identity = super::file_identity(&file)?;
    let final_path = super::final_path(&file)?;
    if tag.attributes & (FILE_ATTRIBUTE_DIRECTORY | FILE_ATTRIBUTE_REPARSE_POINT) != 0
        || identity.volume_serial != expected.volume_serial
        || identity.file_index != Some(expected.file_index)
        || final_path.to_str().and_then(local_path_comparison_key)
            != node.path.to_str().and_then(local_path_comparison_key)
        || node
            .path
            .to_str()
            .and_then(local_path_comparison_key)
            .is_none()
    {
        return Err(invalid());
    }
    control.check(metrics)?;
    Ok(file)
}

#[cfg(test)]
pub(crate) fn read_shortcut_cached_target(
    node: &fs_model::FileSystemNode,
    control: &ReadControl<'_>,
    metrics: &mut ShortcutCollectionMetrics,
) -> io::Result<String> {
    let mut file = open_verified_shortcut(node, control, metrics)?;
    read_cached_target(&mut ControlledReader::new(&mut file, control, metrics))
}

pub(crate) fn read_shortcut_contents(
    node: &fs_model::FileSystemNode,
    control: &ReadControl<'_>,
    metrics: &mut ShortcutCollectionMetrics,
) -> io::Result<ShortcutContents> {
    let mut file = open_verified_shortcut(node, control, metrics)?;
    let target = read_cached_target(&mut ControlledReader::new(&mut file, control, metrics));
    let app_id = control.check(metrics).and_then(|()| {
        read_shortcut_app_id(&mut ControlledReader::new(&mut file, control, metrics))
    });
    let context = control.check(metrics).and_then(|()| {
        read_shortcut_context(&mut ControlledReader::new(&mut file, control, metrics))
    });
    Ok(ShortcutContents {
        target,
        app_id,
        context,
    })
}

/// Test-only Windows Shell serialization for a fixed, process-owned marked fixture.
#[cfg(test)]
pub(crate) fn create_owned_app_id_link(root: &std::path::Path) -> windows::core::Result<()> {
    use std::mem::ManuallyDrop;
    use std::os::windows::ffi::OsStrExt;
    use windows::core::{w, Interface, GUID, PCWSTR, PWSTR};
    use windows::Win32::Foundation::PROPERTYKEY;
    use windows::Win32::System::Com::StructuredStorage::{
        PROPVARIANT, PROPVARIANT_0, PROPVARIANT_0_0, PROPVARIANT_0_0_0,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemAlloc, CoUninitialize, IPersistFile,
        CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
    };
    use windows::Win32::System::Variant::VT_LPWSTR;
    use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
    use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};

    let resolved = root.canonicalize().expect("owned fixture root");
    assert_eq!(
        resolved.parent(),
        Some(std::env::temp_dir().canonicalize().unwrap().as_path())
    );
    assert!(resolved
        .file_name()
        .unwrap()
        .to_string_lossy()
        .starts_with("slothspace-owned-shortcut-bench-"));
    assert_eq!(
        std::fs::read(resolved.join(".slothspace-owned")).unwrap(),
        b"shortcut-benchmark-v1"
    );
    let target = root.join("fixture.exe");
    let output = root.join("隔离链接-00000.lnk");
    std::fs::write(&target, b"fixture; never execute").expect("owned dummy target");
    // IShellLink::SetPath expects a shell path, not the extended Win32 prefix
    // used by our file-opening adapter. These fixed temp paths are short.
    let target_wide: Vec<u16> = target.as_os_str().encode_wide().chain([0]).collect();
    let root_wide: Vec<u16> = root.as_os_str().encode_wide().chain([0]).collect();
    let output_wide: Vec<u16> = output.as_os_str().encode_wide().chain([0]).collect();
    assert!(target_wide.len() < 260 && output_wide.len() < 260);
    let id: Vec<u16> = "SlothSpace.Fixture!App".encode_utf16().chain([0]).collect();
    struct Apartment;
    impl Drop for Apartment {
        fn drop(&mut self) {
            unsafe { CoUninitialize() }
        }
    }
    // SAFETY: COM apartment is initialized for this test thread; all COM objects
    // drop before the apartment and point only to fixed values and the owned fixture.
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let _apartment = Apartment;
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.SetPath(PCWSTR(target_wide.as_ptr()))
            .expect("set fixture target");
        link.SetArguments(w!("--private-fixture-argument"))
            .expect("set fixture argument");
        link.SetWorkingDirectory(PCWSTR(root_wide.as_ptr()))
            .expect("set fixture working directory");
        link.SetIconLocation(PCWSTR(target_wide.as_ptr()), 0)
            .expect("set fixture icon location");
        let store: IPropertyStore = link.cast()?;
        let key = PROPERTYKEY {
            fmtid: GUID::from_u128(0x9f4c2855_9f79_4b39_a8d0_e1d42de1d5f3),
            pid: 5,
        };
        // PROPVARIANT's Drop calls PropVariantClear, which requires CoTaskMem storage.
        let owned_id = CoTaskMemAlloc(id.len() * std::mem::size_of::<u16>()).cast::<u16>();
        assert!(!owned_id.is_null());
        std::ptr::copy_nonoverlapping(id.as_ptr(), owned_id, id.len());
        let value = PROPVARIANT {
            Anonymous: PROPVARIANT_0 {
                Anonymous: ManuallyDrop::new(PROPVARIANT_0_0 {
                    vt: VT_LPWSTR,
                    Anonymous: PROPVARIANT_0_0_0 {
                        pwszVal: PWSTR(owned_id),
                    },
                    ..Default::default()
                }),
            },
        };
        store.SetValue(&key, &value).expect("set fixture app id");
        store.Commit().expect("commit fixture property");
        let persist: IPersistFile = link.cast()?;
        persist
            .Save(PCWSTR(output_wide.as_ptr()), true)
            .expect("save fixture shortcut");
    }
    Ok(())
}

/// Resolve only the fixed process-owned Shell fixture. This is not a production adapter.
#[cfg(test)]
pub(crate) fn resolve_owned_shell_fixture(root: &std::path::Path) -> windows::core::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows::core::{Interface, PCWSTR};
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, IPersistFile, CLSCTX_INPROC_SERVER,
        COINIT_APARTMENTTHREADED, STGM_READ,
    };
    use windows::Win32::UI::Shell::{
        IShellLinkW, ShellLink, SLR_NOLINKINFO, SLR_NOSEARCH, SLR_NOTRACK, SLR_NOUPDATE, SLR_NO_UI,
    };

    let resolved = root.canonicalize().expect("owned fixture root");
    assert_eq!(
        resolved.parent(),
        Some(std::env::temp_dir().canonicalize().unwrap().as_path())
    );
    assert!(resolved
        .file_name()
        .unwrap()
        .to_string_lossy()
        .starts_with("slothspace-owned-shortcut-bench-"));
    assert_eq!(
        std::fs::read(resolved.join(".slothspace-owned")).unwrap(),
        b"shortcut-benchmark-v1"
    );
    let path = root.join("隔离链接-00000.lnk");
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    assert!(wide.len() < 260);
    struct Apartment;
    impl Drop for Apartment {
        fn drop(&mut self) {
            unsafe { CoUninitialize() }
        }
    }
    // SAFETY: the fixed marked fixture is loaded read-only on this thread's COM
    // apartment. No UI, search, tracking, update, MSI or delete option is enabled.
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let _apartment = Apartment;
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        let persist: IPersistFile = link.cast()?;
        persist.Load(PCWSTR(wide.as_ptr()), STGM_READ)?;
        let flags =
            (SLR_NO_UI.0 | SLR_NOUPDATE.0 | SLR_NOSEARCH.0 | SLR_NOTRACK.0 | SLR_NOLINKINFO.0)
                as u32
                | (250_u32 << 16);
        link.Resolve(HWND(std::ptr::null_mut()), flags)
    }
}

/// Test-only sampling of visible top-level windows owned by one test child process.
#[cfg(test)]
pub(crate) fn owned_test_process_has_visible_window(process_id: u32) -> io::Result<bool> {
    use windows_sys::Win32::Foundation::{HWND, LPARAM};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowThreadProcessId, IsWindowVisible,
    };

    struct Observation {
        process_id: u32,
        visible: bool,
    }
    unsafe extern "system" fn observe(window: HWND, parameter: LPARAM) -> i32 {
        // SAFETY: EnumWindows invokes this synchronously while the caller's local
        // Observation is alive and exclusively borrowed by this callback.
        let observation = unsafe { &mut *(parameter as *mut Observation) };
        let mut owner = 0;
        // SAFETY: window is supplied by EnumWindows and owner points to a valid u32.
        unsafe { GetWindowThreadProcessId(window, &mut owner) };
        if owner == observation.process_id && unsafe { IsWindowVisible(window) } != 0 {
            observation.visible = true;
        }
        1
    }
    let mut observation = Observation {
        process_id,
        visible: false,
    };
    // SAFETY: callback and pointer remain valid until this synchronous call returns;
    // no window text, handle, or other process data is retained or logged.
    if unsafe {
        EnumWindows(
            Some(observe),
            (&mut observation as *mut Observation) as LPARAM,
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    Ok(observation.visible)
}

/// Positive control for the test monitor: a zero-sized, non-activating child-owned window.
#[cfg(test)]
pub(crate) fn create_owned_test_window() -> io::Result<()> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP, WS_VISIBLE,
    };
    let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
    // SAFETY: the built-in class name is NUL-terminated, all optional handles and
    // parameters are null, and the zero-sized window cannot activate the desktop.
    // The disposable test child owns it until the parent terminates the child.
    let window = unsafe {
        CreateWindowExW(
            WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
            class.as_ptr(),
            std::ptr::null(),
            WS_POPUP | WS_VISIBLE,
            0,
            0,
            0,
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null(),
        )
    };
    if window.is_null() {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}
