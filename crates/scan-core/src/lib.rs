//! Platform-neutral, read-only scan orchestration for SlothSpace.
//!
//! Platform adapters provide observations through a narrow source trait. This crate owns bounded
//! scheduling, deterministic identities and event order, cancellation, progress, and aggregation;
//! it contains no UI, cleanup policy, elevation, or operating-system API calls.

pub mod cancellation;
pub mod engine;
pub mod error;
pub mod progress;
pub mod source;
pub mod task;

pub use cancellation::CancellationToken;
pub use engine::{ScanEngine, ScanLimits};
pub use error::{ScanIssue, ScanIssueKind};
pub use progress::{ScanPhase, ScanProgress};
pub use source::{ObservedEntry, ReadOnlyScanSource, SourceOutcome};
pub use task::{
    ReparsePolicy, ScanEvent, ScanRequest, ScanRuntimeMetrics, ScanTerminalStatus,
    ScanTerminalSummary, Scanner,
};
