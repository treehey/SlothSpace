//! Filesystem node observations.

use std::ffi::OsString;
use std::path::PathBuf;
use std::time::SystemTime;

use crate::{FileIdentity, NodeId};

/// Structural kind of a node.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum NodeType {
    /// A regular file.
    File,
    /// A directory whose children may have been observed.
    Directory,
    /// A reparse point that was recorded without following its target.
    ReparsePoint,
}

/// User-facing semantic category. `Unknown` is deliberately conservative.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum FileCategory {
    /// Installed program binaries and bundled resources.
    InstalledApplication,
    /// A portable application without an installer record.
    PortableApplication,
    /// Data that an application can regenerate.
    RegenerableCache,
    /// Projects, saves, profiles, configuration, and other user-owned data.
    UserData,
    /// A suspected remnant of an application that is no longer installed.
    SuspectedRemnant,
    /// Windows or shared runtime material.
    SystemOrShared,
    /// A normal file without a more specific classification.
    Ordinary,
    /// There is not enough evidence to classify the node.
    Unknown,
}

/// Completeness of the observation for one node.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum ScanState {
    /// Metadata and requested children were observed successfully.
    Complete,
    /// Access was denied; the node is retained with partial metadata.
    AccessDenied,
    /// A link was recorded but its target was intentionally not traversed.
    LinkNotFollowed,
    /// The node disappeared while it was being observed.
    Disappeared,
    /// The node changed during observation, so size data may be inconsistent.
    ChangedDuringScan,
    /// One or more descendants could not be observed completely.
    DescendantIncomplete,
    /// Another structured, non-fatal problem occurred.
    Incomplete(String),
}

/// Storage attributes reported by a filesystem adapter.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct StorageFlags {
    /// The file is sparse and its logical length may be much larger than allocation.
    pub sparse: bool,
    /// The filesystem reports transparent compression for the file.
    pub compressed: bool,
}

/// Complete domain observation of one filesystem node.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FileSystemNode {
    /// Scan-local node identifier.
    pub id: NodeId,
    /// Parent node, or `None` for a scan root.
    pub parent_id: Option<NodeId>,
    /// Absolute display path as observed by the adapter.
    pub path: PathBuf,
    /// Final path component suitable for display.
    pub name: OsString,
    /// Structural kind.
    pub node_type: NodeType,
    /// Sum of file lengths. Hard links are counted at every visible path.
    pub logical_size: u64,
    /// Physical allocation when the adapter can determine it.
    pub allocated_size: Option<u64>,
    /// Sparse/compressed attributes, or `None` when the adapter cannot determine them.
    pub storage_flags: Option<StorageFlags>,
    /// Number of file entries represented by this node.
    pub file_count: u64,
    /// Number of descendant directory entries represented by this node.
    pub directory_count: u64,
    /// Last modification time when available.
    pub modified_at: Option<SystemTime>,
    /// Creation time when available.
    pub created_at: Option<SystemTime>,
    /// Physical identity when available.
    pub file_id: Option<FileIdentity>,
    /// Number of hard links when reported by the filesystem.
    pub hard_link_count: Option<u32>,
    /// Windows reparse tag when this is a reparse point.
    pub reparse_tag: Option<u32>,
    /// Normalized extension without a leading dot.
    pub extension: Option<OsString>,
    /// Semantic classification produced by rules or ownership analysis.
    pub category: Option<FileCategory>,
    /// Completeness of this observation.
    pub scan_state: ScanState,
}
