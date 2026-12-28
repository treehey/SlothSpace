//! Narrow M3 Cleanup Basket application service.
//!
//! Frontend callers can only name a completed scan task, opaque node IDs, opaque plan IDs, and
//! a plan revision. Raw filesystem paths stay inside `ScanRegistry` and `cleanup-engine`.

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use cleanup_engine::{
    CleanupExecutionSummary, CleanupItemExecutionResult, CleanupItemExecutionStatus, CleanupPlan,
    CleanupPlanId, CleanupPlanItem, CleanupPlanItemId, CleanupPlanPreview, CleanupPlanStatus,
    CleanupPlanner, PlanError, PlanRevision, ProtectionPolicy, ValidatedRecycleOperation,
};
use cleanup_proposal::{
    CleanupDraftProposalStatus, CleanupDraftProposalV1, DraftInboxError, LocalDraftInbox,
};
use fs_model::{FileCategory, FileIdentity, NodeType, ScanState};
use scan_core::{
    CancellationToken, ScanEngine, ScanLimits, ScanRequest, ScanTerminalStatus, Scanner,
};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};
use windows_integration::{
    LocalSqliteDatabase, RecycleBinError, RecycleBinOutcome, RecycleBinPort,
    WindowsReadOnlyScanSource, WindowsRecycleBin,
};

use crate::scan_service::{CommandError, ScanRegistry};

/// 内存中最多保留的历史清理计划数（超出后自动淘汰最旧的终态计划）。
const MAX_RETAINED_PLANS: usize = 32;
/// 回收站执行后自动同步复扫的最大预估条目上限；超出大范围改为引导用户显式点击带进度重扫。
const MAX_AUTO_RESCAN_ENTRIES: u64 = 25_000;

/// One in-memory registry of unexecuted M3 plans. Plans intentionally expire on app restart.
pub(crate) struct CleanupRegistry {
    inner: Mutex<CleanupRegistryState>,
    planner: CleanupPlanner,
    operation_log: CleanupOperationLog,
    recycler: Box<dyn RecycleBinPort>,
    draft_inbox: Option<LocalDraftInbox>,
}

#[derive(Debug, Default)]
struct CleanupRegistryState {
    next_plan_number: u64,
    next_confirmation_number: u64,
    active_execution_plan_id: Option<String>,
    plans: BTreeMap<String, ManagedPlan>,
}

#[derive(Debug)]
struct ManagedPlan {
    plan: CleanupPlan,
    confirmation_id: Option<String>,
    operations: Vec<ValidatedRecycleOperation>,
    cancellation: Option<CancellationToken>,
}

impl Default for CleanupRegistry {
    fn default() -> Self {
        let policy = windows_integration::discover_protected_locations()
            .map(|locations| {
                ProtectionPolicy::windows_defaults(
                    &locations.windows,
                    &locations.program_files,
                    &locations.program_files_x86,
                    &locations.program_data,
                )
            })
            .unwrap_or_else(|_| {
                ProtectionPolicy::deny_all("无法验证 Windows 受保护位置；清理计划已安全阻止。")
            });
        Self::new(
            policy,
            CleanupOperationLog::in_memory().expect("in-memory cleanup log must initialize"),
            Box::new(WindowsRecycleBin),
        )
    }
}

impl CleanupRegistry {
    fn new(
        policy: ProtectionPolicy,
        operation_log: CleanupOperationLog,
        recycler: Box<dyn RecycleBinPort>,
    ) -> Self {
        Self::with_inbox(policy, operation_log, recycler, None)
    }

    fn with_inbox(
        policy: ProtectionPolicy,
        operation_log: CleanupOperationLog,
        recycler: Box<dyn RecycleBinPort>,
        draft_inbox: Option<LocalDraftInbox>,
    ) -> Self {
        Self {
            inner: Mutex::new(CleanupRegistryState::default()),
            planner: CleanupPlanner::new(policy),
            operation_log,
            recycler,
            draft_inbox,
        }
    }

    /// Create the production registry and migrate the local operation log before the app starts.
    pub(crate) fn open_persistent(
        path: &Path,
        draft_inbox_dir: &Path,
    ) -> Result<Self, Box<dyn Error>> {
        let policy = windows_integration::discover_protected_locations()
            .map(|locations| {
                ProtectionPolicy::windows_defaults(
                    &locations.windows,
                    &locations.program_files,
                    &locations.program_files_x86,
                    &locations.program_data,
                )
            })
            .unwrap_or_else(|_| {
                ProtectionPolicy::deny_all("无法验证 Windows 受保护位置；清理计划已安全阻止。")
            });
        Ok(Self::with_inbox(
            policy,
            CleanupOperationLog::open(path)?,
            Box::new(WindowsRecycleBin),
            Some(LocalDraftInbox::new(draft_inbox_dir.to_path_buf())),
        ))
    }

    /// 窗口关闭或退出时协作取消正在执行的清理计划。
    pub(crate) fn cancel_active(&self) {
        let Ok(state) = self.inner.lock() else {
            return;
        };
        if let Some(plan_id) = state.active_execution_plan_id.as_deref() {
            if let Some(managed) = state.plans.get(plan_id) {
                if let Some(cancellation) = managed.cancellation.as_ref() {
                    cancellation.cancel();
                }
            }
        }
    }
}

/// Structured Cleanup Basket command error without raw path disclosure.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CleanupCommandError {
    code: &'static str,
    message: &'static str,
}

impl CleanupCommandError {
    fn internal() -> Self {
        Self {
            code: "cleanup-internal",
            message: "清理计划服务暂时不可用；未执行任何文件操作。",
        }
    }

    fn from_plan(error: PlanError) -> Self {
        match error {
            PlanError::InvalidIdentifier => Self {
                code: "invalid-cleanup-id",
                message: "清理计划标识无效；未执行任何文件操作。",
            },
            PlanError::EmptyPlan | PlanError::TooManyItems | PlanError::DuplicateCandidate => {
                Self {
                    code: "invalid-cleanup-selection",
                    message: "清理计划项目无效或超出可检查上限。",
                }
            }
            PlanError::ItemNotFound => Self {
                code: "unknown-cleanup-item",
                message: "该清理项目已不存在；请重新检查计划。",
            },
            PlanError::RevisionMismatch => Self {
                code: "stale-cleanup-plan",
                message: "计划已变化；请重新预演并确认。",
            },
            PlanError::InvalidState => Self {
                code: "cleanup-plan-state",
                message: "当前计划状态不能执行该操作。",
            },
            PlanError::InvalidConfirmation => Self {
                code: "invalid-cleanup-confirmation",
                message: "确认已失效；请重新检查计划。",
            },
            PlanError::PreviewBlocked => Self {
                code: "cleanup-preview-blocked",
                message: "计划包含阻断项，不能确认。",
            },
            PlanError::RevisionOverflow => Self::internal(),
        }
    }

    fn from_scan(error: CommandError) -> Self {
        Self {
            code: error.code,
            message: error.message,
        }
    }

    fn from_reveal(error: windows_integration::RevealError) -> Self {
        use windows_integration::RevealError;

        match error {
            RevealError::TargetUnavailable
            | RevealError::IdentityChanged
            | RevealError::ReparsePointDetected
            | RevealError::FinalPathChanged => Self {
                code: "cleanup-location-changed",
                message: "该项目已变化；请重新扫描后再打开位置。",
            },
            RevealError::PlatformFailure | RevealError::UnsupportedPlatform => Self {
                code: "explorer-unavailable",
                message: "Windows 资源管理器暂时无法打开该项目。",
            },
        }
    }
}

/// Request to create a plan from Rust-authoritative scan node IDs.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct CreateCleanupDraftRequest {
    task_id: String,
    node_ids: Vec<String>,
}

/// One supported in-memory draft edit. No variant accepts a path or process command.
#[derive(Clone, Debug, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub(crate) enum CleanupDraftChangeRequest {
    /// Include or exclude one candidate in the next preview.
    SetSelected { item_id: String, selected: bool },
    /// Record independent acknowledgement for user data or unknown content.
    SetUserDataAcknowledged { item_id: String, acknowledged: bool },
}

/// Request to revise a draft using an optimistic revision check.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct ReviseCleanupDraftRequest {
    plan_id: String,
    expected_revision: String,
    change: CleanupDraftChangeRequest,
}

/// Request to calculate a current preview.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct PreviewCleanupPlanRequest {
    plan_id: String,
    expected_revision: String,
}

/// Request to consume a current, explicit confirmation.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct ConfirmCleanupPlanRequest {
    plan_id: String,
    expected_revision: String,
    challenge: String,
}

/// Request to execute one previously confirmed plan. It names no filesystem path or command.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct ExecuteCleanupPlanRequest {
    plan_id: String,
    confirmation_id: String,
}

/// Request cooperative cancellation of not-yet-started items in an executing plan.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct CancelCleanupExecutionRequest {
    plan_id: String,
}

/// Request to reveal one server-owned plan item. It contains no filesystem path.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct OpenCleanupItemLocationRequest {
    plan_id: String,
    item_id: String,
}

#[derive(Clone, Debug)]
struct ReviewedCleanupLocation {
    path: PathBuf,
    expected_identity: FileIdentity,
    expected_final_path: PathBuf,
}

/// User-visible, non-authorizing plan item summary.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CleanupPlanItemDto {
    id: String,
    node_id: String,
    display_path: String,
    logical_bytes: String,
    allocated_bytes: Option<String>,
    category: &'static str,
    risk: &'static str,
    selected: bool,
    user_data_acknowledged: bool,
}

/// Current plan state returned to the renderer.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CleanupPlanDto {
    plan_id: String,
    task_id: String,
    revision: String,
    status: &'static str,
    items: Vec<CleanupPlanItemDto>,
}

/// A preview with no executable raw path or adapter capability.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CleanupPreviewDto {
    plan: CleanupPlanDto,
    selected_logical_bytes: String,
    estimated_source_removal_bytes: Option<String>,
    recycle_bin_item_count: usize,
    executable_item_count: usize,
    is_confirmable: bool,
    challenge: String,
    issues: Vec<CleanupPreviewIssueDto>,
}

/// User-safe summary of a blocked candidate.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CleanupPreviewIssueDto {
    item_id: String,
    code: &'static str,
    message: String,
}

/// Confirmation response. The opaque ID authorizes exactly one subsequent Recycle Bin execution.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CleanupConfirmationDto {
    plan: CleanupPlanDto,
    confirmation_id: String,
}

/// Per-item result returned after the Recycle Bin adapter has finished or skipped an item.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CleanupExecutionItemDto {
    item_id: String,
    status: &'static str,
}

/// Truthful completion state for one serialized Cleanup Basket execution.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CleanupExecutionDto {
    plan: CleanupPlanDto,
    succeeded: usize,
    skipped: usize,
    failed: usize,
    cancelled: usize,
    unknown: usize,
    rescan_required: bool,
    rescan: Option<CleanupRescanDto>,
    persistence_degraded: bool,
    items: Vec<CleanupExecutionItemDto>,
}

