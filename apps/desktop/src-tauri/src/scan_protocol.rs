//! Versioned, lossless JSON DTOs for the M1 scan event boundary.

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use fs_model::{FileSystemNode, NodeType, ScanState};
use scan_core::{
    ScanIssue, ScanIssueKind, ScanPhase, ScanProgress, ScanRuntimeMetrics, ScanTerminalStatus,
    ScanTerminalSummary,
};
use serde::Serialize;

pub(crate) const SCAN_EVENT_NAME: &str = "slothspace://scan-event";

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ScanEventEnvelope {
    protocol_version: u8,
    task_id: String,
    attempt_id: String,
    pub(crate) sequence: u32,
    event: ScanEventDto,
}

impl ScanEventEnvelope {
    pub(crate) fn new(task_id: &str, attempt_id: &str, sequence: u32, event: ScanEventDto) -> Self {
        Self {
            protocol_version: 1,
            task_id: task_id.to_string(),
            attempt_id: attempt_id.to_string(),
            sequence,
            event,
        }
    }

    pub(crate) fn task_id(&self) -> &str {
        &self.task_id
    }

    pub(crate) fn attempt_id(&self) -> &str {
        &self.attempt_id
    }

    pub(crate) fn is_terminal(&self) -> bool {
        matches!(self.event, ScanEventDto::Terminal { .. })
    }

    /// Whether this terminal preserves a complete enough hierarchy for read-only exploration or M3 planning.
    pub(crate) fn is_completed_or_partial(&self) -> bool {
        matches!(
            self.event,
            ScanEventDto::Terminal {
                status: TerminalStatusDto::Completed | TerminalStatusDto::Partial,
                ..
            }
        )
    }

    /// Whether this is the sole terminal state eligible for semantic sidecar analysis.
    pub(crate) fn is_completed(&self) -> bool {
        matches!(
            self.event,
            ScanEventDto::Terminal {
                status: TerminalStatusDto::Completed,
                ..
            }
        )
    }

    /// Whether the terminal is a partial result rather than a complete semantic input.
    pub(crate) fn is_partial(&self) -> bool {
        matches!(
            self.event,
            ScanEventDto::Terminal {
                status: TerminalStatusDto::Partial,
                ..
            }
        )
    }

    /// Whether the terminal is a user-cancelled result rather than a complete semantic input.
    pub(crate) fn is_cancelled(&self) -> bool {
        matches!(
            self.event,
            ScanEventDto::Terminal {
                status: TerminalStatusDto::Cancelled,
                ..
            }
        )
    }

