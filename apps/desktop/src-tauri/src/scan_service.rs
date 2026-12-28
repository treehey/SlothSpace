//! Tauri application service for explicitly authorized M1 read-only scans.

#[cfg(any(test, feature = "cleanup-basket"))]
use std::collections::BTreeMap;
#[cfg(any(
    feature = "experimental-semantic-debug",
    feature = "experimental-storage-explanation"
))]
use std::collections::VecDeque;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::Path;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use std::time::{Duration, Instant};

#[cfg(any(test, feature = "cleanup-basket"))]
use cleanup_engine::{CleanupCandidate, RecycleBinCapability};
#[cfg(any(test, feature = "cleanup-basket"))]
use fs_model::FileCategory;
use fs_model::{FileSystemNode, NodeType};
#[cfg(any(test, feature = "cleanup-basket"))]
use rule_engine::RiskLevel;
use scan_core::{
    CancellationToken, ScanEngine, ScanEvent, ScanLimits, ScanPhase, ScanProgress, ScanRequest,
    ScanTerminalStatus, Scanner,
};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::DialogExt;
use windows_integration::{list_local_volumes, LocalVolume, WindowsReadOnlyScanSource};

use crate::scan_protocol::{
    ScanEventDto, ScanEventEnvelope, ScanIssueDto, ScanNodeDto, ScanTreeModeDto, SCAN_EVENT_NAME,
};
use crate::scan_tree::{
    query_scope_response, search_response, ScanAgeFilter, ScanScopeQuery, ScanScopeResponse,
    ScanScopeSort, ScanSearchQuery, ScanSearchResponse, ScanSizeMetric, ScanTree, ScanTreeBuilder,
    ScanTypeFilter, MAX_SCOPE_LIMIT, MAX_SEARCH_LIMIT,
};
use crate::semantic_sidecar::{
    analyze_completed_scan, SemanticAnalysisInput, SemanticAnalysisOutcome,
    SemanticUnavailableReason,
};

const NODE_BATCH_SIZE: usize = 256;
const ISSUE_BATCH_SIZE: usize = 64;
const MAX_BATCH_ESTIMATED_JSON_BYTES: usize = 512 * 1024;
const MAX_BATCH_LATENCY: Duration = Duration::from_millis(50);
const PROGRESS_UPDATE_INTERVAL: Duration = Duration::from_millis(100);
/// 索引模式下仅向前端流式推送前 512 个文件作为发现预览，避免百万节点打爆 WebView2 IPC。
const MAX_STREAMED_PREVIEW_NODES: usize = 512;
/// 索引模式下最多流式推送 256 条问题样例；精确总数仍通过进度与终态持续汇报。
const MAX_STREAMED_ISSUE_SAMPLES: usize = 256;
const MAX_SEARCH_QUERY_CHARS: usize = 256;
const INTERNAL_SCAN_FAILURE: &str =
    "扫描服务内部任务异常；已停止扫描，请重新启动 SlothSpace 后再试。";
const TRANSPORT_SCAN_FAILURE: &str = "扫描结果通道已断开；已停止扫描，未将缺失批次伪装为完整结果。";
#[cfg(any(
    feature = "experimental-semantic-debug",
    feature = "experimental-storage-explanation"
))]
const RETIRED_SEMANTIC_TASK_LIMIT: usize = 32;

#[derive(Debug, Default)]
pub(crate) struct ScanRegistry {
    inner: Mutex<RegistryState>,
    rescan_preflight: Arc<AtomicBool>,
}

struct RescanPermit(Arc<AtomicBool>);
impl Drop for RescanPermit {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

#[derive(Debug, Default)]
struct RegistryState {
    next_task_number: u64,
    active: Option<ActiveScan>,
    completed: Option<CompletedScan>,
    #[cfg(any(
        feature = "experimental-semantic-debug",
        feature = "experimental-storage-explanation"
    ))]
    retired_semantic_task_ids: VecDeque<String>,
}

#[derive(Clone, Debug)]
struct ActiveScan {
    task_id: String,
    attempt_id: String,
    cancellation: CancellationToken,
    last_sequence: u32,
    terminal: Option<ScanEventEnvelope>,
    tree: Option<Arc<ScanTree>>,
    fixture_builder: Option<ScanTreeBuilder>,
    root_anchor: Option<windows_integration::filesystem::ScanRootAnchor>,
}

#[derive(Clone, Debug)]
struct CompletedScan {
    task_id: String,
    attempt_id: String,
    last_sequence: u32,
    terminal: Option<ScanEventEnvelope>,
    cleanup_pending: bool,
    tree: Option<Arc<ScanTree>>,
    root_anchor: Option<windows_integration::filesystem::ScanRootAnchor>,
    semantic_outcome: SemanticAnalysisOutcome,
}

/// A cloned, scan-bound semantic outcome for the opt-in diagnostic command.
///
/// This type exists only with the diagnostic feature. Its caller must release the registry lock
/// before mapping or serializing the retained outcome.
#[cfg(any(
    feature = "experimental-semantic-debug",
    feature = "experimental-storage-explanation"
))]
pub(crate) struct SemanticDiagnosticSnapshot {
    pub(crate) outcome: SemanticAnalysisOutcome,
    #[allow(
        dead_code,
        reason = "The storage-explanation feature only needs the cloned outcome; debug measurement consumes these fields."
    )]
    pub(crate) registry_lookup_duration: Duration,
    #[allow(
        dead_code,
        reason = "The storage-explanation feature only needs the cloned outcome; debug measurement consumes these fields."
    )]
    pub(crate) outcome_clone_duration: Duration,
}

/// Result of looking up an exact scan task for the opt-in diagnostic command.
#[cfg(any(
    feature = "experimental-semantic-debug",
    feature = "experimental-storage-explanation"
))]
pub(crate) enum SemanticDiagnosticLookup {
    Snapshot(Box<SemanticDiagnosticSnapshot>),
    ActiveScan,
    StaleTask,
    NotFound,
}

/// Aggregate retained from the completed source scan for one exact directory range.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg(any(test, feature = "cleanup-basket"))]
pub(crate) struct CleanupRangeObservation {
    pub(crate) logical_bytes: u64,
    pub(crate) allocated_bytes: Option<u64>,
}

impl ScanRegistry {
    fn rescan_target(&self, task_id: &str) -> Option<(PathBuf, fs_model::FileIdentity, PathBuf)> {
        let root_id = {
            let state = self.inner.lock().ok()?;
            let scan = state
                .completed
                .as_ref()
                .filter(|scan| scan.task_id == task_id)?;
            scan.tree.as_ref()?.root_id()?
        };
        self.reveal_target(task_id, root_id)
    }

    /// Resolve only an ordinary node from the current, fully completed scan.
    /// This is a read-only location observation, never cleanup authority.
    pub(crate) fn reveal_target(
        &self,
        task_id: &str,
        node_id: u64,
    ) -> Option<(PathBuf, fs_model::FileIdentity, PathBuf)> {
        let state = self.inner.lock().ok()?;
        if state.active.is_some() {
            return None;
        }
        let scan = state.completed.as_ref().filter(|scan| {
            scan.task_id == task_id
                && !scan.cleanup_pending
                && scan
                    .terminal
                    .as_ref()
                    .is_some_and(ScanEventEnvelope::is_completed)
        })?;
        let node = scan.tree.as_ref()?.get_node(node_id)?;
        if !matches!(
            node.node_type,
            fs_model::NodeType::File | fs_model::NodeType::Directory
        ) || node.scan_state != fs_model::ScanState::Complete
            || node.reparse_tag.is_some()
        {
            return None;
        }
        let expected = scan.root_anchor.as_ref()?.expected_final_path(&node)?;
        Some((node.path.clone(), node.file_id?, expected))
    }

    /// 获取当前已完成/部分完成扫描的只读树索引句柄（仅在锁内复制 Arc，不执行任何计算或 I/O）。
    fn query_tree(&self, task_id: &str) -> Result<Arc<ScanTree>, CommandError> {
        let state = self.inner.lock().map_err(|_| CommandError::internal())?;
        if let Some(active) = state.active.as_ref() {
            if active.task_id == task_id
                && active
                    .terminal
                    .as_ref()
                    .is_some_and(ScanEventEnvelope::is_completed_or_partial)
            {
                if let Some(tree) = active.tree.as_ref() {
                    return Ok(Arc::clone(tree));
                }
            }
            return Err(CommandError::new(
                "scan-not-ready",
                "扫描尚未生成可查询的目录索引。",
            ));
        }
        let completed = state
            .completed
            .as_ref()
            .filter(|scan| scan.task_id == task_id)
            .ok_or_else(|| {
                CommandError::new("unknown-scan-task", "扫描结果已过期，请重新扫描。")
            })?;
        if completed.cleanup_pending
            || !completed
                .terminal
                .as_ref()
                .is_some_and(ScanEventEnvelope::is_completed_or_partial)
        {
            return Err(CommandError::new(
                "scan-not-ready",
                "当前扫描状态不可用于目录索引查询。",
            ));
        }
        completed.tree.as_ref().map(Arc::clone).ok_or_else(|| {
            CommandError::new("scan-tree-unavailable", "当前扫描没有可用的目录索引。")
        })
    }

    fn install_tree(&self, task_id: &str, tree: Arc<ScanTree>) -> Result<(), CommandError> {
        let mut state = self.inner.lock().map_err(|_| CommandError::internal())?;
        let active = state.active.as_mut().ok_or_else(|| {
            CommandError::new("inactive-task", "扫描任务已结束，无法保存目录索引。")
        })?;
        if active.task_id != task_id || active.terminal.is_some() {
            return Err(CommandError::new(
                "tree-task-mismatch",
                "目录索引不属于当前正在扫描的任务。",
            ));
        }
        active.tree = Some(tree);
        Ok(())
    }

    /// Snapshot nodes and the original handle-derived root together for the same current task.
    #[cfg(feature = "experimental-app-map")]
    pub(crate) fn app_map_nodes_and_root(
        &self,
        task_id: &str,
    ) -> Option<(
        Vec<FileSystemNode>,
        windows_integration::filesystem::ScanRootAnchor,
    )> {
        let state = self.inner.lock().ok()?;
        if state.active.is_some() {
            return None;
        }
        let scan = state
            .completed
            .as_ref()
            .filter(|scan| scan.task_id == task_id)?;
        let tree = scan.tree.as_ref()?;
        if scan.cleanup_pending
            || tree.len() > 100_000
            || !scan
                .terminal
                .as_ref()
                .is_some_and(ScanEventEnvelope::is_completed)
        {
            return None;
        }
        let root_anchor = scan.root_anchor.clone()?;
        Some((tree.all_nodes(), root_anchor))
    }

    fn record_root_anchor(
        &self,
        task_id: &str,
        anchor: windows_integration::filesystem::ScanRootAnchor,
    ) {
        let Ok(mut state) = self.inner.lock() else {
            return;
        };
        let Some(scan) = state.active.as_mut().filter(|scan| scan.task_id == task_id) else {
            return;
        };
        if !scan
            .terminal
            .as_ref()
            .is_some_and(ScanEventEnvelope::is_completed)
        {
            return;
        }
        let Some(root) = scan.tree.as_ref().and_then(|tree| tree.root_node()) else {
            return;
        };
        if anchor.matches_root(&root) {
            scan.root_anchor = Some(anchor);
        }
    }
    /// Bounded copy of the exact completed scan; never reads a renderer-supplied path.
    #[cfg(feature = "experimental-app-map")]
    pub(crate) fn app_map_nodes(&self, task_id: &str) -> Option<Vec<FileSystemNode>> {
        let state = self.inner.lock().ok()?;
        if state.active.is_some() {
            return None;
        }
        let completed = state
            .completed
            .as_ref()
            .filter(|scan| scan.task_id == task_id)?;
        let tree = completed.tree.as_ref()?;
        if completed.cleanup_pending
            || tree.len() > 100_000
            || !completed
                .terminal
                .as_ref()
                .is_some_and(ScanEventEnvelope::is_completed)
        {
            return None;
        }
        Some(tree.all_nodes())
    }

    /// Revalidate the binding without cloning nodes, including before publishing a result.
    #[cfg(feature = "experimental-app-map")]
    pub(crate) fn app_map_task_is_current(&self, task_id: &str) -> bool {
        self.with_current_app_map_task(task_id, || ()).is_some()
    }

    /// Linearize a short in-memory catalog operation with scan retirement.
    /// Lock order: scan registry before app-map registry; never do I/O here.
    #[cfg(feature = "experimental-app-map")]
    pub(crate) fn with_current_app_map_task<T>(
        &self,
        task_id: &str,
        operation: impl FnOnce() -> T,
    ) -> Option<T> {
        let state = self.inner.lock().ok()?;
        if state.active.is_some()
            || state.completed.as_ref().is_none_or(|scan| {
                scan.task_id != task_id
                    || scan.cleanup_pending
                    || !scan
                        .terminal
                        .as_ref()
                        .is_some_and(ScanEventEnvelope::is_completed)
            })
        {
            return None;
        }
        Some(operation())
    }

    fn begin(&self, attempt_id: &str) -> Result<ActiveScan, CommandError> {
        let mut state = self.inner.lock().map_err(|_| CommandError::internal())?;
        Self::begin_locked(&mut state, attempt_id)
    }

    fn begin_rescan(&self, task_id: &str, attempt_id: &str) -> Result<ActiveScan, CommandError> {
        let mut state = self.inner.lock().map_err(|_| CommandError::internal())?;
        if state
            .completed
            .as_ref()
            .is_none_or(|scan| scan.task_id != task_id)
        {
            return Err(CommandError::new(
                "stale-rescan",
                "原扫描已失效，请重新选择扫描范围。",
            ));
        }
        if state
            .completed
            .as_ref()
            .is_some_and(|scan| scan.attempt_id == attempt_id)
        {
            return Err(CommandError::new(
                "reused-attempt",
                "重扫需要新的扫描尝试标识。",
            ));
        }
        Self::begin_locked(&mut state, attempt_id)
    }