/// Actual aggregate observed by the read-only rescan started after a completed execution.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CleanupRescanDto {
    status: &'static str,
    logical_bytes: String,
    allocated_bytes: Option<String>,
    previous_logical_bytes: Option<String>,
    previous_allocated_bytes: Option<String>,
    logical_change_bytes: Option<String>,
    allocated_change_bytes: Option<String>,
    volume_available_change_bytes: Option<String>,
    elapsed_ms: String,
}

/// Progress event that names only opaque plan/item IDs and no raw filesystem path.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct CleanupProgressEvent {
    plan_id: String,
    item_id: String,
    status: &'static str,
}

#[tauri::command]
pub(crate) async fn create_cleanup_draft(
    app: AppHandle,
    request: CreateCleanupDraftRequest,
) -> Result<CleanupPlanDto, CleanupCommandError> {
    validate_token(&request.task_id).map_err(|_| CleanupCommandError {
        code: "invalid-task",
        message: "扫描任务标识无效；未建立清理计划。",
    })?;
    tauri::async_runtime::spawn_blocking(move || {
        let candidates = app
            .state::<ScanRegistry>()
            .cleanup_candidates(&request.task_id, &request.node_ids)
            .map_err(CleanupCommandError::from_scan)?;
        let prepared = prepare_candidates(candidates);
        app.state::<CleanupRegistry>()
            .create_draft(request.task_id, prepared)
    })
    .await
    .map_err(|_| CleanupCommandError::internal())?
}

/// Perform a read-only, no-follow preflight before a candidate can become previewable.
///
/// Failures intentionally remain candidates with no trusted final path, so the planner reports a
/// blocker instead of accidentally losing the user's selection or guessing a replacement path.
fn prepare_candidates(
    candidates: Vec<cleanup_engine::CleanupCandidate>,
) -> Vec<cleanup_engine::CleanupCandidate> {
    candidates
        .into_iter()
        .map(|mut candidate| {
            let Ok((metadata, recycle_bin_capability)) =
                windows_integration::inspect_cleanup_candidate(&candidate.raw_path)
            else {
                candidate.expected_final_path = None;
                candidate.guard_path = None;
                candidate.scan_state = ScanState::ChangedDuringScan;
                candidate.recycle_bin_capability = cleanup_engine::RecycleBinCapability::Unknown;
                return candidate;
            };
            candidate.recycle_bin_capability = recycle_bin_capability;
            if metadata.file_identity != candidate.expected_identity {
                candidate.expected_final_path = None;
                candidate.guard_path = None;
                candidate.scan_state = ScanState::ChangedDuringScan;
                return candidate;
            }
            if metadata.reparse_tag.is_some() {
                candidate.expected_final_path = None;
                candidate.guard_path = None;
                candidate.node_type = NodeType::ReparsePoint;
                return candidate;
            }
            let Some(guard_path) = strict_windows_path_text(&metadata.final_path) else {
                candidate.expected_final_path = None;
                candidate.guard_path = None;
                return candidate;
            };
            candidate.expected_final_path = Some(metadata.final_path);
            candidate.guard_path = Some(guard_path);
            candidate
        })
        .collect()
}

/// Convert a Windows path without lossy replacement before giving it to lexical Space Guard.
fn strict_windows_path_text(path: &Path) -> Option<String> {
    use std::os::windows::ffi::OsStrExt;

    char::decode_utf16(path.as_os_str().encode_wide())
        .map(Result::ok)
        .collect()
}

#[tauri::command]
pub(crate) fn revise_cleanup_draft(
    cleanup_registry: State<'_, CleanupRegistry>,
    request: ReviseCleanupDraftRequest,
) -> Result<CleanupPlanDto, CleanupCommandError> {
    cleanup_registry.revise(request)
}

#[tauri::command]
pub(crate) fn preview_cleanup_plan(
    cleanup_registry: State<'_, CleanupRegistry>,
    request: PreviewCleanupPlanRequest,
) -> Result<CleanupPreviewDto, CleanupCommandError> {
    cleanup_registry.preview(request)
}

#[tauri::command]
pub(crate) fn confirm_cleanup_plan(
    scan_registry: State<'_, ScanRegistry>,
    cleanup_registry: State<'_, CleanupRegistry>,
    request: ConfirmCleanupPlanRequest,
) -> Result<CleanupConfirmationDto, CleanupCommandError> {
    cleanup_registry.ensure_plan_scan_current(&request.plan_id, scan_registry.inner())?;
    cleanup_registry.confirm(request)
}

#[tauri::command]
pub(crate) async fn execute_cleanup_plan(
    app: AppHandle,
    request: ExecuteCleanupPlanRequest,
) -> Result<CleanupExecutionDto, CleanupCommandError> {
    let execution_app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        execution_app
            .state::<CleanupRegistry>()
            .execute(Some(&execution_app), request)
    })
    .await
    .map_err(|_| CleanupCommandError::internal())?
}

#[tauri::command]
pub(crate) fn cancel_cleanup_execution(
    cleanup_registry: State<'_, CleanupRegistry>,
    request: CancelCleanupExecutionRequest,
) -> Result<(), CleanupCommandError> {
    cleanup_registry.cancel_execution(request)
}

#[tauri::command]
pub(crate) async fn open_cleanup_item_location(
    cleanup_registry: State<'_, CleanupRegistry>,
    request: OpenCleanupItemLocationRequest,
) -> Result<(), CleanupCommandError> {
    let location = cleanup_registry.reviewed_location(request)?;
    tauri::async_runtime::spawn_blocking(move || {
        windows_integration::reveal_reviewed_path(
            &location.path,
            location.expected_identity,
            &location.expected_final_path,
        )
        .map_err(CleanupCommandError::from_reveal)
    })
    .await
    .map_err(|_| CleanupCommandError::internal())?
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct DraftProposalActionRequest {
    draft_id: String,
}

/// 桌面端待审外部草案的摘要 DTO（仅用于呈现，不具任何执行授权）。
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CleanupDraftProposalItemDto {
    proposed_item_id: String,
    target_path: String,
    reason: String,
    evidence_tags: Vec<String>,
}

/// 桌面端待审外部草案信封 DTO。
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CleanupDraftProposalDto {
    draft_id: String,
    source_agent: String,
    created_at_unix_ms: String,
    root_display_label: String,
    title: String,
    summary: String,
    status: &'static str,
    item_count: usize,
    items: Vec<CleanupDraftProposalItemDto>,
}

/// 单项外部草案说明（用于导入后在 Cleanup Basket 中显示来源与理由，绝不覆盖服务端风险判断）。
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ImportedDraftItemNoteDto {
    node_id: String,
    reason: String,
    evidence_tags: Vec<String>,
}

/// 导入外部草案时未能绑定当前扫描的跳过项说明。
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ImportedDraftSkippedItemDto {
    proposed_item_id: String,
    target_path: String,
    code: &'static str,
}

/// 导入外部 Draft-only 草案的结果：已重新绑定当前真实 `ScanTree` 并创建标准 Draft 计划。
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ImportCleanupDraftResponseDto {
    draft_id: String,
    source_agent: String,
    title: String,
    summary: String,
    plan: CleanupPlanDto,
    item_notes: Vec<ImportedDraftItemNoteDto>,
    skipped_items: Vec<ImportedDraftSkippedItemDto>,
}

#[tauri::command]
pub(crate) async fn list_cleanup_draft_inbox(
    app: AppHandle,
) -> Result<Vec<CleanupDraftProposalDto>, CleanupCommandError> {
    tauri::async_runtime::spawn_blocking(move || app.state::<CleanupRegistry>().list_draft_inbox())
        .await
        .map_err(|_| CleanupCommandError::internal())?
}

#[tauri::command]
pub(crate) async fn import_cleanup_draft_proposal(
    app: AppHandle,
    request: DraftProposalActionRequest,
) -> Result<ImportCleanupDraftResponseDto, CleanupCommandError> {
    validate_token(&request.draft_id).map_err(|_| CleanupCommandError {
        code: "invalid-draft-id",
        message: "外部清理草案标识无效。",
    })?;
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<CleanupRegistry>()
            .import_draft_proposal(app.state::<ScanRegistry>().inner(), &request.draft_id)
    })
    .await
    .map_err(|_| CleanupCommandError::internal())?
}

#[tauri::command]
pub(crate) async fn dismiss_cleanup_draft_proposal(
    app: AppHandle,
    request: DraftProposalActionRequest,
) -> Result<(), CleanupCommandError> {
    validate_token(&request.draft_id).map_err(|_| CleanupCommandError {
        code: "invalid-draft-id",
        message: "外部清理草案标识无效。",
    })?;
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<CleanupRegistry>()
            .dismiss_draft_proposal(&request.draft_id)
    })
    .await
    .map_err(|_| CleanupCommandError::internal())?
}

/// 保证执行锁（`active_execution_plan_id`）在整个回收站执行及局部复扫完成后才释放。
struct ActiveExecutionGuard<'a> {
    registry: &'a CleanupRegistry,
}

impl Drop for ActiveExecutionGuard<'_> {
    fn drop(&mut self) {
        if let Ok(mut state) = self.registry.inner.lock() {
            state.active_execution_plan_id = None;
        }
    }
}

impl CleanupRegistry {
    fn create_draft(
        &self,
        task_id: String,
        candidates: Vec<cleanup_engine::CleanupCandidate>,
    ) -> Result<CleanupPlanDto, CleanupCommandError> {
        let mut state = self
            .inner
            .lock()
            .map_err(|_| CleanupCommandError::internal())?;
        state.next_plan_number = state
            .next_plan_number
            .checked_add(1)
            .ok_or_else(CleanupCommandError::internal)?;
        let plan_id = CleanupPlanId::new(format!("cleanup-plan-{:08}", state.next_plan_number))
            .map_err(CleanupCommandError::from_plan)?;
        let plan = self
            .planner
            .create_draft(plan_id, task_id, 1, candidates)
            .map_err(CleanupCommandError::from_plan)?;
        let dto = plan_to_dto(&plan);
        state.plans.insert(
            dto.plan_id.clone(),
            ManagedPlan {
                plan,
                confirmation_id: None,
                operations: Vec::new(),
                cancellation: None,
            },
        );
        prune_retained_plans(&mut state);
        Ok(dto)
    }

    fn ensure_plan_scan_current(
        &self,
        plan_id: &str,
        scan_registry: &ScanRegistry,
    ) -> Result<(), CleanupCommandError> {
        let mut state = self
            .inner
            .lock()
            .map_err(|_| CleanupCommandError::internal())?;
        let Some(managed) = state.plans.get_mut(plan_id) else {
            return Ok(());
        };
        if !scan_registry.is_current_cleanup_task(&managed.plan.scan_task_id) {
            let _ = self.planner.expire(&mut managed.plan);
            managed.confirmation_id = None;
            managed.operations.clear();
            return Err(CleanupCommandError {
                code: "stale-cleanup-plan",
                message: "原扫描已过期或已有新扫描；请基于最新扫描重新建立预演。",
            });
        }
        Ok(())
    }

