//! Snapshot domain, pure comparison, and persistence ports.
//!
//! M0 intentionally has no SQLite connection and performs no local I/O.

pub mod diff;
pub mod model;
pub mod repository;
pub mod schema;

pub use diff::{compare_snapshots, NodeChange, NodeChangeKind};
pub use model::{Snapshot, SnapshotId, SnapshotNode};
pub use repository::{SnapshotRepository, StoreError};
