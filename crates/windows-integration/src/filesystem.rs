//! Handle-bound, read-only Windows filesystem adapter used by the M1 scanner.

use std::io;
use std::path::Path;

#[cfg(windows)]
use std::collections::{BTreeMap, HashMap};
#[cfg(windows)]
use std::sync::{Arc, Mutex};

#[cfg(feature = "cleanup-adapter")]
use cleanup_engine::RecycleBinCapability;
use fs_model::{FileIdentity, NodeType, ScanState, StorageFlags};
use scan_core::{ObservedEntry, ReadOnlyScanSource, ScanIssue, ScanIssueKind, SourceOutcome};

/// Read-only metadata operation that could not be completed for one path.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MetadataOperation {
    /// Opening a path for metadata-only queries failed.
    OpenFile,
    /// The filesystem did not provide a stable file identity.
    FileIdentity,
    /// The filesystem did not provide logical or physical allocation values.
    Allocation,
    /// Basic creation or modification times were unavailable.
    BasicInfo,
    /// The reparse tag could not be read even though the attribute was present.
    ReparseTag,
}

/// A non-fatal limitation retained alongside otherwise usable path metadata.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MetadataLimitation {
    /// The read-only metadata operation that failed.
    pub operation: MetadataOperation,
    /// Native Windows error code when one was available.
    pub platform_code: Option<u32>,
}

/// Windows-specific metadata that is not available through the portable Rust API.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WindowsPathMetadata {
    /// Canonical DOS path resolved from the opened no-follow handle.
    ///
    /// This is an execution-time safety datum, not a renderer-facing display string.
    pub final_path: std::path::PathBuf,
    /// Raw Windows file attributes.
    pub attributes: u32,
    /// Reparse tag, or `None` for an ordinary path or an unavailable tag.
    pub reparse_tag: Option<u32>,
    /// Volume-scoped physical file identity when available.
    pub file_identity: Option<FileIdentity>,
    /// Number of hard links when reported by the filesystem.
    pub hard_link_count: Option<u32>,
    /// Physical allocation in bytes for a regular file when available.
    pub allocated_size: Option<u64>,
    /// Whether Windows marks the file as sparse.
    pub is_sparse: bool,
    /// Whether Windows marks the file as compressed.
    pub is_compressed: bool,
    /// Non-fatal metadata fields that could not be collected.
    pub limitations: Vec<MetadataLimitation>,
}

/// Private-path anchor observed from the scan source's authorized root handle.
///
/// This is a transient observation, not operation authority. Callers must bind it to the
/// completed scan and discard it when that scan is retired. It never implements serialization.
#[derive(Clone)]
pub struct ScanRootAnchor {
    requested_path: std::path::PathBuf,
    final_path: std::path::PathBuf,
    identity: FileIdentity,
    #[cfg(windows)]
    pub(crate) root_handle: crate::raw::RawOpenedPath,
}

impl std::fmt::Debug for ScanRootAnchor {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("ScanRootAnchor([redacted])")
    }
}

impl ScanRootAnchor {
    /// Check that this anchor corresponds to the root node retained for the same scan.
    pub fn matches_root(&self, node: &fs_model::FileSystemNode) -> bool {
        node.parent_id.is_none()
            && node.node_type == NodeType::Directory
            && node.scan_state == ScanState::Complete
            && node.reparse_tag.is_none()
            && node.file_id == Some(self.identity)
            && node.path == self.requested_path
    }

    /// Construct the expected final path for a node already selected from that scan.
    ///
    /// This only checks lexical containment. Callers must also enforce completed/current scan
    /// generation, node identity, final-path equality and any relevant ancestry/policy checks.
    pub fn expected_final_path(
        &self,
        node: &fs_model::FileSystemNode,
    ) -> Option<std::path::PathBuf> {
        let relative = node.path.strip_prefix(&self.requested_path).ok()?;
        if relative
            .components()
            .any(|part| !matches!(part, std::path::Component::Normal(_)))
        {
            return None;
        }
        Some(self.final_path.join(relative))
    }
}

#[cfg(windows)]
#[derive(Debug)]
struct AuthorizedRoot {
    // Keeping this no-follow handle alive pins the authorized root object for this source.
    _handle: crate::raw::RawOpenedPath,
    final_path: std::path::PathBuf,
    requested_path: std::path::PathBuf,
    volume_serial: u64,
    identity: Option<FileIdentity>,
}

#[cfg(windows)]
#[derive(Debug, Default)]
struct ActiveReaderRegistry {
    state: Mutex<ActiveReaderState>,
}

#[cfg(windows)]
#[derive(Debug, Default)]
struct ActiveReaderState {
    next_id: u64,
    handles: BTreeMap<u64, crate::raw::RawCancelHandle>,
}

#[cfg(windows)]
impl ActiveReaderRegistry {
    fn register(
        self: &Arc<Self>,
        handle: crate::raw::RawCancelHandle,
    ) -> io::Result<ActiveReaderRegistration> {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let id = state.next_id;
        state.next_id = state.next_id.checked_add(1).ok_or_else(|| {
            io::Error::other("active directory reader identifier space was exhausted")
        })?;
        let replaced = state.handles.insert(id, handle);
        debug_assert!(replaced.is_none());
        Ok(ActiveReaderRegistration {
            id,
            registry: Arc::clone(self),
        })
    }

    fn unregister(&self, id: u64) {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .handles
            .remove(&id);
    }

    fn cancel_all(&self) {
        let handles = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .handles
            .values()
            .cloned()
            .collect::<Vec<_>>();
        for handle in handles {
            // Cancellation is best-effort. The engine remains cooperative between fixed-size
            // native batches and truthfully retains a worker when a filesystem driver cannot
            // interrupt its current synchronous query.
            let _ = handle.cancel_pending_io();
        }
    }
}

#[cfg(windows)]
#[derive(Debug)]
struct ActiveReaderRegistration {
    id: u64,
    registry: Arc<ActiveReaderRegistry>,
}

#[cfg(windows)]
impl Drop for ActiveReaderRegistration {
    fn drop(&mut self) {
        self.registry.unregister(self.id);
    }
}

/// Native read-only source consumed by the platform-neutral scan engine.
///
/// One instance authorizes one root. `observe_root` opens and records that root; every later
/// directory open must resolve to the same volume and a descendant of its handle-derived final
/// path. The final component is always opened with `FILE_FLAG_OPEN_REPARSE_POINT`.
///
/// Cancellation calls `CancelIoEx` for every exact directory handle currently registered. Native
/// `CreateFileW` and metadata queries that a filesystem driver does not make cancellable can still
/// finish only at their system-call boundary; the scan engine reports such a lingering worker.
#[cfg(windows)]
#[derive(Debug, Default)]
pub struct WindowsReadOnlyScanSource {
    authorized_root: std::sync::RwLock<Option<std::sync::Arc<AuthorizedRoot>>>,
    active_readers: Arc<ActiveReaderRegistry>,
    expected_directories: Arc<Mutex<HashMap<std::path::PathBuf, FileIdentity>>>,
}

/// Unsupported-platform placeholder preserving the cross-platform crate contract.
#[cfg(not(windows))]
#[derive(Debug, Default)]
pub struct WindowsReadOnlyScanSource;

impl WindowsReadOnlyScanSource {
    /// Copy the authorized root observed by this source, if a physical identity was available.
    ///
    /// This does not establish scan completion or a current task generation. The anchor retains
    /// one shared read-only root handle until its last clone is dropped.
    pub fn capture_root_anchor(&self) -> Option<ScanRootAnchor> {
        #[cfg(windows)]
        {
            let root = self.authorized_root.read().ok()?;
            let root = root.as_ref()?;
            Some(ScanRootAnchor {
                requested_path: root.requested_path.clone(),
                final_path: root.final_path.clone(),
                identity: root.identity?,
                root_handle: root._handle.clone(),
            })
        }
        #[cfg(not(windows))]
        {
            None
        }
    }
}

impl ReadOnlyScanSource for WindowsReadOnlyScanSource {
    fn observe_root(&self, root: &Path) -> Result<ObservedEntry, ScanIssue> {
        #[cfg(windows)]
        {
            self.observe_windows_root(root)
        }
        #[cfg(not(windows))]
        {
            Err(platform_issue(root, "Windows-only scan adapter"))
        }
    }

    fn read_directory<'a>(
        &'a self,
        directory: &'a Path,
    ) -> Result<Box<dyn Iterator<Item = SourceOutcome> + Send + 'a>, ScanIssue> {
        #[cfg(windows)]
        {
            self.read_windows_directory(directory)
        }
        #[cfg(not(windows))]
        {
            Err(platform_issue(directory, "Windows-only scan adapter"))
        }
    }

    fn cancel_pending_io(&self) {
        #[cfg(windows)]
        self.active_readers.cancel_all();
    }
}

#[cfg(windows)]
impl WindowsReadOnlyScanSource {
    fn observe_windows_root(&self, root: &Path) -> Result<ObservedEntry, ScanIssue> {
        use windows_sys::Win32::Storage::FileSystem::{
            FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT,
        };

        *self
            .authorized_root
            .write()
            .map_err(|_| platform_issue(root, "scan-root authorization state was unavailable"))? =
            None;
        validate_local_root(root)?;
        let opened = crate::raw::open_directory_no_follow(root)
            .map_err(|error| issue_from_io(root, &error, ScanIssueKind::Platform))?;
        let tag = opened
            .attribute_tag()
            .map_err(|error| issue_from_io(root, &error, ScanIssueKind::InvalidMetadata))?;
        if tag.attributes & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return Err(scope_issue(root, "scan root may not be a reparse point"));
        }
        if tag.attributes & FILE_ATTRIBUTE_DIRECTORY == 0 {
            return Err(scope_issue(
                root,
                "scan root must be a directory or local volume",
            ));
        }