    fn list_draft_inbox(&self) -> Result<Vec<CleanupDraftProposalDto>, CleanupCommandError> {
        let Some(inbox) = self.draft_inbox.as_ref() else {
            return Ok(Vec::new());
        };
        let drafts = inbox.list().map_err(draft_inbox_error)?;
        Ok(drafts
            .into_iter()
            .filter(|draft| draft.status == CleanupDraftProposalStatus::PendingUserReview)
            .map(proposal_to_dto)
            .collect())
    }

    fn dismiss_draft_proposal(&self, draft_id: &str) -> Result<(), CleanupCommandError> {
        let Some(inbox) = self.draft_inbox.as_ref() else {
            return Err(CleanupCommandError {
                code: "draft-inbox-unavailable",
                message: "本地草案队列不可用。",
            });
        };
        inbox
            .update_status(draft_id, CleanupDraftProposalStatus::Dismissed)
            .map_err(draft_inbox_error)?;
        Ok(())
    }

    fn import_draft_proposal(
        &self,
        scan_registry: &ScanRegistry,
        draft_id: &str,
    ) -> Result<ImportCleanupDraftResponseDto, CleanupCommandError> {
        let Some(inbox) = self.draft_inbox.as_ref() else {
            return Err(CleanupCommandError {
                code: "draft-inbox-unavailable",
                message: "本地草案队列不可用。",
            });
        };
        let proposal = inbox.get(draft_id).map_err(draft_inbox_error)?;
        if proposal.status != CleanupDraftProposalStatus::PendingUserReview {
            return Err(CleanupCommandError {
                code: "draft-not-pending",
                message: "该外部草案已被处理或已过期。",
            });
        }
        let (task_id, tree) = scan_registry
            .current_cleanup_tree()
            .ok_or(CleanupCommandError {
                code: "scan-required-for-draft",
                message: "请先在 SlothSpace 中完成对应目录扫描，再导入外部清理草案。",
            })?;
        let Some(expected_root) = proposal
            .root_identity
            .as_ref()
            .and_then(|identity| identity.to_file_identity())
        else {
            return Err(CleanupCommandError {
                code: "draft-root-identity-required",
                message: "外部清理草案缺少有效的扫描根身份锚点，已安全拒绝导入。",
            });
        };
        let actual_root = tree.root_node().and_then(|node| node.file_id);
        if actual_root != Some(expected_root) {
            return Err(CleanupCommandError {
                code: "draft-root-mismatch",
                message: "当前扫描范围与外部草案来源目录不一致；请先扫描同一目录后再导入。",
            });
        }

        let mut matched_node_ids = Vec::new();
        let mut seen_node_ids = BTreeSet::new();
        let mut item_notes = Vec::new();
        let mut skipped_items = Vec::new();

        for item in &proposal.items {
            let Some(node) = tree.find_complete_node_by_path(Path::new(&item.target_path)) else {
                skipped_items.push(ImportedDraftSkippedItemDto {
                    proposed_item_id: item.proposed_item_id.clone(),
                    target_path: item.target_path.clone(),
                    code: "not-in-current-scan",
                });
                continue;
            };
            // 强制核验文件身份（草案必须附带与当前扫描一致的 FileIdentity，杜绝同名替换欺骗）。
            let identity_ok = match item
                .expected_identity
                .as_ref()
                .and_then(|value| value.to_file_identity())
            {
                Some(expected) => node.file_id == Some(expected),
                None => false,
            };
            if !identity_ok {
                skipped_items.push(ImportedDraftSkippedItemDto {
                    proposed_item_id: item.proposed_item_id.clone(),
                    target_path: item.target_path.clone(),
                    code: "identity-mismatch",
                });
                continue;
            }
            if node.parent_id.is_none() || node.node_type == NodeType::ReparsePoint {
                skipped_items.push(ImportedDraftSkippedItemDto {
                    proposed_item_id: item.proposed_item_id.clone(),
                    target_path: item.target_path.clone(),
                    code: "ineligible-target",
                });
                continue;
            }
            let node_id_str = node.id.0.to_string();
            if seen_node_ids.insert(node_id_str.clone()) {
                matched_node_ids.push(node_id_str.clone());
                item_notes.push(ImportedDraftItemNoteDto {
                    node_id: node_id_str,
                    reason: item.reason.clone(),
                    evidence_tags: item.evidence_tags.clone(),
                });
            }
        }

        if matched_node_ids.is_empty() {
            return Err(CleanupCommandError {
                code: "draft-no-matching-targets",
                message: "外部草案中的所有项目均未能与当前扫描结果核验匹配；未导入任何项。",
            });
        }

        let candidates = scan_registry
            .cleanup_candidates(&task_id, &matched_node_ids)
            .map_err(CleanupCommandError::from_scan)?;
        let prepared = prepare_candidates(candidates);
        let plan = self.create_draft(task_id, prepared)?;
        let _ = self.operation_log.record(
            &plan.plan_id,
            "draft-import",
            "agent-draft-imported",
            "draft",
            Some(draft_id),
        );
        inbox
            .update_status(draft_id, CleanupDraftProposalStatus::Imported)
            .map_err(draft_inbox_error)?;

        Ok(ImportCleanupDraftResponseDto {
            draft_id: proposal.draft_id,
            source_agent: proposal.source_agent,
            title: proposal.title,
            summary: proposal.summary,
            plan,
            item_notes,
            skipped_items,
        })
    }

    fn revise(
        &self,
        request: ReviseCleanupDraftRequest,
    ) -> Result<CleanupPlanDto, CleanupCommandError> {
        let expected_revision = parse_revision(&request.expected_revision)?;
        validate_token(&request.plan_id).map_err(|_| CleanupCommandError {
            code: "invalid-cleanup-id",
            message: "清理计划标识无效。",
        })?;
        let mut state = self
            .inner
            .lock()
            .map_err(|_| CleanupCommandError::internal())?;
        let managed = state
            .plans
            .get_mut(&request.plan_id)
            .ok_or(CleanupCommandError {
                code: "unknown-cleanup-plan",
                message: "清理计划已过期；请从当前扫描重新添加项目。",
            })?;
        match request.change {
            CleanupDraftChangeRequest::SetSelected { item_id, selected } => {
                let item_id =
                    CleanupPlanItemId::new(item_id).map_err(CleanupCommandError::from_plan)?;
                self.planner
                    .set_selected(&mut managed.plan, expected_revision, &item_id, selected)
                    .map_err(CleanupCommandError::from_plan)?;
            }
            CleanupDraftChangeRequest::SetUserDataAcknowledged {
                item_id,
                acknowledged,
            } => {
                let item_id =
                    CleanupPlanItemId::new(item_id).map_err(CleanupCommandError::from_plan)?;
                self.planner
                    .set_user_data_acknowledged(
                        &mut managed.plan,
                        expected_revision,
                        &item_id,
                        acknowledged,
                    )
                    .map_err(CleanupCommandError::from_plan)?;
            }
        }
        managed.confirmation_id = None;
        managed.operations.clear();
        managed.cancellation = None;
        Ok(plan_to_dto(&managed.plan))
    }

    fn preview(
        &self,
        request: PreviewCleanupPlanRequest,
    ) -> Result<CleanupPreviewDto, CleanupCommandError> {
        let expected_revision = parse_revision(&request.expected_revision)?;
        validate_token(&request.plan_id).map_err(|_| CleanupCommandError {
            code: "invalid-cleanup-id",
            message: "清理计划标识无效。",
        })?;
        let mut state = self
            .inner
            .lock()
            .map_err(|_| CleanupCommandError::internal())?;
        let challenge_number = state
            .next_confirmation_number
            .checked_add(1)
            .ok_or_else(CleanupCommandError::internal)?;
        state.next_confirmation_number = challenge_number;
        let challenge = format!("cleanup-confirm-{challenge_number:08}");
        let managed = state
            .plans
            .get_mut(&request.plan_id)
            .ok_or(CleanupCommandError {
                code: "unknown-cleanup-plan",
                message: "清理计划已过期；请从当前扫描重新添加项目。",
            })?;
        let preview = self
            .planner
            .preview(&mut managed.plan, expected_revision, challenge.clone())
            .map_err(CleanupCommandError::from_plan)?;
        managed.confirmation_id = None;
        managed.operations.clear();
        managed.cancellation = None;
        Ok(preview_to_dto(&managed.plan, preview, challenge))
    }

    fn confirm(
        &self,
        request: ConfirmCleanupPlanRequest,
    ) -> Result<CleanupConfirmationDto, CleanupCommandError> {
        let expected_revision = parse_revision(&request.expected_revision)?;
        validate_token(&request.plan_id).map_err(|_| CleanupCommandError {
            code: "invalid-cleanup-id",
            message: "清理计划标识无效。",
        })?;
        validate_token(&request.challenge).map_err(|_| CleanupCommandError {
            code: "invalid-cleanup-confirmation",
            message: "确认标识无效；请重新检查计划。",
        })?;
        let mut state = self
            .inner
            .lock()
            .map_err(|_| CleanupCommandError::internal())?;
        let confirmation_number = state
            .next_confirmation_number
            .checked_add(1)
            .ok_or_else(CleanupCommandError::internal)?;
        state.next_confirmation_number = confirmation_number;
        let confirmation_id = format!("cleanup-confirmed-{confirmation_number:08}");
        let managed = state
            .plans
            .get_mut(&request.plan_id)
            .ok_or(CleanupCommandError {
                code: "unknown-cleanup-plan",
                message: "清理计划已过期；请从当前扫描重新添加项目。",
            })?;
        let operations = self
            .planner
            .confirm(&mut managed.plan, expected_revision, &request.challenge)
            .map_err(CleanupCommandError::from_plan)?;
        managed.confirmation_id = Some(confirmation_id.clone());
        managed.operations = operations;
        managed.cancellation = None;
        Ok(CleanupConfirmationDto {
            plan: plan_to_dto(&managed.plan),
            confirmation_id,
        })
    }

