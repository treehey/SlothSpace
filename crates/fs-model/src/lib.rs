//! Platform-neutral filesystem types shared by SlothSpace domain crates.
//!
//! This crate describes observations; it never traverses or mutates the host filesystem.

pub mod aggregate;
pub mod identity;
pub mod node;

pub use aggregate::{
    aggregate_directories, aggregate_directories_cancellable, aggregate_files, AggregateError,
    AggregationStatus, SizeSummary,
};
pub use identity::{FileIdentity, NodeId};
pub use node::{FileCategory, FileSystemNode, NodeType, ScanState, StorageFlags};