        let final_path = opened
            .final_path()
            .map_err(|error| issue_from_io(root, &error, ScanIssueKind::InvalidMetadata))?;
        validate_local_drive_type(&final_path)?;
        let identity = opened
            .file_identity()
            .map_err(|error| issue_from_io(root, &error, ScanIssueKind::InvalidMetadata))?;
        let observation = observed_from_handle(&opened, root_name(root), tag, identity)?;
        let authorized = std::sync::Arc::new(AuthorizedRoot {
            _handle: opened,
            final_path,
            requested_path: root.to_path_buf(),
            volume_serial: identity.volume_serial,
            identity: identity.file_index.map(|file_index| FileIdentity {
                volume_serial: identity.volume_serial,
                file_index,
            }),
        });
        {
            let mut expected = self
                .expected_directories
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            expected.clear();
            if let Some(file_index) = identity.file_index {
                expected.insert(
                    root.to_path_buf(),
                    FileIdentity {
                        volume_serial: identity.volume_serial,
                        file_index,
                    },
                );
            }
        }
        let mut slot = self
            .authorized_root
            .write()
            .map_err(|_| platform_issue(root, "scan-root authorization state was unavailable"))?;
        *slot = Some(authorized);
        Ok(observation)
    }

    fn read_windows_directory<'a>(
        &'a self,
        directory: &'a Path,
    ) -> Result<Box<dyn Iterator<Item = SourceOutcome> + Send + 'a>, ScanIssue> {
        use windows_sys::Win32::Storage::FileSystem::{
            FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT,
        };

        let authorized = self
            .authorized_root
            .read()
            .map_err(|_| {
                platform_issue(directory, "scan-root authorization state was unavailable")
            })?
            .clone()
            .ok_or_else(|| scope_issue(directory, "scan root has not been authorized"))?;
        let relative = directory
            .strip_prefix(&authorized.requested_path)
            .map_err(|_| {
                scope_issue(
                    directory,
                    "directory resolved outside the authorized scan root",
                )
            })?;
        if relative
            .components()
            .any(|component| !matches!(component, std::path::Component::Normal(_)))
        {
            return Err(scope_issue(
                directory,
                "directory path contains an unsupported component",
            ));
        }
        let expected_path = authorized.final_path.join(relative);
        let opened = crate::raw::open_directory_for_enumeration(directory).map_err(|error| {
            issue_from_io(directory, &error, ScanIssueKind::DirectoryReadFailed)
        })?;
        let tag = opened
            .attribute_tag()
            .map_err(|error| issue_from_io(directory, &error, ScanIssueKind::InvalidMetadata))?;
        if tag.attributes & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return Err(scope_issue(
                directory,
                "directory became a reparse point before enumeration",
            ));
        }
        if tag.attributes & FILE_ATTRIBUTE_DIRECTORY == 0 {
            return Err(scope_issue(
                directory,
                "directory path no longer identifies a directory",
            ));
        }
        let identity = opened
            .file_identity()
            .map_err(|error| issue_from_io(directory, &error, ScanIssueKind::InvalidMetadata))?;

        // Identity detects replacement, but it does not prove a directory stayed
        // within the authorized root: an ancestor can be moved and linked back.
        let expected_identity = self
            .expected_directories
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(directory)
            .copied();

        if expected_identity.is_some_and(|expected| {
            expected.volume_serial != identity.volume_serial
                || Some(expected.file_index) != identity.file_index
        }) {
            return Err(changed_issue(
                directory,
                "directory identity changed after it was observed",
            ));
        }
        let final_path = opened
            .final_path()
            .map_err(|error| issue_from_io(directory, &error, ScanIssueKind::InvalidMetadata))?;
        if identity.volume_serial != authorized.volume_serial
            || !path_is_within(&authorized.final_path, &final_path)
            || expected_path.components().count() != final_path.components().count()
            || !path_is_within(&expected_path, &final_path)
        {
            return Err(scope_issue(
                directory,
                "directory resolved outside the authorized scan root",
            ));
        }

        let registration = self
            .active_readers
            .register(opened.cancel_handle())
            .map_err(|error| {
                issue_from_io(directory, &error, ScanIssueKind::DirectoryReadFailed)
            })?;
        Ok(Box::new(WindowsReadDirectory {
            directory: directory.to_path_buf(),
            expected_final_path: expected_path,
            reader: opened.into_directory_reader(),
            current_batch: Vec::new().into_iter(),
            volume_serial: identity.volume_serial,
            finished: false,
            _registration: registration,
            expected_directories: Arc::clone(&self.expected_directories),
        }))
    }
}

#[cfg(windows)]
struct WindowsReadDirectory {
    directory: std::path::PathBuf,
    expected_final_path: std::path::PathBuf,
    reader: crate::raw::RawDirectoryReader,
    current_batch: std::vec::IntoIter<crate::raw::RawDirectoryEntry>,
    volume_serial: u64,
    finished: bool,
    _registration: ActiveReaderRegistration,
    expected_directories: Arc<Mutex<HashMap<std::path::PathBuf, FileIdentity>>>,
}

#[cfg(windows)]
impl Iterator for WindowsReadDirectory {
    type Item = SourceOutcome;

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            if let Some(entry) = self.current_batch.next() {
                self.remember_directory_identity(&entry);
                return Some(SourceOutcome::Entry(observed_from_directory_record(
                    entry,
                    self.volume_serial,
                )));
            }
            if self.finished {
                return None;
            }
            if let Err(issue) = self.check_location() {
                self.finished = true;
                return Some(SourceOutcome::Issue(issue));
            }
            let batch = self.reader.next_batch();
            if let Err(issue) = self.check_location() {
                self.finished = true;
                return Some(SourceOutcome::Issue(issue));
            }
            match batch {
                Ok(Some(batch)) => self.current_batch = batch.into_iter(),
                Ok(None) => self.finished = true,
                Err(error) => {
                    self.finished = true;
                    return Some(SourceOutcome::Issue(directory_enumeration_issue(
                        &self.directory,
                        &error,
                    )));
                }
            }
        }
    }
}

#[cfg(windows)]
impl WindowsReadDirectory {
    fn check_location(&self) -> Result<(), ScanIssue> {
        let current = self.reader.final_path().map_err(|error| {
            issue_from_io(&self.directory, &error, ScanIssueKind::InvalidMetadata)
        })?;
        if self.expected_final_path.components().count() != current.components().count()
            || !path_is_within(&self.expected_final_path, &current)
        {
            return Err(changed_issue(
                &self.directory,
                "directory location changed during enumeration",
            ));
        }
        Ok(())
    }

    fn remember_directory_identity(&self, entry: &crate::raw::RawDirectoryEntry) {
        use windows_sys::Win32::Storage::FileSystem::{
            FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT,
        };

        if entry.attributes & FILE_ATTRIBUTE_DIRECTORY == 0
            || entry.attributes & FILE_ATTRIBUTE_REPARSE_POINT != 0
        {
            return;
        }
        let Some(file_index) = entry.file_index else {
            return;
        };
        self.expected_directories
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(
                self.directory.join(&entry.name),
                FileIdentity {
                    volume_serial: self.volume_serial,
                    file_index,
                },
            );
    }
}

/// Inspect one path through a no-follow handle.
#[cfg(windows)]
pub fn inspect_path(path: &Path) -> io::Result<WindowsPathMetadata> {
    validate_local_root(path).map_err(scan_issue_to_io)?;
    let opened = crate::raw::open_metadata_no_follow(path)?;
    inspect_opened(&opened, None).map(|observation| observation.windows)
}

/// Inspect a candidate and classify its opened volume for M3 Recycle Bin planning.
#[cfg(all(windows, feature = "cleanup-adapter"))]
pub fn inspect_cleanup_candidate(
    path: &Path,
) -> io::Result<(WindowsPathMetadata, RecycleBinCapability)> {
    validate_local_root(path).map_err(scan_issue_to_io)?;
    let opened = crate::raw::open_metadata_no_follow(path)?;
    let metadata = inspect_opened(&opened, None)?.windows;
    let capability = classify_recycle_bin_filesystem(&opened.volume_filesystem_name()?);
    Ok((metadata, capability))
}

/// Return an unsupported-platform error outside Windows.
#[cfg(all(not(windows), feature = "cleanup-adapter"))]
pub fn inspect_cleanup_candidate(
    _path: &Path,
) -> io::Result<(WindowsPathMetadata, RecycleBinCapability)> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "SlothSpace cleanup inspection is available only on Windows",
    ))
}

/// Execution-only inspection that also proves the current process can request delete access.
///
/// The returned guard keeps the no-follow handle alive through the Shell call. It does not make
/// the path-based Shell API race-free, so the caller still compares identity and canonical path.
#[cfg(all(windows, feature = "cleanup-adapter"))]
pub(crate) fn inspect_recycle_target(path: &Path) -> io::Result<RecycleTargetInspection> {
    validate_local_root(path).map_err(scan_issue_to_io)?;
    let handle = crate::raw::open_recycle_preflight_no_follow(path)?;
    let metadata = inspect_opened(&handle, None)?.windows;
    let capability = classify_recycle_bin_filesystem(&handle.volume_filesystem_name()?);
    Ok(RecycleTargetInspection {
        metadata,
        capability,
        _handle: handle,
    })
}

#[cfg(all(windows, feature = "cleanup-adapter"))]
pub(crate) struct RecycleTargetInspection {
    pub(crate) metadata: WindowsPathMetadata,
    pub(crate) capability: RecycleBinCapability,
    _handle: crate::raw::RawOpenedPath,
}

#[cfg(all(windows, feature = "cleanup-adapter"))]
fn classify_recycle_bin_filesystem(filesystem: &str) -> RecycleBinCapability {
    if filesystem.eq_ignore_ascii_case("NTFS") || filesystem.eq_ignore_ascii_case("exFAT") {
        RecycleBinCapability::Supported
    } else {
        RecycleBinCapability::Unsupported
    }
}

/// Return an unsupported-platform error outside Windows.
#[cfg(not(windows))]
pub fn inspect_path(_path: &Path) -> io::Result<WindowsPathMetadata> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "SlothSpace filesystem metadata is available only on Windows",
    ))
}

#[cfg(windows)]
struct HandleObservation {
    windows: WindowsPathMetadata,
    logical_size: Option<u64>,
    created_at: Option<std::time::SystemTime>,
    modified_at: Option<std::time::SystemTime>,
}