    fn execute(
        &self,
        app: Option<&AppHandle>,
        request: ExecuteCleanupPlanRequest,
    ) -> Result<CleanupExecutionDto, CleanupCommandError> {
        validate_token(&request.plan_id).map_err(|_| CleanupCommandError {
            code: "invalid-cleanup-id",
            message: "清理计划标识无效；未执行任何文件操作。",
        })?;
        validate_token(&request.confirmation_id).map_err(|_| CleanupCommandError {
            code: "invalid-cleanup-confirmation",
            message: "确认标识无效；未执行任何文件操作。",
        })?;

        if let Some(app) = app {
            self.ensure_plan_scan_current(&request.plan_id, app.state::<ScanRegistry>().inner())?;
        }

        let (operations, cancellation, source_task_id) = {
            let mut state = self
                .inner
                .lock()
                .map_err(|_| CleanupCommandError::internal())?;
            if state.active_execution_plan_id.is_some() {
                return Err(CleanupCommandError {
                    code: "cleanup-execution-busy",
                    message: "另一个清理计划正在处理；请等待当前系统操作结束。",
                });
            }
            let prepared = {
                let managed = state
                    .plans
                    .get_mut(&request.plan_id)
                    .ok_or(CleanupCommandError {
                        code: "unknown-cleanup-plan",
                        message: "清理计划已过期；请从当前扫描重新添加项目。",
                    })?;
                if managed.confirmation_id.as_deref() != Some(request.confirmation_id.as_str()) {
                    return Err(CleanupCommandError {
                        code: "invalid-cleanup-confirmation",
                        message: "确认已失效；请重新检查计划。",
                    });
                }
                if managed.operations.is_empty() {
                    return Err(CleanupCommandError {
                        code: "cleanup-empty-operation",
                        message: "当前确认不包含可执行项目；未执行任何文件操作。",
                    });
                }
                // The durable intent rows are committed before the plan can enter Executing and
                // before any adapter call. A process interruption can therefore be recovered as
                // an explicitly unknown outcome rather than silently presented as success.
                self.operation_log
                    .record_pending(&managed.plan, &managed.operations)
                    .map_err(|_| CleanupCommandError::internal())?;
                let revision = managed.plan.revision;
                self.planner
                    .begin_execution(&mut managed.plan, revision)
                    .map_err(CleanupCommandError::from_plan)?;
                let cancellation = CancellationToken::default();
                managed.cancellation = Some(cancellation.clone());
                (
                    managed.operations.clone(),
                    cancellation,
                    managed.plan.scan_task_id.clone(),
                )
            };
            state.active_execution_plan_id = Some(request.plan_id.clone());
            prepared
        };
        let _active_guard = ActiveExecutionGuard { registry: self };

        let volume_available_before = cleanup_volume_available(app, &source_task_id);
        let mut results = Vec::with_capacity(operations.len());
        let mut persistence_degraded = false;
        let mut stop_scheduling = false;
        for operation in &operations {
            let item_id = operation.item_id().clone();
            let (status, outcome_code) = if stop_scheduling || cancellation.is_cancelled() {
                (
                    CleanupItemExecutionStatus::Cancelled,
                    "cancelled-before-start",
                )
            } else if self.operation_log.record_running(operation).is_err() {
                // Do not make a destructive call if the mandatory pre-operation status cannot be
                // persisted. Remaining work is cooperatively cancelled without touching it.
                persistence_degraded = true;
                stop_scheduling = true;
                (CleanupItemExecutionStatus::Failed, "audit-write-failed")
            } else {
                emit_cleanup_progress(app, operation, &item_id, "running");
                match self.recycler.recycle(operation) {
                    Ok(RecycleBinOutcome::Recycled) => {
                        (CleanupItemExecutionStatus::Succeeded, "recycled")
                    }
                    Ok(RecycleBinOutcome::Aborted) => {
                        stop_scheduling = true;
                        (CleanupItemExecutionStatus::Cancelled, "shell-aborted")
                    }
                    Err(RecycleBinError::TargetUnavailable) => {
                        (CleanupItemExecutionStatus::Skipped, "target-unavailable")
                    }
                    Err(RecycleBinError::UnsupportedFilesystem) => (
                        CleanupItemExecutionStatus::Skipped,
                        "unsupported-filesystem",
                    ),
                    Err(RecycleBinError::IdentityChanged) => {
                        (CleanupItemExecutionStatus::Skipped, "identity-changed")
                    }
                    Err(RecycleBinError::ReparsePointDetected) => {
                        (CleanupItemExecutionStatus::Skipped, "reparse-detected")
                    }
                    Err(RecycleBinError::ObjectKindChanged) => {
                        (CleanupItemExecutionStatus::Skipped, "object-kind-changed")
                    }
                    Err(RecycleBinError::FinalPathChanged) => {
                        (CleanupItemExecutionStatus::Skipped, "final-path-changed")
                    }
                    Err(RecycleBinError::PlatformFailure { .. }) => {
                        (CleanupItemExecutionStatus::Failed, "platform-failure")
                    }
                    Err(RecycleBinError::UnsupportedPlatform) => {
                        (CleanupItemExecutionStatus::Failed, "unsupported-platform")
                    }
                }
            };
            let result = CleanupItemExecutionResult {
                item_id: item_id.clone(),
                status,
            };
            if self
                .operation_log
                .record_terminal(operation, status, outcome_code)
                .is_err()
            {
                persistence_degraded = true;
            }
            emit_cleanup_progress(app, operation, &item_id, execution_status_label(status));
            results.push(result);
        }

        let (plan, summary) = {
            let mut state = self
                .inner
                .lock()
                .map_err(|_| CleanupCommandError::internal())?;
            let managed = state
                .plans
                .get_mut(&request.plan_id)
                .ok_or_else(CleanupCommandError::internal)?;
            let summary = self
                .planner
                .finish_execution(&mut managed.plan, &results)
                .map_err(CleanupCommandError::from_plan)?;
            managed.confirmation_id = None;
            managed.cancellation = None;
            (plan_to_dto(&managed.plan), summary)
        };
        if self
            .operation_log
            .record_summary(&plan.plan_id, &summary)
            .is_err()
        {
            persistence_degraded = true;
        }
        let successful_items = results
            .iter()
            .filter(|result| result.status == CleanupItemExecutionStatus::Succeeded)
            .map(|result| result.item_id.as_str().to_string())
            .collect::<BTreeSet<_>>();
        let rescan = post_cleanup_rescan(
            app,
            &plan.task_id,
            &operations,
            &successful_items,
            volume_available_before,
        );
        if let Some(rescan) = &rescan {
            if self
                .operation_log
                .record_rescan(&plan.plan_id, rescan)
                .is_err()
            {
                persistence_degraded = true;
            }
        }
        Ok(execution_to_dto(
            plan,
            summary,
            results,
            persistence_degraded,
            rescan,
        ))
    }

    fn cancel_execution(
        &self,
        request: CancelCleanupExecutionRequest,
    ) -> Result<(), CleanupCommandError> {
        validate_token(&request.plan_id).map_err(|_| CleanupCommandError {
            code: "invalid-cleanup-id",
            message: "清理计划标识无效。",
        })?;
        let state = self
            .inner
            .lock()
            .map_err(|_| CleanupCommandError::internal())?;
        let managed = state
            .plans
            .get(&request.plan_id)
            .ok_or(CleanupCommandError {
                code: "unknown-cleanup-plan",
                message: "清理计划已过期；无法取消。",
            })?;
        let cancellation = managed.cancellation.as_ref().ok_or(CleanupCommandError {
            code: "cleanup-not-executing",
            message: "当前清理计划没有正在执行的项目。",
        })?;
        cancellation.cancel();
        Ok(())
    }

    fn reviewed_location(
        &self,
        request: OpenCleanupItemLocationRequest,
    ) -> Result<ReviewedCleanupLocation, CleanupCommandError> {
        validate_token(&request.plan_id).map_err(|_| CleanupCommandError {
            code: "invalid-cleanup-id",
            message: "清理计划标识无效。",
        })?;
        validate_token(&request.item_id).map_err(|_| CleanupCommandError {
            code: "invalid-cleanup-id",
            message: "清理项目标识无效。",
        })?;
        let state = self
            .inner
            .lock()
            .map_err(|_| CleanupCommandError::internal())?;
        let managed = state
            .plans
            .get(&request.plan_id)
            .ok_or(CleanupCommandError {
                code: "unknown-cleanup-plan",
                message: "清理计划已过期；请从当前扫描重新添加项目。",
            })?;
        if managed.plan.status == CleanupPlanStatus::Executing {
            return Err(CleanupCommandError {
                code: "cleanup-plan-state",
                message: "项目正在处理；请等待当前系统操作返回后再打开位置。",
            });
        }
        let item = managed
            .plan
            .items
            .iter()
            .find(|item| item.id.as_str() == request.item_id)
            .ok_or(CleanupCommandError {
                code: "unknown-cleanup-item",
                message: "该清理项目已不存在；请重新检查计划。",
            })?;
        let expected_identity = item
            .candidate
            .expected_identity
            .ok_or(CleanupCommandError {
                code: "cleanup-location-unverified",
                message: "该项目身份无法验证；请重新扫描后再打开位置。",
            })?;
        let expected_final_path =
            item.candidate
                .expected_final_path
                .clone()
                .ok_or(CleanupCommandError {
                    code: "cleanup-location-unverified",
                    message: "该项目位置无法验证；请重新扫描后再打开位置。",
                })?;
        Ok(ReviewedCleanupLocation {
            path: item.candidate.raw_path.clone(),
            expected_identity,
            expected_final_path,
        })
    }
}

fn emit_cleanup_progress(
    app: Option<&AppHandle>,
    operation: &ValidatedRecycleOperation,
    item_id: &CleanupPlanItemId,
    status: &'static str,
) {
    if let Some(app) = app {
        let _ = app.emit(
            "cleanup-progress",
            CleanupProgressEvent {
                plan_id: operation.plan_id().as_str().to_string(),
                item_id: item_id.as_str().to_string(),
                status,
            },
        );
    }
}

fn post_cleanup_rescan(
    app: Option<&AppHandle>,
    source_task_id: &str,
    operations: &[ValidatedRecycleOperation],
    successful_items: &BTreeSet<String>,
    volume_available_before: Option<u64>,
) -> Option<CleanupRescanDto> {
    let app = app?;
    if successful_items.is_empty() {
        return None;
    }
    let source_root = app
        .state::<ScanRegistry>()
        .cleanup_rescan_root(source_task_id)
        .ok()?;
    let affected_targets = operations
        .iter()
        .filter(|operation| successful_items.contains(operation.item_id().as_str()))
        .map(|operation| operation.raw_path().to_path_buf())
        .collect::<Vec<_>>();
    let root = narrowest_affected_root(&source_root, &affected_targets);
    // 若受影响范围在原扫描中预估超过自动复扫上限（如跨顶级目录回退到整盘），
    // 不执行无进度同步全盘扫描，直接交由 UI 提示用户点击带进度重扫。
    if app
        .state::<ScanRegistry>()
        .cleanup_range_entry_estimate(source_task_id, &root)
        .is_some_and(|estimate| estimate > MAX_AUTO_RESCAN_ENTRIES)
    {
        return None;
    }
    let previous = app
        .state::<ScanRegistry>()
        .cleanup_range_observation(source_task_id, &root)
        .ok();
    let started = Instant::now();
    let engine = ScanEngine::new(WindowsReadOnlyScanSource::default(), ScanLimits::default());
    let cancellation = CancellationToken::default();
    let mut discard_events = |_| {};
    let summary = engine.scan(
        &ScanRequest::safe_default(root),
        &cancellation,
        &mut discard_events,
    );
    let status = post_rescan_status_label(summary.status);
    let comparison_is_complete = summary.status == ScanTerminalStatus::Completed;
    let volume_available_after = windows_integration::volume_available_bytes(&source_root).ok();
    Some(CleanupRescanDto {
        status,
        logical_bytes: summary.logical_bytes_seen.to_string(),
        allocated_bytes: summary.allocated_size.map(|bytes| bytes.to_string()),
        previous_logical_bytes: previous.map(|value| value.logical_bytes.to_string()),
        previous_allocated_bytes: previous
            .and_then(|value| value.allocated_bytes)
            .map(|bytes| bytes.to_string()),
        logical_change_bytes: comparison_is_complete
            .then(|| {
                previous.map(|value| {
                    signed_byte_change(value.logical_bytes, summary.logical_bytes_seen)
                })
            })
            .flatten(),
        allocated_change_bytes: comparison_is_complete
            .then(|| {
                previous
                    .and_then(|value| value.allocated_bytes)
                    .zip(summary.allocated_size)
                    .map(|(before, after)| signed_byte_change(before, after))
            })
            .flatten(),
        volume_available_change_bytes: volume_available_before
            .zip(volume_available_after)
            .map(|(before, after)| signed_byte_change(before, after)),
        elapsed_ms: u64::try_from(started.elapsed().as_millis())
            .unwrap_or(u64::MAX)
            .to_string(),
    })
}