    fn begin_locked(
        state: &mut RegistryState,
        attempt_id: &str,
    ) -> Result<ActiveScan, CommandError> {
        if state
            .completed
            .as_ref()
            .is_some_and(|completed| completed.cleanup_pending)
        {
            return Err(CommandError::new(
                "scan-cleanup-pending",
                "上一次扫描仍有无法中断的系统读取。请重新启动 SlothSpace 后再扫描。",
            ));
        }
        if state.active.is_some() {
            return Err(CommandError::new(
                "scan-busy",
                "已有扫描正在运行。请先等待完成或取消当前扫描。",
            ));
        }
        state.next_task_number = state
            .next_task_number
            .checked_add(1)
            .ok_or_else(CommandError::internal)?;
        let active = ActiveScan {
            task_id: format!("scan-{:08}", state.next_task_number),
            attempt_id: attempt_id.to_string(),
            cancellation: CancellationToken::default(),
            last_sequence: 0,
            terminal: None,
            tree: None,
            fixture_builder: None,
            root_anchor: None,
        };
        #[cfg(any(
            feature = "experimental-semantic-debug",
            feature = "experimental-storage-explanation"
        ))]
        if let Some(previous) = state.completed.take() {
            state.retired_semantic_task_ids.push_back(previous.task_id);
            while state.retired_semantic_task_ids.len() > RETIRED_SEMANTIC_TASK_LIMIT {
                let _ = state.retired_semantic_task_ids.pop_front();
            }
        }
        #[cfg(not(any(
            feature = "experimental-semantic-debug",
            feature = "experimental-storage-explanation"
        )))]
        {
            state.completed = None;
        }
        state.active = Some(active.clone());
        Ok(active)
    }

    /// Move one terminal M3 scan into the completed registry and schedule no semantic work itself.
    ///
    /// The returned task ID lets a later background job copy its own semantic input only after the
    /// M3 completion state and Cleanup Basket candidates are already available.
    fn finish(&self, task_id: &str, cleanup_pending: bool) -> Option<String> {
        let mut state = self.inner.lock().ok()?;
        let mut active = state.active.take()?;
        if active.task_id != task_id {
            state.active = Some(active);
            return None;
        }
        Self::ensure_failed_terminal(
            &mut active,
            INTERNAL_SCAN_FAILURE,
            u64::from(cleanup_pending),
        );
        let scan_issue_count = active
            .terminal
            .as_ref()
            .map_or(0, ScanEventEnvelope::terminal_issue_count);
        let semantic_outcome = SemanticAnalysisOutcome::unavailable(
            active.task_id.clone(),
            semantic_unavailable_reason(active.terminal.as_ref()),
            scan_issue_count,
        );
        let schedule_semantic_sidecar = cfg!(any(
            test,
            feature = "experimental-semantic-debug",
            feature = "experimental-storage-explanation"
        )) && active
            .terminal
            .as_ref()
            .is_some_and(ScanEventEnvelope::is_completed);
        let completed_task_id = active.task_id.clone();
        let finalized_tree = active.tree.or_else(|| {
            active
                .fixture_builder
                .and_then(|builder| (!builder.is_empty()).then_some(builder))
                .and_then(|builder| builder.build(None, false).ok())
                .map(Arc::new)
        });
        state.completed = Some(CompletedScan {
            task_id: active.task_id,
            attempt_id: active.attempt_id,
            last_sequence: active.last_sequence,
            terminal: active.terminal,
            cleanup_pending,
            tree: finalized_tree,
            root_anchor: active.root_anchor,
            semantic_outcome,
        });
        schedule_semantic_sidecar.then_some(completed_task_id)
    }

    /// Copy semantic input only after the exact M3 completion has become available to existing
    /// Cleanup Basket callers. A new scan removes the completed state, so stale jobs fail closed.
    fn semantic_input(&self, task_id: &str) -> Option<SemanticAnalysisInput> {
        let state = self.inner.lock().ok()?;
        let completed = state
            .completed
            .as_ref()
            .filter(|completed| completed.task_id == task_id)?;
        if !completed
            .terminal
            .as_ref()
            .is_some_and(ScanEventEnvelope::is_completed)
        {
            return None;
        }
        Some(SemanticAnalysisInput {
            scan_id: completed.task_id.clone(),
            nodes: completed
                .tree
                .as_ref()
                .map_or_else(Vec::new, |tree| tree.all_nodes()),
            scan_issue_count: completed
                .terminal
                .as_ref()
                .map_or(0, ScanEventEnvelope::terminal_issue_count),
        })
    }

    /// Return one scan-bound diagnostic result for internal tests only.
    #[cfg(test)]
    fn semantic_outcome(&self, task_id: &str) -> Option<SemanticAnalysisOutcome> {
        let state = self.inner.lock().ok()?;
        state
            .completed
            .as_ref()
            .filter(|completed| completed.task_id == task_id)
            .map(|completed| completed.semantic_outcome.clone())
    }

    /// Clone one exact retained outcome while holding the registry lock only for lookup and clone.
    ///
    /// The feature-gated diagnostic command maps and serializes only after this method returns,
    /// so it cannot wait for sidecar work or keep the scan registry locked during IPC work.
    #[cfg(any(
        feature = "experimental-semantic-debug",
        feature = "experimental-storage-explanation"
    ))]
    pub(crate) fn diagnostic_semantic_snapshot(
        &self,
        task_id: &str,
    ) -> Result<SemanticDiagnosticLookup, ()> {
        let lock_started = Instant::now();
        let state = self.inner.lock().map_err(|_| ())?;
        let registry_lookup_duration = lock_started.elapsed();

        if let Some(completed) = state
            .completed
            .as_ref()
            .filter(|completed| completed.task_id == task_id)
        {
            let clone_started = Instant::now();
            let outcome = completed.semantic_outcome.clone();
            return Ok(SemanticDiagnosticLookup::Snapshot(Box::new(
                SemanticDiagnosticSnapshot {
                    outcome,
                    registry_lookup_duration,
                    outcome_clone_duration: clone_started.elapsed(),
                },
            )));
        }

        if state
            .active
            .as_ref()
            .is_some_and(|active| active.task_id == task_id)
        {
            return Ok(SemanticDiagnosticLookup::ActiveScan);
        }

        if state
            .retired_semantic_task_ids
            .iter()
            .any(|retired_task_id| retired_task_id == task_id)
        {
            return Ok(SemanticDiagnosticLookup::StaleTask);
        }

        Ok(SemanticDiagnosticLookup::NotFound)
    }

    /// Store a sidecar result only while its exact M3 scan remains current.
    fn record_semantic_outcome(&self, outcome: SemanticAnalysisOutcome) -> bool {
        if !outcome.assignments_are_inform_only() {
            return false;
        }
        let Ok(mut state) = self.inner.lock() else {
            return false;
        };
        let Some(completed) = state
            .completed
            .as_mut()
            .filter(|completed| completed.task_id == outcome.scan_id())
        else {
            return false;
        };
        completed.semantic_outcome = outcome;
        true
    }

    fn ensure_failed_terminal(
        active: &mut ActiveScan,
        message: &'static str,
        lingering_workers: u64,
    ) {
        if active.terminal.is_some() {
            return;
        }
        let sequence = active.last_sequence.saturating_add(1);
        active.last_sequence = sequence;
        active.terminal = Some(ScanEventEnvelope::new(
            &active.task_id,
            &active.attempt_id,
            sequence,
            ScanEventDto::failed(message, lingering_workers),
        ));
    }

    fn fail_active(
        &self,
        task_id: &str,
        attempt_id: &str,
        message: &'static str,
    ) -> Result<(), CommandError> {
        let mut state = self.inner.lock().map_err(|_| CommandError::internal())?;
        let active = state.active.as_mut().ok_or_else(|| {
            CommandError::new("inactive-task", "扫描任务已结束，无法记录失败终态。")
        })?;
        if active.task_id != task_id || active.attempt_id != attempt_id {
            return Err(CommandError::new(
                "event-task-mismatch",
                "扫描失败终态不属于当前任务。",
            ));
        }
        Self::ensure_failed_terminal(active, message, 0);
        Ok(())
    }

    fn replace_failed_delivery(&self, envelope: &ScanEventEnvelope) -> Result<(), CommandError> {
        let mut state = self.inner.lock().map_err(|_| CommandError::internal())?;
        let active = state.active.as_mut().ok_or_else(|| {
            CommandError::new("inactive-task", "扫描任务已结束，无法记录通道失败。")
        })?;
        if active.task_id != envelope.task_id() || active.attempt_id != envelope.attempt_id() {
            return Err(CommandError::new(
                "event-task-mismatch",
                "扫描通道失败不属于当前任务。",
            ));
        }
        if active.terminal.is_none() && active.last_sequence == envelope.sequence {
            active.terminal = Some(ScanEventEnvelope::new(
                envelope.task_id(),
                envelope.attempt_id(),
                envelope.sequence,
                ScanEventDto::failed(TRANSPORT_SCAN_FAILURE, 0),
            ));
        }
        Ok(())
    }

    fn record(&self, envelope: &ScanEventEnvelope) -> Result<(), CommandError> {
        let mut state = self.inner.lock().map_err(|_| CommandError::internal())?;
        let active = state.active.as_mut().ok_or_else(|| {
            CommandError::new("inactive-task", "扫描任务已结束，事件未被继续接收。")
        })?;
        if active.task_id != envelope.task_id() || active.attempt_id != envelope.attempt_id() {
            return Err(CommandError::new(
                "event-task-mismatch",
                "扫描事件不属于当前任务，已停止接收。",
            ));
        }
        if active.terminal.is_some() {
            return Err(CommandError::new(
                "event-after-terminal",
                "扫描终态之后不得继续记录事件。",
            ));
        }
        let expected = active.last_sequence.checked_add(1).ok_or_else(|| {
            CommandError::new("sequence-exhausted", "扫描事件序号已耗尽，任务已停止。")
        })?;
        if envelope.sequence != expected {
            return Err(CommandError::new(
                "event-sequence",
                "扫描事件序列不连续，任务已停止。",
            ));
        }
        active.last_sequence = envelope.sequence;
        if envelope.is_terminal() {
            if active.tree.is_none() {
                if let Some(builder) = active.fixture_builder.take() {
                    if !builder.is_empty() {
                        active.tree = builder.build(None, false).ok().map(Arc::new);
                    }
                }
            }
            active.terminal = Some(envelope.clone());
        }
        Ok(())
    }

    fn record_candidate(&self, task_id: &str, node: &FileSystemNode) -> Result<(), CommandError> {
        let mut state = self.inner.lock().map_err(|_| CommandError::internal())?;
        let active = state.active.as_mut().ok_or_else(|| {
            CommandError::new("inactive-task", "扫描任务已结束，不能再建立清理候选索引。")
        })?;
        if active.task_id != task_id || active.terminal.is_some() {
            return Err(CommandError::new(
                "candidate-task-mismatch",
                "清理候选不属于当前正在扫描的任务。",
            ));
        }
        let builder = active
            .fixture_builder
            .get_or_insert_with(ScanTreeBuilder::default);
        builder.insert(node).map_err(|_| {
            CommandError::new(
                "duplicate-scan-node",
                "扫描节点标识重复，不能建立安全清理候选。",
            )
        })?;
        Ok(())
    }

    #[cfg(any(test, feature = "cleanup-basket"))]
    pub(crate) fn cleanup_candidates(
        &self,
        task_id: &str,
        node_ids: &[String],
    ) -> Result<Vec<CleanupCandidate>, CommandError> {
        if node_ids.is_empty() || node_ids.len() > cleanup_engine::MAX_PLAN_ITEMS {
            return Err(CommandError::new(
                "invalid-candidate-count",
                "清理计划需要 1 到 512 个已扫描项目。",
            ));
        }
        // 锁内仅做状态校验并复制不可变 Arc<ScanTree>，避免在大卷上持锁遍历节点。
        let tree = {
            let state = self.inner.lock().map_err(|_| CommandError::internal())?;
            let completed = state
                .completed
                .as_ref()
                .filter(|completed| completed.task_id == task_id)
                .ok_or_else(|| {
                    CommandError::new(
                        "unknown-scan-task",
                        "扫描任务已过期；请重新扫描后再建立清理计划。",
                    )
                })?;
            if completed.cleanup_pending
                || !completed
                    .terminal
                    .as_ref()
                    .is_some_and(ScanEventEnvelope::is_completed_or_partial)
            {
                return Err(CommandError::new(
                    "scan-not-cleanup-ready",
                    "扫描结果未完整结束，不能用于建立清理计划。",
                ));
            }
            completed.tree.as_ref().map(Arc::clone).ok_or_else(|| {
                CommandError::new("unknown-scan-node", "扫描索引不可用，未建立计划。")
            })?
        };
        let mut seen = BTreeMap::new();
        let mut resolved_nodes = Vec::with_capacity(node_ids.len());
        let mut multi_link_identities = std::collections::HashSet::new();
        for node_id in node_ids {
            let parsed = node_id.parse::<u64>().map_err(|_| {
                CommandError::new("invalid-node-id", "清理候选标识无效，未建立计划。")
            })?;
            if node_id != &parsed.to_string() || seen.insert(parsed, ()).is_some() {
                return Err(CommandError::new(
                    "invalid-node-id",
                    "清理候选标识重复或不规范，未建立计划。",
                ));
            }
            let node = tree.get_node(parsed).ok_or_else(|| {
                CommandError::new("unknown-scan-node", "所选项目不属于当前扫描，未建立计划。")
            })?;
            // 仅当系统报告硬链接数 > 1 时才需要全树计数；普通单链文件零遍历直接短路。
            if node.hard_link_count.is_some_and(|count| count > 1) {
                if let Some(identity) = node.file_id {
                    multi_link_identities.insert(identity);
                }
            }
            resolved_nodes.push(node);
        }
        let multi_link_counts = tree.observed_hard_link_counts(&multi_link_identities);
        let candidates = resolved_nodes
            .iter()
            .map(|node| candidate_from_node(node, &tree, &multi_link_counts))
            .collect();
        Ok(candidates)
    }

    /// 检查给定扫描任务是否仍为当前有效、可用于清理确认/执行的最新扫描。
    #[cfg(feature = "cleanup-basket")]
    pub(crate) fn is_current_cleanup_task(&self, task_id: &str) -> bool {
        let Ok(state) = self.inner.lock() else {
            return false;
        };
        if state.active.is_some() {
            return false;
        }
        state.completed.as_ref().is_some_and(|completed| {
            completed.task_id == task_id
                && !completed.cleanup_pending
                && completed
                    .terminal
                    .as_ref()
                    .is_some_and(ScanEventEnvelope::is_completed_or_partial)
        })
    }

    /// 供受限清理草案导入时按只读扫描树核验目标节点并复制当前任务标识与不可变树句柄。
    #[cfg(feature = "cleanup-basket")]
    pub(crate) fn current_cleanup_tree(&self) -> Option<(String, Arc<ScanTree>)> {
        let state = self.inner.lock().ok()?;
        if state.active.is_some() {
            return None;
        }
        let completed = state.completed.as_ref()?;
        if completed.cleanup_pending
            || !completed
                .terminal
                .as_ref()
                .is_some_and(ScanEventEnvelope::is_completed_or_partial)
        {
            return None;
        }
        let tree = completed.tree.as_ref().map(Arc::clone)?;
        Some((completed.task_id.clone(), tree))
    }

    /// Recover the explicitly selected root for a post-operation, read-only rescan.
    ///
    /// The root remains Rust-only; callers receive a path solely to pass into the same reviewed
    /// scanner, never back across IPC as a mutation capability.
    #[cfg(feature = "cleanup-basket")]
    pub(crate) fn cleanup_rescan_root(&self, task_id: &str) -> Result<PathBuf, CommandError> {
        let state = self.inner.lock().map_err(|_| CommandError::internal())?;
        let completed = state
            .completed
            .as_ref()
            .filter(|completed| completed.task_id == task_id)
            .ok_or_else(|| {
                CommandError::new(
                    "unknown-scan-task",
                    "原始扫描已过期，无法验证清理后的空间变化。",
                )
            })?;
        if completed.cleanup_pending
            || !completed
                .terminal
                .as_ref()
                .is_some_and(ScanEventEnvelope::is_completed_or_partial)
        {
            return Err(CommandError::new(
                "scan-not-rescan-ready",
                "原始扫描状态不足以进行清理后复扫。",
            ));
        }
        completed
            .tree
            .as_ref()
            .and_then(|tree| tree.root_node())
            .map(|node| node.path)
            .ok_or_else(|| {
                CommandError::new(
                    "scan-root-unavailable",
                    "原始扫描根已不可用，无法验证清理后的空间变化。",
                )
            })
    }

    /// Recover the original aggregate for an exact post-operation rescan root.
    ///
    /// The observation remains Rust-only and is used solely to compute a truthful before/after
    /// comparison. A missing or changed range produces no guessed baseline.
    #[cfg(any(test, feature = "cleanup-basket"))]
    pub(crate) fn cleanup_range_observation(
        &self,
        task_id: &str,
        root: &Path,
    ) -> Result<CleanupRangeObservation, CommandError> {
        let tree = {
            let state = self.inner.lock().map_err(|_| CommandError::internal())?;
            let completed = state
                .completed
                .as_ref()
                .filter(|completed| completed.task_id == task_id)
                .ok_or_else(|| {
                    CommandError::new(
                        "unknown-scan-task",
                        "原始扫描已过期，无法比较清理前后的空间变化。",
                    )
                })?;
            completed.tree.as_ref().map(Arc::clone)
        };
        tree.as_ref()
            .and_then(|tree| tree.find_complete_node_by_path(root))
            .map(|node| CleanupRangeObservation {
                logical_bytes: node.logical_size,
                allocated_bytes: node.allocated_size,
            })
            .ok_or_else(|| {
                CommandError::new(
                    "scan-range-unavailable",
                    "原始扫描没有完整的对应范围，无法计算实际空间变化。",
                )
            })
    }

    /// 估算清理后局部复扫范围在原扫描中的条目规模，供大卷防止无进度全盘阻塞复扫。
    #[cfg(feature = "cleanup-basket")]
    pub(crate) fn cleanup_range_entry_estimate(&self, task_id: &str, root: &Path) -> Option<u64> {
        let tree = {
            let state = self.inner.lock().ok()?;
            let completed = state
                .completed
                .as_ref()
                .filter(|completed| completed.task_id == task_id)?;
            completed.tree.as_ref().map(Arc::clone)?
        };
        if let Some(node) = tree.find_complete_node_by_path(root) {
            return Some(
                node.file_count
                    .saturating_add(node.directory_count)
                    .saturating_add(1),
            );
        }
        Some(u64::try_from(tree.len()).unwrap_or(u64::MAX))
    }

    /// 测试辅助：将真实扫描完成的 `ScanTree` 安装为当前完成任务，供清理与草案导入桥接测试使用。
    #[cfg(all(test, feature = "cleanup-basket"))]
    pub(crate) fn install_completed_tree_for_test(
        &self,
        attempt_id: &str,
        tree: Arc<ScanTree>,
        summary: scan_core::ScanTerminalSummary,
    ) -> String {
        let active = self.begin(attempt_id).expect("begin test scan");
        self.install_tree(&active.task_id, tree)
            .expect("install test tree");
        let terminal = ScanEventEnvelope::new(
            &active.task_id,
            &active.attempt_id,
            1,
            ScanEventDto::terminal_with_mode(&summary, 1, ScanTreeModeDto::Indexed),
        );
        self.record(&terminal).expect("record test terminal");
        let _ = self.finish(&active.task_id, false);
        active.task_id
    }

    fn cancel(&self, task_id: &str, attempt_id: &str) -> Result<CancelScanResponse, CommandError> {
        let state = self.inner.lock().map_err(|_| CommandError::internal())?;
        match state.active.as_ref() {
            Some(active) if active.task_id == task_id && active.attempt_id == attempt_id => {
                if active.terminal.is_some() {
                    return Ok(CancelScanResponse {
                        accepted: false,
                        already_terminal: true,
                        terminal: active.terminal.clone(),
                    });
                }
                active.cancellation.cancel();
                Ok(CancelScanResponse {
                    // Idempotent: matching an active task guarantees the cancellation token is set.
                    accepted: true,
                    already_terminal: false,
                    terminal: active.terminal.clone(),
                })
            }
            _ => {
                let terminal = state
                    .completed
                    .as_ref()
                    .filter(|completed| {
                        completed.task_id == task_id && completed.attempt_id == attempt_id
                    })
                    .and_then(|completed| completed.terminal.clone());
                Ok(CancelScanResponse {
                    accepted: false,
                    already_terminal: terminal.is_some(),
                    terminal,
                })
            }
        }
    }

    fn status(&self, attempt_id: &str) -> Result<ScanStatusResponse, CommandError> {
        let state = self.inner.lock().map_err(|_| CommandError::internal())?;
        if let Some(active) = state
            .active
            .as_ref()
            .filter(|active| active.attempt_id == attempt_id)
        {
            return Ok(ScanStatusResponse {
                active: true,
                task_id: Some(active.task_id.clone()),
                last_sequence: active.last_sequence,
                terminal: active.terminal.clone(),
                cleanup_pending: false,
            });
        }
        if let Some(completed) = state
            .completed
            .as_ref()
            .filter(|completed| completed.attempt_id == attempt_id)
        {
            return Ok(ScanStatusResponse {
                active: false,
                task_id: Some(completed.task_id.clone()),
                last_sequence: completed.last_sequence,
                terminal: completed.terminal.clone(),
                cleanup_pending: completed.cleanup_pending,
            });
        }
        Ok(ScanStatusResponse {
            active: false,
            task_id: None,
            last_sequence: 0,
            terminal: None,
            cleanup_pending: false,
        })
    }

    pub(crate) fn cancel_active(&self) {
        if let Ok(state) = self.inner.lock() {
            if let Some(active) = &state.active {
                active.cancellation.cancel();
            }
        }
    }
}