#[cfg(windows)]
fn inspect_opened(
    opened: &crate::raw::RawOpenedPath,
    known_identity: Option<crate::raw::RawFileIdentity>,
) -> io::Result<HandleObservation> {
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_ATTRIBUTE_COMPRESSED, FILE_ATTRIBUTE_REPARSE_POINT, FILE_ATTRIBUTE_SPARSE_FILE,
    };

    let final_path = opened.final_path()?;
    let tag = opened.attribute_tag()?;
    let is_reparse = tag.attributes & FILE_ATTRIBUTE_REPARSE_POINT != 0;
    let mut limitations = Vec::new();
    let identity = known_identity.or_else(|| match opened.file_identity() {
        Ok(value) => Some(value),
        Err(error) => {
            limitations.push(limitation(MetadataOperation::FileIdentity, &error));
            None
        }
    });
    let standard = match opened.standard_info() {
        Ok(value) => Some(value),
        Err(error) => {
            limitations.push(limitation(MetadataOperation::Allocation, &error));
            None
        }
    };
    let basic = match opened.basic_info() {
        Ok(value) => Some(value),
        Err(error) => {
            limitations.push(limitation(MetadataOperation::BasicInfo, &error));
            None
        }
    };

    Ok(HandleObservation {
        windows: WindowsPathMetadata {
            final_path,
            attributes: tag.attributes,
            reparse_tag: is_reparse.then_some(tag.reparse_tag),
            file_identity: identity.and_then(|value| {
                value.file_index.map(|file_index| FileIdentity {
                    volume_serial: value.volume_serial,
                    file_index,
                })
            }),
            hard_link_count: identity
                .and_then(|value| value.hard_link_count)
                .or_else(|| standard.map(|value| value.hard_link_count)),
            allocated_size: standard.and_then(|value| value.allocated_size),
            is_sparse: tag.attributes & FILE_ATTRIBUTE_SPARSE_FILE != 0,
            is_compressed: tag.attributes & FILE_ATTRIBUTE_COMPRESSED != 0,
            limitations,
        },
        logical_size: standard.and_then(|value| value.logical_size),
        created_at: basic.and_then(|value| windows_time(value.creation_time)),
        modified_at: basic.and_then(|value| windows_time(value.last_write_time)),
    })
}

#[cfg(windows)]
fn observed_from_handle(
    opened: &crate::raw::RawOpenedPath,
    name: std::ffi::OsString,
    tag: crate::raw::RawAttributeTag,
    identity: crate::raw::RawFileIdentity,
) -> Result<ObservedEntry, ScanIssue> {
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT,
    };

    let observation = inspect_opened(opened, Some(identity))
        .map_err(|error| issue_from_io(Path::new(&name), &error, ScanIssueKind::InvalidMetadata))?;
    let is_reparse = tag.attributes & FILE_ATTRIBUTE_REPARSE_POINT != 0;
    let node_type = if is_reparse {
        NodeType::ReparsePoint
    } else if tag.attributes & FILE_ATTRIBUTE_DIRECTORY != 0 {
        NodeType::Directory
    } else {
        NodeType::File
    };
    let state = if is_reparse {
        ScanState::LinkNotFollowed
    } else if observation.windows.limitations.is_empty() {
        ScanState::Complete
    } else {
        ScanState::Incomplete("metadata-unavailable".to_string())
    };
    Ok(ObservedEntry {
        extension: file_extension(node_type, &name),
        name,
        node_type,
        logical_size: if node_type == NodeType::File {
            observation.logical_size.unwrap_or(0)
        } else {
            0
        },
        allocated_size: (node_type == NodeType::File)
            .then_some(observation.windows.allocated_size)
            .flatten(),
        storage_flags: (node_type == NodeType::File).then_some(StorageFlags {
            sparse: observation.windows.is_sparse,
            compressed: observation.windows.is_compressed,
        }),
        modified_at: observation.modified_at,
        created_at: observation.created_at,
        file_id: observation.windows.file_identity,
        hard_link_count: observation.windows.hard_link_count,
        reparse_tag: observation.windows.reparse_tag,
        category: None,
        scan_state: state,
    })
}

#[cfg(windows)]
fn observed_from_directory_record(
    entry: crate::raw::RawDirectoryEntry,
    volume_serial: u64,
) -> ObservedEntry {
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_ATTRIBUTE_COMPRESSED, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT,
        FILE_ATTRIBUTE_SPARSE_FILE,
    };

    let is_reparse = entry.attributes & FILE_ATTRIBUTE_REPARSE_POINT != 0;
    let node_type = if is_reparse {
        NodeType::ReparsePoint
    } else if entry.attributes & FILE_ATTRIBUTE_DIRECTORY != 0 {
        NodeType::Directory
    } else {
        NodeType::File
    };
    ObservedEntry {
        extension: file_extension(node_type, &entry.name),
        name: entry.name,
        node_type,
        logical_size: if node_type == NodeType::File {
            entry.logical_size.unwrap_or(0)
        } else {
            0
        },
        allocated_size: if node_type == NodeType::File {
            entry.allocated_size
        } else {
            None
        },
        storage_flags: (node_type == NodeType::File).then_some(StorageFlags {
            sparse: entry.attributes & FILE_ATTRIBUTE_SPARSE_FILE != 0,
            compressed: entry.attributes & FILE_ATTRIBUTE_COMPRESSED != 0,
        }),
        modified_at: windows_time(entry.last_write_time),
        created_at: windows_time(entry.creation_time),
        file_id: entry.file_index.map(|file_index| FileIdentity {
            volume_serial,
            file_index,
        }),
        hard_link_count: None,
        reparse_tag: if is_reparse { entry.reparse_tag } else { None },
        category: None,
        scan_state: if is_reparse {
            ScanState::LinkNotFollowed
        } else {
            ScanState::Complete
        },
    }
}

#[cfg(windows)]
pub(crate) fn path_is_within(root: &Path, candidate: &Path) -> bool {
    // These are handle-derived normalized DOS paths. Directory components use exact
    // spelling: Windows can enable case sensitivity per directory, so folding them
    // could make distinct sibling directories appear to share a scan root.
    let root_components = root.components().collect::<Vec<_>>();
    let candidate_components = candidate.components().collect::<Vec<_>>();
    root_components.len() <= candidate_components.len()
        && root_components
            .iter()
            .zip(candidate_components.iter())
            .enumerate()
            .all(|(index, (root_component, candidate_component))| {
                if index == 0 {
                    crate::raw::path_component_eq(
                        root_component.as_os_str(),
                        candidate_component.as_os_str(),
                    )
                } else {
                    root_component.as_os_str() == candidate_component.as_os_str()
                }
            })
}

fn validate_local_root(root: &Path) -> Result<(), ScanIssue> {
    use std::path::{Component, Prefix};

    let supported_prefix = matches!(
        root.components().next(),
        Some(Component::Prefix(prefix))
            if matches!(prefix.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_))
    );
    if !root.is_absolute() || !supported_prefix {
        return Err(scope_issue(
            root,
            "scan root must be an absolute local drive path",
        ));
    }
    #[cfg(windows)]
    validate_local_drive_type(root)?;
    Ok(())
}

#[cfg(windows)]
fn validate_local_drive_type(path: &Path) -> Result<(), ScanIssue> {
    let drive_type = crate::raw::drive_type(path)
        .map_err(|error| issue_from_io(path, &error, ScanIssueKind::InvalidMetadata))?;
    if !supported_local_drive_type(drive_type) {
        return Err(scope_issue(
            path,
            "scan root must resolve to a fixed or removable local drive",
        ));
    }
    Ok(())
}

#[cfg(windows)]
pub(crate) fn supported_local_drive_type(drive_type: u32) -> bool {
    use windows_sys::Win32::System::WindowsProgramming::{DRIVE_FIXED, DRIVE_REMOVABLE};

    matches!(drive_type, DRIVE_FIXED | DRIVE_REMOVABLE)
}

fn root_name(root: &Path) -> std::ffi::OsString {
    root.file_name()
        .filter(|name| !name.is_empty())
        .map(std::ffi::OsStr::to_os_string)
        .unwrap_or_else(|| root.as_os_str().to_os_string())
}

fn file_extension(node_type: NodeType, name: &std::ffi::OsStr) -> Option<std::ffi::OsString> {
    (node_type == NodeType::File)
        .then(|| {
            Path::new(name)
                .extension()
                .map(std::ffi::OsStr::to_os_string)
        })
        .flatten()
}

#[cfg(windows)]
fn windows_time(value: i64) -> Option<std::time::SystemTime> {
    const WINDOWS_TO_UNIX_SECONDS: u64 = 11_644_473_600;
    let ticks = u64::try_from(value).ok()?;
    let seconds = ticks / 10_000_000;
    if seconds < WINDOWS_TO_UNIX_SECONDS {
        return None;
    }
    let nanos = ((ticks % 10_000_000) * 100) as u32;
    std::time::UNIX_EPOCH.checked_add(std::time::Duration::new(
        seconds - WINDOWS_TO_UNIX_SECONDS,
        nanos,
    ))
}

fn issue_from_io(path: &Path, error: &io::Error, fallback: ScanIssueKind) -> ScanIssue {
    let kind = match error.kind() {
        io::ErrorKind::PermissionDenied => ScanIssueKind::AccessDenied,
        io::ErrorKind::NotFound => ScanIssueKind::NotFound,
        _ => fallback,
    };
    ScanIssue {
        path: path.to_path_buf(),
        kind,
        platform_code: error
            .raw_os_error()
            .and_then(|code| u32::try_from(code).ok()),
        detail: match kind {
            ScanIssueKind::AccessDenied => "access denied while reading filesystem metadata",
            ScanIssueKind::NotFound => "entry disappeared before its handle was opened",
            ScanIssueKind::DirectoryReadFailed => "handle-bound directory enumeration failed",
            ScanIssueKind::InvalidMetadata => "filesystem metadata was unavailable",
            _ => "Windows filesystem adapter error",
        }
        .to_string(),
    }
}

#[cfg(windows)]
fn directory_enumeration_issue(path: &Path, error: &io::Error) -> ScanIssue {
    let mut issue = issue_from_io(path, error, ScanIssueKind::DirectoryReadFailed);
    if issue
        .platform_code
        .is_some_and(crate::raw::unsupported_directory_information_class)
    {
        issue.detail =
            "filesystem driver does not support handle-bound directory enumeration".to_string();
    }
    issue
}

#[cfg(windows)]
fn scan_issue_to_io(issue: ScanIssue) -> io::Error {
    issue.platform_code.map_or_else(
        || io::Error::new(io::ErrorKind::InvalidInput, issue.detail),
        |code| io::Error::from_raw_os_error(code as i32),
    )
}

fn scope_issue(path: &Path, detail: &'static str) -> ScanIssue {
    ScanIssue {
        path: path.to_path_buf(),
        kind: ScanIssueKind::InvalidMetadata,
        platform_code: None,
        detail: detail.to_string(),
    }
}