fn cleanup_volume_available(app: Option<&AppHandle>, source_task_id: &str) -> Option<u64> {
    let source_root = app?
        .state::<ScanRegistry>()
        .cleanup_rescan_root(source_task_id)
        .ok()?;
    windows_integration::volume_available_bytes(&source_root).ok()
}

fn signed_byte_change(before: u64, after: u64) -> String {
    (i128::from(after) - i128::from(before)).to_string()
}

/// Return the narrowest common existing parent that is still inside the user-authorized scan
/// root. Ambiguous or external-looking paths deliberately fall back to the original read-only
/// root instead of widening a mutation capability or guessing a replacement location.
fn narrowest_affected_root(
    source_root: &Path,
    affected_targets: &[std::path::PathBuf],
) -> std::path::PathBuf {
    let Some(first_target) = affected_targets.first() else {
        return source_root.to_path_buf();
    };
    let Some(first_parent) = first_target.parent() else {
        return source_root.to_path_buf();
    };
    if !first_parent.starts_with(source_root) {
        return source_root.to_path_buf();
    }
    let mut common = first_parent.to_path_buf();
    for target in &affected_targets[1..] {
        let Some(parent) = target.parent() else {
            return source_root.to_path_buf();
        };
        if !parent.starts_with(source_root) {
            return source_root.to_path_buf();
        }
        while !parent.starts_with(&common) {
            if !common.pop() {
                return source_root.to_path_buf();
            }
        }
    }
    common
}

fn prune_retained_plans(state: &mut CleanupRegistryState) {
    if state.plans.len() <= MAX_RETAINED_PLANS {
        return;
    }
    let excess = state.plans.len().saturating_sub(MAX_RETAINED_PLANS);
    let removable: Vec<String> = state
        .plans
        .iter()
        .filter(|(id, managed)| {
            state.active_execution_plan_id.as_deref() != Some(id.as_str())
                && !matches!(
                    managed.plan.status,
                    CleanupPlanStatus::Executing | CleanupPlanStatus::Confirmed
                )
        })
        .take(excess)
        .map(|(id, _)| id.clone())
        .collect();
    for id in removable {
        state.plans.remove(&id);
    }
}

fn draft_inbox_error(error: DraftInboxError) -> CleanupCommandError {
    match error {
        DraftInboxError::InvalidIdentifier => CleanupCommandError {
            code: "invalid-draft-id",
            message: "外部清理草案标识无效。",
        },
        DraftInboxError::NotFound => CleanupCommandError {
            code: "unknown-draft-proposal",
            message: "未找到指定的外部清理草案。",
        },
        DraftInboxError::UnsafeInboxLocation => CleanupCommandError {
            code: "unsafe-draft-inbox",
            message: "本地草案目录不安全，已拒绝读取。",
        },
        _ => CleanupCommandError {
            code: "invalid-draft-proposal",
            message: "外部清理草案格式或内容无效，已安全忽略。",
        },
    }
}

fn proposal_to_dto(proposal: CleanupDraftProposalV1) -> CleanupDraftProposalDto {
    let status = match proposal.status {
        CleanupDraftProposalStatus::PendingUserReview => "pending-user-review",
        CleanupDraftProposalStatus::Imported => "imported",
        CleanupDraftProposalStatus::Dismissed => "dismissed",
        CleanupDraftProposalStatus::Expired => "expired",
    };
    CleanupDraftProposalDto {
        draft_id: proposal.draft_id,
        source_agent: proposal.source_agent,
        created_at_unix_ms: proposal.created_at_unix_ms.to_string(),
        root_display_label: proposal.root_display_label,
        title: proposal.title,
        summary: proposal.summary,
        status,
        item_count: proposal.items.len(),
        items: proposal
            .items
            .into_iter()
            .map(|item| CleanupDraftProposalItemDto {
                proposed_item_id: item.proposed_item_id,
                target_path: item.target_path,
                reason: item.reason,
                evidence_tags: item.evidence_tags,
            })
            .collect(),
    }
}

fn post_rescan_status_label(status: ScanTerminalStatus) -> &'static str {
    match status {
        ScanTerminalStatus::Completed => "completed",
        ScanTerminalStatus::Partial => "partial",
        ScanTerminalStatus::Cancelled => "cancelled",
        ScanTerminalStatus::Failed => "failed",
    }
}

/// Minimal SQLite audit trail for Cleanup Basket state transitions.
///
/// It records opaque plan/item IDs and state only; raw paths, display paths, filenames, and file
/// contents never enter the database. Incomplete rows are converted to `unknown` on startup.
struct CleanupOperationLog {
    database: LocalSqliteDatabase,
}

impl CleanupOperationLog {
    fn in_memory() -> io::Result<Self> {
        Self::from_database(LocalSqliteDatabase::open(Path::new(":memory:"))?)
    }

    fn open(path: &Path) -> io::Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        Self::from_database(LocalSqliteDatabase::open(path)?)
    }

    fn from_database(database: LocalSqliteDatabase) -> io::Result<Self> {
        database.execute_batch(include_str!("../migrations/0001_cleanup_operation_log.sql"))?;
        database.execute_batch(&format!(
            "INSERT OR IGNORE INTO schema_migrations (version, applied_at_unix_ms) VALUES (1, {});",
            unix_millis()
        ))?;
        // A pending/running row means process termination or a failed handoff interrupted the
        // operation. It is never promoted to success without a later scan.
        database.execute_batch(
            "UPDATE cleanup_operation_log
             SET event = 'recovered-after-interruption', status = 'unknown', outcome_code = 'interrupted'
             WHERE status IN ('pending', 'running');",
        )?;
        Ok(Self { database })
    }

    fn record_pending(
        &self,
        plan: &CleanupPlan,
        operations: &[ValidatedRecycleOperation],
    ) -> io::Result<()> {
        for operation in operations {
            self.record(
                plan.id.as_str(),
                operation.item_id().as_str(),
                "scheduled",
                "pending",
                None,
            )?;
        }
        Ok(())
    }

    fn record_running(&self, operation: &ValidatedRecycleOperation) -> io::Result<()> {
        self.record(
            operation.plan_id().as_str(),
            operation.item_id().as_str(),
            "execution-started",
            "running",
            None,
        )
    }

    fn record_terminal(
        &self,
        operation: &ValidatedRecycleOperation,
        status: CleanupItemExecutionStatus,
        outcome_code: &str,
    ) -> io::Result<()> {
        self.record(
            operation.plan_id().as_str(),
            operation.item_id().as_str(),
            "execution-finished",
            execution_status_label(status),
            Some(outcome_code),
        )
    }

    fn record_summary(&self, plan_id: &str, summary: &CleanupExecutionSummary) -> io::Result<()> {
        self.record(
            plan_id,
            "plan-summary",
            "execution-summary",
            plan_status_label(summary.status),
            Some(plan_status_label(summary.status)),
        )
    }

    fn record_rescan(&self, plan_id: &str, rescan: &CleanupRescanDto) -> io::Result<()> {
        let allocated = match rescan.allocated_bytes.as_deref() {
            Some(value) => format!("'{}'", audit_sql_text(value)?),
            None => "NULL".to_string(),
        };
        self.database.execute_batch(&format!(
            "INSERT INTO cleanup_rescan_log \
             (plan_id, status, logical_bytes, allocated_bytes, elapsed_ms, recorded_at_unix_ms) \
             VALUES ('{}', '{}', '{}', {}, {}, {});",
            audit_sql_text(plan_id)?,
            audit_sql_text(rescan.status)?,
            audit_sql_text(&rescan.logical_bytes)?,
            allocated,
            audit_sql_text(&rescan.elapsed_ms)?,
            unix_millis(),
        ))
    }

    fn record(
        &self,
        plan_id: &str,
        item_id: &str,
        event: &str,
        status: &str,
        outcome_code: Option<&str>,
    ) -> io::Result<()> {
        let outcome = match outcome_code {
            Some(value) => format!("'{}'", audit_sql_text(value)?),
            None => "NULL".to_string(),
        };
        self.database.execute_batch(&format!(
            "INSERT INTO cleanup_operation_log \
             (plan_id, item_id, event, status, outcome_code, recorded_at_unix_ms) \
             VALUES ('{}', '{}', '{}', '{}', {}, {});",
            audit_sql_text(plan_id)?,
            audit_sql_text(item_id)?,
            audit_sql_text(event)?,
            audit_sql_text(status)?,
            outcome,
            unix_millis(),
        ))
    }

    #[cfg(test)]
    fn count(&self) -> usize {
        usize::try_from(
            self.database
                .query_i64("SELECT COUNT(*) FROM cleanup_operation_log;")
                .expect("test log count"),
        )
        .expect("nonnegative log count")
    }
}

fn audit_sql_text(value: &str) -> io::Result<&str> {
    (!value.is_empty()
        && value.len() <= 128
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_')))
    .then_some(value)
    .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "invalid cleanup audit token"))
}

fn unix_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|duration| i64::try_from(duration.as_millis()).ok())
        .unwrap_or(0)
}

fn execution_to_dto(
    plan: CleanupPlanDto,
    summary: CleanupExecutionSummary,
    results: Vec<CleanupItemExecutionResult>,
    persistence_degraded: bool,
    rescan: Option<CleanupRescanDto>,
) -> CleanupExecutionDto {
    let rescan_required = summary.succeeded > 0
        && rescan
            .as_ref()
            .is_none_or(|observation| observation.status != "completed");
    CleanupExecutionDto {
        plan,
        succeeded: summary.succeeded,
        skipped: summary.skipped,
        failed: summary.failed,
        cancelled: summary.cancelled,
        unknown: summary.unknown,
        // A Shell result is only point-in-time feedback. When the original scan root is still
        // available, the executor performs a bounded read-only rescan; otherwise the UI must
        // request a new user-approved scan before presenting allocation as truth.
        rescan_required,
        rescan,
        persistence_degraded,
        items: results
            .into_iter()
            .map(|result| CleanupExecutionItemDto {
                item_id: result.item_id.as_str().to_string(),
                status: execution_status_label(result.status),
            })
            .collect(),
    }
}