    /// Terminal issue count retained without preserving issue paths in the semantic sidecar.
    pub(crate) fn terminal_issue_count(&self) -> u64 {
        match &self.event {
            ScanEventDto::Terminal { issue_count, .. } => issue_count.parse().unwrap_or(u64::MAX),
            ScanEventDto::Progress { .. }
            | ScanEventDto::NodeBatch { .. }
            | ScanEventDto::IssueBatch { .. } => 0,
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(
    tag = "type",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
pub(crate) enum ScanEventDto {
    Progress {
        phase: ProgressPhaseDto,
        entries_seen: String,
        directories_seen: String,
        logical_bytes_seen: String,
        allocated_bytes_seen: Option<String>,
        issue_count: String,
        current_display_path: Option<String>,
        current_path_escaped: bool,
    },
    NodeBatch {
        nodes: Vec<ScanNodeDto>,
    },
    IssueBatch {
        issues: Vec<ScanIssueDto>,
    },
    Terminal {
        status: TerminalStatusDto,
        tree_mode: ScanTreeModeDto,
        root_id: Option<String>,
        entries_seen: String,
        directories_seen: String,
        logical_bytes: String,
        allocated_bytes: Option<String>,
        issue_count: String,
        lingering_workers: String,
        runtime: ScanRuntimeMetricsDto,
        elapsed_ms: u32,
        message: Option<&'static str>,
    },
}

impl ScanEventDto {
    pub(crate) fn progress(
        progress: &ScanProgress,
        issue_count: u64,
        current_path: Option<(&str, bool)>,
    ) -> Option<Self> {
        let phase = match progress.phase {
            ScanPhase::Preparing => ProgressPhaseDto::Preparing,
            ScanPhase::Enumerating => ProgressPhaseDto::Enumerating,
            ScanPhase::Aggregating => ProgressPhaseDto::Aggregating,
            ScanPhase::Complete | ScanPhase::Cancelled | ScanPhase::Failed => return None,
        };
        let (current_display_path, current_path_escaped) = current_path
            .map(|(path, escaped)| (Some(path.to_string()), escaped))
            .unwrap_or((None, false));
        Some(Self::Progress {
            phase,
            entries_seen: progress.entries_seen.to_string(),
            directories_seen: progress.directories_seen.to_string(),
            logical_bytes_seen: progress.logical_bytes_seen.to_string(),
            allocated_bytes_seen: None,
            issue_count: issue_count.to_string(),
            current_display_path,
            current_path_escaped,
        })
    }

    pub(crate) fn terminal(summary: &ScanTerminalSummary, elapsed_ms: u32) -> Self {
        Self::terminal_with_mode(summary, elapsed_ms, ScanTreeModeDto::Streamed)
    }

    pub(crate) fn terminal_with_mode(
        summary: &ScanTerminalSummary,
        elapsed_ms: u32,
        tree_mode: ScanTreeModeDto,
    ) -> Self {
        let (status, message) = match summary.status {
            ScanTerminalStatus::Completed => (TerminalStatusDto::Completed, None),
            ScanTerminalStatus::Partial => (
                TerminalStatusDto::Partial,
                Some("部分路径未能完整读取；已保留可用结果和问题明细。"),
            ),
            ScanTerminalStatus::Cancelled => (
                TerminalStatusDto::Cancelled,
                Some("扫描已安全取消；当前结果不是完整快照。"),
            ),
            ScanTerminalStatus::Failed => (
                TerminalStatusDto::Failed,
                Some("扫描根不可用或扫描器无法生成可用结果。"),
            ),
        };
        let effective_mode = match summary.status {
            ScanTerminalStatus::Completed | ScanTerminalStatus::Partial => tree_mode,
            ScanTerminalStatus::Cancelled | ScanTerminalStatus::Failed => ScanTreeModeDto::Streamed,
        };
        Self::Terminal {
            status,
            tree_mode: effective_mode,
            root_id: summary.root_id.map(|id| id.0.to_string()),
            entries_seen: summary.entries_seen.to_string(),
            directories_seen: summary.directories_seen.to_string(),
            logical_bytes: summary.logical_bytes_seen.to_string(),
            allocated_bytes: summary.allocated_size.map(|value| value.to_string()),
            issue_count: summary.issue_count.to_string(),
            lingering_workers: summary.lingering_workers.to_string(),
            runtime: summary.runtime.into(),
            elapsed_ms,
            message,
        }
    }

    pub(crate) fn failed(message: &'static str, lingering_workers: u64) -> Self {
        Self::Terminal {
            status: TerminalStatusDto::Failed,
            tree_mode: ScanTreeModeDto::Streamed,
            root_id: None,
            entries_seen: "0".to_string(),
            directories_seen: "0".to_string(),
            logical_bytes: "0".to_string(),
            allocated_bytes: None,
            issue_count: "1".to_string(),
            lingering_workers: lingering_workers.to_string(),
            runtime: ScanRuntimeMetrics::default().into(),
            elapsed_ms: 0,
            message: Some(message),
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ScanRuntimeMetricsDto {
    peak_queued_directory_jobs: String,
    peak_outstanding_directory_jobs: String,
    peak_buffered_worker_chunks: String,
    peak_buffered_worker_outcomes: String,
    peak_event_queue_depth: String,
}

impl From<ScanRuntimeMetrics> for ScanRuntimeMetricsDto {
    fn from(metrics: ScanRuntimeMetrics) -> Self {
        Self {
            peak_queued_directory_jobs: metrics.peak_queued_directory_jobs.to_string(),
            peak_outstanding_directory_jobs: metrics.peak_outstanding_directory_jobs.to_string(),
            peak_buffered_worker_chunks: metrics.peak_buffered_worker_chunks.to_string(),
            peak_buffered_worker_outcomes: metrics.peak_buffered_worker_outcomes.to_string(),
            peak_event_queue_depth: metrics.peak_event_queue_depth.to_string(),
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum ProgressPhaseDto {
    Preparing,
    Enumerating,
    Aggregating,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum ScanTreeModeDto {
    Streamed,
    Indexed,
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum TerminalStatusDto {
    Completed,
    Partial,
    Cancelled,
    Failed,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ScanNodeDto {
    id: String,
    parent_id: Option<String>,
    display_name: String,
    display_path: String,
    display_path_escaped: bool,
    kind: NodeKindDto,
    logical_bytes: String,
    allocated_bytes: Option<String>,
    file_count: String,
    directory_count: String,
    modified_at_ms: Option<String>,
    extension: Option<String>,
    state: NodeStateDto,
    hard_link_count: Option<u32>,
    reparse_tag: Option<u32>,
    is_sparse: bool,
    is_compressed: bool,
}

impl From<FileSystemNode> for ScanNodeDto {
    fn from(node: FileSystemNode) -> Self {
        let name = display_os_string(&node.name);
        let path = display_path(&node.path);
        let extension = node.extension.as_deref().map(display_os_string);
        let flags = node.storage_flags.unwrap_or(fs_model::StorageFlags {
            sparse: false,
            compressed: false,
        });
        Self {
            id: node.id.0.to_string(),
            parent_id: node.parent_id.map(|id| id.0.to_string()),
            display_name: name.text,
            display_path: path.text,
            display_path_escaped: path.escaped || name.escaped,
            kind: match node.node_type {
                NodeType::Directory => NodeKindDto::Directory,
                NodeType::File => NodeKindDto::File,
                NodeType::ReparsePoint => NodeKindDto::Link,
            },
            logical_bytes: node.logical_size.to_string(),
            allocated_bytes: node.allocated_size.map(|value| value.to_string()),
            file_count: node.file_count.to_string(),
            directory_count: node.directory_count.to_string(),
            modified_at_ms: node.modified_at.and_then(system_time_millis),
            extension: extension.map(|value| value.text),
            state: match node.scan_state {
                ScanState::Complete => NodeStateDto::Complete,
                ScanState::AccessDenied => NodeStateDto::AccessDenied,
                ScanState::LinkNotFollowed => NodeStateDto::LinkNotFollowed,
                ScanState::Disappeared => NodeStateDto::Disappeared,
                ScanState::ChangedDuringScan => NodeStateDto::ChangedDuringScan,
                ScanState::DescendantIncomplete => NodeStateDto::DescendantIncomplete,
                ScanState::Incomplete(_) => NodeStateDto::MetadataUnavailable,
            },
            hard_link_count: node.hard_link_count,
            reparse_tag: node.reparse_tag,
            is_sparse: flags.sparse,
            is_compressed: flags.compressed,
        }
    }
}

impl ScanNodeDto {
    pub(crate) fn estimated_json_bytes(&self) -> usize {
        512usize
            .saturating_add(json_text_upper_bound(&self.display_name))
            .saturating_add(json_text_upper_bound(&self.display_path))
            .saturating_add(self.extension.as_deref().map_or(0, json_text_upper_bound))
    }

    pub(crate) fn progress_path(&self) -> (&str, bool) {
        (&self.display_path, self.display_path_escaped)
    }
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "kebab-case")]
enum NodeKindDto {
    Directory,
    File,
    Link,
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "kebab-case")]
enum NodeStateDto {
    Complete,
    AccessDenied,
    LinkNotFollowed,
    Disappeared,
    ChangedDuringScan,
    DescendantIncomplete,
    MetadataUnavailable,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ScanIssueDto {
    kind: IssueKindDto,
    display_path: String,
    display_path_escaped: bool,
    platform_code: Option<u32>,
    detail: String,
}

impl From<ScanIssue> for ScanIssueDto {
    fn from(issue: ScanIssue) -> Self {
        let path = display_path(&issue.path);
        Self {
            kind: match issue.kind {
                ScanIssueKind::AccessDenied => IssueKindDto::AccessDenied,
                ScanIssueKind::NotFound => IssueKindDto::NotFound,
                ScanIssueKind::ChangedDuringScan => IssueKindDto::ChangedDuringScan,
                ScanIssueKind::ReparsePointNotFollowed => IssueKindDto::ReparsePointNotFollowed,
                ScanIssueKind::InvalidMetadata | ScanIssueKind::InvalidChildName => {
                    IssueKindDto::MetadataUnavailable
                }
                ScanIssueKind::DirectoryReadFailed
                | ScanIssueKind::Platform
                | ScanIssueKind::Internal => IssueKindDto::Platform,
            },
            display_path: path.text,
            display_path_escaped: path.escaped,
            platform_code: issue.platform_code,
            detail: issue.detail,
        }
    }
}

impl ScanIssueDto {
    pub(crate) fn estimated_json_bytes(&self) -> usize {
        384usize
            .saturating_add(json_text_upper_bound(&self.display_path))
            .saturating_add(json_text_upper_bound(&self.detail))
    }
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "kebab-case")]
enum IssueKindDto {
    AccessDenied,
    NotFound,
    ChangedDuringScan,
    ReparsePointNotFollowed,
    MetadataUnavailable,
    Platform,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct DisplayText {
    text: String,
    escaped: bool,
}

fn display_path(path: &Path) -> DisplayText {
    display_os_string(path.as_os_str())
}

// A JSON string byte can expand to six ASCII bytes (for example `\u0000`).
// The estimate intentionally overstates ordinary UTF-8 so batching has a hard budget
// without serializing the same DTO twice.
fn json_text_upper_bound(value: &str) -> usize {
    value.len().saturating_mul(6)
}

fn display_os_string(value: &OsStr) -> DisplayText {
    let mut text = String::new();
    let mut escaped = false;
    for decoded in char::decode_utf16(value.encode_wide()) {
        match decoded {
            Ok(character) => text.push(character),
            Err(error) => {
                escaped = true;
                text.push_str(&format!(r"\u{{{:04X}}}", error.unpaired_surrogate()));
            }
        }
    }
    DisplayText { text, escaped }
}

fn system_time_millis(value: SystemTime) -> Option<String> {
    value
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|duration| u64::try_from(duration.as_millis()).ok())
        .map(|milliseconds| milliseconds.to_string())
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;

    use fs_model::NodeId;
    use scan_core::{
        ScanPhase, ScanProgress, ScanRuntimeMetrics, ScanTerminalStatus, ScanTerminalSummary,
    };

    use super::{display_os_string, ScanEventDto, ScanEventEnvelope};

    #[test]
    fn invalid_utf16_is_explicitly_escaped_in_display_text() {
        let value = OsString::from_wide(&[b'a' as u16, 0xD800, b'z' as u16]);
        let displayed = display_os_string(&value);
        assert_eq!(displayed.text, r"a\u{D800}z");
        assert!(displayed.escaped);
    }

    #[test]
    fn terminal_json_contract_keeps_correlation_u64_and_runtime_metrics_lossless() {
        let summary = ScanTerminalSummary {
            status: ScanTerminalStatus::Partial,
            root_id: Some(NodeId(42)),
            entries_seen: 9_007_199_254_740_993,
            files_seen: 1,
            directories_seen: 2,
            logical_bytes_seen: u64::MAX,
            allocated_size: None,
            nodes_emitted: 3,
            issue_count: 4,
            lingering_workers: 1,
            runtime: ScanRuntimeMetrics {
                peak_queued_directory_jobs: 5,
                peak_outstanding_directory_jobs: 6,
                peak_buffered_worker_chunks: 7,
                peak_buffered_worker_outcomes: 8,
                peak_event_queue_depth: 9,
            },
        };
        let envelope = ScanEventEnvelope::new(
            "scan-contract",
            "attempt-contract",
            11,
            ScanEventDto::terminal(&summary, 12),
        );
        let json = serde_json::to_value(envelope).expect("serialize terminal contract");

        assert_eq!(json["protocolVersion"], 1);
        assert_eq!(json["attemptId"], "attempt-contract");
        assert_eq!(json["taskId"], "scan-contract");
        assert_eq!(json["event"]["type"], "terminal");
        assert_eq!(json["event"]["treeMode"], "streamed");
        assert_eq!(json["event"]["logicalBytes"], u64::MAX.to_string());
        assert_eq!(json["event"]["lingeringWorkers"], "1");
        assert_eq!(json["event"]["runtime"]["peakEventQueueDepth"], "9");
    }

    #[test]
    fn progress_contract_can_name_the_most_recent_observed_path() {
        let progress = ScanProgress {
            phase: ScanPhase::Enumerating,
            entries_seen: 12,
            directories_seen: 3,
            logical_bytes_seen: 99,
            estimated_total_entries: None,
        };
        let event = ScanEventDto::progress(&progress, 1, Some((r"D:\fixture\escaped", true)))
            .expect("enumerating progress");
        let json = serde_json::to_value(ScanEventEnvelope::new(
            "scan-progress",
            "attempt-progress",
            1,
            event,
        ))
        .expect("serialize progress");

        assert_eq!(json["event"]["currentDisplayPath"], r"D:\fixture\escaped");
        assert_eq!(json["event"]["currentPathEscaped"], true);
    }
}
