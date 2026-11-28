//! Scan request, event, and terminal-result contracts.

use std::path::PathBuf;

use fs_model::{FileSystemNode, NodeId};

use crate::{CancellationToken, ScanIssue, ScanProgress};

/// Reparse traversal policy supported by the M1 read-only engine.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ReparsePolicy {
    /// Record the link and its tag but never enumerate its target.
    RecordOnly,
}

/// User-authorized root and traversal policy for one scan.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ScanRequest {
    /// Explicitly selected root.
    pub root: PathBuf,
    /// Fail-closed reparse behavior. M1 intentionally exposes no follow capability.
    pub reparse_policy: ReparsePolicy,
}

impl ScanRequest {
    /// Build the safe M1 request, which records but never follows reparse points.
    pub fn safe_default(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            reparse_policy: ReparsePolicy::RecordOnly,
        }
    }
}

/// Mutually exclusive terminal state for a scan.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ScanTerminalStatus {
    /// Every requested ordinary directory was enumerated without completeness-affecting issues.
    Completed,
    /// A usable tree was produced, but one or more paths are incomplete.
    Partial,
    /// Cooperative cancellation stopped the scan before a complete tree was produced.
    Cancelled,
    /// The root or an engine invariant prevented a usable result.
    Failed,
}

/// Measured high-water marks for one scan's bounded queues.
///
/// These values are observations of the run, not configured capacities. The terminal event itself
/// is excluded from `peak_event_queue_depth` because the metric is embedded in that event.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ScanRuntimeMetrics {
    /// Most directory jobs waiting in the bounded work channel at once.
    pub peak_queued_directory_jobs: u64,
    /// Most directory jobs waiting or executing at once.
    pub peak_outstanding_directory_jobs: u64,
    /// Most prepared worker chunks awaiting coordinator acknowledgement at once.
    pub peak_buffered_worker_chunks: u64,
    /// Most prepared outcomes retained by chunks awaiting coordinator acknowledgement at once.
    pub peak_buffered_worker_outcomes: u64,
    /// Most public events waiting in the bounded event channel at once, excluding the terminal
    /// event that contains this metric.
    pub peak_event_queue_depth: u64,
}

/// Structured counters emitted exactly once at terminal completion.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ScanTerminalSummary {
    /// Final state.
    pub status: ScanTerminalStatus,
    /// Root node identity when root metadata was observed successfully.
    pub root_id: Option<NodeId>,
    /// Total node observations accepted, including the root.
    pub entries_seen: u64,
    /// Regular file entries observed.
    pub files_seen: u64,
    /// Ordinary directory entries observed.
    pub directories_seen: u64,
    /// Visible logical bytes from regular-file paths observed so far.
    pub logical_bytes_seen: u64,
    /// Exact root allocation after aggregation, or `None` when unavailable/incomplete.
    pub allocated_size: Option<u64>,
    /// Nodes forwarded to the event sink before the terminal event.
    pub nodes_emitted: u64,
    /// Structured issues forwarded to the event sink.
    pub issue_count: u64,
    /// Source-call workers still unwinding after cancellation or failure.
    ///
    /// The engine will not start another scan while this value remains non-zero.
    pub lingering_workers: u64,
    /// Actual queue high-water marks observed during this scan.
    pub runtime: ScanRuntimeMetrics,
}

/// Typed event emitted through a bounded, backpressured event queue.
#[derive(Clone, Debug, PartialEq)]
pub enum ScanEvent {
    /// Monotonic progress update.
    Progress(ScanProgress),
    /// Completed leaf observation or bottom-up finalized directory.
    Node(FileSystemNode),
    /// Non-fatal or fatal path-specific issue.
    Issue(ScanIssue),
    /// The unique terminal event. No node event follows it.
    Terminal(ScanTerminalSummary),
}

/// Platform-neutral scan engine contract.
pub trait Scanner {
    /// Scan an explicitly authorized root and forward typed events.
    ///
    /// The callback runs on a dedicated scoped emitter thread so a slow consumer creates bounded
    /// backpressure without letting worker completion order affect public event order.
    fn scan(
        &self,
        request: &ScanRequest,
        cancellation: &CancellationToken,
        emit: &mut (dyn FnMut(ScanEvent) + Send),
    ) -> ScanTerminalSummary;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safe_default_exposes_only_record_only_reparse_policy() {
        let request = ScanRequest::safe_default(PathBuf::from("chosen-root"));

        assert_eq!(request.root, PathBuf::from("chosen-root"));
        assert_eq!(request.reparse_policy, ReparsePolicy::RecordOnly);
    }
}