fn execution_status_label(status: CleanupItemExecutionStatus) -> &'static str {
    match status {
        CleanupItemExecutionStatus::Pending => "pending",
        CleanupItemExecutionStatus::Running => "running",
        CleanupItemExecutionStatus::Succeeded => "succeeded",
        CleanupItemExecutionStatus::Skipped => "skipped",
        CleanupItemExecutionStatus::Failed => "failed",
        CleanupItemExecutionStatus::Cancelled => "cancelled",
        CleanupItemExecutionStatus::Unknown => "unknown",
    }
}

fn plan_to_dto(plan: &CleanupPlan) -> CleanupPlanDto {
    CleanupPlanDto {
        plan_id: plan.id.as_str().to_string(),
        task_id: plan.scan_task_id.clone(),
        revision: plan.revision.0.to_string(),
        status: plan_status_label(plan.status),
        items: plan.items.iter().map(item_to_dto).collect(),
    }
}

fn item_to_dto(item: &CleanupPlanItem) -> CleanupPlanItemDto {
    CleanupPlanItemDto {
        id: item.id.as_str().to_string(),
        node_id: item.candidate.node_id.clone(),
        display_path: item.candidate.display_path.clone(),
        logical_bytes: item.candidate.logical_bytes.to_string(),
        allocated_bytes: item
            .candidate
            .allocated_bytes
            .map(|bytes| bytes.to_string()),
        category: category_label(item.candidate.category),
        risk: risk_label(item.candidate.risk),
        selected: item.selected,
        user_data_acknowledged: item.user_data_acknowledged,
    }
}

fn preview_to_dto(
    plan: &CleanupPlan,
    preview: CleanupPlanPreview,
    challenge: String,
) -> CleanupPreviewDto {
    CleanupPreviewDto {
        plan: plan_to_dto(plan),
        selected_logical_bytes: preview.selected_logical_bytes.to_string(),
        estimated_source_removal_bytes: preview
            .estimated_source_removal_bytes
            .map(|bytes| bytes.to_string()),
        recycle_bin_item_count: preview.recycle_bin_item_count,
        executable_item_count: preview.executable_item_count,
        is_confirmable: preview.is_confirmable,
        challenge,
        issues: preview
            .issues
            .into_iter()
            .map(|issue| CleanupPreviewIssueDto {
                item_id: issue.item_id.as_str().to_string(),
                code: preview_issue_label(issue.code),
                message: issue.message,
            })
            .collect(),
    }
}

fn parse_revision(value: &str) -> Result<PlanRevision, CleanupCommandError> {
    if value.is_empty() || value.len() > 20 || !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(CleanupCommandError {
            code: "invalid-cleanup-revision",
            message: "清理计划版本无效；请重新检查计划。",
        });
    }
    let parsed = value.parse::<u64>().map_err(|_| CleanupCommandError {
        code: "invalid-cleanup-revision",
        message: "清理计划版本无效；请重新检查计划。",
    })?;
    if value != parsed.to_string() {
        return Err(CleanupCommandError {
            code: "invalid-cleanup-revision",
            message: "清理计划版本无效；请重新检查计划。",
        });
    }
    Ok(PlanRevision(parsed))
}

fn validate_token(value: &str) -> Result<(), ()> {
    (!value.is_empty()
        && value.len() <= 128
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b':')))
    .then_some(())
    .ok_or(())
}

fn plan_status_label(status: CleanupPlanStatus) -> &'static str {
    match status {
        CleanupPlanStatus::Draft => "draft",
        CleanupPlanStatus::Previewed => "previewed",
        CleanupPlanStatus::Confirmed => "confirmed",
        CleanupPlanStatus::Executing => "executing",
        CleanupPlanStatus::Completed => "completed",
        CleanupPlanStatus::Partial => "partial",
        CleanupPlanStatus::Cancelled => "cancelled",
        CleanupPlanStatus::Failed => "failed",
        CleanupPlanStatus::Unknown => "unknown",
        CleanupPlanStatus::Expired => "expired",
    }
}

fn category_label(category: FileCategory) -> &'static str {
    match category {
        FileCategory::InstalledApplication => "installed-application",
        FileCategory::PortableApplication => "portable-application",
        FileCategory::RegenerableCache => "regenerable-cache",
        FileCategory::UserData => "user-data",
        FileCategory::SuspectedRemnant => "suspected-remnant",
        FileCategory::SystemOrShared => "system-or-shared",
        FileCategory::Ordinary => "ordinary",
        FileCategory::Unknown => "unknown",
    }
}

fn risk_label(risk: rule_engine::RiskLevel) -> &'static str {
    match risk {
        rule_engine::RiskLevel::Blocked => "blocked",
        rule_engine::RiskLevel::High => "high",
        rule_engine::RiskLevel::Medium => "medium",
        rule_engine::RiskLevel::Low => "low",
    }
}

