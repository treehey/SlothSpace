//! Monotonic progress snapshots.

/// Current stage of a scan task.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ScanPhase {
    /// Task has been accepted but has not started enumeration.
    Preparing,
    /// Directory entries are being observed.
    Enumerating,
    /// Directory totals are being aggregated.
    Aggregating,
    /// Scan finished successfully or with retained non-fatal issues.
    Complete,
    /// User cancellation completed safely.
    Cancelled,
    /// The task could not produce a usable result.
    Failed,
}

/// Point-in-time scan progress. Total work is intentionally optional.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ScanProgress {
    /// Current stage.
    pub phase: ScanPhase,
    /// Entries observed so far.
    pub entries_seen: u64,
    /// Directories observed so far.
    pub directories_seen: u64,
    /// Logical bytes observed so far.
    pub logical_bytes_seen: u64,
    /// Estimated entries when a reliable estimate exists.
    pub estimated_total_entries: Option<u64>,
}
