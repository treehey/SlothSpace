//! Structured non-fatal scan issues.

use std::path::PathBuf;

/// Stable category for one observation failure.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum ScanIssueKind {
    /// Access was denied.
    AccessDenied,
    /// Node disappeared during observation.
    NotFound,
    /// Node changed while metadata was collected.
    ChangedDuringScan,
    /// Link was intentionally not followed.
    ReparsePointNotFollowed,
    /// Path or metadata could not be represented safely.
    InvalidMetadata,
    /// An adapter returned a child name that was not one native path component.
    InvalidChildName,
    /// A directory could not be opened or enumeration stopped before it completed.
    DirectoryReadFailed,
    /// Other adapter error retaining its operating-system code.
    Platform,
    /// The platform-neutral engine detected a broken adapter contract or internal invariant.
    Internal,
}

/// One path-scoped scan issue retained without aborting unrelated work.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct ScanIssue {
    /// Affected path.
    pub path: PathBuf,
    /// Stable issue category.
    pub kind: ScanIssueKind,
    /// Optional Windows error code.
    pub platform_code: Option<u32>,
    /// Sanitized detail suitable for a local operation log.
    pub detail: String,
}

impl ScanIssue {
    /// Whether this issue means the resulting tree is incomplete rather than intentionally pruned.
    pub fn affects_completeness(&self) -> bool {
        self.kind != ScanIssueKind::ReparsePointNotFollowed
    }
}