fn preview_issue_label(issue: cleanup_engine::PreviewIssueCode) -> &'static str {
    match issue {
        cleanup_engine::PreviewIssueCode::ProtectedPath => "protected-path",
        cleanup_engine::PreviewIssueCode::ScanRoot => "scan-root",
        cleanup_engine::PreviewIssueCode::UnsupportedCategory => "unsupported-category",
        cleanup_engine::PreviewIssueCode::IncompleteObservation => "incomplete-observation",
        cleanup_engine::PreviewIssueCode::UnsupportedVolume => "unsupported-volume",
        cleanup_engine::PreviewIssueCode::ReparsePoint => "reparse-point",
        cleanup_engine::PreviewIssueCode::ReparseDescendant => "reparse-descendant",
        cleanup_engine::PreviewIssueCode::IncompleteDescendant => "incomplete-descendant",
        cleanup_engine::PreviewIssueCode::MissingIdentity => "missing-identity",
        cleanup_engine::PreviewIssueCode::MissingFinalPath => "missing-final-path",
        cleanup_engine::PreviewIssueCode::MissingUserDataAcknowledgement => {
            "missing-user-data-acknowledgement"
        }
        cleanup_engine::PreviewIssueCode::UnsafeRisk => "unsafe-risk",
        cleanup_engine::PreviewIssueCode::OverlappingTarget => "overlapping-target",
        cleanup_engine::PreviewIssueCode::InvalidPath => "invalid-path",
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::{Arc, Condvar, Mutex};
    use std::time::Duration;

    use fs_model::{FileCategory, FileIdentity, NodeType, ScanState};
    use rule_engine::RiskLevel;
    use windows_integration::{RecycleBinError, RecycleBinOutcome, RecycleBinPort};

    use super::*;

    #[test]
    fn file_backed_cleanup_audit_opens_migrates_and_reopens_on_owned_paths() {
        let process_id = std::process::id();
        let manifest_directory = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let workspace_root = manifest_directory
            .ancestors()
            .nth(3)
            .expect("desktop manifest must be nested below the workspace root");
        let paths = [
            (
                "process-owned temp path",
                std::env::temp_dir()
                    .join(format!("slothspace-sqlite-smoke-{process_id}-temp"))
                    .join("audit.sqlite3"),
            ),
            (
                "workspace target path",
                workspace_root
                    .join("target")
                    .join(format!("slothspace-sqlite-smoke-{process_id}-target"))
                    .join("audit.sqlite3"),
            ),
        ];

        for (label, path) in paths {
            let audit = CleanupOperationLog::open(&path)
                .unwrap_or_else(|error| panic!("{label} should open and migrate: {error}"));
            assert_eq!(
                audit
                    .database
                    .query_i64("SELECT COUNT(*) FROM schema_migrations;")
                    .expect("migration table must be queryable"),
                1,
                "{label} must apply the initial migration exactly once"
            );
            drop(audit);

            let reopened = CleanupOperationLog::open(&path)
                .unwrap_or_else(|error| panic!("{label} should reopen: {error}"));
            assert_eq!(
                reopened
                    .database
                    .query_i64("SELECT COUNT(*) FROM schema_migrations;")
                    .expect("reopened migration table must be queryable"),
                1,
                "{label} must preserve its migration state after reopening"
            );
        }
    }

    #[derive(Clone, Default)]
    struct RecordingRecycle(Arc<Mutex<Vec<String>>>);

    impl RecycleBinPort for RecordingRecycle {
        fn recycle(
            &self,
            operation: &ValidatedRecycleOperation,
        ) -> Result<RecycleBinOutcome, RecycleBinError> {
            self.0
                .lock()
                .expect("recording recycler lock")
                .push(operation.item_id().as_str().to_string());
            Ok(RecycleBinOutcome::Recycled)
        }
    }

    #[derive(Clone, Default)]
    struct AbortingRecycle(Arc<Mutex<usize>>);

    impl RecycleBinPort for AbortingRecycle {
        fn recycle(
            &self,
            _operation: &ValidatedRecycleOperation,
        ) -> Result<RecycleBinOutcome, RecycleBinError> {
            *self.0.lock().expect("aborting recycler lock") += 1;
            Ok(RecycleBinOutcome::Aborted)
        }
    }

    #[derive(Default)]
    struct BlockingRecycleState {
        started: bool,
        release: bool,
        calls: usize,
    }

    #[derive(Clone, Default)]
    struct BlockingRecycle(Arc<(Mutex<BlockingRecycleState>, Condvar)>);

    impl RecycleBinPort for BlockingRecycle {
        fn recycle(
            &self,
            _operation: &ValidatedRecycleOperation,
        ) -> Result<RecycleBinOutcome, RecycleBinError> {
            let (lock, wake) = &*self.0;
            let mut state = lock.lock().expect("blocking recycler lock");
            state.started = true;
            state.calls += 1;
            wake.notify_all();
            while !state.release {
                state = wake.wait(state).expect("blocking recycler wait");
            }
            Ok(RecycleBinOutcome::Recycled)
        }
    }

    fn execution_candidate(id: &str) -> cleanup_engine::CleanupCandidate {
        cleanup_engine::CleanupCandidate {
            node_id: id.into(),
            raw_path: PathBuf::from(format!(r"C:\Fixture\reviewed-{id}.txt")),
            display_path: format!(r"C:\Fixture\reviewed-{id}.txt"),
            guard_path: Some(format!(r"C:\Fixture\reviewed-{id}.txt")),
            expected_identity: Some(FileIdentity {
                volume_serial: 1,
                file_index: id.parse().unwrap_or(42),
            }),
            expected_final_path: Some(PathBuf::from(format!(r"C:\Fixture\reviewed-{id}.txt"))),
            node_type: NodeType::File,
            logical_bytes: 12,
            allocated_bytes: Some(4096),
            hard_link_count: Some(1),
            observed_hard_link_count: 1,
            category: FileCategory::Ordinary,
            risk: RiskLevel::Low,
            scan_state: ScanState::Complete,
            recycle_bin_capability: cleanup_engine::RecycleBinCapability::Supported,
            is_scan_root: false,
            has_reparse_descendant: false,
            has_incomplete_descendant: false,
        }
    }

    fn test_registry(recycler: RecordingRecycle) -> CleanupRegistry {
        CleanupRegistry::new(
            ProtectionPolicy::windows_defaults(
                r"C:\Windows",
                r"C:\Program Files",
                r"C:\Program Files (x86)",
                r"C:\ProgramData",
            ),
            CleanupOperationLog::in_memory().expect("in-memory audit log"),
            Box::new(recycler),
        )
    }

    #[test]
    fn rejects_noncanonical_revision_and_path_like_identifiers() {
        assert!(parse_revision("01").is_err());
        assert!(parse_revision("1").is_ok());
        assert!(validate_token("cleanup-plan-00000001").is_ok());
        assert!(validate_token("C:\\unsafe").is_err());
    }

    #[test]
    fn revise_request_accepts_frontend_camel_case_nested_change() {
        let request: ReviseCleanupDraftRequest = serde_json::from_value(serde_json::json!({
            "planId": "cleanup-plan-00000001",
            "expectedRevision": "1",
            "change": {
                "type": "set-user-data-acknowledged",
                "itemId": "item-0000",
                "acknowledged": true
            }
        }))
        .expect("the exact frontend IPC payload must deserialize");

        assert!(matches!(
            request.change,
            CleanupDraftChangeRequest::SetUserDataAcknowledged {
                ref item_id,
                acknowledged: true
            } if item_id == "item-0000"
        ));
    }

    #[test]
    fn reviewed_location_resolves_only_opaque_plan_and_item_ids() {
        let registry = test_registry(RecordingRecycle::default());
        let candidate = execution_candidate("1");
        let expected_path = candidate.raw_path.clone();
        let plan = registry
            .create_draft("scan-reviewed-location".into(), vec![candidate])
            .expect("create plan");

        let location = registry
            .reviewed_location(OpenCleanupItemLocationRequest {
                plan_id: plan.plan_id.clone(),
                item_id: plan.items[0].id.clone(),
            })
            .expect("resolve reviewed location");
        assert_eq!(location.path, expected_path);
        assert!(registry
            .reviewed_location(OpenCleanupItemLocationRequest {
                plan_id: plan.plan_id,
                item_id: r"C:\unsafe".into(),
            })
            .is_err());
    }

    #[test]
    fn signed_byte_change_preserves_growth_reduction_and_u64_extremes() {
        assert_eq!(signed_byte_change(4_096, 1_024), "-3072");
        assert_eq!(signed_byte_change(1_024, 4_096), "3072");
        assert_eq!(signed_byte_change(u64::MAX, 0), "-18446744073709551615");
    }

    #[test]
    fn execution_uses_only_confirmed_operations_and_writes_a_local_audit_trail() {
        let recycler = RecordingRecycle::default();
        let calls = Arc::clone(&recycler.0);
        let registry = test_registry(recycler);
        let plan = registry
            .create_draft("scan-00000001".into(), vec![execution_candidate("42")])
            .expect("draft");
        let preview = registry
            .preview(PreviewCleanupPlanRequest {
                plan_id: plan.plan_id.clone(),
                expected_revision: plan.revision.clone(),
            })
            .expect("preview");
        let confirmation = registry
            .confirm(ConfirmCleanupPlanRequest {
                plan_id: preview.plan.plan_id.clone(),
                expected_revision: preview.plan.revision.clone(),
                challenge: preview.challenge,
            })
            .expect("confirmation");

        let execution = registry
            .execute(
                None,
                ExecuteCleanupPlanRequest {
                    plan_id: confirmation.plan.plan_id.clone(),
                    confirmation_id: confirmation.confirmation_id.clone(),
                },
            )
            .expect("execution");

        assert_eq!(execution.plan.status, "completed");
        assert_eq!(execution.succeeded, 1);
        assert!(execution.rescan_required);
        assert_eq!(
            calls.lock().expect("recorded call").as_slice(),
            ["item-0000"]
        );
        assert!(registry.operation_log.count() >= 4);
        assert!(registry
            .execute(
                None,
                ExecuteCleanupPlanRequest {
                    plan_id: confirmation.plan.plan_id,
                    confirmation_id: confirmation.confirmation_id,
                },
            )
            .is_err());
    }

    #[test]
    fn shell_abort_stops_unscheduled_items_without_calling_the_adapter_again() {
        let recycler = AbortingRecycle::default();
        let calls = Arc::clone(&recycler.0);
        let registry = CleanupRegistry::new(
            ProtectionPolicy::windows_defaults(
                r"C:\Windows",
                r"C:\Program Files",
                r"C:\Program Files (x86)",
                r"C:\ProgramData",
            ),
            CleanupOperationLog::in_memory().expect("in-memory audit log"),
            Box::new(recycler),
        );
        let draft = registry
            .create_draft(
                "scan-00000001".into(),
                vec![execution_candidate("42"), execution_candidate("43")],
            )
            .expect("draft");
        let preview = registry
            .preview(PreviewCleanupPlanRequest {
                plan_id: draft.plan_id,
                expected_revision: draft.revision,
            })
            .expect("preview");
        let confirmation = registry
            .confirm(ConfirmCleanupPlanRequest {
                plan_id: preview.plan.plan_id,
                expected_revision: preview.plan.revision,
                challenge: preview.challenge,
            })
            .expect("confirmation");
        let result = registry
            .execute(
                None,
                ExecuteCleanupPlanRequest {
                    plan_id: confirmation.plan.plan_id,
                    confirmation_id: confirmation.confirmation_id,
                },
            )
            .expect("execution");

        assert_eq!(*calls.lock().expect("adapter calls"), 1);
        assert_eq!(result.cancelled, 2);
        assert_eq!(result.plan.status, "cancelled");
    }

    #[test]
    fn cancellation_during_one_adapter_call_skips_every_unscheduled_item() {
        let recycler = BlockingRecycle::default();
        let control = Arc::clone(&recycler.0);
        let registry = Arc::new(CleanupRegistry::new(
            ProtectionPolicy::windows_defaults(
                r"C:\Windows",
                r"C:\Program Files",
                r"C:\Program Files (x86)",
                r"C:\ProgramData",
            ),
            CleanupOperationLog::in_memory().expect("in-memory audit log"),
            Box::new(recycler),
        ));
        let draft = registry
            .create_draft(
                "scan-00000001".into(),
                vec![execution_candidate("42"), execution_candidate("43")],
            )
            .expect("draft");
        let preview = registry
            .preview(PreviewCleanupPlanRequest {
                plan_id: draft.plan_id,
                expected_revision: draft.revision,
            })
            .expect("preview");
        let confirmation = registry
            .confirm(ConfirmCleanupPlanRequest {
                plan_id: preview.plan.plan_id,
                expected_revision: preview.plan.revision,
                challenge: preview.challenge,
            })
            .expect("confirmation");
        let executing_registry = Arc::clone(&registry);
        let executing = std::thread::spawn(move || {
            executing_registry.execute(
                None,
                ExecuteCleanupPlanRequest {
                    plan_id: confirmation.plan.plan_id,
                    confirmation_id: confirmation.confirmation_id,
                },
            )
        });

        let (lock, wake) = &*control;
        let state = lock.lock().expect("blocking recycler lock");
        let (mut state, wait) = wake
            .wait_timeout_while(state, Duration::from_secs(2), |value| !value.started)
            .expect("wait for first adapter call");
        assert!(!wait.timed_out(), "first adapter call must start");
        drop(state);

        registry
            .cancel_execution(CancelCleanupExecutionRequest {
                plan_id: "cleanup-plan-00000001".into(),
            })
            .expect("cancel executing plan");
        state = lock.lock().expect("blocking recycler lock");
        state.release = true;
        wake.notify_all();
        drop(state);

        let result = executing
            .join()
            .expect("execution thread")
            .expect("execution result");
        assert_eq!(control.0.lock().expect("adapter calls").calls, 1);
        assert_eq!(result.succeeded, 1);
        assert_eq!(result.cancelled, 1);
        assert_eq!(result.plan.status, "partial");
    }

    #[test]
    fn a_second_plan_cannot_enter_an_adapter_while_one_execution_is_active() {
        let recycler = BlockingRecycle::default();
        let control = Arc::clone(&recycler.0);
        let registry = Arc::new(CleanupRegistry::new(
            ProtectionPolicy::windows_defaults(
                r"C:\Windows",
                r"C:\Program Files",
                r"C:\Program Files (x86)",
                r"C:\ProgramData",
            ),
            CleanupOperationLog::in_memory().expect("in-memory audit log"),
            Box::new(recycler),
        ));
        let confirm = |registry: &CleanupRegistry, scan: &str, candidate: &str| {
            let draft = registry
                .create_draft(scan.into(), vec![execution_candidate(candidate)])
                .expect("draft");
            let preview = registry
                .preview(PreviewCleanupPlanRequest {
                    plan_id: draft.plan_id,
                    expected_revision: draft.revision,
                })
                .expect("preview");
            registry
                .confirm(ConfirmCleanupPlanRequest {
                    plan_id: preview.plan.plan_id,
                    expected_revision: preview.plan.revision,
                    challenge: preview.challenge,
                })
                .expect("confirmation")
        };
        let first = confirm(&registry, "scan-first", "42");
        let second = confirm(&registry, "scan-second", "43");
        let executing_registry = Arc::clone(&registry);
        let executing = std::thread::spawn(move || {
            executing_registry.execute(
                None,
                ExecuteCleanupPlanRequest {
                    plan_id: first.plan.plan_id,
                    confirmation_id: first.confirmation_id,
                },
            )
        });

        let (lock, wake) = &*control;
        let state = lock.lock().expect("blocking recycler lock");
        let (mut state, wait) = wake
            .wait_timeout_while(state, Duration::from_secs(2), |value| !value.started)
            .expect("wait for first adapter call");
        assert!(!wait.timed_out(), "first adapter call must start");
        drop(state);

        let error = registry
            .execute(
                None,
                ExecuteCleanupPlanRequest {
                    plan_id: second.plan.plan_id,
                    confirmation_id: second.confirmation_id,
                },
            )
            .expect_err("a second plan must fail closed while the adapter is active");
        assert_eq!(error.code, "cleanup-execution-busy");
        assert_eq!(control.0.lock().expect("adapter calls").calls, 1);

        state = lock.lock().expect("blocking recycler lock");
        state.release = true;
        wake.notify_all();
        drop(state);
        executing
            .join()
            .expect("execution thread")
            .expect("first execution result");
    }

    #[test]
    fn post_operation_rescan_uses_the_narrowest_safe_common_parent() {
        let source = PathBuf::from(r"C:\fixture");
        let targets = vec![
            PathBuf::from(r"C:\fixture\cache\one.bin"),
            PathBuf::from(r"C:\fixture\cache\nested\two.bin"),
        ];
        assert_eq!(
            narrowest_affected_root(&source, &targets),
            PathBuf::from(r"C:\fixture\cache")
        );

        let external = vec![PathBuf::from(r"D:\outside\replacement.bin")];
        assert_eq!(narrowest_affected_root(&source, &external), source);
    }

    #[test]
    fn cancel_active_and_plan_pruning_enforce_lifecycle_bounds() {
        let recycler = RecordingRecycle::default();
        let registry = test_registry(recycler);
        for idx in 0..(MAX_RETAINED_PLANS + 8) {
            let _ = registry
                .create_draft(
                    format!("scan-{idx:04}"),
                    vec![execution_candidate(&idx.to_string())],
                )
                .expect("create draft");
        }
        assert!(
            registry.inner.lock().unwrap().plans.len() <= MAX_RETAINED_PLANS,
            "retained plans must be bounded"
        );
        // 空闲调用 cancel_active 必须幂等且不崩溃。
        registry.cancel_active();
    }

    #[test]
    fn stale_scan_plan_is_expired_and_blocked_before_confirmation() {
        let registry = test_registry(RecordingRecycle::default());
        let scan_registry = ScanRegistry::default();
        let plan = registry
            .create_draft("scan-expired-1".into(), vec![execution_candidate("7")])
            .expect("draft");
        let error = registry
            .ensure_plan_scan_current(&plan.plan_id, &scan_registry)
            .expect_err("stale scan must fail closed");
        assert_eq!(error.code, "stale-cleanup-plan");
        assert_eq!(
            registry
                .inner
                .lock()
                .unwrap()
                .plans
                .get(&plan.plan_id)
                .unwrap()
                .plan
                .status,
            CleanupPlanStatus::Expired
        );
    }

    #[test]
    fn draft_inbox_import_requires_matching_scan_and_identity_and_never_executes() {
        use cleanup_proposal::{
            DraftProposalItemV1, FileIdentityDto, ProposedActionKind, DRAFT_PROPOSAL_SCHEMA_VERSION,
        };

        let temp_root = std::env::temp_dir().join(format!(
            "slothspace-draft-import-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&temp_root);
        let inbox_dir = temp_root.join("inbox");
        let inbox = LocalDraftInbox::new(inbox_dir.clone());
        let proposal = CleanupDraftProposalV1 {
            schema_version: DRAFT_PROPOSAL_SCHEMA_VERSION,
            draft_id: "mcp-draft-001".to_string(),
            source_agent: "codex-local".to_string(),
            created_at_unix_ms: 1_766_000_000_000,
            root_display_label: r"D:\Fixture".to_string(),
            root_identity: Some(FileIdentityDto {
                volume_serial: "99".to_string(),
                file_index: "1".to_string(),
            }),
            title: "Clean temp".to_string(),
            summary: "Test draft".to_string(),
            status: CleanupDraftProposalStatus::PendingUserReview,
            items: vec![DraftProposalItemV1 {
                proposed_item_id: "p1".to_string(),
                node_id: Some("2".to_string()),
                target_path: r"D:\Fixture\temp.log".to_string(),
                expected_identity: Some(FileIdentityDto {
                    volume_serial: "99".to_string(),
                    file_index: "2".to_string(),
                }),
                reason: "Disposable log".to_string(),
                evidence_tags: vec!["log".to_string()],
                suggested_action: ProposedActionKind::ReviewForRecycle,
            }],
        };
        inbox.submit(proposal).unwrap();

        let recycler = RecordingRecycle::default();
        let calls = Arc::clone(&recycler.0);
        let registry = CleanupRegistry::with_inbox(
            ProtectionPolicy::windows_defaults(
                r"C:\Windows",
                r"C:\Program Files",
                r"C:\Program Files (x86)",
                r"C:\ProgramData",
            ),
            CleanupOperationLog::in_memory().unwrap(),
            Box::new(recycler),
            Some(inbox),
        );
        let listed = registry.list_draft_inbox().unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].draft_id, "mcp-draft-001");

        // 没有当前扫描时必须 fail-closed 拒绝导入，且绝不触发回收站适配器。
        let scan_registry = ScanRegistry::default();
        let err = registry
            .import_draft_proposal(&scan_registry, "mcp-draft-001")
            .expect_err("must require active completed scan");
        assert_eq!(err.code, "scan-required-for-draft");
        assert!(calls.lock().unwrap().is_empty());

        // 忽略草案后不再出现在待审列表。
        registry.dismiss_draft_proposal("mcp-draft-001").unwrap();
        assert!(registry.list_draft_inbox().unwrap().is_empty());

        let _ = std::fs::remove_dir_all(&temp_root);
    }

    #[cfg(windows)]
    #[test]
    fn draft_inbox_import_verifies_file_identity_against_live_scan_tree_and_blocks_until_user_confirms(
    ) {
        use cleanup_proposal::{
            DraftProposalItemV1, FileIdentityDto, ProposedActionKind, DRAFT_PROPOSAL_SCHEMA_VERSION,
        };
        use scan_core::{
            CancellationToken, ScanEngine, ScanEvent, ScanLimits, ScanRequest, Scanner,
        };
        use windows_integration::WindowsReadOnlyScanSource;

        let temp_root = std::env::temp_dir().join(format!(
            "slothspace-draft-bridge-e2e-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&temp_root);
        let scan_dir = temp_root.join("scan-root");
        let inbox_dir = temp_root.join("inbox");
        std::fs::create_dir_all(&scan_dir).unwrap();
        let valid_file = scan_dir.join("cache.tmp");
        let spoofed_file = scan_dir.join("spoofed.tmp");
        std::fs::write(&valid_file, b"cache-data").unwrap();
        std::fs::write(&spoofed_file, b"keep-me").unwrap();

        let root_meta = windows_integration::inspect_path(&scan_dir).unwrap();
        let valid_meta = windows_integration::inspect_path(&valid_file).unwrap();

        // 在 ScanRegistry 中写入一次真实只读扫描结果。
        let scan_registry = ScanRegistry::default();
        let mut builder = crate::scan_tree::ScanTreeBuilder::default();
        let engine = ScanEngine::new(WindowsReadOnlyScanSource::default(), ScanLimits::default());
        let cancel = CancellationToken::default();
        let summary = engine.scan(
            &ScanRequest::safe_default(scan_dir.clone()),
            &cancel,
            &mut |ev| {
                if let ScanEvent::Node(node) = ev {
                    builder.insert(&node).unwrap();
                }
            },
        );
        let tree = Arc::new(builder.build(summary.root_id.map(|id| id.0), true).unwrap());
        let task_id =
            scan_registry.install_completed_tree_for_test("attempt-draft-bridge", tree, summary);

        let inbox = LocalDraftInbox::new(inbox_dir);
        // 缺少扫描根身份锚点的伪造草案必须被 fail-closed 拒绝。
        inbox
            .submit(CleanupDraftProposalV1 {
                schema_version: DRAFT_PROPOSAL_SCHEMA_VERSION,
                draft_id: "mcp-missing-root-id".to_string(),
                source_agent: "untrusted-local-writer".to_string(),
                created_at_unix_ms: 1_766_000_000_001,
                root_display_label: scan_dir.to_string_lossy().to_string(),
                root_identity: None,
                title: "Missing root anchor".to_string(),
                summary: "Must be rejected".to_string(),
                status: CleanupDraftProposalStatus::PendingUserReview,
                items: vec![DraftProposalItemV1 {
                    proposed_item_id: "p-no-root".to_string(),
                    node_id: None,
                    target_path: valid_file.to_string_lossy().to_string(),
                    expected_identity: valid_meta.file_identity.map(FileIdentityDto::from),
                    reason: "Should fail without root identity".to_string(),
                    evidence_tags: vec![],
                    suggested_action: ProposedActionKind::ReviewForRecycle,
                }],
            })
            .unwrap();
        inbox
            .submit(CleanupDraftProposalV1 {
                schema_version: DRAFT_PROPOSAL_SCHEMA_VERSION,
                draft_id: "mcp-bridge-e2e".to_string(),
                source_agent: "codex-local".to_string(),
                created_at_unix_ms: 1_766_000_000_000,
                root_display_label: scan_dir.to_string_lossy().to_string(),
                root_identity: root_meta.file_identity.map(FileIdentityDto::from),
                title: "Clean disposable cache".to_string(),
                summary: "Only matched identity may enter draft".to_string(),
                status: CleanupDraftProposalStatus::PendingUserReview,
                items: vec![
                    DraftProposalItemV1 {
                        proposed_item_id: "p-valid".to_string(),
                        node_id: None,
                        target_path: valid_file.to_string_lossy().to_string(),
                        expected_identity: valid_meta.file_identity.map(FileIdentityDto::from),
                        reason: "Verified temp file".to_string(),
                        evidence_tags: vec!["temp".to_string()],
                        suggested_action: ProposedActionKind::ReviewForRecycle,
                    },
                    DraftProposalItemV1 {
                        proposed_item_id: "p-spoof".to_string(),
                        node_id: None,
                        target_path: spoofed_file.to_string_lossy().to_string(),
                        expected_identity: Some(FileIdentityDto {
                            volume_serial: "1".to_string(),
                            file_index: "999999999".to_string(),
                        }),
                        reason: "Wrong identity must be skipped".to_string(),
                        evidence_tags: vec![],
                        suggested_action: ProposedActionKind::ReviewForRecycle,
                    },
                ],
            })
            .unwrap();

        let recycler = RecordingRecycle::default();
        let calls = Arc::clone(&recycler.0);
        let cleanup_registry = CleanupRegistry::with_inbox(
            ProtectionPolicy::windows_defaults(
                r"C:\Windows",
                r"C:\Program Files",
                r"C:\Program Files (x86)",
                r"C:\ProgramData",
            ),
            CleanupOperationLog::in_memory().unwrap(),
            Box::new(recycler),
            Some(inbox),
        );

        let missing_root_err = cleanup_registry
            .import_draft_proposal(&scan_registry, "mcp-missing-root-id")
            .unwrap_err();
        assert_eq!(missing_root_err.code, "draft-root-identity-required");

        let imported = cleanup_registry
            .import_draft_proposal(&scan_registry, "mcp-bridge-e2e")
            .expect("matching identity should import into draft plan");
        assert_eq!(imported.plan.task_id, task_id);
        assert_eq!(imported.plan.status, "draft");
        assert_eq!(imported.plan.items.len(), 1);
        assert_eq!(imported.item_notes.len(), 1);
        assert_eq!(imported.skipped_items.len(), 1);
        assert_eq!(imported.skipped_items[0].code, "identity-mismatch");
        // 导入绝不触发回收站，且在预演时仍按高风险 Unknown 默认阻断等待用户独立勾选。
        assert!(calls.lock().unwrap().is_empty());
        let preview = cleanup_registry
            .preview(PreviewCleanupPlanRequest {
                plan_id: imported.plan.plan_id.clone(),
                expected_revision: imported.plan.revision.clone(),
            })
            .unwrap();
        assert!(
            !preview.is_confirmable,
            "imported external draft must still require independent user acknowledgement"
        );
        assert!(calls.lock().unwrap().is_empty());

        let _ = std::fs::remove_dir_all(&temp_root);
    }
}
