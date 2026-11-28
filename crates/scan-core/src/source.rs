//! Platform-neutral, read-only source observations consumed by the scan engine.

use std::ffi::OsString;
use std::path::Path;
use std::time::SystemTime;

use fs_model::{
    FileCategory, FileIdentity, FileSystemNode, NodeId, NodeType, ScanState, StorageFlags,
};

use crate::ScanIssue;

/// Metadata for one root or direct directory entry.
///
/// Child observations carry exactly one native path component in [`Self::name`]. The scan core
/// validates that component and joins it to the authorized parent, so an adapter cannot silently
/// replace the requested traversal root with an arbitrary absolute path.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct ObservedEntry {
    /// Native filename. It is not converted through lossy UTF-8.
    pub name: OsString,
    /// Structural kind observed without following a reparse target.
    pub node_type: NodeType,
    /// Logical file length. Directory values are replaced by bottom-up aggregation.
    pub logical_size: u64,
    /// Physical allocation when the adapter can determine it reliably.
    pub allocated_size: Option<u64>,
    /// Sparse/compressed flags, or `None` when unavailable.
    pub storage_flags: Option<StorageFlags>,
    /// Last modification time when available.
    pub modified_at: Option<SystemTime>,
    /// Creation time when available.
    pub created_at: Option<SystemTime>,
    /// Physical identity when both its volume and file index are known.
    pub file_id: Option<FileIdentity>,
    /// Number of links reported by the filesystem when available.
    pub hard_link_count: Option<u32>,
    /// Reparse tag for a non-followed link.
    pub reparse_tag: Option<u32>,
    /// Native extension without a leading dot, when available.
    pub extension: Option<OsString>,
    /// Optional later-stage semantic category; scan adapters normally leave this `None`.
    pub category: Option<FileCategory>,
    /// Completeness of this individual metadata observation.
    pub scan_state: ScanState,
}

impl ObservedEntry {
    /// Construct a complete directory observation with no filesystem-specific metadata.
    pub fn directory(name: impl Into<OsString>) -> Self {
        Self {
            name: name.into(),
            node_type: NodeType::Directory,
            logical_size: 0,
            allocated_size: Some(0),
            storage_flags: None,
            modified_at: None,
            created_at: None,
            file_id: None,
            hard_link_count: None,
            reparse_tag: None,
            extension: None,
            category: None,
            scan_state: ScanState::Complete,
        }
    }

    /// Construct a complete regular-file observation.
    pub fn file(name: impl Into<OsString>, logical_size: u64, allocated_size: Option<u64>) -> Self {
        Self {
            name: name.into(),
            node_type: NodeType::File,
            logical_size,
            allocated_size,
            storage_flags: None,
            modified_at: None,
            created_at: None,
            file_id: None,
            hard_link_count: None,
            reparse_tag: None,
            extension: None,
            category: None,
            scan_state: ScanState::Complete,
        }
    }

    /// Construct a reparse-point observation that is safe to record without traversal.
    pub fn reparse_point(name: impl Into<OsString>, reparse_tag: u32) -> Self {
        Self {
            name: name.into(),
            node_type: NodeType::ReparsePoint,
            logical_size: 0,
            allocated_size: None,
            storage_flags: None,
            modified_at: None,
            created_at: None,
            file_id: None,
            hard_link_count: None,
            reparse_tag: Some(reparse_tag),
            extension: None,
            category: None,
            scan_state: ScanState::LinkNotFollowed,
        }
    }

    pub(crate) fn into_node(
        self,
        id: NodeId,
        parent_id: Option<NodeId>,
        path: std::path::PathBuf,
    ) -> FileSystemNode {
        let is_file = self.node_type == NodeType::File;
        FileSystemNode {
            id,
            parent_id,
            path,
            name: self.name,
            node_type: self.node_type,
            logical_size: if is_file { self.logical_size } else { 0 },
            allocated_size: if is_file { self.allocated_size } else { None },
            storage_flags: self.storage_flags,
            file_count: u64::from(is_file),
            directory_count: 0,
            modified_at: self.modified_at,
            created_at: self.created_at,
            file_id: self.file_id,
            hard_link_count: self.hard_link_count,
            reparse_tag: self.reparse_tag,
            extension: self.extension,
            category: self.category,
            scan_state: self.scan_state,
        }
    }
}

/// One item yielded while a source enumerates a directory.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SourceOutcome {
    /// Ordinary metadata for one direct child.
    Entry(ObservedEntry),
    /// A structured path issue that does not necessarily abort sibling enumeration.
    Issue(ScanIssue),
}

/// Narrow, read-only adapter port used by the platform-neutral scan engine.
///
/// Implementations perform one bounded native enumeration step per iterator `next` call. They do
/// not make cleanup decisions, interact with UI, mutate files, request elevation, or expose Win32
/// types. Directory iteration may return a structured issue and continue with later siblings.
pub trait ReadOnlyScanSource: Send + Sync + 'static {
    /// Observe the explicitly authorized root without traversing children.
    fn observe_root(&self, root: &Path) -> Result<ObservedEntry, ScanIssue>;

    /// Open a directory and yield direct children or path-scoped issues one bounded item at a time.
    fn read_directory<'a>(
        &'a self,
        directory: &'a Path,
    ) -> Result<Box<dyn Iterator<Item = SourceOutcome> + Send + 'a>, ScanIssue>;

    /// Ask the adapter to cancel any pending native read, when it has such a mechanism.
    ///
    /// This hook must be idempotent, non-blocking, and safe to call when no I/O is pending. The
    /// default does nothing; the engine still closes every result channel and retains a bounded
    /// record of worker threads that have not returned yet.
    fn cancel_pending_io(&self) {}
}
