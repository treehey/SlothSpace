//! Compact snapshot values retained for timeline comparisons.

use std::path::PathBuf;

use fs_model::NodeId;

/// Stable identifier for one saved scan snapshot.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct SnapshotId(
    /// Numeric identity allocated by the snapshot repository.
    pub u64,
);

/// Directory or threshold-qualified file retained in a snapshot.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SnapshotNode {
    /// Stable node identity within this snapshot lineage.
    pub node_id: NodeId,
    /// Stable parent identity.
    pub parent_id: Option<NodeId>,
    /// Display path captured locally.
    pub path: PathBuf,
    /// Logical bytes represented by the node.
    pub logical_size: u64,
    /// Physical allocation when known.
    pub allocated_size: Option<u64>,
    /// File entries represented by the node.
    pub file_count: u64,
    /// Whether collection was complete enough for a definite diff.
    pub observation_complete: bool,
}

/// Saved scan summary used by the Timeline.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Snapshot {
    /// Snapshot identity.
    pub id: SnapshotId,
    /// Volume identity captured by the platform adapter.
    pub volume_id: String,
    /// UTC Unix timestamp in milliseconds.
    pub captured_at_unix_ms: i64,
    /// Total volume capacity at capture time.
    pub total_bytes: u64,
    /// Available volume capacity at capture time.
    pub available_bytes: u64,
    /// Compact nodes retained according to snapshot policy.
    pub nodes: Vec<SnapshotNode>,
}