fn changed_issue(path: &Path, detail: &'static str) -> ScanIssue {
    ScanIssue {
        path: path.to_path_buf(),
        kind: ScanIssueKind::ChangedDuringScan,
        platform_code: None,
        detail: detail.to_string(),
    }
}

fn platform_issue(path: &Path, detail: &'static str) -> ScanIssue {
    ScanIssue {
        path: path.to_path_buf(),
        kind: ScanIssueKind::Platform,
        platform_code: None,
        detail: detail.to_string(),
    }
}

fn limitation(operation: MetadataOperation, error: &io::Error) -> MetadataLimitation {
    MetadataLimitation {
        operation,
        platform_code: error
            .raw_os_error()
            .and_then(|code| u32::try_from(code).ok()),
    }
}

#[cfg(all(test, windows))]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::time::{SystemTime, UNIX_EPOCH};

    #[cfg(feature = "cleanup-adapter")]
    use cleanup_engine::RecycleBinCapability;
    use fs_model::{NodeType, ScanState};
    use scan_core::{
        CancellationToken, ReadOnlyScanSource, ScanEngine, ScanEvent, ScanIssueKind, ScanLimits,
        ScanRequest, ScanTerminalStatus, ScanTerminalSummary, Scanner, SourceOutcome,
    };

    #[cfg(feature = "cleanup-adapter")]
    use super::classify_recycle_bin_filesystem;
    use super::{
        directory_enumeration_issue, inspect_path, path_is_within, supported_local_drive_type,
        validate_local_root, WindowsReadOnlyScanSource,
    };

    struct OwnedTempRoot {
        path: PathBuf,
        marker: PathBuf,
    }

    // The adapter intentionally has one process-wide in-flight slot.
    static BINDING_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[cfg(feature = "cleanup-adapter")]
    #[test]
    fn recycle_bin_support_matrix_is_explicit_and_case_insensitive() {
        assert_eq!(
            classify_recycle_bin_filesystem("NTFS"),
            RecycleBinCapability::Supported
        );
        assert_eq!(
            classify_recycle_bin_filesystem("exfat"),
            RecycleBinCapability::Supported
        );
        assert_eq!(
            classify_recycle_bin_filesystem("FAT32"),
            RecycleBinCapability::Unsupported
        );
        assert_eq!(
            classify_recycle_bin_filesystem("ReFS"),
            RecycleBinCapability::Unsupported
        );
    }

    #[test]
    fn final_path_containment_requires_exact_directory_component_case() {
        let root = Path::new(r"\\?\C:\fixture\CaseSensitive");
        assert!(path_is_within(
            root,
            Path::new(r"\\?\c:\fixture\CaseSensitive\child")
        ));
        assert!(!path_is_within(
            root,
            Path::new(r"\\?\C:\fixture\casesensitive\child")
        ));
        assert!(!path_is_within(
            root,
            Path::new(r"\\?\C:\fixture\CaseSensitive-other\child")
        ));
        assert!(!path_is_within(root, Path::new(r"\\?\C:\fixture")));
    }

    struct OwnedDirectoryLink {
        path: PathBuf,
        owner_marker: PathBuf,
    }

    #[derive(Clone, Debug, Eq, PartialEq)]
    enum FingerprintKind {
        Directory,
        File(Vec<u8>),
        ReparsePoint,
    }

    #[derive(Clone, Debug, Eq, PartialEq)]
    struct FingerprintEntry {
        relative_path: PathBuf,
        kind: FingerprintKind,
    }

    #[derive(Clone, Copy)]
    struct NamedFixtureSpec {
        name: &'static str,
        branches: usize,
        files_per_branch: usize,
    }

    impl OwnedDirectoryLink {
        fn new(path: PathBuf, owner_marker: PathBuf) -> Self {
            Self { path, owner_marker }
        }
    }

    impl Drop for OwnedDirectoryLink {
        fn drop(&mut self) {
            assert!(self.owner_marker.is_file(), "owner marker must remain live");
            assert!(
                self.path.starts_with(
                    self.owner_marker
                        .parent()
                        .expect("owner marker has a parent")
                ),
                "link cleanup must stay inside its process-owned root"
            );
            if let Ok(metadata) = fs::symlink_metadata(&self.path) {
                assert!(
                    metadata.file_type().is_symlink(),
                    "link guard must never remove an ordinary directory"
                );
                fs::remove_dir(&self.path).expect("remove process-owned directory link");
            }
        }
    }

    impl OwnedTempRoot {
        fn create(label: &str) -> Self {
            let nonce = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("clock after epoch")
                .as_nanos();
            let path = std::env::temp_dir().join(format!(
                "slothspace-windows-{label}-{}-{nonce}",
                std::process::id()
            ));
            fs::create_dir(&path).expect("create process-owned root");
            let marker = path.join(".slothspace-test-root");
            fs::write(&marker, b"owned-by-windows-integration-test")
                .expect("create ownership marker");
            Self { path, marker }
        }
    }

    impl Drop for OwnedTempRoot {
        fn drop(&mut self) {
            assert!(self.path.starts_with(std::env::temp_dir()));
            assert!(
                self.marker.is_file(),
                "ownership marker must exist before cleanup"
            );
            fs::remove_dir_all(&self.path).expect("remove process-owned root");
        }
    }

    fn fingerprint_tree(root: &Path) -> Vec<FingerprintEntry> {
        let mut pending = vec![root.to_path_buf()];
        let mut fingerprint = Vec::new();
        while let Some(directory) = pending.pop() {
            let mut children = fs::read_dir(&directory)
                .expect("enumerate process-owned fixture for mutation check")
                .map(|entry| entry.expect("read process-owned fixture entry").path())
                .collect::<Vec<_>>();
            children.sort();
            for child in children {
                let metadata = fs::symlink_metadata(&child)
                    .expect("inspect process-owned fixture without following links");
                let relative_path = child
                    .strip_prefix(root)
                    .expect("fixture entry remains below owned root")
                    .to_path_buf();
                let kind = if metadata.file_type().is_symlink() {
                    FingerprintKind::ReparsePoint
                } else if metadata.is_dir() {
                    pending.push(child);
                    FingerprintKind::Directory
                } else {
                    FingerprintKind::File(
                        fs::read(&child).expect("read process-owned fixture contents"),
                    )
                };
                fingerprint.push(FingerprintEntry {
                    relative_path,
                    kind,
                });
            }
        }
        fingerprint.sort_by(|left, right| left.relative_path.cmp(&right.relative_path));
        fingerprint
    }

    fn populate_named_fixture(root: &OwnedTempRoot, spec: NamedFixtureSpec) {
        for branch_index in 0..spec.branches {
            let branch = root.path.join(format!("branch-{branch_index:03}"));
            let nested = branch.join("nested");
            fs::create_dir(&branch).expect("create named fixture branch");
            fs::create_dir(&nested).expect("create named fixture nested branch");
            for file_index in 0..spec.files_per_branch {
                let parent = if file_index % 2 == 0 {
                    &branch
                } else {
                    &nested
                };
                let contents = format!("{}:{branch_index:03}:{file_index:03}", spec.name);
                fs::write(
                    parent.join(format!("file-{file_index:03}.bin")),
                    contents.as_bytes(),
                )
                .expect("write deterministic named fixture file");
            }
        }
    }

    fn scan_owned_fixture(root: &OwnedTempRoot) -> (ScanTerminalSummary, Vec<ScanEvent>) {
        let limits = ScanLimits::new(3, 4, 4, 8)
            .expect("non-zero scan limits")
            .with_entry_chunk_size(7)
            .expect("non-zero entry chunk");
        let engine = ScanEngine::new(WindowsReadOnlyScanSource::default(), limits);
        let cancellation = CancellationToken::default();
        let request = ScanRequest::safe_default(root.path.clone());
        let mut events = Vec::new();
        let summary = engine.scan(&request, &cancellation, &mut |event| events.push(event));
        (summary, events)
    }

    #[test]
    fn scan_root_handle_is_released_when_source_and_anchors_are_dropped() {
        let root = OwnedTempRoot::create("anchor-release");
        let source = WindowsReadOnlyScanSource::default();
        source.observe_root(&root.path).unwrap();
        let anchor = source.capture_root_anchor().unwrap();
        let weak = anchor.root_handle.weak_file();
        let clone = anchor.clone();
        drop(source);
        drop(anchor);
        assert!(weak.upgrade().is_some());
        drop(clone);
        assert!(weak.upgrade().is_none());
    }

    #[test]
    fn relative_child_probe_stays_on_original_directory_after_rename() {
        use crate::application_catalog::registry::RegistryLocationProbe;
        let root = OwnedTempRoot::create("relative-probe");
        let original = root.path.join("original");
        let moved = root.path.join("moved");
        fs::create_dir(&original).unwrap();
        let handle = crate::raw::open_metadata_pinned_no_follow(&original).unwrap();
        if fs::rename(&original, &moved).is_err() {
            eprintln!("SKIP: filesystem prevents renaming the held directory");
            return;
        }
        fs::create_dir(&original).unwrap();
        fs::write(original.join("only-in-replacement"), b"fixture").unwrap();
        assert_eq!(
            handle.probe_child(std::ffi::OsStr::new("only-in-replacement")),
            RegistryLocationProbe::NotFound
        );
        assert_eq!(
            handle.probe_child(std::ffi::OsStr::new("..")),
            RegistryLocationProbe::Indeterminate
        );
        assert_eq!(
            handle.probe_child(std::ffi::OsStr::new("x:y")),
            RegistryLocationProbe::Indeterminate
        );
    }

    #[test]
    fn root_anchor_comes_from_the_scanned_handle_and_rejects_wrong_root() {
        use crate::application_catalog::scan_binding::{
            observe_anchored_scan_binding, ScanBindingResult,
        };
        let _binding_test = BINDING_TEST_LOCK.lock().unwrap();
        let root = OwnedTempRoot::create("anchor");
        let child = root.path.join("child.txt");
        let directory = root.path.join("pinned-directory");
        let moved_directory = root.path.join("moved-directory");
        fs::create_dir(&directory).unwrap();
        fs::write(&child, b"owned fixture").unwrap();
        let source = WindowsReadOnlyScanSource::default();
        assert!(source.capture_root_anchor().is_none());
        let engine = ScanEngine::new(source, ScanLimits::default());
        let mut events = Vec::new();
        let summary = engine.scan(
            &ScanRequest::safe_default(root.path.clone()),
            &CancellationToken::default(),
            &mut |event| events.push(event),
        );
        assert_eq!(summary.status, ScanTerminalStatus::Completed);
        let anchor = engine.source().capture_root_anchor().unwrap();
        let nodes = events
            .iter()
            .filter_map(|event| match event {
                ScanEvent::Node(node) => Some(node),
                _ => None,
            })
            .collect::<Vec<_>>();
        let root_node = nodes.iter().find(|node| node.path == root.path).unwrap();
        let child_node = nodes.iter().find(|node| node.path == child).unwrap();
        let directory_node = nodes.iter().find(|node| node.path == directory).unwrap();
        assert!(anchor.matches_root(root_node));
        assert!(!anchor.matches_root(child_node));
        let mut wrong_identity = (*root_node).clone();
        wrong_identity.file_id = None;
        assert!(!anchor.matches_root(&wrong_identity));
        let chain = vec![(*root_node).clone(), (*child_node).clone()];
        let cancellation = CancellationToken::default();
        assert_eq!(
            observe_anchored_scan_binding(&chain, &anchor, &cancellation),
            ScanBindingResult::Observed(child_node.id)
        );
        let mut forged = chain.clone();
        forged[0] = wrong_identity;
        assert_eq!(
            observe_anchored_scan_binding(&forged, &anchor, &cancellation),
            ScanBindingResult::InvalidChain
        );
        assert_eq!(
            observe_anchored_scan_binding(&chain[1..], &anchor, &cancellation),
            ScanBindingResult::InvalidChain
        );
        cancellation.cancel();
        assert_eq!(
            observe_anchored_scan_binding(&chain, &anchor, &cancellation),
            ScanBindingResult::Cancelled
        );
        let mut partial = (*root_node).clone();
        partial.scan_state = ScanState::DescendantIncomplete;
        assert!(!anchor.matches_root(&partial));
        assert_eq!(
            anchor.expected_final_path(child_node),
            Some(inspect_path(&child).unwrap().final_path)
        );
        use crate::application_catalog::registry::RegistryLocationProbe;
        use crate::application_catalog::scan_binding::probe_anchored_child;
        let parent_chain = vec![(*root_node).clone()];
        let pinned_chain = vec![(*root_node).clone(), (*directory_node).clone()];
        let renamed = std::cell::Cell::new(false);
        let pin_result = crate::application_catalog::scan_binding::with_pinned_chain_for_test(
            &pinned_chain,
            &anchor,
            || {
                renamed.set(fs::rename(&directory, &moved_directory).is_ok());
            },
        );
        if renamed.get() {
            fs::rename(&moved_directory, &directory).unwrap();
            assert_eq!(pin_result, ScanBindingResult::ChangedOrAmbiguous);
        } else {
            assert_eq!(pin_result, ScanBindingResult::Observed(directory_node.id));
        }
        let child_cancelled = std::sync::atomic::AtomicBool::new(false);
        assert_eq!(
            probe_anchored_child(&parent_chain, &anchor, &child, &child_cancelled),
            RegistryLocationProbe::Present
        );
        fs::remove_file(&child).expect("remove owned fixture file");
        assert_eq!(
            probe_anchored_child(&parent_chain, &anchor, &child, &child_cancelled),
            RegistryLocationProbe::NotFound
        );
        assert_eq!(
            probe_anchored_child(
                &parent_chain,
                &anchor,
                &root.path.parent().unwrap().join("outside"),
                &child_cancelled
            ),
            RegistryLocationProbe::Indeterminate
        );
        child_cancelled.store(true, std::sync::atomic::Ordering::Relaxed);
        assert_eq!(
            probe_anchored_child(&parent_chain, &anchor, &child, &child_cancelled),
            RegistryLocationProbe::Indeterminate
        );
        let mut outside = (*child_node).clone();
        outside.path = root.path.parent().unwrap().join("outside-fixture");
        assert!(anchor.expected_final_path(&outside).is_none());
        outside.path = root.path.join("..").join("outside-fixture");
        assert!(anchor.expected_final_path(&outside).is_none());
        assert!(!format!("{anchor:?}").contains(root.path.to_str().unwrap()));
        let moved_root = root.path.with_extension("moved-root");
        if fs::rename(&root.path, &moved_root).is_ok() {
            fs::create_dir(&root.path).unwrap();
            let observed = observe_anchored_scan_binding(
                &parent_chain,
                &anchor,
                &CancellationToken::default(),
            );
            let child_result = probe_anchored_child(
                &parent_chain,
                &anchor,
                &child,
                &std::sync::atomic::AtomicBool::new(false),
            );
            fs::remove_dir(&root.path).unwrap();
            fs::rename(&moved_root, &root.path).unwrap();
            assert_eq!(observed, ScanBindingResult::ChangedOrAmbiguous);
            assert_eq!(child_result, RegistryLocationProbe::Indeterminate);
        } else {
            eprintln!("SKIP: filesystem prevents renaming the held scan root");
        }
        assert!(engine
            .source()
            .observe_root(Path::new(r"\\server\share"))
            .is_err());
        assert!(engine.source().capture_root_anchor().is_none());
    }

    #[test]
    fn root_anchor_retains_handle_spelling_when_user_selected_root_differs_in_case() {
        let root = OwnedTempRoot::create("MixedCaseAnchor");
        fs::write(root.path.join("fixture.exe"), b"MZ owned fixture").unwrap();
        let name = root
            .path
            .file_name()
            .unwrap()
            .to_string_lossy()
            .to_ascii_lowercase();
        let alias = root.path.parent().unwrap().join(name);
        let original = inspect_path(&root.path).unwrap();
        let alias_metadata = match inspect_path(&alias) {
            Ok(metadata) if metadata.file_identity == original.file_identity => metadata,
            _ => {
                eprintln!("SKIP: fixture parent does not support a case-insensitive root alias");
                return;
            }
        };
        let source = WindowsReadOnlyScanSource::default();
        let engine = ScanEngine::new(source, ScanLimits::default());
        let mut nodes = Vec::new();
        let summary = engine.scan(
            &ScanRequest::safe_default(alias),
            &CancellationToken::default(),
            &mut |event| {
                if let ScanEvent::Node(node) = event {
                    nodes.push(node)
                }
            },
        );
        assert_eq!(summary.status, ScanTerminalStatus::Completed);
        let anchor = engine.source().capture_root_anchor().unwrap();
        let root_node = nodes.iter().find(|node| node.parent_id.is_none()).unwrap();
        assert!(anchor.matches_root(root_node));
        assert_eq!(
            anchor.expected_final_path(root_node),
            Some(alias_metadata.final_path)
        );
        let executable = nodes
            .iter()
            .find(|node| node.name == "fixture.exe")
            .unwrap();
        let plain =
            crate::application_catalog::signature_probe::ScannedSignatureTarget::from_scan_node(
                executable,
            )
            .unwrap();
        assert!(matches!(
            crate::raw::OpenedSignatureFile::open(&plain),
            Err(crate::application_catalog::signature_probe::SignatureProbeError::Changed)
        ));
        let bound = crate::application_catalog::signature_probe::ScannedSignatureTarget::from_scan_node_with_root_anchor(executable, &anchor).unwrap();
        let opened = crate::raw::OpenedSignatureFile::open(&bound)
            .expect("anchored alias opens the scanned file");
        assert!(opened.unchanged());
        drop(opened);
        let mut outside = executable.clone();
        outside.path = root.path.parent().unwrap().join("outside.exe");
        assert!(matches!(crate::application_catalog::signature_probe::ScannedSignatureTarget::from_scan_node_with_root_anchor(&outside, &anchor), Err(crate::application_catalog::signature_probe::SignatureProbeError::Ineligible)));
    }

    #[test]
    fn scan_binding_revalidates_real_nodes_and_rejects_stale_or_shared_files() {
        use crate::application_catalog::scan_binding::{observe_scan_binding, ScanBindingResult};

        let _binding_test = BINDING_TEST_LOCK.lock().unwrap();
        let root = OwnedTempRoot::create("binding");
        let folder = root.path.join("settings");
        let file = folder.join("settings.json");
        let old = folder.join("old.json");
        let link = folder.join("alias.json");
        fs::create_dir(&folder).expect("create owned directory");
        fs::write(&file, b"fixture").expect("write owned file");
        let original_final = inspect_path(&root.path).expect("inspect root").final_path;
        let (summary, events) = scan_owned_fixture(&root);
        assert_eq!(summary.status, ScanTerminalStatus::Completed);
        let nodes = events
            .into_iter()
            .filter_map(|event| match event {
                ScanEvent::Node(node) => Some(node),
                _ => None,
            })
            .collect::<Vec<_>>();
        let node = |path: &Path| {
            nodes
                .iter()
                .find(|node| node.path == path)
                .expect("scanned node")
                .clone()
        };
        let chain = vec![node(&root.path), node(&folder), node(&file)];
        let cancel = CancellationToken::default();
        assert_eq!(
            observe_scan_binding(&chain, &original_final, &cancel),
            ScanBindingResult::Observed(chain[2].id)
        );

        let mut forged = chain.clone();
        forged[2].parent_id = Some(forged[0].id);
        assert_eq!(
            observe_scan_binding(&forged, &original_final, &cancel),
            ScanBindingResult::InvalidChain
        );
        let mut forged_root = chain.clone();
        forged_root[0].parent_id = Some(fs_model::NodeId(999));
        assert_eq!(
            observe_scan_binding(&forged_root, &original_final, &cancel),
            ScanBindingResult::InvalidChain
        );
        let child_final = inspect_path(&folder)
            .expect("inspect owned directory")
            .final_path;
        assert_eq!(
            observe_scan_binding(&chain[1..], &child_final, &cancel),
            ScanBindingResult::InvalidChain
        );
        let mut incomplete = chain.clone();
        incomplete[1].scan_state = ScanState::DescendantIncomplete;
        assert_eq!(
            observe_scan_binding(&incomplete, &original_final, &cancel),
            ScanBindingResult::InvalidChain
        );
        let mut missing_identity = chain.clone();
        missing_identity[2].file_id = None;
        assert_eq!(
            observe_scan_binding(&missing_identity, &original_final, &cancel),
            ScanBindingResult::InvalidChain
        );
        let mut traversal = chain.clone();
        traversal[2].name = "..".into();
        assert_eq!(
            observe_scan_binding(&traversal, &original_final, &cancel),
            ScanBindingResult::InvalidChain
        );
        assert_eq!(
            observe_scan_binding(&chain, Path::new(r"\\server\share"), &cancel),
            ScanBindingResult::InvalidChain
        );
        assert_eq!(
            observe_scan_binding(&chain, &original_final.join("wrong"), &cancel),
            ScanBindingResult::ChangedOrAmbiguous
        );

        fs::hard_link(&file, &link).expect("create owned hard link");
        assert_eq!(
            observe_scan_binding(&chain, &original_final, &cancel),
            ScanBindingResult::ChangedOrAmbiguous
        );
        fs::remove_file(&link).expect("remove owned hard link");
        fs::rename(&file, &old).expect("move owned file within fixture");
        fs::write(&file, b"replacement").expect("create owned replacement");
        assert_eq!(
            observe_scan_binding(&chain, &original_final, &cancel),
            ScanBindingResult::ChangedOrAmbiguous
        );

        cancel.cancel();
        assert_eq!(
            observe_scan_binding(&chain, &original_final, &cancel),
            ScanBindingResult::Cancelled
        );
    }

    fn try_owned_directory_symlink(
        owner: &OwnedTempRoot,
        link_name: &str,
        target: &Path,
    ) -> Option<OwnedDirectoryLink> {
        use std::os::windows::fs::symlink_dir;

        let link = owner.path.join(link_name);
        match symlink_dir(target, &link) {
            Ok(()) => Some(OwnedDirectoryLink::new(link, owner.marker.clone())),
            Err(error) if error.raw_os_error() == Some(1314) => {
                eprintln!(
                    "SKIP: named pathological fixture could not create a directory symlink; \
                     Developer Mode or symlink privilege is unavailable"
                );
                None
            }
            Err(error) => panic!("create process-owned named-fixture symlink: {error}"),
        }
    }

    fn assert_completed_scan_matches_fingerprint(
        root: &OwnedTempRoot,
        before: &[FingerprintEntry],
        summary: &ScanTerminalSummary,
        events: &[ScanEvent],
    ) {
        let files = before
            .iter()
            .filter(|entry| matches!(&entry.kind, FingerprintKind::File(_)))
            .count() as u64;
        let directories = before
            .iter()
            .filter(|entry| entry.kind == FingerprintKind::Directory)
            .count() as u64
            + 1;
        let reparse_points = before
            .iter()
            .filter(|entry| entry.kind == FingerprintKind::ReparsePoint)
            .count() as u64;
        let logical_bytes = before
            .iter()
            .filter_map(|entry| match &entry.kind {
                FingerprintKind::File(contents) => Some(contents.len() as u64),
                FingerprintKind::Directory | FingerprintKind::ReparsePoint => None,
            })
            .sum::<u64>();
        let expected_entries = before.len() as u64 + 1;

        assert_eq!(summary.status, ScanTerminalStatus::Completed);
        assert!(summary.root_id.is_some());
        assert_eq!(summary.entries_seen, expected_entries);
        assert_eq!(summary.files_seen, files);
        assert_eq!(summary.directories_seen, directories);
        assert_eq!(summary.logical_bytes_seen, logical_bytes);
        assert_eq!(summary.nodes_emitted, expected_entries);
        assert_eq!(summary.issue_count, reparse_points);

        let nodes = events
            .iter()
            .filter_map(|event| match event {
                ScanEvent::Node(node) => Some(node),
                _ => None,
            })
            .collect::<Vec<_>>();
        let issues = events
            .iter()
            .filter_map(|event| match event {
                ScanEvent::Issue(issue) => Some(issue),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(nodes.len() as u64, expected_entries);
        assert_eq!(issues.len() as u64, reparse_points);
        assert!(issues
            .iter()
            .all(|issue| issue.kind == ScanIssueKind::ReparsePointNotFollowed));
        assert!(nodes
            .iter()
            .all(|node| { node.path == root.path || node.path.starts_with(root.path.as_path()) }));
        assert_eq!(
            events
                .iter()
                .filter(|event| matches!(event, ScanEvent::Terminal(_)))
                .count(),
            1
        );
        assert!(matches!(
            events.last(),
            Some(ScanEvent::Terminal(terminal)) if terminal == summary
        ));

        for link in before
            .iter()
            .filter(|entry| entry.kind == FingerprintKind::ReparsePoint)
        {
            let link_path = root.path.join(&link.relative_path);
            assert!(nodes.iter().any(|node| {
                node.path == link_path
                    && node.node_type == NodeType::ReparsePoint
                    && node.scan_state == ScanState::LinkNotFollowed
            }));
            assert!(!nodes
                .iter()
                .any(|node| node.path != link_path && node.path.starts_with(&link_path)));
        }

        assert_eq!(fingerprint_tree(&root.path).as_slice(), before);
    }

    #[test]
    fn named_fixture_matrix_scans_small_medium_and_large_without_mutation() {
        // Benchmark-sized 100 / 10K / 100K trees stay in the benchmark harness. These fixtures
        // intentionally exercise real Win32 handles at deterministic, CI-friendly sizes.
        let specs = [
            NamedFixtureSpec {
                name: "small",
                branches: 1,
                files_per_branch: 3,
            },
            NamedFixtureSpec {
                name: "medium",
                branches: 6,
                files_per_branch: 8,
            },
            NamedFixtureSpec {
                name: "large",
                branches: 12,
                files_per_branch: 24,
            },
        ];

        for spec in specs {
            let root = OwnedTempRoot::create(spec.name);
            populate_named_fixture(&root, spec);
            let before = fingerprint_tree(&root.path);
            let expected_fixture_entries =
                spec.branches * 2 + spec.branches * spec.files_per_branch + 1; // ownership marker
            assert_eq!(
                before.len(),
                expected_fixture_entries,
                "{} fixture construction",
                spec.name
            );
            let (summary, events) = scan_owned_fixture(&root);

            assert_completed_scan_matches_fingerprint(&root, &before, &summary, &events);
            assert_eq!(summary.issue_count, 0, "{} fixture", spec.name);
        }
    }

    #[test]
    fn named_fixture_matrix_scans_pathological_without_following_reparse_points() {
        let root = OwnedTempRoot::create("pathological");
        let outside = OwnedTempRoot::create("pathological-outside");

        let unicode_directory = root.path.join("组合-e\u{301}-空间-🦥");
        fs::create_dir(&unicode_directory).expect("create pathological Unicode directory");
        fs::write(unicode_directory.join("数据.bin"), b"unicode fixture")
            .expect("write pathological Unicode file");

        let first_hard_link = root.path.join("hardlink-original.bin");
        let second_hard_link = root.path.join("hardlink-alias.bin");
        fs::write(&first_hard_link, vec![0x5a_u8; 8 * 1024])
            .expect("write pathological hard-link source");
        fs::hard_link(&first_hard_link, &second_hard_link)
            .expect("create pathological hard-link alias");
        fs::write(root.path.join("zero-length.bin"), []).expect("write empty file");
        fs::create_dir(root.path.join("empty-directory")).expect("create empty directory");

        let mut long_directory = root.path.join("long-root");
        while long_directory.as_os_str().len() < 285 {
            long_directory.push("segment-0123456789");
        }
        fs::create_dir_all(&long_directory).expect("create pathological long directory");
        let long_file = long_directory.join("终点.txt");
        fs::write(&long_file, b"long path fixture").expect("write pathological long-path file");

        fs::write(
            outside.path.join("outside-sentinel.txt"),
            b"must never appear below the link",
        )
        .expect("write process-owned outside sentinel");
        let outside_before = fingerprint_tree(&outside.path);
        let link_guard = try_owned_directory_symlink(&root, "outside-link", outside.path.as_path());
        let link_path = root.path.join("outside-link");
        let reparse_created = link_guard.is_some();

        let before = fingerprint_tree(&root.path);
        let (summary, events) = scan_owned_fixture(&root);
        assert_completed_scan_matches_fingerprint(&root, &before, &summary, &events);
        assert_eq!(fingerprint_tree(&outside.path), outside_before);

        let nodes = events
            .iter()
            .filter_map(|event| match event {
                ScanEvent::Node(node) => Some(node),
                _ => None,
            })
            .collect::<Vec<_>>();
        let first = nodes
            .iter()
            .find(|node| node.path == first_hard_link)
            .expect("original hard-link node");
        let second = nodes
            .iter()
            .find(|node| node.path == second_hard_link)
            .expect("alias hard-link node");
        assert!(first.file_id.is_some());
        assert_eq!(first.file_id, second.file_id);
        assert!(nodes.iter().any(|node| node.path == long_file));

        if reparse_created {
            assert_eq!(summary.issue_count, 1);
            assert!(events.iter().any(|event| matches!(
                event,
                ScanEvent::Issue(issue)
                    if issue.kind == ScanIssueKind::ReparsePointNotFollowed
                        && issue.path == link_path
            )));
            assert!(!nodes
                .iter()
                .any(|node| node.path == link_path.join("outside-sentinel.txt")));
        } else {
            assert_eq!(summary.issue_count, 0);
        }

        drop(link_guard);
    }

    #[test]
    fn named_fixture_cancellation_is_terminal_and_read_only() {
        let root = OwnedTempRoot::create("cancel-matrix");
        populate_named_fixture(
            &root,
            NamedFixtureSpec {
                name: "cancel-matrix",
                branches: 8,
                files_per_branch: 12,
            },
        );
        let before = fingerprint_tree(&root.path);
        let limits = ScanLimits::new(2, 2, 2, 1)
            .expect("non-zero scan limits")
            .with_entry_chunk_size(4)
            .expect("non-zero entry chunk");
        let engine = ScanEngine::new(WindowsReadOnlyScanSource::default(), limits);
        let cancellation = CancellationToken::default();
        let cancel_from_sink = cancellation.clone();
        let request = ScanRequest::safe_default(root.path.clone());
        let mut events = Vec::new();
        let mut cancel_sent = false;
        let summary = engine.scan(&request, &cancellation, &mut |event| {
            if !cancel_sent && matches!(event, ScanEvent::Node(_)) {
                cancel_sent = true;
                cancel_from_sink.cancel();
            }
            events.push(event);
        });

        assert!(cancel_sent, "fixture must emit a node before cancellation");
        assert_eq!(
            summary.status,
            ScanTerminalStatus::Cancelled,
            "unexpected cancellation summary {summary:?}; events {events:?}"
        );
        assert!(summary.nodes_emitted > 0);
        assert_eq!(
            summary.issue_count, 0,
            "cancelled process-owned fixture must not report scan issues: {events:?}"
        );
        assert_eq!(summary.lingering_workers, 0);
        assert!(
            !events
                .iter()
                .any(|event| matches!(event, ScanEvent::Issue(_))),
            "cancelled process-owned fixture emitted an unexpected issue: {events:?}"
        );
        assert_eq!(
            events
                .iter()
                .filter(|event| matches!(event, ScanEvent::Terminal(_)))
                .count(),
            1
        );
        assert!(matches!(
            events.last(),
            Some(ScanEvent::Terminal(terminal)) if terminal == &summary
        ));
        assert_eq!(fingerprint_tree(&root.path), before);
    }

    #[test]
    fn hard_links_share_identity_and_allocation_is_reported() {
        let root = OwnedTempRoot::create("hardlink");
        let first = root.path.join("Unicode-空间-🦥.bin");
        let second = root.path.join("same-physical-file.bin");
        fs::write(&first, vec![7_u8; 16 * 1024]).expect("write fixture");
        fs::hard_link(&first, &second).expect("create hard link fixture");

        let first_metadata = inspect_path(&first).expect("inspect first path");
        let second_metadata = inspect_path(&second).expect("inspect second path");
        assert_eq!(first_metadata.file_identity, second_metadata.file_identity);
        assert!(first_metadata.file_identity.is_some());
        assert!(first_metadata
            .hard_link_count
            .is_some_and(|count| count >= 2));
        assert_eq!(
            first_metadata.allocated_size,
            second_metadata.allocated_size
        );
        assert!(first_metadata.allocated_size.is_some());
        assert!(first_metadata.limitations.is_empty());
    }

    #[test]
    fn handle_enumeration_preserves_unicode_and_hard_link_identity() {
        let root = OwnedTempRoot::create("unicode");
        let first = root.path.join("组合字符-e\u{301}-空间-🦥.bin");
        let second = root.path.join("另一个路径.bin");
        fs::write(&first, vec![5_u8; 8 * 1024]).expect("write fixture");
        fs::hard_link(&first, &second).expect("create hard link fixture");

        let source = WindowsReadOnlyScanSource::default();
        source.observe_root(&root.path).expect("authorize root");
        let outcomes = source
            .read_directory(&root.path)
            .expect("open owned root")
            .collect::<Vec<_>>();
        let files = outcomes
            .into_iter()
            .filter_map(|outcome| match outcome {
                SourceOutcome::Entry(entry) if entry.node_type == NodeType::File => Some(entry),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(files.len(), 3, "two data paths plus the ownership marker");
        let first_entry = files
            .iter()
            .find(|entry| entry.name == first.file_name().expect("fixture name"))
            .expect("first Unicode path");
        let second_entry = files
            .iter()
            .find(|entry| entry.name == second.file_name().expect("fixture name"))
            .expect("second Unicode path");
        assert_eq!(first_entry.file_id, second_entry.file_id);
        assert!(first_entry.file_id.is_some());
    }

    #[test]
    fn long_directory_roots_and_children_are_not_truncated() {
        let root = OwnedTempRoot::create("long");
        let mut long = root.path.clone();
        while long.as_os_str().len() < 280 {
            long.push("long-segment-0123456789");
        }
        fs::create_dir_all(&long).expect("create extended-length fixture");
        let child = long.join("终点.txt");
        fs::write(&child, b"long path").expect("write long-path fixture");

        let source = WindowsReadOnlyScanSource::default();
        let observed = source.observe_root(&long).expect("observe long root");
        assert_eq!(observed.node_type, NodeType::Directory);
        let child_entry = source
            .read_directory(&long)
            .expect("enumerate long root")
            .find_map(|outcome| match outcome {
                SourceOutcome::Entry(entry) if entry.name == "终点.txt" => Some(entry),
                _ => None,
            })
            .expect("long-path child");
        assert_eq!(child_entry.name, child.file_name().expect("child name"));
    }

    #[test]
    fn directories_outside_the_authorized_root_are_rejected() {
        let authorized = OwnedTempRoot::create("scope-a");
        let outside = OwnedTempRoot::create("scope-b");
        let source = WindowsReadOnlyScanSource::default();
        source
            .observe_root(&authorized.path)
            .expect("authorize first root");
        let error = match source.read_directory(&outside.path) {
            Ok(_) => panic!("outside directory must not receive an iterator"),
            Err(error) => error,
        };
        assert_eq!(error.kind, scan_core::ScanIssueKind::InvalidMetadata);
        assert!(error.detail.contains("outside the authorized scan root"));
        let absent = outside.path.join("does-not-exist");
        let error = match source.read_directory(&absent) {
            Ok(_) => panic!("outside directory must not receive an iterator"),
            Err(error) => error,
        };
        assert_eq!(error.kind, scan_core::ScanIssueKind::InvalidMetadata);
        assert!(error.detail.contains("outside the authorized scan root"));
    }

    #[test]
    fn an_ordinary_directory_replacement_is_reported_as_changed() {
        let root = OwnedTempRoot::create("identity-swap");
        let child = root.path.join("child");
        let retired = root.path.join("retired-original");
        fs::create_dir(&child).expect("create original child");

        let source = WindowsReadOnlyScanSource::default();
        source.observe_root(&root.path).expect("authorize root");
        let initial = source
            .read_directory(&root.path)
            .expect("enumerate authorized root")
            .find_map(|outcome| match outcome {
                SourceOutcome::Entry(entry) if entry.name == "child" => Some(entry),
                _ => None,
            })
            .expect("ordinary child before replacement");
        assert_eq!(initial.node_type, NodeType::Directory);
        assert!(initial.file_id.is_some());

        fs::rename(&child, &retired).expect("retain original identity under another owned name");
        fs::create_dir(&child).expect("create replacement child");
        let error = match source.read_directory(&child) {
            Ok(_) => panic!("a replacement object must not satisfy the queued directory identity"),
            Err(error) => error,
        };
        assert_eq!(error.kind, scan_core::ScanIssueKind::ChangedDuringScan);
        assert!(error.detail.contains("identity changed"));
    }

    #[test]
    fn unc_and_mapped_network_roots_are_rejected_by_policy() {
        use windows_sys::Win32::System::WindowsProgramming::{
            DRIVE_FIXED, DRIVE_REMOTE, DRIVE_REMOVABLE,
        };

        let unc_error = validate_local_root(PathBuf::from(r"\\server\share").as_path())
            .expect_err("UNC roots are outside the M1 local-volume scope");
        assert!(unc_error.detail.contains("absolute local drive path"));
        assert!(!supported_local_drive_type(DRIVE_REMOTE));
        assert!(supported_local_drive_type(DRIVE_FIXED));
        assert!(supported_local_drive_type(DRIVE_REMOVABLE));

        let inspect_error = inspect_path(PathBuf::from(r"\\server\share\sentinel").as_path())
            .expect_err("standalone metadata inspection must not bypass local-volume policy");
        assert_eq!(inspect_error.kind(), std::io::ErrorKind::InvalidInput);
    }

    #[test]
    fn pending_io_cancellation_is_idempotent_without_an_active_reader() {
        let source = WindowsReadOnlyScanSource::default();
        source.cancel_pending_io();
        source.cancel_pending_io();
    }

    #[test]
    fn unsupported_directory_classes_are_reported_explicitly() {
        use windows_sys::Win32::Foundation::ERROR_NOT_SUPPORTED;

        let issue = directory_enumeration_issue(
            PathBuf::from(r"C:\owned-fixture").as_path(),
            &std::io::Error::from_raw_os_error(ERROR_NOT_SUPPORTED as i32),
        );
        assert_eq!(issue.kind, scan_core::ScanIssueKind::DirectoryReadFailed);
        assert_eq!(issue.platform_code, Some(ERROR_NOT_SUPPORTED));
        assert!(issue.detail.contains("does not support"));
    }

    #[test]
    fn swapped_directory_link_never_exposes_an_outside_sentinel() {
        use std::os::windows::fs::symlink_dir;

        let authorized = OwnedTempRoot::create("swap-a");
        let outside = OwnedTempRoot::create("swap-b");
        let child = authorized.path.join("child");
        fs::create_dir(&child).expect("create original child");
        fs::write(
            outside.path.join("outside-sentinel.txt"),
            b"must remain unseen",
        )
        .expect("create outside sentinel");
        let source = WindowsReadOnlyScanSource::default();
        source
            .observe_root(&authorized.path)
            .expect("authorize first root");
        let initial = source
            .read_directory(&authorized.path)
            .expect("enumerate authorized root")
            .find_map(|outcome| match outcome {
                SourceOutcome::Entry(entry) if entry.name == "child" => Some(entry),
                _ => None,
            })
            .expect("ordinary child before swap");
        assert_eq!(initial.node_type, NodeType::Directory);

        fs::remove_dir(&child).expect("remove original empty child");
        if let Err(error) = symlink_dir(&outside.path, &child) {
            if error.raw_os_error() == Some(1314) {
                eprintln!(
                    "SKIP: directory symlink creation requires Developer Mode or symlink privilege"
                );
                return;
            }
            panic!("create process-owned directory symlink: {error}");
        }
        let _link_guard = OwnedDirectoryLink::new(child.clone(), authorized.marker.clone());

        let result = source.read_directory(&child);
        assert!(
            result.is_err(),
            "the swapped reparse point must be rejected"
        );
        if let Ok(mut outcomes) = result {
            assert!(!outcomes.any(|outcome| matches!(
                outcome,
                SourceOutcome::Entry(entry) if entry.name == "outside-sentinel.txt"
            )));
        }
    }

    #[test]
    fn swapped_intermediate_link_never_exposes_an_outside_sentinel() {
        use std::os::windows::fs::symlink_dir;

        let authorized = OwnedTempRoot::create("intermediate-swap-a");
        let outside = OwnedTempRoot::create("intermediate-swap-b");
        let parent = authorized.path.join("parent");
        let queued = parent.join("queued");
        let retired = authorized.path.join("retired-parent");
        fs::create_dir(&parent).expect("create original parent");
        fs::create_dir(&queued).expect("create originally queued child");
        fs::create_dir(outside.path.join("queued")).expect("create outside lookalike child");
        fs::write(
            outside.path.join("queued").join("outside-sentinel.txt"),
            b"must remain unseen",
        )
        .expect("create outside sentinel");

        let source = WindowsReadOnlyScanSource::default();
        source
            .observe_root(&authorized.path)
            .expect("authorize first root");
        source
            .read_directory(&authorized.path)
            .expect("enumerate authorized root")
            .for_each(drop);
        source
            .read_directory(&parent)
            .expect("enumerate original parent")
            .for_each(drop);

        fs::rename(&parent, &retired).expect("retain original parent inside owned root");
        if let Err(error) = symlink_dir(&outside.path, &parent) {
            if error.raw_os_error() == Some(1314) {
                eprintln!(
                    "SKIP: directory symlink creation requires Developer Mode or symlink privilege"
                );
                return;
            }
            panic!("create process-owned intermediate directory symlink: {error}");
        }
        let _link_guard = OwnedDirectoryLink::new(parent, authorized.marker.clone());

        let result = source.read_directory(&queued);
        assert!(
            result.is_err(),
            "an intermediate reparse escape must fail before enumeration"
        );
        if let Ok(mut outcomes) = result {
            assert!(!outcomes.any(|outcome| matches!(
                outcome,
                SourceOutcome::Entry(entry) if entry.name == "outside-sentinel.txt"
            )));
        }
    }

    #[test]
    fn moved_same_identity_through_intermediate_link_is_rejected() {
        use crate::application_catalog::scan_binding::{observe_scan_binding, ScanBindingResult};
        let _binding_test = BINDING_TEST_LOCK.lock().unwrap();
        struct JunctionGuard {
            path: PathBuf,
            marker: PathBuf,
        }
        impl Drop for JunctionGuard {
            fn drop(&mut self) {
                assert!(self.marker.is_file());
                assert_eq!(self.path.parent(), self.marker.parent());
                assert_eq!(
                    inspect_path(&self.path).unwrap().reparse_tag,
                    Some(0xa0000003)
                );
                fs::remove_dir(&self.path).expect("remove only the owned junction");
            }
        }
        for inside in [false, true] {
            let authorized = OwnedTempRoot::create("same-identity-a");
            let outside = OwnedTempRoot::create("same-identity-b");
            let parent = authorized.path.join("parent");
            let queued = parent.join("queued");
            let target_root = if inside {
                &authorized.path
            } else {
                &outside.path
            };
            let moved = target_root.join("moved-parent");
            fs::create_dir(&parent).expect("create owned parent");
            fs::create_dir(&queued).expect("create owned queued child");
            fs::write(queued.join("outside-sentinel.txt"), b"owned fixture")
                .expect("create owned sentinel");

            let expected_root = inspect_path(&authorized.path).unwrap().final_path;
            let (summary, events) = scan_owned_fixture(&authorized);
            assert_eq!(summary.status, ScanTerminalStatus::Completed);
            let nodes = events
                .into_iter()
                .filter_map(|event| match event {
                    ScanEvent::Node(node) => Some(node),
                    _ => None,
                })
                .collect::<Vec<_>>();
            let node = |path: &Path| nodes.iter().find(|node| node.path == path).unwrap().clone();
            let chain = vec![node(&authorized.path), node(&parent), node(&queued)];
            let cancel = CancellationToken::default();
            assert_eq!(
                observe_scan_binding(&chain, &expected_root, &cancel),
                ScanBindingResult::Observed(chain[2].id)
            );

            let source = WindowsReadOnlyScanSource::default();
            source
                .observe_root(&authorized.path)
                .expect("authorize owned root");
            source
                .read_directory(&authorized.path)
                .expect("enumerate root")
                .for_each(drop);
            source
                .read_directory(&parent)
                .expect("queue child identity")
                .for_each(drop);
            let identity_before = inspect_path(&queued).unwrap().file_identity.unwrap();

            let authorized_abs = authorized.path.canonicalize().unwrap();
            let target_abs = target_root.canonicalize().unwrap();
            assert_eq!(
                parent.canonicalize().unwrap().parent(),
                Some(authorized_abs.as_path())
            );
            assert_eq!(moved.parent().unwrap().canonicalize().unwrap(), target_abs);
            assert!(!moved.exists());
            fs::rename(&parent, &moved)
                .expect("move owned parent only into the selected owned root");
            fs::create_dir(&parent).expect("create empty owned junction directory");
            if let Err(error) = crate::raw::create_owned_same_identity_junction(
                &authorized.path,
                &outside.path,
                inside,
            ) {
                fs::remove_dir(&parent)
                    .expect("remove empty owned directory after junction failure");
                panic!("create owned test junction: {error}");
            }
            let _link_guard = JunctionGuard {
                path: parent,
                marker: authorized.marker.clone(),
            };
            assert_eq!(
                inspect_path(&queued).unwrap().file_identity,
                Some(identity_before)
            );
            assert_eq!(
                observe_scan_binding(&chain, &expected_root, &cancel),
                ScanBindingResult::ChangedOrAmbiguous
            );
            assert!(
                source.read_directory(&queued).is_err(),
                "unchanged identity must not authorize an intermediate junction (inside={inside})"
            );
        }
    }

    #[cfg(feature = "cleanup-adapter")]
    #[test]
    fn directory_enumeration_blocks_rename_only_until_reader_drops() {
        let authorized = OwnedTempRoot::create("after-open-a");
        let outside = OwnedTempRoot::create("after-open-b");
        let parent = authorized.path.join("parent");
        let queued = parent.join("queued");
        let moved = outside.path.join("moved-queued");
        fs::create_dir(&parent).unwrap();
        fs::create_dir(&queued).unwrap();
        fs::write(queued.join("inside.txt"), b"owned fixture").unwrap();
        let source = WindowsReadOnlyScanSource::default();
        source.observe_root(&authorized.path).unwrap();
        source
            .read_directory(&authorized.path)
            .unwrap()
            .for_each(drop);
        source.read_directory(&parent).unwrap().for_each(drop);
        let prior_delete_handle = super::inspect_recycle_target(&queued).unwrap();
        assert!(
            source.read_directory(&queued).is_err(),
            "existing delete access must prevent enumeration"
        );
        drop(prior_delete_handle);
        let mut reader = source.read_directory(&queued).unwrap();
        let authorized_abs = authorized.path.canonicalize().unwrap();
        let outside_abs = outside.path.canonicalize().unwrap();
        assert_eq!(
            parent.canonicalize().unwrap().parent(),
            Some(authorized_abs.as_path())
        );
        assert_eq!(
            queued.canonicalize().unwrap().parent(),
            Some(parent.canonicalize().unwrap().as_path())
        );
        assert_eq!(moved.parent().unwrap().canonicalize().unwrap(), outside_abs);
        assert!(!moved.exists());
        let error =
            fs::rename(&queued, &moved).expect_err("live enumeration must block directory rename");
        assert!(matches!(error.raw_os_error(), Some(5 | 32)));
        assert!(!moved.exists());
        assert!(reader.any(
            |event| matches!(event, SourceOutcome::Entry(entry) if entry.name == "inside.txt")
        ));
        drop(reader);
        fs::rename(&queued, &moved).expect("rename must work again after reader is dropped");
    }

    #[test]
    fn directory_batch_recheck_reports_an_unpinned_handle_moved_outside() {
        // Fault injection: production opens enumeration handles without delete sharing;
        // this test deliberately uses the older shared handle to exercise revalidation.
        let authorized = OwnedTempRoot::create("batch-recheck-a");
        let outside = OwnedTempRoot::create("batch-recheck-b");
        let directory = authorized.path.join("queued");
        let moved = outside.path.join("moved-queued");
        fs::create_dir(&directory).unwrap();
        let opened = crate::raw::open_directory_no_follow(&directory).unwrap();
        let expected_final_path = opened.final_path().unwrap();
        let volume_serial = opened.file_identity().unwrap().volume_serial;
        let source = WindowsReadOnlyScanSource::default();
        let registration = source
            .active_readers
            .register(opened.cancel_handle())
            .unwrap();
        let mut reader = super::WindowsReadDirectory {
            directory: directory.clone(),
            expected_final_path,
            reader: opened.into_directory_reader(),
            current_batch: Vec::new().into_iter(),
            volume_serial,
            finished: false,
            _registration: registration,
            expected_directories: std::sync::Arc::clone(&source.expected_directories),
        };
        let authorized_abs = authorized.path.canonicalize().unwrap();
        let outside_abs = outside.path.canonicalize().unwrap();
        assert_eq!(
            directory.canonicalize().unwrap().parent(),
            Some(authorized_abs.as_path())
        );
        assert_eq!(moved.parent().unwrap().canonicalize().unwrap(), outside_abs);
        assert!(!moved.exists());
        fs::rename(&directory, &moved).expect("move only the owned fixture directory");
        fs::write(moved.join("outside-added.txt"), b"owned fixture").unwrap();
        let Some(SourceOutcome::Issue(issue)) = reader.next() else {
            panic!("moved handle must yield an issue, not an outside entry");
        };
        assert_eq!(issue.kind, ScanIssueKind::ChangedDuringScan);
        assert!(reader.next().is_none());
    }

    #[test]
    fn reparse_child_is_recorded_and_not_a_directory_task() {
        use std::os::windows::fs::symlink_dir;

        let root = OwnedTempRoot::create("reparse");
        let link = root.path.join("loop-link");
        if let Err(error) = symlink_dir(&root.path, &link) {
            if error.raw_os_error() == Some(1314) {
                eprintln!(
                    "SKIP: directory symlink creation requires Developer Mode or symlink privilege"
                );
                return;
            }
            panic!("create process-owned directory symlink: {error}");
        }
        let _link_guard = OwnedDirectoryLink::new(link.clone(), root.marker.clone());
        let source = WindowsReadOnlyScanSource::default();
        source.observe_root(&root.path).expect("authorize root");
        let entry = source
            .read_directory(&root.path)
            .expect("open owned root")
            .find_map(|outcome| match outcome {
                SourceOutcome::Entry(entry) if entry.name == "loop-link" => Some(entry),
                _ => None,
            })
            .expect("link observation");
        assert_eq!(entry.node_type, NodeType::ReparsePoint);
        assert_eq!(entry.scan_state, ScanState::LinkNotFollowed);
        assert!(entry.reparse_tag.is_some());
    }
}
