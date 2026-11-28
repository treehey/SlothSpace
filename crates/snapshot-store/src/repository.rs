//! Persistence port implemented by a future SQLite adapter.

use crate::{Snapshot, SnapshotId};

/// Structured storage failure without leaking SQL implementation details to callers.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum StoreError {
    /// Requested snapshot does not exist.
    NotFound(SnapshotId),
    /// On-disk schema is newer than this application understands.
    UnsupportedSchema(u32),
    /// Database is unavailable or corrupt; detail is kept local.
    Storage(String),
}

/// Snapshot persistence boundary. M0 provides no filesystem-backed implementation.
pub trait SnapshotRepository {
    /// Save a complete transaction or leave the prior database unchanged.
    fn save(&mut self, snapshot: &Snapshot) -> Result<(), StoreError>;

    /// Load a single snapshot.
    fn load(&self, id: SnapshotId) -> Result<Snapshot, StoreError>;

    /// List snapshot headers in chronological order.
    fn list(&self) -> Result<Vec<Snapshot>, StoreError>;

    /// Delete only the selected snapshot in a transaction.
    fn delete(&mut self, id: SnapshotId) -> Result<(), StoreError>;
}