#[cfg(any(test, feature = "cleanup-basket"))]
fn candidate_from_node(
    node: &FileSystemNode,
    tree: &ScanTree,
    multi_link_counts: &std::collections::HashMap<fs_model::FileIdentity, u32>,
) -> CleanupCandidate {
    // M1 scanning intentionally has no ownership classification. Treat the absence of M4
    // evidence as Unknown rather than silently granting M3's low-risk ordinary-file route.
    let category = node.category.unwrap_or(FileCategory::Unknown);
    let (display_path, _) = display_path_for_response(&node.path);
    let (has_reparse_descendant, has_incomplete_descendant) =
        tree.descendant_safety_summary(node.id.0);
    let observed_hard_link_count = match node.file_id {
        Some(identity) if node.hard_link_count.is_some_and(|count| count > 1) => {
            multi_link_counts.get(&identity).copied().unwrap_or(1)
        }
        Some(_) => 1,
        None => 0,
    };
    CleanupCandidate {
        node_id: node.id.0.to_string(),
        raw_path: node.path.clone(),
        display_path,
        guard_path: None,
        expected_identity: node.file_id,
        // A path becomes executable only after `CleanupRegistry` opens it through the reviewed
        // Windows adapter and records its canonical final path. Scan events alone never grant a
        // mutation capability.
        expected_final_path: None,
        node_type: node.node_type,
        logical_bytes: node.logical_size,
        allocated_bytes: node.allocated_size,
        hard_link_count: node.hard_link_count,
        observed_hard_link_count,
        category,
        risk: if matches!(category, FileCategory::UserData | FileCategory::Unknown) {
            RiskLevel::High
        } else {
            RiskLevel::Low
        },
        scan_state: node.scan_state.clone(),
        recycle_bin_capability: RecycleBinCapability::Unknown,
        is_scan_root: node.parent_id.is_none(),
        has_reparse_descendant,
        has_incomplete_descendant,
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LocalVolumeDto {
    id: String,
    root_label: String,
    display_name: String,
    filesystem: Option<String>,
    total_bytes: Option<String>,
    available_bytes: Option<String>,
    is_ready: bool,
    supports_hard_links: bool,
    platform_error: Option<u32>,
}

impl From<LocalVolume> for LocalVolumeDto {
    fn from(volume: LocalVolume) -> Self {
        let root_label = volume
            .root
            .to_string_lossy()
            .trim_end_matches(['\\', '/'])
            .to_string();
        Self {
            id: volume.id,
            root_label,
            display_name: volume.display_name,
            filesystem: volume.filesystem,
            total_bytes: volume.total_bytes.map(|value| value.to_string()),
            available_bytes: volume.available_bytes.map(|value| value.to_string()),
            is_ready: volume.is_ready,
            supports_hard_links: volume.supports_hard_links,
            platform_error: volume.platform_error,
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ScanStartResponse {
    task_id: String,
    attempt_id: String,
    root_label: String,
    root_label_escaped: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CancelScanResponse {
    accepted: bool,
    already_terminal: bool,
    terminal: Option<ScanEventEnvelope>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ScanStatusResponse {
    active: bool,
    task_id: Option<String>,
    last_sequence: u32,
    terminal: Option<ScanEventEnvelope>,
    cleanup_pending: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CommandError {
    pub(crate) code: &'static str,
    pub(crate) message: &'static str,
    platform_code: Option<u32>,
}

impl CommandError {
    fn new(code: &'static str, message: &'static str) -> Self {
        Self {
            code,
            message,
            platform_code: None,
        }
    }

    fn internal() -> Self {
        Self::new(
            "internal-state",
            "扫描服务内部状态不可用。请重新启动 SlothSpace。",
        )
    }
}

#[tauri::command]
pub(crate) async fn list_scan_roots() -> Result<Vec<LocalVolumeDto>, CommandError> {
    tauri::async_runtime::spawn_blocking(list_local_volumes)
        .await
        .map_err(|_| CommandError::internal())?
        .map(|volumes| volumes.into_iter().map(LocalVolumeDto::from).collect())
        .map_err(|error| CommandError {
            code: "volume-catalog",
            message: "无法读取本地卷列表。仍可尝试选择普通文件夹。",
            platform_code: error.platform_code,
        })
}

#[tauri::command]
pub(crate) async fn pick_and_start_scan(
    app: AppHandle,
    registry: State<'_, ScanRegistry>,
    attempt_id: String,
) -> Result<Option<ScanStartResponse>, CommandError> {
    validate_attempt_id(&attempt_id)?;
    ensure_idle(&registry)?;
    let selection = app.dialog().file().blocking_pick_folder();
    let Some(selection) = selection else {
        return Ok(None);
    };
    let root = selection.into_path().map_err(|_| {
        CommandError::new("invalid-selection", "Windows 返回了无法表示的文件夹选择。")
    })?;
    start_scan(app, registry.inner(), root, attempt_id, None).map(Some)
}

#[tauri::command]
pub(crate) async fn start_volume_scan(
    app: AppHandle,
    registry: State<'_, ScanRegistry>,
    volume_id: String,
    attempt_id: String,
) -> Result<ScanStartResponse, CommandError> {
    validate_attempt_id(&attempt_id)?;
    validate_volume_id(&volume_id)?;
    ensure_idle(&registry)?;
    let volumes = tauri::async_runtime::spawn_blocking(list_local_volumes)
        .await
        .map_err(|_| CommandError::internal())?
        .map_err(|error| CommandError {
            code: "volume-catalog",
            message: "无法重新验证所选本地卷。",
            platform_code: error.platform_code,
        })?;
    let volume = volumes
        .into_iter()
        .find(|volume| volume.id == volume_id && volume.is_ready)
        .ok_or_else(|| {
            CommandError::new("invalid-volume", "所选卷已不可用或不再属于可扫描的本地卷。")
        })?;
    start_scan(app, registry.inner(), volume.root, attempt_id, None)
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct RescanRequest {
    task_id: String,
    attempt_id: String,
}

#[tauri::command]
pub(crate) async fn rescan_current_root(
    app: AppHandle,
    registry: State<'_, ScanRegistry>,
    request: RescanRequest,
) -> Result<ScanStartResponse, CommandError> {
    validate_task_id(&request.task_id)?;
    validate_attempt_id(&request.attempt_id)?;
    ensure_idle(&registry)?;
    let (root, identity, expected_path) =
        registry.rescan_target(&request.task_id).ok_or_else(|| {
            CommandError::new(
                "rescan-unavailable",
                "当前结果无法直接重扫，请重新选择扫描范围。",
            )
        })?;
    registry
        .rescan_preflight
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .map_err(|_| CommandError::new("rescan-busy", "重扫请求仍在核实，请稍后重试。"))?;
    let permit = RescanPermit(Arc::clone(&registry.rescan_preflight));
    let checked_root = root.clone();
    let (unchanged, _permit) = tauri::async_runtime::spawn_blocking(move || {
        let unchanged = rescan_root_is_unchanged(&checked_root, identity, &expected_path);
        (unchanged, permit)
    })
    .await
    .map_err(|_| CommandError::internal())?;
    if !unchanged {
        return Err(CommandError::new(
            "rescan-root-changed",
            "扫描根目录已变化或无法核实，请重新选择扫描范围。",
        ));
    }
    start_scan(
        app,
        registry.inner(),
        root,
        request.attempt_id,
        Some(&request.task_id),
    )
}

fn rescan_root_is_unchanged(
    root: &Path,
    identity: fs_model::FileIdentity,
    expected_path: &Path,
) -> bool {
    windows_integration::inspect_path(root).is_ok_and(|metadata| {
        metadata.file_identity == Some(identity)
            && metadata.reparse_tag.is_none()
            && metadata.final_path == expected_path
    })
}

#[tauri::command]
pub(crate) fn cancel_scan(
    registry: State<'_, ScanRegistry>,
    task_id: String,
    attempt_id: String,
) -> Result<CancelScanResponse, CommandError> {
    validate_task_id(&task_id)?;
    validate_attempt_id(&attempt_id)?;
    registry.cancel(&task_id, &attempt_id)
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct ScanScopeRequest {
    task_id: String,
    node_id: String,
    offset: u32,
    limit: u32,
    sort: ScanScopeSort,
    size_metric: ScanSizeMetric,
    type_filter: ScanTypeFilter,
    age_filter: ScanAgeFilter,
    now_ms: String,
    include_nested_preview: bool,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct ScanSearchRequest {
    task_id: String,
    query: String,
    type_filter: ScanTypeFilter,
    age_filter: ScanAgeFilter,
    now_ms: String,
    limit: u32,
}

fn parse_canonical_node_id(value: &str) -> Result<u64, CommandError> {
    if value.is_empty() || value.len() > 20 {
        return Err(CommandError::new("invalid-node-id", "扫描节点标识无效。"));
    }
    let parsed = value
        .parse::<u64>()
        .map_err(|_| CommandError::new("invalid-node-id", "扫描节点标识无效。"))?;
    if parsed == 0 || parsed.to_string() != value {
        return Err(CommandError::new("invalid-node-id", "扫描节点标识不规范。"));
    }
    Ok(parsed)
}

fn parse_canonical_u64(value: &str) -> Result<u64, CommandError> {
    if value.is_empty() || value.len() > 20 {
        return Err(CommandError::new("invalid-parameter", "时间戳参数无效。"));
    }
    let parsed = value
        .parse::<u64>()
        .map_err(|_| CommandError::new("invalid-parameter", "时间戳参数无效。"))?;
    if parsed.to_string() != value {
        return Err(CommandError::new("invalid-parameter", "时间戳参数不规范。"));
    }
    Ok(parsed)
}

/// 读取当前已完成/部分完成扫描索引中某个目录的分页视图与次级预览（纯内存只读，无磁盘 I/O）。
#[tauri::command]
pub(crate) async fn get_scan_scope(
    registry: State<'_, ScanRegistry>,
    request: ScanScopeRequest,
) -> Result<ScanScopeResponse, CommandError> {
    validate_task_id(&request.task_id)?;
    let node_id = parse_canonical_node_id(&request.node_id)?;
    if request.limit == 0 || request.limit > MAX_SCOPE_LIMIT {
        return Err(CommandError::new("invalid-limit", "分页大小超出允许范围。"));
    }
    let now_ms = parse_canonical_u64(&request.now_ms)?;
    let tree = registry.query_tree(&request.task_id)?;
    let task_id = request.task_id;
    let query = ScanScopeQuery {
        node_id,
        offset: request.offset,
        limit: request.limit,
        sort: request.sort,
        size_metric: request.size_metric,
        type_filter: request.type_filter,
        age_filter: request.age_filter,
        now_ms,
        include_nested_preview: request.include_nested_preview,
    };
    tauri::async_runtime::spawn_blocking(move || {
        query_scope_response(&tree, &task_id, &query)
            .ok_or_else(|| CommandError::new("unknown-scan-node", "所选目录不属于当前扫描结果。"))
    })
    .await
    .map_err(|_| CommandError::internal())?
}

/// 在当前已完成/部分完成扫描索引中执行有界、只读搜索（纯内存只读，无磁盘 I/O）。
#[tauri::command]
pub(crate) async fn search_scan_nodes(
    registry: State<'_, ScanRegistry>,
    request: ScanSearchRequest,
) -> Result<ScanSearchResponse, CommandError> {
    validate_task_id(&request.task_id)?;
    if request.limit == 0 || request.limit > MAX_SEARCH_LIMIT {
        return Err(CommandError::new(
            "invalid-limit",
            "搜索返回数量超出允许范围。",
        ));
    }
    if request.query.contains('\0') || request.query.chars().count() > MAX_SEARCH_QUERY_CHARS {
        return Err(CommandError::new(
            "invalid-query",
            "搜索关键词长度或格式无效。",
        ));
    }
    let now_ms = parse_canonical_u64(&request.now_ms)?;
    let tree = registry.query_tree(&request.task_id)?;
    let task_id = request.task_id;
    let query_text = request.query;
    let type_filter = request.type_filter;
    let age_filter = request.age_filter;
    let limit = request.limit;
    tauri::async_runtime::spawn_blocking(move || {
        search_response(
            &tree,
            &task_id,
            &ScanSearchQuery {
                query: &query_text,
                type_filter,
                age_filter,
                now_ms,
                limit,
            },
        )
    })
    .await
    .map_err(|_| CommandError::internal())
}

#[tauri::command]
pub(crate) fn get_scan_status(
    registry: State<'_, ScanRegistry>,
    attempt_id: String,
) -> Result<ScanStatusResponse, CommandError> {
    validate_attempt_id(&attempt_id)?;
    registry.status(&attempt_id)
}

fn ensure_idle(registry: &ScanRegistry) -> Result<(), CommandError> {
    let state = registry
        .inner
        .lock()
        .map_err(|_| CommandError::internal())?;
    if state
        .completed
        .as_ref()
        .is_some_and(|completed| completed.cleanup_pending)
    {
        Err(CommandError::new(
            "scan-cleanup-pending",
            "上一次扫描仍有无法中断的系统读取。请重新启动 SlothSpace 后再扫描。",
        ))
    } else if state.active.is_some() {
        Err(CommandError::new(
            "scan-busy",
            "已有扫描正在运行。请先等待完成或取消当前扫描。",
        ))
    } else {
        Ok(())
    }
}

fn validate_attempt_id(attempt_id: &str) -> Result<(), CommandError> {
    if !valid_correlation_token(attempt_id) {
        return Err(CommandError::new(
            "invalid-attempt",
            "扫描尝试标识无效，任务未开始。",
        ));
    }
    Ok(())
}

fn validate_task_id(task_id: &str) -> Result<(), CommandError> {
    if !valid_correlation_token(task_id) {
        return Err(CommandError::new(
            "invalid-task",
            "扫描任务标识无效，取消请求未执行。",
        ));
    }
    Ok(())
}

fn valid_correlation_token(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b':'))
}

fn validate_volume_id(volume_id: &str) -> Result<(), CommandError> {
    if volume_id.is_empty() || volume_id.len() > 1_024 || volume_id.contains('\0') {
        return Err(CommandError::new(
            "invalid-volume",
            "所选卷标识无效，扫描未开始。",
        ));
    }
    Ok(())
}

fn begin_scan_and_invalidate(
    registry: &ScanRegistry,
    attempt_id: &str,
    invalidate: impl FnOnce(),
) -> Result<ActiveScan, CommandError> {
    let active = registry.begin(attempt_id)?;
    invalidate();
    Ok(active)
}

fn start_scan(
    app: AppHandle,
    registry: &ScanRegistry,
    root: PathBuf,
    attempt_id: String,
    source_task: Option<&str>,
) -> Result<ScanStartResponse, CommandError> {
    let source = WindowsReadOnlyScanSource::default();
    let invalidate = || {
        // The previous completed scan has now been retired. Stop its optional
        // analysis and invalidate cached results before the new worker starts.
        #[cfg(feature = "experimental-app-map")]
        app.state::<crate::application_catalog_service::AppMapRegistry>()
            .cancel(None);
    };
    let active = if let Some(task_id) = source_task {
        let active = registry.begin_rescan(task_id, &attempt_id)?;
        invalidate();
        active
    } else {
        begin_scan_and_invalidate(registry, &attempt_id, invalidate)?
    };
    let displayed = display_path_for_response(&root);
    let response = ScanStartResponse {
        task_id: active.task_id.clone(),
        attempt_id: attempt_id.clone(),
        root_label: displayed.0,
        root_label_escaped: displayed.1,
    };
    let task_id = active.task_id.clone();
    let cancellation = active.cancellation.clone();
    let task_app = app.clone();
    let registry_app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let outcome = catch_unwind(AssertUnwindSafe(|| {
            run_scan_task(task_app, &task_id, &attempt_id, root, cancellation, source)
        }));
        let cleanup_pending = match outcome {
            Ok(lingering_workers) => lingering_workers > 0,
            Err(_) => true,
        };
        let semantic_task_id = registry_app
            .state::<ScanRegistry>()
            .finish(&task_id, cleanup_pending);
        if let Some(semantic_task_id) = semantic_task_id {
            let semantic_app = registry_app.clone();
            tauri::async_runtime::spawn_blocking(move || {
                let registry = semantic_app.state::<ScanRegistry>();
                let Some(input) = registry.semantic_input(&semantic_task_id) else {
                    return;
                };
                let semantic_outcome = analyze_completed_scan(input);
                let _ = registry.record_semantic_outcome(semantic_outcome);
            });
        }
    });
    Ok(response)
}

fn semantic_unavailable_reason(terminal: Option<&ScanEventEnvelope>) -> SemanticUnavailableReason {
    match terminal {
        Some(terminal) if terminal.is_completed() => SemanticUnavailableReason::NotStarted,
        Some(terminal) if terminal.is_partial() => SemanticUnavailableReason::ScanPartial,
        Some(terminal) if terminal.is_cancelled() => SemanticUnavailableReason::ScanCancelled,
        Some(_) | None => SemanticUnavailableReason::ScanFailed,
    }
}

fn run_scan_task(
    app: AppHandle,
    task_id: &str,
    attempt_id: &str,
    root: PathBuf,
    cancellation: CancellationToken,
    source: WindowsReadOnlyScanSource,
) -> u64 {
    let anchor_app = app.clone();
    let publisher = TauriPublisher {
        app,
        cancellation: cancellation.clone(),
        task_id: task_id.to_string(),
    };
    // 桌面真实扫描统一使用 Rust 侧紧凑索引模式：扫描期仅推送有界预览节点与低频进度，
    // 终态后由前端按需分页查询视图与执行搜索，彻底杜绝百万节点 IPC 拥塞与 WebView2 内存膨胀。
    let mut batcher = ScanEventBatcher::new_indexed(task_id, attempt_id, publisher);
    let engine = ScanEngine::new(source, ScanLimits::default());
    let mut emit = |event| batcher.accept(event);
    let summary = engine.scan(&ScanRequest::safe_default(root), &cancellation, &mut emit);
    if summary.status == scan_core::ScanTerminalStatus::Completed && summary.lingering_workers == 0
    {
        if let Some(anchor) = engine.source().capture_root_anchor() {
            anchor_app
                .state::<ScanRegistry>()
                .record_root_anchor(task_id, anchor);
        }
    }
    summary.lingering_workers
}

trait EventPublisher {
    fn publish(&mut self, envelope: ScanEventEnvelope) -> Result<(), ()>;

    /// Retain the Rust-only authority needed to turn a later node ID into a cleanup candidate.
    fn record_candidate(&mut self, _node: &FileSystemNode) -> Result<(), ()> {
        Ok(())
    }

    /// 索引模式下在终态发布前一次性安装已校验的紧凑扫描树。
    fn install_tree(&mut self, _tree: Arc<ScanTree>) -> Result<(), ()> {
        Ok(())
    }

    /// 当扫描树构建出现结构违例时主动触发取消，避免后台继续无意义遍历。
    fn cancel_scan(&mut self) {}
}

struct TauriPublisher {
    app: AppHandle,
    cancellation: CancellationToken,
    task_id: String,
}

impl EventPublisher for TauriPublisher {
    fn publish(&mut self, envelope: ScanEventEnvelope) -> Result<(), ()> {
        let registry = self.app.state::<ScanRegistry>();
        if registry.record(&envelope).is_err() {
            let _ = registry.fail_active(
                envelope.task_id(),
                envelope.attempt_id(),
                INTERNAL_SCAN_FAILURE,
            );
            self.cancellation.cancel();
            return Err(());
        }
        if self
            .app
            .emit_to("main", SCAN_EVENT_NAME, envelope.clone())
            .is_err()
        {
            // Replace the undelivered sequence with a failed terminal at the same sequence.
            // Status polling can then recover continuously without pretending a missing batch
            // was delivered or complete.
            let _ = registry.replace_failed_delivery(&envelope);
            self.cancellation.cancel();
            return Err(());
        }
        Ok(())
    }

    fn record_candidate(&mut self, node: &FileSystemNode) -> Result<(), ()> {
        let registry = self.app.state::<ScanRegistry>();
        if registry.record_candidate(&self.task_id, node).is_err() {
            self.cancellation.cancel();
            return Err(());
        }
        Ok(())
    }

    fn install_tree(&mut self, tree: Arc<ScanTree>) -> Result<(), ()> {
        let registry = self.app.state::<ScanRegistry>();
        if registry.install_tree(&self.task_id, tree).is_err() {
            self.cancellation.cancel();
            return Err(());
        }
        Ok(())
    }

    fn cancel_scan(&mut self) {
        self.cancellation.cancel();
    }
}

struct ScanEventBatcher<P> {
    task_id: String,
    attempt_id: String,
    sequence: u32,
    publisher: P,
    indexed_mode: bool,
    tree_builder: Option<ScanTreeBuilder>,
    preview_nodes_emitted: usize,
    issues_emitted: usize,
    nodes: Vec<ScanNodeDto>,
    node_estimated_json_bytes: usize,
    issues: Vec<ScanIssueDto>,
    issue_estimated_json_bytes: usize,
    issue_count: u64,
    latest_raw_path: Option<PathBuf>,
    current_display_path: Option<(String, bool)>,
    started_at: Instant,
    last_flush: Instant,
    last_progress: Option<(ScanPhase, Instant)>,
    sent_first_node: bool,
    failed: bool,
}

impl<P: EventPublisher> ScanEventBatcher<P> {
    #[cfg(test)]
    fn new(task_id: &str, attempt_id: &str, publisher: P) -> Self {
        Self::with_mode(task_id, attempt_id, publisher, false)
    }

    fn new_indexed(task_id: &str, attempt_id: &str, publisher: P) -> Self {
        Self::with_mode(task_id, attempt_id, publisher, true)
    }

    fn with_mode(task_id: &str, attempt_id: &str, publisher: P, indexed_mode: bool) -> Self {
        let now = Instant::now();
        Self {
            task_id: task_id.to_string(),
            attempt_id: attempt_id.to_string(),
            sequence: 0,
            publisher,
            indexed_mode,
            tree_builder: indexed_mode.then(ScanTreeBuilder::default),
            preview_nodes_emitted: 0,
            issues_emitted: 0,
            nodes: Vec::with_capacity(NODE_BATCH_SIZE),
            node_estimated_json_bytes: 0,
            issues: Vec::with_capacity(ISSUE_BATCH_SIZE),
            issue_estimated_json_bytes: 0,
            issue_count: 0,
            latest_raw_path: None,
            current_display_path: None,
            started_at: now,
            last_flush: now,
            last_progress: None,
            sent_first_node: false,
            failed: false,
        }
    }

    fn accept(&mut self, event: ScanEvent) {
        if self.failed {
            return;
        }
        match event {
            ScanEvent::Progress(progress) => {
                self.accept_progress(progress, Instant::now());
            }
            ScanEvent::Node(node) => {
                if self.indexed_mode {
                    self.accept_indexed_node(node);
                } else {
                    self.accept_streamed_node(node);
                }
            }
            ScanEvent::Issue(issue) => {
                self.issue_count = self.issue_count.saturating_add(1);
                if self.indexed_mode && self.issues_emitted >= MAX_STREAMED_ISSUE_SAMPLES {
                    return;
                }
                self.flush_nodes();
                let issue = ScanIssueDto::from(issue);
                let estimated_bytes = issue.estimated_json_bytes();
                if !self.issues.is_empty()
                    && self
                        .issue_estimated_json_bytes
                        .saturating_add(estimated_bytes)
                        > MAX_BATCH_ESTIMATED_JSON_BYTES
                {
                    self.flush_issues();
                }
                self.issue_estimated_json_bytes = self
                    .issue_estimated_json_bytes
                    .saturating_add(estimated_bytes);
                self.issues.push(issue);
                self.issues_emitted = self.issues_emitted.saturating_add(1);
                if self.issues.len() >= ISSUE_BATCH_SIZE
                    || self.last_flush.elapsed() >= MAX_BATCH_LATENCY
                    || (self.indexed_mode && self.issues_emitted >= MAX_STREAMED_ISSUE_SAMPLES)
                {
                    self.flush_issues();
                }
            }
            ScanEvent::Terminal(summary) => {
                self.flush_pending();
                let elapsed_ms =
                    u32::try_from(self.started_at.elapsed().as_millis()).unwrap_or(u32::MAX);
                if self.indexed_mode {
                    self.finish_indexed_terminal(summary, elapsed_ms);
                } else {
                    self.send(ScanEventDto::terminal(&summary, elapsed_ms));
                }
                self.failed = true;
            }
        }
    }

    fn accept_indexed_node(&mut self, node: FileSystemNode) {
        let Some(builder) = self.tree_builder.as_mut() else {
            self.publisher.cancel_scan();
            self.failed = true;
            return;
        };
        if builder.insert(&node).is_err() {
            self.tree_builder = None;
            self.publisher.cancel_scan();
            self.send(ScanEventDto::failed(INTERNAL_SCAN_FAILURE, 0));
            self.failed = true;
            return;
        }
        let emit_for_preview = node.node_type != NodeType::Directory
            && self.preview_nodes_emitted < MAX_STREAMED_PREVIEW_NODES;
        if emit_for_preview {
            self.flush_issues();
            let dto = ScanNodeDto::from(node);
            let estimated_bytes = dto.estimated_json_bytes();
            if !self.nodes.is_empty()
                && self
                    .node_estimated_json_bytes
                    .saturating_add(estimated_bytes)
                    > MAX_BATCH_ESTIMATED_JSON_BYTES
            {
                self.flush_nodes();
            }
            self.node_estimated_json_bytes = self
                .node_estimated_json_bytes
                .saturating_add(estimated_bytes);
            let (path, escaped) = dto.progress_path();
            self.current_display_path = Some((path.to_string(), escaped));
            self.latest_raw_path = None;
            self.nodes.push(dto);
            self.preview_nodes_emitted = self.preview_nodes_emitted.saturating_add(1);
            if !self.sent_first_node
                || self.nodes.len() >= NODE_BATCH_SIZE
                || self.preview_nodes_emitted >= MAX_STREAMED_PREVIEW_NODES
                || self.last_flush.elapsed() >= MAX_BATCH_LATENCY
            {
                self.flush_nodes();
                self.sent_first_node = true;
            }
        } else {
            // 仅保留最新原始路径；按 100 ms 进度节拍惰性转换 UTF-16，避免百万节点逐个编码字符串。
            self.latest_raw_path = Some(node.path);
        }
    }

    fn accept_streamed_node(&mut self, node: FileSystemNode) {
        if self.publisher.record_candidate(&node).is_err() {
            self.failed = true;
            return;
        }
        self.flush_issues();
        let node = ScanNodeDto::from(node);
        let estimated_bytes = node.estimated_json_bytes();
        if !self.nodes.is_empty()
            && self
                .node_estimated_json_bytes
                .saturating_add(estimated_bytes)
                > MAX_BATCH_ESTIMATED_JSON_BYTES
        {
            self.flush_nodes();
        }
        self.node_estimated_json_bytes = self
            .node_estimated_json_bytes
            .saturating_add(estimated_bytes);
        let (path, escaped) = node.progress_path();
        self.current_display_path = Some((path.to_string(), escaped));
        self.nodes.push(node);
        if !self.sent_first_node
            || self.nodes.len() >= NODE_BATCH_SIZE
            || self.last_flush.elapsed() >= MAX_BATCH_LATENCY
        {
            self.flush_nodes();
            self.sent_first_node = true;
        }
    }

    fn finish_indexed_terminal(
        &mut self,
        summary: scan_core::ScanTerminalSummary,
        elapsed_ms: u32,
    ) {
        if matches!(
            summary.status,
            ScanTerminalStatus::Completed | ScanTerminalStatus::Partial
        ) {
            let builder = self.tree_builder.take().unwrap_or_default();
            match builder.build(summary.root_id.map(|id| id.0), true) {
                Ok(tree) => {
                    if self.publisher.install_tree(Arc::new(tree)).is_err() {
                        self.send(ScanEventDto::failed(
                            INTERNAL_SCAN_FAILURE,
                            summary.lingering_workers,
                        ));
                        return;
                    }
                    self.send(ScanEventDto::terminal_with_mode(
                        &summary,
                        elapsed_ms,
                        ScanTreeModeDto::Indexed,
                    ));
                }
                Err(reason) => {
                    self.publisher.cancel_scan();
                    self.send(ScanEventDto::failed(reason, summary.lingering_workers));
                }
            }
        } else {
            self.tree_builder = None;
            self.send(ScanEventDto::terminal_with_mode(
                &summary,
                elapsed_ms,
                ScanTreeModeDto::Streamed,
            ));
        }
    }

    fn accept_progress(&mut self, progress: ScanProgress, now: Instant) {
        // Directory/chunk completion can arrive far faster than the renderer can use it.
        // Keep all nodes/issues, but do not fragment their batches for redundant counters.
        // Phase changes bypass the interval, and Terminal always flushes final counters.
        if self.last_progress.is_some_and(|(phase, last)| {
            phase == progress.phase
                && now.saturating_duration_since(last) < PROGRESS_UPDATE_INTERVAL
        }) {
            return;
        }
        self.flush_pending();
        if let Some(raw_path) = self.latest_raw_path.take() {
            self.current_display_path = Some(display_path_for_response(&raw_path));
        }
        if let Some(event) = ScanEventDto::progress(
            &progress,
            self.issue_count,
            self.current_display_path
                .as_ref()
                .map(|(path, escaped)| (path.as_str(), *escaped)),
        ) {
            self.send(event);
            if !self.failed {
                self.last_progress = Some((progress.phase, now));
            }
        }
    }

    fn flush_pending(&mut self) {
        self.flush_nodes();
        self.flush_issues();
    }

    fn flush_nodes(&mut self) {
        if self.nodes.is_empty() || self.failed {
            return;
        }
        let nodes = std::mem::replace(&mut self.nodes, Vec::with_capacity(NODE_BATCH_SIZE));
        self.node_estimated_json_bytes = 0;
        self.send(ScanEventDto::NodeBatch { nodes });
    }

    fn flush_issues(&mut self) {
        if self.issues.is_empty() || self.failed {
            return;
        }
        let issues = std::mem::replace(&mut self.issues, Vec::with_capacity(ISSUE_BATCH_SIZE));
        self.issue_estimated_json_bytes = 0;
        self.send(ScanEventDto::IssueBatch { issues });
    }

    fn send(&mut self, event: ScanEventDto) {
        let Some(sequence) = self.sequence.checked_add(1) else {
            self.failed = true;
            return;
        };
        self.sequence = sequence;
        if self
            .publisher
            .publish(ScanEventEnvelope::new(
                &self.task_id,
                &self.attempt_id,
                sequence,
                event,
            ))
            .is_err()
        {
            self.failed = true;
            return;
        }
        self.last_flush = Instant::now();
    }
}

fn display_path_for_response(path: &std::path::Path) -> (String, bool) {
    use std::os::windows::ffi::OsStrExt;

    let mut text = String::new();
    let mut escaped = false;
    for decoded in char::decode_utf16(path.as_os_str().encode_wide()) {
        match decoded {
            Ok(character) => text.push(character),
            Err(error) => {
                escaped = true;
                text.push_str(&format!(r"\u{{{:04X}}}", error.unpaired_surrogate()));
            }
        }
    }
    (text, escaped)
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};
    #[cfg(feature = "experimental-semantic-debug")]
    use std::thread;
    #[cfg(feature = "experimental-semantic-debug")]
    use std::time::{Duration, Instant};

    use fs_model::{FileCategory, FileSystemNode, NodeId, NodeType, ScanState};
    use ownership_engine::{ActionBoundary, DataType, SubjectKind};
    use rule_engine::RiskLevel;
    use scan_core::{ScanEvent, ScanRuntimeMetrics, ScanTerminalStatus, ScanTerminalSummary};

    use super::{
        validate_attempt_id, validate_task_id, validate_volume_id, EventPublisher,
        ScanEventBatcher, ScanEventDto, ScanEventEnvelope, ScanRegistry,
    };
    use crate::semantic_sidecar::{
        analyze_completed_scan, SemanticAnalysisFailureKind, SemanticAnalysisInput,
        SemanticAnalysisOutcome, SemanticUnavailableReason,
    };
    #[cfg(feature = "experimental-semantic-debug")]
    use crate::{
        semantic_debug::read_experimental_semantic_v1,
        semantic_dto::{GeneratedAtRfc3339V1, SemanticDtoGenerationContextV1},
    };

    fn terminal_summary(lingering_workers: u64) -> ScanTerminalSummary {
        ScanTerminalSummary {
            status: ScanTerminalStatus::Completed,
            root_id: Some(NodeId(1)),
            entries_seen: 1,
            files_seen: 0,
            directories_seen: 1,
            logical_bytes_seen: 0,
            allocated_size: Some(0),
            nodes_emitted: 1,
            issue_count: 0,
            lingering_workers,
            runtime: ScanRuntimeMetrics::default(),
        }
    }

    #[derive(Clone, Default)]
    struct RecordingPublisher(Arc<Mutex<Vec<ScanEventEnvelope>>>);

    impl EventPublisher for RecordingPublisher {
        fn publish(&mut self, envelope: ScanEventEnvelope) -> Result<(), ()> {
            self.0.lock().expect("recording publisher").push(envelope);
            Ok(())
        }
    }

    fn directory_node(id: u64, name: impl Into<std::ffi::OsString>) -> FileSystemNode {
        let name = name.into();
        FileSystemNode {
            id: NodeId(id),
            parent_id: None,
            path: std::path::PathBuf::from("C:\\fixture").join(&name),
            name,
            node_type: NodeType::Directory,
            logical_size: 0,
            allocated_size: Some(0),
            storage_flags: None,
            file_count: 0,
            directory_count: 0,
            modified_at: None,
            created_at: None,
            file_id: None,
            hard_link_count: None,
            reparse_tag: None,
            extension: None,
            category: None,
            scan_state: ScanState::Complete,
        }
    }

    fn semantic_tree(root_name: &str, children: &[(&str, NodeType)]) -> Vec<FileSystemNode> {
        let root_path = std::path::PathBuf::from(r"C:\semantic-fixture").join(root_name);
        let mut nodes = vec![FileSystemNode {
            id: NodeId(1),
            parent_id: None,
            path: root_path.clone(),
            name: root_name.into(),
            node_type: NodeType::Directory,
            logical_size: 0,
            allocated_size: Some(0),
            storage_flags: None,
            file_count: 0,
            directory_count: 0,
            modified_at: None,
            created_at: None,
            file_id: None,
            hard_link_count: None,
            reparse_tag: None,
            extension: None,
            category: None,
            scan_state: ScanState::Complete,
        }];
        for (offset, (name, node_type)) in children.iter().enumerate() {
            nodes.push(FileSystemNode {
                id: NodeId(u64::try_from(offset).expect("fixture offset") + 2),
                parent_id: Some(NodeId(1)),
                path: root_path.join(name),
                name: (*name).into(),
                node_type: *node_type,
                logical_size: 0,
                allocated_size: Some(0),
                storage_flags: None,
                file_count: u64::from(*node_type == NodeType::File),
                directory_count: u64::from(*node_type == NodeType::Directory),
                modified_at: None,
                created_at: None,
                file_id: None,
                hard_link_count: None,
                reparse_tag: (*node_type == NodeType::ReparsePoint).then_some(0),
                extension: None,
                category: None,
                scan_state: ScanState::Complete,
            });
        }
        nodes
    }

    fn terminal_summary_with(
        status: ScanTerminalStatus,
        root_id: Option<NodeId>,
        issue_count: u64,
    ) -> ScanTerminalSummary {
        ScanTerminalSummary {
            status,
            root_id,
            entries_seen: 0,
            files_seen: 0,
            directories_seen: 0,
            logical_bytes_seen: 0,
            allocated_size: Some(0),
            nodes_emitted: 0,
            issue_count,
            lingering_workers: 0,
            runtime: ScanRuntimeMetrics::default(),
        }
    }

    fn finish_fixture_scan(
        registry: &ScanRegistry,
        attempt_id: &str,
        nodes: &[FileSystemNode],
        status: ScanTerminalStatus,
    ) -> (String, Option<SemanticAnalysisInput>) {
        let active = registry.begin(attempt_id).expect("begin fixture scan");
        for node in nodes {
            registry
                .record_candidate(&active.task_id, node)
                .expect("retain fixture node");
        }
        let terminal = ScanEventEnvelope::new(
            &active.task_id,
            &active.attempt_id,
            1,
            ScanEventDto::terminal(&terminal_summary_with(status, Some(NodeId(1)), 2), 1),
        );
        registry.record(&terminal).expect("record fixture terminal");
        let semantic_input = registry
            .finish(&active.task_id, false)
            .and_then(|task_id| registry.semantic_input(&task_id));
        (active.task_id, semantic_input)
    }

    #[cfg(windows)]
    #[test]
    fn captured_root_anchor_is_current_completed_scan_only() {
        use scan_core::{CancellationToken, ScanEngine, ScanLimits, ScanRequest, Scanner};
        use windows_integration::WindowsReadOnlyScanSource;

        let temp = std::env::temp_dir();
        let root = temp.join(format!(
            "slothspace-anchor-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&root).unwrap();
        let marker = root.join(".owner");
        std::fs::write(&marker, b"slothspace-anchor-fixture").unwrap();
        let source = WindowsReadOnlyScanSource::default();
        assert!(source.capture_root_anchor().is_none());
        let engine = ScanEngine::new(source, ScanLimits::default());
        let mut nodes = Vec::new();
        let terminal = engine.scan(
            &ScanRequest::safe_default(&root),
            &CancellationToken::default(),
            &mut |event| {
                if let ScanEvent::Node(node) = event {
                    nodes.push(node);
                }
            },
        );
        assert_eq!(terminal.status, ScanTerminalStatus::Completed);
        let anchor = engine.source().capture_root_anchor().unwrap();
        let registry = ScanRegistry::default();
        let active = registry.begin("owned-anchor").unwrap();
        for node in &nodes {
            registry.record_candidate(&active.task_id, node).unwrap();
        }
        registry.record_root_anchor(&active.task_id, anchor.clone());
        assert!(registry
            .inner
            .lock()
            .unwrap()
            .active
            .as_ref()
            .unwrap()
            .root_anchor
            .is_none());
        let event = ScanEventEnvelope::new(
            &active.task_id,
            &active.attempt_id,
            1,
            ScanEventDto::terminal(&terminal, 1),
        );
        registry.record(&event).unwrap();
        registry.record_root_anchor("scan-incorrect", anchor.clone());
        assert!(registry
            .inner
            .lock()
            .unwrap()
            .active
            .as_ref()
            .unwrap()
            .root_anchor
            .is_none());
        registry.record_root_anchor(&active.task_id, anchor.clone());
        registry.finish(&active.task_id, false);
        let (rescan_path, rescan_identity, rescan_final) =
            registry.rescan_target(&active.task_id).unwrap();
        assert!(super::rescan_root_is_unchanged(
            &rescan_path,
            rescan_identity,
            &rescan_final
        ));
        let mut different_identity = rescan_identity;
        different_identity.volume_serial ^= 1;
        assert!(!super::rescan_root_is_unchanged(
            &rescan_path,
            different_identity,
            &rescan_final
        ));
        assert!(!super::rescan_root_is_unchanged(
            &rescan_path,
            rescan_identity,
            &rescan_final.join("wrong")
        ));
        assert!(registry.begin_rescan("scan-wrong", "new-attempt").is_err());
        assert!(registry
            .begin_rescan(&active.task_id, &active.attempt_id)
            .is_err());
        assert!(registry.reveal_target(&active.task_id, 1).is_some());
        let file_id = nodes
            .iter()
            .find(|node| node.node_type == NodeType::File)
            .unwrap()
            .id
            .0;
        let (path, identity, expected) = registry.reveal_target(&active.task_id, file_id).unwrap();
        let metadata = windows_integration::inspect_path(&path).unwrap();
        assert_eq!(metadata.file_identity, Some(identity));
        assert_eq!(metadata.final_path, expected);
        {
            let mut state = registry.inner.lock().unwrap();
            let tree = state.completed.as_mut().unwrap().tree.as_mut().unwrap();
            Arc::make_mut(tree).set_node_type_for_test(file_id, NodeType::ReparsePoint);
        }
        assert!(registry.reveal_target(&active.task_id, file_id).is_none());
        assert!(registry.reveal_target("scan-wrong", 1).is_none());
        assert!(registry.reveal_target(&active.task_id, u64::MAX).is_none());
        {
            let mut state = registry.inner.lock().unwrap();
            state.completed.as_mut().unwrap().cleanup_pending = true;
        }
        assert!(registry.reveal_target(&active.task_id, 1).is_none());
        registry
            .inner
            .lock()
            .unwrap()
            .completed
            .as_mut()
            .unwrap()
            .cleanup_pending = false;
        #[cfg(feature = "experimental-app-map")]
        {
            let (snapshot, retained) = registry.app_map_nodes_and_root(&active.task_id).unwrap();
            assert!(snapshot.iter().any(|node| retained.matches_root(node)));
        }
        let next = registry.begin_rescan(&active.task_id, "new-scan").unwrap();
        assert_ne!(next.task_id, active.task_id);
        assert!(registry
            .begin_rescan(&active.task_id, "concurrent-rescan")
            .is_err());
        assert!(registry.rescan_target(&active.task_id).is_none());
        assert!(registry.reveal_target(&active.task_id, 1).is_none());
        #[cfg(feature = "experimental-app-map")]
        assert!(registry.app_map_nodes_and_root(&active.task_id).is_none());
        registry.record_root_anchor(&active.task_id, anchor);
        assert!(registry
            .inner
            .lock()
            .unwrap()
            .active
            .as_ref()
            .unwrap()
            .root_anchor
            .is_none());
        drop(engine);
        assert_eq!(
            root.canonicalize().unwrap().parent(),
            Some(temp.canonicalize().unwrap().as_path())
        );
        assert_eq!(
            std::fs::read(&marker).unwrap(),
            b"slothspace-anchor-fixture"
        );
        assert!(std::fs::symlink_metadata(&root).unwrap().is_dir());
        std::fs::remove_file(marker).unwrap();
        std::fs::remove_dir(root).unwrap();
    }

    #[test]
    fn rescan_request_cannot_supply_a_path() {
        assert!(serde_json::from_str::<super::RescanRequest>(
            r#"{"taskId":"scan-1","attemptId":"attempt-new","path":"unused"}"#
        )
        .is_err());
        assert!(serde_json::from_str::<super::RescanRequest>(
            r#"{"taskId":"scan-1","attemptId":"attempt-new"}"#
        )
        .is_ok());
    }

    #[cfg(feature = "experimental-app-map")]
    #[test]
    fn scan_retirement_cannot_interleave_with_bound_catalog_commit() {
        let registry = ScanRegistry::default();
        let nodes = semantic_tree("ordinary", &[("unclassified", NodeType::Directory)]);
        let (old_task, _) =
            finish_fixture_scan(&registry, "old", &nodes, ScanTerminalStatus::Completed);
        let (started_tx, started_rx) = std::sync::mpsc::channel();
        let (finished_tx, finished_rx) = std::sync::mpsc::channel();
        std::thread::scope(|scope| {
            registry
                .with_current_app_map_task(&old_task, || {
                    scope.spawn(|| {
                        started_tx.send(()).unwrap();
                        let next = registry.begin("new");
                        finished_tx.send(next.is_ok()).unwrap();
                    });
                    started_rx.recv().unwrap();
                    assert!(matches!(
                        finished_rx.try_recv(),
                        Err(std::sync::mpsc::TryRecvError::Empty)
                    ));
                })
                .expect("old scan was current");
            assert!(finished_rx
                .recv_timeout(std::time::Duration::from_secs(5))
                .unwrap());
        });
        assert!(registry
            .with_current_app_map_task(&old_task, || panic!("stale operation ran"))
            .is_none());
    }

    #[cfg(feature = "experimental-app-map")]
    #[test]
    fn accepted_scan_invalidates_previous_analysis_but_rejected_start_does_not() {
        let registry = ScanRegistry::default();
        let nodes = semantic_tree("ordinary", &[("unclassified", NodeType::Directory)]);
        let (old_task, _) =
            finish_fixture_scan(&registry, "old", &nodes, ScanTerminalStatus::Completed);
        let calls = std::cell::Cell::new(0);
        super::begin_scan_and_invalidate(&registry, "new", || {
            assert!(!registry.app_map_task_is_current(&old_task));
            calls.set(calls.get() + 1);
        })
        .unwrap();
        assert_eq!(calls.get(), 1);
        assert!(
            super::begin_scan_and_invalidate(&registry, "busy", || calls.set(calls.get() + 1))
                .is_err()
        );
        assert_eq!(calls.get(), 1);
    }

    #[cfg(feature = "experimental-app-map")]
    #[test]
    fn application_nodes_require_the_exact_complete_scan_and_do_not_change_cleanup_candidates() {
        let registry = ScanRegistry::default();
        let nodes = semantic_tree("ordinary", &[("unclassified", NodeType::Directory)]);
        for status in [
            ScanTerminalStatus::Partial,
            ScanTerminalStatus::Cancelled,
            ScanTerminalStatus::Failed,
        ] {
            let (task, _) = finish_fixture_scan(&registry, "app-map-negative", &nodes, status);
            assert!(registry.app_map_nodes(&task).is_none());
            assert!(!registry.app_map_task_is_current(&task));
        }
        let (task, _) = finish_fixture_scan(
            &registry,
            "app-map-complete",
            &nodes,
            ScanTerminalStatus::Completed,
        );
        let before = cleanup_candidate_node_ids(&registry, &task, &nodes);
        assert_eq!(registry.app_map_nodes(&task).unwrap().len(), nodes.len());
        // A complete synthetic scan without a handle-derived anchor cannot feed the real catalog.
        assert!(registry.app_map_nodes_and_root(&task).is_none());
        assert_eq!(before, cleanup_candidate_node_ids(&registry, &task, &nodes));
        registry.begin("app-map-next-scan").unwrap();
        assert!(registry.app_map_nodes(&task).is_none());
        assert!(!registry.app_map_task_is_current(&task));
    }

    #[cfg(feature = "experimental-semantic-debug")]
    fn debug_context() -> SemanticDtoGenerationContextV1 {
        SemanticDtoGenerationContextV1::new(
            GeneratedAtRfc3339V1::parse("2026-07-29T00:00:00Z")
                .expect("fixed diagnostic timestamp"),
        )
    }

    #[cfg(feature = "experimental-semantic-debug")]
    fn assert_no_operation_fields(value: &serde_json::Value) {
        let forbidden = [
            "cleanup_plan_id",
            "cleanup_draft_id",
            "node_selection",
            "can_delete",
            "safe_to_clean",
            "recommended_action",
            "execute",
            "confirm",
            "uninstall",
            "reclaimable_bytes",
        ];
        match value {
            serde_json::Value::Object(object) => {
                for (key, nested) in object {
                    assert!(
                        !forbidden.contains(&key.as_str()),
                        "diagnostic payload must not expose operation field {key}"
                    );
                    assert_no_operation_fields(nested);
                }
            }
            serde_json::Value::Array(values) => {
                for nested in values {
                    assert_no_operation_fields(nested);
                }
            }
            _ => {}
        }
    }

    fn cleanup_candidate_node_ids(
        registry: &ScanRegistry,
        task_id: &str,
        nodes: &[FileSystemNode],
    ) -> Vec<String> {
        let node_ids = nodes
            .iter()
            .map(|node| node.id.0.to_string())
            .collect::<Vec<_>>();
        registry
            .cleanup_candidates(task_id, &node_ids)
            .expect("M3 cleanup candidates remain available")
            .into_iter()
            .map(|candidate| candidate.node_id)
            .collect()
    }

    #[test]
    fn batcher_preserves_sequence_and_terminal_is_last() {
        let publisher = RecordingPublisher::default();
        let recorded = publisher.0.clone();
        let mut batcher = ScanEventBatcher::new("scan-test", "attempt-test", publisher);
        batcher.accept(ScanEvent::Node(directory_node(1, "fixture")));
        batcher.accept(ScanEvent::Terminal(terminal_summary(0)));
        batcher.accept(ScanEvent::Node(directory_node(2, "must-not-be-sent")));

        let events = recorded.lock().expect("recorded events");
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].sequence, 1);
        assert_eq!(events[1].sequence, 2);
        assert_eq!(events[1].attempt_id(), "attempt-test");
        assert!(events[1].is_terminal());
    }

    #[test]
    fn unclassified_scan_nodes_are_high_risk_cleanup_candidates() {
        let node = directory_node(1, "unclassified");
        let mut builder = crate::scan_tree::ScanTreeBuilder::default();
        builder.insert(&node).expect("insert fixture node");
        let tree = builder.build(Some(1), true).expect("build fixture tree");
        let candidate = super::candidate_from_node(&node, &tree, &std::collections::HashMap::new());

        assert_eq!(candidate.category, FileCategory::Unknown);
        assert_eq!(candidate.risk, RiskLevel::High);
    }

    #[test]
    fn completed_scan_retains_an_exact_cleanup_range_baseline() {
        let registry = ScanRegistry::default();
        let active = registry.begin("attempt-range").expect("begin scan");
        let mut root = directory_node(1, "fixture");
        root.path = std::path::PathBuf::from(r"C:\fixture");
        root.logical_size = 8_192;
        root.allocated_size = Some(12_288);
        registry
            .record_candidate(&active.task_id, &root)
            .expect("record range");
        let terminal = ScanEventEnvelope::new(
            &active.task_id,
            &active.attempt_id,
            1,
            ScanEventDto::terminal(&terminal_summary(0), 1),
        );
        registry.record(&terminal).expect("record terminal");
        registry.finish(&active.task_id, false);

        let observed = registry
            .cleanup_range_observation(&active.task_id, &root.path)
            .expect("recover exact source aggregate");
        assert_eq!(observed.logical_bytes, 8_192);
        assert_eq!(observed.allocated_bytes, Some(12_288));
        assert!(registry
            .cleanup_range_observation(&active.task_id, std::path::Path::new(r"C:\other"))
            .is_err());
    }

    #[test]
    fn incomplete_source_range_never_becomes_a_before_after_baseline() {
        let registry = ScanRegistry::default();
        let active = registry
            .begin("attempt-incomplete-range")
            .expect("begin scan");
        let mut root = directory_node(1, "fixture");
        root.path = std::path::PathBuf::from(r"C:\fixture");
        root.logical_size = 8_192;
        root.allocated_size = Some(12_288);
        root.scan_state = ScanState::DescendantIncomplete;
        registry
            .record_candidate(&active.task_id, &root)
            .expect("record incomplete range");
        let terminal = ScanEventEnvelope::new(
            &active.task_id,
            &active.attempt_id,
            1,
            ScanEventDto::terminal(&terminal_summary(1), 1),
        );
        registry.record(&terminal).expect("record terminal");
        registry.finish(&active.task_id, false);

        assert!(registry
            .cleanup_range_observation(&active.task_id, &root.path)
            .is_err());
    }

    #[test]
    fn completed_pnpm_scan_runs_an_inform_only_sidecar_without_changing_m3_candidates() {
        let nodes = semantic_tree(
            "pnpm-project",
            &[
                ("package.json", NodeType::File),
                ("pnpm-lock.yaml", NodeType::File),
                ("node_modules", NodeType::Directory),
                ("src", NodeType::Directory),
            ],
        );
        let registry = ScanRegistry::default();
        let (task_id, input) = finish_fixture_scan(
            &registry,
            "attempt-pnpm-sidecar",
            &nodes,
            ScanTerminalStatus::Completed,
        );
        assert!(matches!(
            registry.semantic_outcome(&task_id),
            Some(SemanticAnalysisOutcome::Unavailable(unavailable))
                if unavailable.reason == SemanticUnavailableReason::NotStarted
        ));
        let before = cleanup_candidate_node_ids(&registry, &task_id, &nodes);

        let outcome = analyze_completed_scan(input.expect("completed scan runs sidecar"));
        assert!(outcome.assignments_are_inform_only());
        let SemanticAnalysisOutcome::Ready(ready) = &outcome else {
            panic!("completed pnpm fixture should produce an explanatory result");
        };
        assert_eq!(ready.scan_issue_summary.total_count, 2);
        assert!(ready.performance.node_count >= 5);
        assert!(ready
            .subjects
            .iter()
            .any(|subject| subject.id == "toolchain.pnpm"));
        let node_modules = ready
            .assignments
            .iter()
            .find(|assessment| assessment.node_id == NodeId(4))
            .expect("node_modules assessment");
        assert!(node_modules.assignments.iter().any(|assignment| {
            assignment.subject.id == "toolchain.pnpm"
                && assignment.subject.kind == SubjectKind::Toolchain
                && assignment.data_type == DataType::Dependency
        }));
        assert!(node_modules
            .assignments
            .iter()
            .all(|_| node_modules.action_boundary == ActionBoundary::InformOnly));

        assert!(registry.record_semantic_outcome(outcome));
        assert_eq!(
            cleanup_candidate_node_ids(&registry, &task_id, &nodes),
            before
        );
    }

    #[test]
    fn completed_cargo_scan_explains_target_but_retains_source_as_project_data() {
        let nodes = semantic_tree(
            "cargo-project",
            &[
                ("Cargo.toml", NodeType::File),
                ("target", NodeType::Directory),
                ("src", NodeType::Directory),
            ],
        );
        let registry = ScanRegistry::default();
        let (task_id, input) = finish_fixture_scan(
            &registry,
            "attempt-cargo-sidecar",
            &nodes,
            ScanTerminalStatus::Completed,
        );
        let before = cleanup_candidate_node_ids(&registry, &task_id, &nodes);

        let outcome = analyze_completed_scan(input.expect("completed scan runs sidecar"));
        let SemanticAnalysisOutcome::Ready(ready) = &outcome else {
            panic!("completed Cargo fixture should produce an explanatory result");
        };
        let target = ready
            .assignments
            .iter()
            .find(|assessment| assessment.node_id == NodeId(3))
            .expect("target assessment");
        assert!(target
            .assignments
            .iter()
            .any(|assignment| assignment.data_type == DataType::Temporary));
        let source = ready
            .assignments
            .iter()
            .find(|assessment| assessment.node_id == NodeId(4))
            .expect("source assessment");
        assert!(source
            .assignments
            .iter()
            .any(|assignment| assignment.data_type == DataType::ProjectData));
        assert!(outcome.assignments_are_inform_only());

        assert!(registry.record_semantic_outcome(outcome));
        assert_eq!(
            cleanup_candidate_node_ids(&registry, &task_id, &nodes),
            before
        );
    }

    #[test]
    fn ordinary_target_and_node_modules_remain_unknown_and_do_not_change_m3_candidates() {
        for (attempt_id, child) in [
            ("attempt-ordinary-target", "target"),
            ("attempt-ordinary-node-modules", "node_modules"),
        ] {
            let nodes = semantic_tree("ordinary", &[(child, NodeType::Directory)]);
            let registry = ScanRegistry::default();
            let (task_id, input) =
                finish_fixture_scan(&registry, attempt_id, &nodes, ScanTerminalStatus::Completed);
            let before = cleanup_candidate_node_ids(&registry, &task_id, &nodes);
            let outcome = analyze_completed_scan(input.expect("completed scan runs sidecar"));
            let SemanticAnalysisOutcome::Ready(ready) = &outcome else {
                panic!("ordinary complete fixture should still yield an explanatory unknown");
            };
            let assessment = ready
                .assignments
                .iter()
                .find(|assessment| assessment.node_id == NodeId(2))
                .expect("ordinary child assessment");
            assert!(assessment.is_unknown());
            assert!(registry.record_semantic_outcome(outcome));
            assert_eq!(
                cleanup_candidate_node_ids(&registry, &task_id, &nodes),
                before
            );
        }
    }

    #[test]
    fn cancelled_partial_and_failed_scans_keep_m3_terminal_and_publish_no_assignments() {
        for (attempt_id, status, expected_reason) in [
            (
                "attempt-cancelled-sidecar",
                ScanTerminalStatus::Cancelled,
                SemanticUnavailableReason::ScanCancelled,
            ),
            (
                "attempt-partial-sidecar",
                ScanTerminalStatus::Partial,
                SemanticUnavailableReason::ScanPartial,
            ),
            (
                "attempt-failed-sidecar",
                ScanTerminalStatus::Failed,
                SemanticUnavailableReason::ScanFailed,
            ),
        ] {
            let nodes = semantic_tree("non-complete", &[("target", NodeType::Directory)]);
            let registry = ScanRegistry::default();
            let (task_id, input) = finish_fixture_scan(&registry, attempt_id, &nodes, status);
            assert!(
                input.is_none(),
                "only completed scans may schedule sidecar work"
            );
            let semantic = registry
                .semantic_outcome(&task_id)
                .expect("terminal result stored");
            assert!(matches!(
                semantic,
                SemanticAnalysisOutcome::Unavailable(unavailable) if unavailable.reason == expected_reason
            ));
            let terminal = registry
                .status(attempt_id)
                .expect("M3 status")
                .terminal
                .expect("original terminal remains available");
            assert!(terminal.is_terminal());
        }
    }

    #[test]
    fn semantic_collector_failure_preserves_completed_scan_and_cleanup_basket_inputs() {
        let nodes = semantic_tree(
            "collector-failure",
            &[
                ("Cargo.toml", NodeType::File),
                ("target", NodeType::Directory),
            ],
        );
        let registry = ScanRegistry::default();
        let (task_id, _) = finish_fixture_scan(
            &registry,
            "attempt-collector-failure",
            &nodes,
            ScanTerminalStatus::Completed,
        );
        let before = cleanup_candidate_node_ids(&registry, &task_id, &nodes);
        let mut malformed_nodes = nodes.clone();
        malformed_nodes.push(nodes[1].clone());
        let failure = analyze_completed_scan(SemanticAnalysisInput {
            scan_id: task_id.clone(),
            nodes: malformed_nodes,
            scan_issue_count: 2,
        });
        assert!(matches!(
            &failure,
            SemanticAnalysisOutcome::Failed(failed)
                if failed.kind == SemanticAnalysisFailureKind::CollectorRejected
        ));
        assert!(registry.record_semantic_outcome(failure));

        let terminal = registry
            .status("attempt-collector-failure")
            .expect("M3 status")
            .terminal
            .expect("completed terminal");
        assert!(terminal.is_completed());
        assert_eq!(
            cleanup_candidate_node_ids(&registry, &task_id, &nodes),
            before
        );
    }

    #[test]
    fn scan_bound_semantic_result_cannot_cross_into_a_new_m3_scan() {
        let nodes = semantic_tree(
            "scan-a",
            &[
                ("package.json", NodeType::File),
                ("pnpm-lock.yaml", NodeType::File),
            ],
        );
        let registry = ScanRegistry::default();
        let (task_a, input) = finish_fixture_scan(
            &registry,
            "attempt-scan-a",
            &nodes,
            ScanTerminalStatus::Completed,
        );
        let outcome_a = analyze_completed_scan(input.expect("completed scan runs sidecar"));
        assert!(registry.record_semantic_outcome(outcome_a.clone()));
        assert!(registry.semantic_outcome(&task_a).is_some());

        let scan_b = registry
            .begin("attempt-scan-b")
            .expect("start a new M3 scan");
        assert!(registry.semantic_outcome(&task_a).is_none());
        assert!(!registry.record_semantic_outcome(outcome_a));
        assert_eq!(scan_b.attempt_id, "attempt-scan-b");
    }

    #[test]
    fn batcher_coalesces_repeated_progress_within_interval() {
        let publisher = RecordingPublisher::default();
        let recorded = publisher.0.clone();
        let mut batcher = ScanEventBatcher::new("scan-test", "attempt-test", publisher);
        let now = std::time::Instant::now();
        for entries_seen in 1..=1_000 {
            batcher.accept_progress(
                scan_core::ScanProgress {
                    phase: scan_core::ScanPhase::Enumerating,
                    entries_seen,
                    directories_seen: entries_seen,
                    logical_bytes_seen: 0,
                    estimated_total_entries: None,
                },
                now,
            );
        }
        assert_eq!(
            recorded.lock().expect("recorded events").len(),
            1,
            "per-directory progress must not flood the UI event queue"
        );
    }

    #[test]
    fn batcher_sends_latest_progress_at_interval_and_phase_changes_immediately() {
        let publisher = RecordingPublisher::default();
        let recorded = publisher.0.clone();
        let mut batcher = ScanEventBatcher::new("scan-test", "attempt-test", publisher);
        let now = std::time::Instant::now();
        let progress = scan_core::ScanProgress {
            phase: scan_core::ScanPhase::Enumerating,
            entries_seen: 1,
            directories_seen: 1,
            logical_bytes_seen: 0,
            estimated_total_entries: None,
        };
        batcher.accept_progress(progress.clone(), now);
        batcher.accept(ScanEvent::Node(directory_node(1, "first")));
        batcher.accept(ScanEvent::Node(directory_node(2, "second")));
        batcher.accept_progress(
            scan_core::ScanProgress {
                entries_seen: 99,
                ..progress.clone()
            },
            now + std::time::Duration::from_millis(99),
        );
        assert_eq!(recorded.lock().unwrap().len(), 2);
        batcher.accept_progress(
            scan_core::ScanProgress {
                entries_seen: 100,
                ..progress.clone()
            },
            now + std::time::Duration::from_millis(100),
        );
        batcher.accept_progress(
            scan_core::ScanProgress {
                phase: scan_core::ScanPhase::Aggregating,
                entries_seen: 101,
                ..progress
            },
            now + std::time::Duration::from_millis(101),
        );
        batcher.accept(ScanEvent::Terminal(terminal_summary(0)));
        let events = recorded.lock().unwrap();
        let json = events
            .iter()
            .map(|event| serde_json::to_value(event).unwrap())
            .collect::<Vec<_>>();
        assert_eq!(json.len(), 6);
        assert_eq!(json[3]["event"]["entriesSeen"], "100");
        assert_eq!(json[4]["event"]["phase"], "aggregating");
        assert_eq!(json[5]["event"]["type"], "terminal");
        for (index, event) in events.iter().enumerate() {
            assert_eq!(event.sequence as usize, index + 1);
        }
        let node_count = json
            .iter()
            .filter_map(|event| event["event"]["nodes"].as_array())
            .map(Vec::len)
            .sum::<usize>();
        assert_eq!(node_count, 2);
    }

    #[test]
    #[ignore = "measurement-only; run explicitly with --ignored --nocapture"]
    fn scan_event_pipeline_benchmark() {
        struct MeasuringPublisher {
            registry: ScanRegistry,
            task_id: String,
            envelopes: usize,
            bytes: usize,
            terminals: usize,
        }
        impl EventPublisher for MeasuringPublisher {
            fn publish(&mut self, envelope: ScanEventEnvelope) -> Result<(), ()> {
                self.registry
                    .record(&envelope)
                    .expect("record benchmark event");
                let bytes = serde_json::to_vec(&envelope).expect("serialize benchmark event");
                self.envelopes += 1;
                self.terminals += usize::from(envelope.is_terminal());
                self.bytes += bytes.len();
                std::hint::black_box(bytes);
                Ok(())
            }
            fn record_candidate(&mut self, node: &FileSystemNode) -> Result<(), ()> {
                self.registry
                    .record_candidate(&self.task_id, node)
                    .expect("record benchmark node");
                Ok(())
            }
        }
        for sample in 0..4 {
            let registry = ScanRegistry::default();
            let active = registry.begin("attempt-benchmark").expect("begin scan");
            let publisher = MeasuringPublisher {
                registry,
                task_id: active.task_id.clone(),
                envelopes: 0,
                bytes: 0,
                terminals: 0,
            };
            let mut batcher =
                ScanEventBatcher::new(&active.task_id, "attempt-benchmark", publisher);
            let started = std::time::Instant::now();
            for id in 1..=100_000 {
                let mut node = directory_node(id, format!("file-{id:06}.bin"));
                node.node_type = NodeType::File;
                node.parent_id = Some(NodeId(100_001));
                batcher.accept(ScanEvent::Node(node));
                if id % 10 == 0 {
                    batcher.accept(ScanEvent::Progress(scan_core::ScanProgress {
                        phase: scan_core::ScanPhase::Enumerating,
                        entries_seen: id,
                        directories_seen: id / 10,
                        logical_bytes_seen: 0,
                        estimated_total_entries: None,
                    }));
                }
            }
            batcher.accept(ScanEvent::Terminal(terminal_summary(0)));
            assert_eq!(batcher.publisher.terminals, 1);
            println!(
                "scan-pipeline sample={sample} elapsed_ms={} envelopes={} json_bytes={}",
                started.elapsed().as_millis(),
                batcher.publisher.envelopes,
                batcher.publisher.bytes
            );
        }
    }

    #[test]
    fn batcher_flushes_before_estimated_json_payload_exceeds_budget() {
        let publisher = RecordingPublisher::default();
        let recorded = publisher.0.clone();
        let mut batcher = ScanEventBatcher::new("scan-test", "attempt-test", publisher);
        let long_name = "x".repeat(43_000);
        batcher.accept(ScanEvent::Node(directory_node(1, &long_name)));
        batcher.accept(ScanEvent::Node(directory_node(2, &long_name)));
        batcher.accept(ScanEvent::Node(directory_node(3, &long_name)));
        batcher.accept(ScanEvent::Terminal(terminal_summary(0)));

        // First-result latency flushes node one; the byte budget prevents nodes two and three
        // from being combined into one oversized JSON event; terminal is last.
        assert_eq!(recorded.lock().expect("recorded events").len(), 4);
    }

    #[test]
    fn batcher_indexed_mode_bounds_ipc_batches_while_retaining_full_queryable_tree() {
        #[derive(Clone, Default)]
        struct IndexedPublisher {
            events: Arc<Mutex<Vec<ScanEventEnvelope>>>,
            tree: Arc<Mutex<Option<Arc<crate::scan_tree::ScanTree>>>>,
        }
        impl EventPublisher for IndexedPublisher {
            fn publish(&mut self, envelope: ScanEventEnvelope) -> Result<(), ()> {
                self.events.lock().unwrap().push(envelope);
                Ok(())
            }
            fn install_tree(&mut self, tree: Arc<crate::scan_tree::ScanTree>) -> Result<(), ()> {
                *self.tree.lock().unwrap() = Some(tree);
                Ok(())
            }
        }

        let publisher = IndexedPublisher::default();
        let events_ref = Arc::clone(&publisher.events);
        let tree_ref = Arc::clone(&publisher.tree);
        let mut batcher = ScanEventBatcher::new_indexed("scan-idx", "attempt-idx", publisher);

        for id in 2..=2_001_u64 {
            let mut file = directory_node(id, format!("file-{id:04}.bin"));
            file.parent_id = Some(NodeId(1));
            file.node_type = NodeType::File;
            file.path = std::path::PathBuf::from(r"C:\fixture\root").join(&file.name);
            file.logical_size = id;
            file.allocated_size = Some(id);
            file.file_count = 1;
            batcher.accept(ScanEvent::Node(file));
        }
        for index in 0..500_u64 {
            batcher.accept(ScanEvent::Issue(scan_core::ScanIssue {
                path: std::path::PathBuf::from(format!(r"C:\fixture\root\denied-{index}")),
                kind: scan_core::ScanIssueKind::AccessDenied,
                platform_code: Some(5),
                detail: "denied".into(),
            }));
        }
        let mut root = directory_node(1, "root");
        root.path = std::path::PathBuf::from(r"C:\fixture\root");
        root.file_count = 2_000;
        batcher.accept(ScanEvent::Node(root));
        batcher.accept(ScanEvent::Terminal(ScanTerminalSummary {
            status: ScanTerminalStatus::Partial,
            root_id: Some(NodeId(1)),
            entries_seen: 2_001,
            files_seen: 2_000,
            directories_seen: 1,
            logical_bytes_seen: 2_003_000,
            allocated_size: None,
            nodes_emitted: 2_001,
            issue_count: 500,
            lingering_workers: 0,
            runtime: ScanRuntimeMetrics::default(),
        }));

        let events = events_ref.lock().unwrap();
        let json: Vec<serde_json::Value> = events
            .iter()
            .map(|envelope| serde_json::to_value(envelope).unwrap())
            .collect();
        let streamed_nodes: usize = json
            .iter()
            .filter_map(|item| item["event"]["nodes"].as_array())
            .map(Vec::len)
            .sum();
        let streamed_issues: usize = json
            .iter()
            .filter_map(|item| item["event"]["issues"].as_array())
            .map(Vec::len)
            .sum();
        assert_eq!(streamed_nodes, super::MAX_STREAMED_PREVIEW_NODES);
        assert_eq!(streamed_issues, super::MAX_STREAMED_ISSUE_SAMPLES);
        let terminal = json.last().unwrap();
        assert_eq!(terminal["event"]["type"], "terminal");
        assert_eq!(terminal["event"]["treeMode"], "indexed");
        assert_eq!(terminal["event"]["issueCount"], "500");
        for (idx, envelope) in events.iter().enumerate() {
            assert_eq!(envelope.sequence as usize, idx + 1);
        }

        let tree = tree_ref
            .lock()
            .unwrap()
            .clone()
            .expect("indexed tree installed");
        assert_eq!(tree.len(), 2_001);
        let scope = crate::scan_tree::query_scope_response(
            &tree,
            "scan-idx",
            &crate::scan_tree::ScanScopeQuery {
                node_id: 1,
                offset: 0,
                limit: 100,
                sort: crate::scan_tree::ScanScopeSort::SizeDesc,
                size_metric: crate::scan_tree::ScanSizeMetric::Logical,
                type_filter: crate::scan_tree::ScanTypeFilter::All,
                age_filter: crate::scan_tree::ScanAgeFilter::All,
                now_ms: 1_800_000_000_000,
                include_nested_preview: false,
            },
        )
        .expect("scope query works for indexed root");
        assert_eq!(scope.total_children, 2_000);
        assert_eq!(scope.children.len(), 100);
        assert!(scope.has_more);
        assert_eq!(scope.remainder.as_ref().unwrap().item_count, 1_900);
    }

    #[test]
    fn scope_and_search_requests_reject_unknown_fields_and_paths() {
        assert!(serde_json::from_str::<super::ScanScopeRequest>(
            r#"{"taskId":"scan-1","nodeId":"1","offset":0,"limit":100,"sort":"size-desc","sizeMetric":"logical","typeFilter":"all","ageFilter":"all","nowMs":"1000","includeNestedPreview":false,"path":"C:\\forbidden"}"#
        )
        .is_err());
        assert!(serde_json::from_str::<super::ScanScopeRequest>(
            r#"{"taskId":"scan-1","nodeId":"1","offset":0,"limit":100,"sort":"size-desc","sizeMetric":"logical","typeFilter":"all","ageFilter":"all","nowMs":"1000","includeNestedPreview":false}"#
        )
        .is_ok());
        assert!(serde_json::from_str::<super::ScanSearchRequest>(
            r#"{"taskId":"scan-1","query":"test","typeFilter":"all","ageFilter":"all","nowMs":"1000","limit":200,"path":"C:\\forbidden"}"#
        )
        .is_err());
        assert!(serde_json::from_str::<super::ScanSearchRequest>(
            r#"{"taskId":"scan-1","query":"test","typeFilter":"all","ageFilter":"all","nowMs":"1000","limit":200}"#
        )
        .is_ok());
    }

    #[cfg(windows)]
    #[test]
    fn indexed_scan_pipeline_supports_reveal_rescan_and_stale_task_rejection() {
        use scan_core::{CancellationToken, ScanEngine, ScanLimits, ScanRequest, Scanner};
        use windows_integration::WindowsReadOnlyScanSource;

        struct RegistryIndexedPublisher {
            registry: Arc<ScanRegistry>,
            task_id: String,
            events: Arc<Mutex<Vec<ScanEventEnvelope>>>,
        }

        impl EventPublisher for RegistryIndexedPublisher {
            fn publish(&mut self, envelope: ScanEventEnvelope) -> Result<(), ()> {
                self.registry.record(&envelope).map_err(|_| ())?;
                self.events.lock().unwrap().push(envelope);
                Ok(())
            }

            fn install_tree(&mut self, tree: Arc<crate::scan_tree::ScanTree>) -> Result<(), ()> {
                self.registry
                    .install_tree(&self.task_id, tree)
                    .map_err(|_| ())
            }
        }

        let temp = std::env::temp_dir();
        let root = temp.join(format!(
            "slothspace-indexed-e2e-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let sub = root.join("sub");
        let marker = root.join(".slothspace-indexed-e2e-owned");
        let alpha = sub.join("alpha.bin");
        let beta = sub.join("beta.bin");
        let gamma = sub.join("gamma.bin");

        std::fs::create_dir(&root).unwrap();
        std::fs::create_dir(&sub).unwrap();
        std::fs::write(&marker, b"slothspace-indexed-e2e-fixture").unwrap();
        std::fs::write(&alpha, vec![0x11_u8; 4_096]).unwrap();
        std::fs::write(&beta, vec![0x22_u8; 8_192]).unwrap();

        let registry = Arc::new(ScanRegistry::default());

        let run_indexed = |task_id: &str, attempt_id: &str| -> Vec<ScanEventEnvelope> {
            let source = WindowsReadOnlyScanSource::default();
            let events = Arc::new(Mutex::new(Vec::new()));
            let publisher = RegistryIndexedPublisher {
                registry: Arc::clone(&registry),
                task_id: task_id.to_string(),
                events: Arc::clone(&events),
            };
            let mut batcher = ScanEventBatcher::new_indexed(task_id, attempt_id, publisher);
            let engine = ScanEngine::new(source, ScanLimits::default());
            let mut emit = |event| batcher.accept(event);
            let summary = engine.scan(
                &ScanRequest::safe_default(&root),
                &CancellationToken::default(),
                &mut emit,
            );
            assert_eq!(summary.status, ScanTerminalStatus::Completed);
            assert_eq!(summary.lingering_workers, 0);
            let anchor = engine
                .source()
                .capture_root_anchor()
                .expect("capture root anchor");
            registry.record_root_anchor(task_id, anchor);
            registry.finish(task_id, false);
            let recorded = events.lock().unwrap().clone();
            recorded
        };

        // 1. 首次索引扫描
        let first = registry.begin("attempt-e2e-1").unwrap();
        let first_events = run_indexed(&first.task_id, &first.attempt_id);
        let first_terminal = serde_json::to_value(first_events.last().unwrap()).unwrap();
        assert_eq!(first_terminal["event"]["type"], "terminal");
        assert_eq!(first_terminal["event"]["status"], "completed");
        assert_eq!(first_terminal["event"]["treeMode"], "indexed");

        // 校验查询、搜索、定位目标与重扫预检全部走新 ScanTree 路径
        let tree1 = registry.query_tree(&first.task_id).unwrap();
        let search1 = crate::scan_tree::search_response(
            &tree1,
            &first.task_id,
            &crate::scan_tree::ScanSearchQuery {
                query: "beta.bin",
                type_filter: crate::scan_tree::ScanTypeFilter::Files,
                age_filter: crate::scan_tree::ScanAgeFilter::All,
                now_ms: 1_800_000_000_000,
                limit: 10,
            },
        );
        assert_eq!(search1.total_matches, 1);
        let beta_id: u64 = serde_json::to_value(&search1.matches[0]).unwrap()["id"]
            .as_str()
            .unwrap()
            .parse()
            .unwrap();
        let (reveal_path, reveal_identity, reveal_expected) =
            registry.reveal_target(&first.task_id, beta_id).unwrap();
        let inspected = windows_integration::inspect_path(&reveal_path).unwrap();
        assert_eq!(inspected.file_identity, Some(reveal_identity));
        assert_eq!(inspected.final_path, reveal_expected);

        let (rescan_path, rescan_identity, rescan_expected) =
            registry.rescan_target(&first.task_id).unwrap();
        assert!(super::rescan_root_is_unchanged(
            &rescan_path,
            rescan_identity,
            &rescan_expected
        ));

        // 2. 在进程自有夹具内新增 16 KiB 文件，验证重扫与旧任务退休
        std::fs::write(&gamma, vec![0x33_u8; 16_384]).unwrap();
        let second = registry
            .begin_rescan(&first.task_id, "attempt-e2e-2")
            .unwrap();
        let _ = run_indexed(&second.task_id, &second.attempt_id);

        // 旧任务查询、定位、重扫必须全部失效
        assert!(registry.query_tree(&first.task_id).is_err());
        assert!(registry.reveal_target(&first.task_id, beta_id).is_none());
        assert!(registry.rescan_target(&first.task_id).is_none());

        // 新任务反映新增的 16 KiB 文件且可正确定位
        let tree2 = registry.query_tree(&second.task_id).unwrap();
        assert_eq!(
            tree2.root_node().unwrap().logical_size,
            tree1.root_node().unwrap().logical_size + 16_384
        );
        let search2 = crate::scan_tree::search_response(
            &tree2,
            &second.task_id,
            &crate::scan_tree::ScanSearchQuery {
                query: "gamma.bin",
                type_filter: crate::scan_tree::ScanTypeFilter::Files,
                age_filter: crate::scan_tree::ScanAgeFilter::All,
                now_ms: 1_800_000_000_000,
                limit: 10,
            },
        );
        assert_eq!(search2.total_matches, 1);
        let gamma_id: u64 = serde_json::to_value(&search2.matches[0]).unwrap()["id"]
            .as_str()
            .unwrap()
            .parse()
            .unwrap();
        let (gamma_path, gamma_identity, gamma_expected) =
            registry.reveal_target(&second.task_id, gamma_id).unwrap();
        let gamma_meta = windows_integration::inspect_path(&gamma_path).unwrap();
        assert_eq!(gamma_meta.file_identity, Some(gamma_identity));
        assert_eq!(gamma_meta.final_path, gamma_expected);

        // 先释放包含根句柄的 registry，再核验所有权标记并逐项清理临时夹具
        drop(tree1);
        drop(tree2);
        drop(registry);
        assert_eq!(
            root.canonicalize().unwrap().parent(),
            Some(temp.canonicalize().unwrap().as_path())
        );
        assert_eq!(
            std::fs::read(&marker).unwrap(),
            b"slothspace-indexed-e2e-fixture"
        );
        std::fs::remove_file(&gamma).unwrap();
        std::fs::remove_file(&beta).unwrap();
        std::fs::remove_file(&alpha).unwrap();
        std::fs::remove_dir(&sub).unwrap();
        std::fs::remove_file(&marker).unwrap();
        std::fs::remove_dir(&root).unwrap();
    }

    #[test]
    fn registry_retains_terminal_for_status_and_idempotent_cancel() {
        let registry = ScanRegistry::default();
        let active = registry.begin("attempt-one").expect("begin scan");
        let terminal = ScanEventEnvelope::new(
            &active.task_id,
            &active.attempt_id,
            1,
            ScanEventDto::terminal(&terminal_summary(0), 12),
        );
        registry.record(&terminal).expect("record terminal");

        let terminal_race_cancel = registry
            .cancel(&active.task_id, "attempt-one")
            .expect("cancel after terminal record");
        assert!(!terminal_race_cancel.accepted);
        assert!(terminal_race_cancel.already_terminal);
        assert!(terminal_race_cancel.terminal.is_some());

        let after_terminal = ScanEventEnvelope::new(
            &active.task_id,
            &active.attempt_id,
            2,
            ScanEventDto::failed("must not replace terminal", 0),
        );
        assert!(registry.record(&after_terminal).is_err());
        registry.finish(&active.task_id, false);

        let status = registry
            .status("attempt-one")
            .expect("query completed scan");
        assert!(!status.active);
        assert_eq!(status.last_sequence, 1);
        assert!(status.terminal.is_some_and(|event| event.is_terminal()));

        let cancellation = registry
            .cancel(&active.task_id, "attempt-one")
            .expect("cancel completed scan");
        assert!(!cancellation.accepted);
        assert!(cancellation.already_terminal);
        assert!(cancellation.terminal.is_some());
    }

    #[test]
    fn active_cancellation_is_idempotently_accepted() {
        let registry = ScanRegistry::default();
        let active = registry.begin("attempt-one").expect("begin scan");

        for _ in 0..2 {
            let response = registry
                .cancel(&active.task_id, &active.attempt_id)
                .expect("cancel active scan");
            assert!(response.accepted);
            assert!(!response.already_terminal);
            assert!(response.terminal.is_none());
        }
    }

    #[test]
    fn undelivered_event_is_replaced_by_a_continuous_failed_terminal() {
        let registry = ScanRegistry::default();
        let active = registry.begin("attempt-one").expect("begin scan");
        let undelivered = ScanEventEnvelope::new(
            &active.task_id,
            &active.attempt_id,
            1,
            ScanEventDto::NodeBatch { nodes: Vec::new() },
        );
        registry.record(&undelivered).expect("record before emit");
        registry
            .replace_failed_delivery(&undelivered)
            .expect("replace failed delivery");

        let status = registry.status("attempt-one").expect("query active scan");
        assert_eq!(status.last_sequence, 1);
        assert!(status
            .terminal
            .is_some_and(|terminal| terminal.is_terminal()));
        assert!(registry
            .record(&ScanEventEnvelope::new(
                &active.task_id,
                &active.attempt_id,
                2,
                ScanEventDto::failed("must be rejected", 0),
            ))
            .is_err());
    }

    #[test]
    fn finish_synthesizes_a_failed_terminal_when_a_task_exits_abnormally() {
        let registry = ScanRegistry::default();
        let active = registry.begin("attempt-one").expect("begin scan");
        registry.finish(&active.task_id, true);

        let status = registry.status("attempt-one").expect("query failed scan");
        assert!(!status.active);
        assert!(status.cleanup_pending);
        assert_eq!(status.last_sequence, 1);
        assert!(status
            .terminal
            .is_some_and(|terminal| terminal.is_terminal()));
    }

    #[test]
    fn cleanup_pending_blocks_another_scan_in_the_same_process() {
        let registry = ScanRegistry::default();
        let active = registry.begin("attempt-one").expect("begin scan");
        registry.finish(&active.task_id, true);

        let status = registry
            .status("attempt-one")
            .expect("query cleanup status");
        assert!(status.cleanup_pending);
        let error = registry
            .begin("attempt-two")
            .expect_err("lingering worker must block another scan");
        assert_eq!(error.code, "scan-cleanup-pending");
    }

    #[test]
    fn attempt_ids_are_narrow_ascii_tokens() {
        assert!(validate_attempt_id("attempt-0123_ab:cd").is_ok());
        assert!(validate_attempt_id("").is_err());
        assert!(validate_attempt_id("attempt/escape").is_err());
        assert!(validate_attempt_id(&"a".repeat(129)).is_err());
        assert!(validate_task_id("scan-00000001").is_ok());
        assert!(validate_task_id("scan/escape").is_err());
        assert!(validate_volume_id("volume:{fixture}").is_ok());
        assert!(validate_volume_id("").is_err());
        assert!(validate_volume_id(&"v".repeat(1_025)).is_err());
    }

    #[cfg(feature = "experimental-semantic-debug")]
    #[test]
    fn debug_semantic_service_uses_actual_sidecar_outcome_and_preserves_m3_inputs() {
        for raw_root in [
            r"C:\Users\ExampleUser\DemoProject",
            r"C:\Users\示例用户\示例项目",
            r"\\ServerName\ShareName\DemoProject",
            r"\\?\D:\DemoProject",
        ] {
            let mut nodes = semantic_tree(
                "DemoProject",
                &[
                    ("package.json", NodeType::File),
                    ("node_modules", NodeType::Directory),
                ],
            );
            let root = std::path::PathBuf::from(raw_root);
            nodes[0].path = root.clone();
            nodes[1].path = root.join("package.json");
            nodes[2].path = root.join("node_modules");
            nodes[2].logical_size = 4_096;

            let registry = ScanRegistry::default();
            let (task_id, input) = finish_fixture_scan(
                &registry,
                "attempt-debug-sidecar",
                &nodes,
                ScanTerminalStatus::Completed,
            );
            let before = cleanup_candidate_node_ids(&registry, &task_id, &nodes);
            let outcome = analyze_completed_scan(input.expect("completed scan supplies sidecar"));
            assert!(registry.record_semantic_outcome(outcome));

            let read = read_experimental_semantic_v1(&registry, &task_id, debug_context())
                .expect("retained outcome maps through the debug-only service");
            let payload = serde_json::to_value(&read.response).expect("V1 DTO serializes");
            let encoded = payload.to_string();
            assert_eq!(payload["scanId"], task_id);
            assert_eq!(payload["featureStatus"], "experimental");
            assert_eq!(payload["accessMode"], "inform_only");
            assert_eq!(payload["privacyMode"], "redacted");
            assert_eq!(payload["state"], "ready");
            assert_no_operation_fields(&payload);
            for sensitive in [
                "ExampleUser",
                "DemoProject",
                "示例用户",
                "示例项目",
                "ServerName",
                "ShareName",
            ] {
                assert!(
                    !encoded.contains(sensitive),
                    "debug DTO leaked fixture-sensitive text {sensitive}"
                );
            }
            assert_eq!(
                cleanup_candidate_node_ids(&registry, &task_id, &nodes),
                before,
                "reading the diagnostic result must not change M3 cleanup candidates"
            );
            assert!(read.metrics.registry_lookup_duration <= Duration::from_secs(1));
            assert!(read.metrics.outcome_clone_duration <= Duration::from_secs(1));
        }
    }

    #[cfg(feature = "experimental-semantic-debug")]
    #[test]
    fn debug_semantic_service_distinguishes_pending_unavailable_failed_active_and_stale_tasks() {
        let nodes = semantic_tree("semantic-status", &[("node_modules", NodeType::Directory)]);

        let pending_registry = ScanRegistry::default();
        let (pending_task_id, _) = finish_fixture_scan(
            &pending_registry,
            "attempt-debug-pending",
            &nodes,
            ScanTerminalStatus::Completed,
        );
        let pending =
            read_experimental_semantic_v1(&pending_registry, &pending_task_id, debug_context())
                .expect("completed scan awaiting sidecar maps to V1 unavailable");
        let pending_json = serde_json::to_value(pending.response).expect("pending DTO serializes");
        assert_eq!(pending_json["state"], "unavailable");
        assert_eq!(pending_json["payload"]["reason"], "analysis_not_started");
        assert_eq!(
            pending_json["payload"]["semanticItems"],
            serde_json::json!([])
        );

        let cancelled_registry = ScanRegistry::default();
        let (cancelled_task_id, _) = finish_fixture_scan(
            &cancelled_registry,
            "attempt-debug-cancelled",
            &nodes,
            ScanTerminalStatus::Cancelled,
        );
        let cancelled =
            read_experimental_semantic_v1(&cancelled_registry, &cancelled_task_id, debug_context())
                .expect("cancelled terminal already has an unavailable semantic outcome");
        let cancelled_json =
            serde_json::to_value(cancelled.response).expect("cancelled DTO serializes");
        assert_eq!(cancelled_json["payload"]["reason"], "scan_cancelled");

        let failed_registry = ScanRegistry::default();
        let (failed_task_id, _) = finish_fixture_scan(
            &failed_registry,
            "attempt-debug-failed",
            &nodes,
            ScanTerminalStatus::Completed,
        );
        let failed =
            SemanticAnalysisOutcome::Failed(crate::semantic_sidecar::SemanticAnalysisFailed {
                scan_id: failed_task_id.clone(),
                kind: SemanticAnalysisFailureKind::CollectorRejected,
                scan_issue_summary: crate::semantic_sidecar::ScanIssueSummary { total_count: 1 },
                collector_duration: Duration::ZERO,
            });
        assert!(failed_registry.record_semantic_outcome(failed));
        let failed =
            read_experimental_semantic_v1(&failed_registry, &failed_task_id, debug_context())
                .expect("sidecar failure remains a V1 failed payload");
        let failed_json = serde_json::to_value(failed.response).expect("failed DTO serializes");
        assert_eq!(failed_json["state"], "failed");
        assert_eq!(failed_json["payload"]["code"], "collector_rejected");

        let stale_registry = ScanRegistry::default();
        let (stale_task_id, _) = finish_fixture_scan(
            &stale_registry,
            "attempt-debug-stale-a",
            &nodes,
            ScanTerminalStatus::Completed,
        );
        let active_b = stale_registry
            .begin("attempt-debug-stale-b")
            .expect("new scan retires completed A");
        let stale = read_experimental_semantic_v1(&stale_registry, &stale_task_id, debug_context())
            .expect_err("retired A must never resolve to B");
        assert_eq!(stale.code(), "semantic-task-stale");
        let active =
            read_experimental_semantic_v1(&stale_registry, &active_b.task_id, debug_context())
                .expect_err("active scan has no semantic outcome yet");
        assert_eq!(active.code(), "semantic-scan-not-complete");
        let differently_cased = read_experimental_semantic_v1(
            &stale_registry,
            &stale_task_id.to_ascii_uppercase(),
            debug_context(),
        )
        .expect_err("task IDs use exact comparison");
        assert_eq!(differently_cased.code(), "semantic-task-not-found");
    }

    #[cfg(feature = "experimental-semantic-debug")]
    #[test]
    fn concurrent_debug_reads_keep_one_exact_task_binding() {
        let nodes = semantic_tree(
            "concurrent-semantic",
            &[
                ("package.json", NodeType::File),
                ("node_modules", NodeType::Directory),
            ],
        );
        let registry = Arc::new(ScanRegistry::default());
        let (task_id, input) = finish_fixture_scan(
            &registry,
            "attempt-debug-concurrent",
            &nodes,
            ScanTerminalStatus::Completed,
        );
        let outcome = analyze_completed_scan(input.expect("completed scan supplies sidecar"));
        assert!(registry.record_semantic_outcome(outcome));

        let handles = (0..8)
            .map(|_| {
                let registry = Arc::clone(&registry);
                let task_id = task_id.clone();
                thread::spawn(move || {
                    let read = read_experimental_semantic_v1(&registry, &task_id, debug_context())
                        .expect("concurrent read maps the retained exact task");
                    serde_json::to_value(read.response).expect("concurrent DTO serializes")
                })
            })
            .collect::<Vec<_>>();
        for handle in handles {
            let payload = handle.join().expect("diagnostic reader did not panic");
            assert_eq!(payload["scanId"], task_id);
            assert_eq!(payload["state"], "ready");
        }
    }

    #[cfg(feature = "experimental-semantic-debug")]
    #[test]
    #[ignore = "measurement-only; run explicitly with --ignored --nocapture"]
    fn reports_debug_semantic_mapping_and_serialization_cost_for_10k_items() {
        let mut nodes = semantic_tree("semantic-debug-scale", &[]);
        let root = nodes[0].clone();
        for id in 2..=10_001_u64 {
            let mut child = root.clone();
            child.id = NodeId(id);
            child.parent_id = Some(NodeId(1));
            child.path = root.path.join(format!("node_modules-{id}"));
            child.name = format!("node_modules-{id}").into();
            child.logical_size = 1_024;
            child.file_count = 1;
            nodes.push(child);
        }
        let registry = ScanRegistry::default();
        let (task_id, input) = finish_fixture_scan(
            &registry,
            "attempt-debug-scale",
            &nodes,
            ScanTerminalStatus::Completed,
        );
        let outcome = analyze_completed_scan(input.expect("scale scan supplies sidecar"));
        assert!(registry.record_semantic_outcome(outcome));

        let read = read_experimental_semantic_v1(&registry, &task_id, debug_context())
            .expect("10k sidecar result maps");
        let serialize_started = Instant::now();
        let encoded = serde_json::to_vec(&read.response).expect("10k DTO serializes");
        let serialization_duration = serialize_started.elapsed();
        let value: serde_json::Value =
            serde_json::from_slice(&encoded).expect("encoded DTO parses");
        let item_count = value["payload"]["semanticItems"]
            .as_array()
            .expect("ready semantic items")
            .len();
        assert!(item_count >= 10_000);
        eprintln!(
            "semantic_debug_items={item_count} registry_lookup_ms={} outcome_clone_ms={} mapper_ms={} json_serialize_ms={} json_bytes={}",
            read.metrics.registry_lookup_duration.as_millis(),
            read.metrics.outcome_clone_duration.as_millis(),
            read.metrics.mapper_duration.as_millis(),
            serialization_duration.as_millis(),
            encoded.len()
        );
    }
}
