//! Immutable cleanup-plan state, preview invariants, and execution summaries.
//!
//! This module deliberately does not delete or move anything. It turns trusted scan candidates
//! into a constrained, confirmed `ValidatedRecycleOperation`; platform adapters may only receive
//! that operation after the application service has persisted a running operation record.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use fs_model::{FileCategory, FileIdentity, NodeType, ScanState};
use rule_engine::RiskLevel;

use crate::protection::{is_same_or_descendant, normalized_for_comparison, ProtectionPolicy};

/// Largest reviewable number of independently selectable cleanup targets in one plan.
pub const MAX_PLAN_ITEMS: usize = 512;

/// Identifier for an in-memory cleanup plan.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct CleanupPlanId(String);

impl CleanupPlanId {
    /// Create an ID after the application service has generated a bounded opaque token.
    pub fn new(value: impl Into<String>) -> Result<Self, PlanError> {
        let value = value.into();
        if is_opaque_id(&value) {
            Ok(Self(value))
        } else {
            Err(PlanError::InvalidIdentifier)
        }
    }

    /// Return the opaque string used at the IPC boundary.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Identifier for one plan-local item.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct CleanupPlanItemId(String);

impl CleanupPlanItemId {
    /// Create an ID after the application service has generated a bounded opaque token.
    pub fn new(value: impl Into<String>) -> Result<Self, PlanError> {
        let value = value.into();
        if is_opaque_id(&value) {
            Ok(Self(value))
        } else {
            Err(PlanError::InvalidIdentifier)
        }
    }

    /// Return the opaque string used at the IPC boundary.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Monotonic version of a plan. A confirmation is valid only for one revision.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct PlanRevision(pub u64);

/// Stable phase of a cleanup plan.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CleanupPlanStatus {
    /// Items may be changed; no preview is current.
    Draft,
    /// A preview was calculated for the current revision.
    Previewed,
    /// The current preview was explicitly confirmed but not executed.
    Confirmed,
    /// The plan is being executed by one serialized executor.
    Executing,
    /// Every scheduled item succeeded.
    Completed,
    /// At least one item succeeded and at least one did not.
    Partial,
    /// No item started before the user cancelled.
    Cancelled,
    /// No item succeeded and the execution failed.
    Failed,
    /// The process ended while an adapter call was active; a rescan is required.
    Unknown,
    /// The source scan, policy, or confirmation became stale.
    Expired,
}

/// Plan-time capability observed from the target's opened volume.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RecycleBinCapability {
    /// The filesystem is explicitly supported by the M3 Recycle Bin adapter.
    Supported,
    /// The filesystem was identified but is outside the M3 support matrix.
    Unsupported,
    /// The filesystem capability could not be established and must fail closed.
    Unknown,
}

/// One candidate derived from the Rust-side scan authority, never from a frontend path string.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CleanupCandidate {
    /// Scan-local node ID represented as an opaque decimal token.
    pub node_id: String,
    /// Raw Windows path retained only inside Rust.
    pub raw_path: PathBuf,
    /// Sanitized, user-visible path snapshot. It is never used to execute an operation.
    pub display_path: String,
    /// Canonical path text used exclusively by Space Guard after a no-follow preflight.
    ///
    /// The renderer does not receive this field. It must describe the same final object as
    /// `expected_final_path`, otherwise the candidate remains blocked.
    pub guard_path: Option<String>,
    /// Expected Windows object identity captured by the scan.
    pub expected_identity: Option<FileIdentity>,
    /// Canonical final path captured through a no-follow handle before preview.
    ///
    /// This is deliberately Rust-only. The executor compares it with the final path it opens
    /// immediately before asking the Shell to recycle the target, which prevents a renamed
    /// parent or substituted reparse point from changing the reviewed object.
    pub expected_final_path: Option<PathBuf>,
    /// Observed object kind.
    pub node_type: NodeType,
    /// Logical bytes shown to users.
    pub logical_bytes: u64,
    /// Physical allocation when known.
    pub allocated_bytes: Option<u64>,
    /// Reported number of names for the same physical file.
    pub hard_link_count: Option<u32>,
    /// Number of matching links observed in the authorized scan.
    pub observed_hard_link_count: u32,
    /// Conservative category available in the current milestone.
    pub category: FileCategory,
    /// Risk supplied by the trusted domain projection.
    pub risk: RiskLevel,
    /// Completeness of the candidate observation.
    pub scan_state: ScanState,
    /// Whether the observed volume is inside the reviewed M3 Recycle Bin support matrix.
    pub recycle_bin_capability: RecycleBinCapability,
    /// The candidate is exactly the root explicitly selected for the scan.
    pub is_scan_root: bool,
    /// A directory contained an observed reparse point.
    pub has_reparse_descendant: bool,
    /// A directory contained an incomplete observation.
    pub has_incomplete_descendant: bool,
}

/// One selected target in a draft plan.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CleanupPlanItem {
    /// Plan-local opaque ID.
    pub id: CleanupPlanItemId,
    /// Trusted candidate snapshot.
    pub candidate: CleanupCandidate,
    /// Whether this item participates in the current preview.
    pub selected: bool,
    /// Acknowledgement required for user data and unknown content.
    pub user_data_acknowledged: bool,
}

/// A mutable plan whose confirmation automatically expires when it changes.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CleanupPlan {
    /// Opaque plan ID.
    pub id: CleanupPlanId,
    /// Scan task whose candidate authority created this plan.
    pub scan_task_id: String,
    /// Current immutable-content version.
    pub revision: PlanRevision,
    /// Current state of the plan.
    pub status: CleanupPlanStatus,
    /// Policy version used to preview and confirm the plan.
    pub policy_version: u32,
    /// User-reviewable targets in insertion order.
    pub items: Vec<CleanupPlanItem>,
    confirmation: Option<PlanConfirmation>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct PlanConfirmation {
    revision: PlanRevision,
    challenge: String,
}

/// A reason one selected item cannot enter a confirmed plan.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CleanupPreviewIssue {
    /// The blocked plan item.
    pub item_id: CleanupPlanItemId,
    /// Stable category used by UI, logs, and tests.
    pub code: PreviewIssueCode,
    /// Safe explanation. This must not contain file content.
    pub message: String,
}

/// Structured category for a preview rejection.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PreviewIssueCode {
    /// Space Guard protected the path or rejected its syntax.
    ProtectedPath,
    /// The candidate was the selected root itself.
    ScanRoot,
    /// The current milestone has no operation for the candidate category.
    UnsupportedCategory,
    /// The scan observation was not complete enough to authorize a change.
    IncompleteObservation,
    /// The volume is unknown or outside the reviewed Recycle Bin support matrix.
    UnsupportedVolume,
    /// Reparse points are never cleanup targets in M3.
    ReparsePoint,
    /// A directory contains a reparse point that would make recursive movement ambiguous.
    ReparseDescendant,
    /// A directory contains incomplete content.
    IncompleteDescendant,
    /// The candidate lacks a stable object identity for execution-time verification.
    MissingIdentity,
    /// The candidate was not successfully opened through a trusted final-path check.
    MissingFinalPath,
    /// A user-data or unknown target lacks its independent acknowledgement.
    MissingUserDataAcknowledgement,
    /// User-data and unknown content must remain high risk.
    UnsafeRisk,
    /// Another selected target already contains this item.
    OverlappingTarget,
    /// The raw path cannot be compared safely.
    InvalidPath,
}

/// Result of a server-side preview calculation.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CleanupPreview {
    /// Revision covered by this result.
    pub revision: PlanRevision,
    /// Sum of logical bytes from all selected items, including blocked ones.
    pub selected_logical_bytes: u64,
    /// Estimated bytes leaving the current source range. `None` means at least one safe item is unknown.
    pub estimated_source_removal_bytes: Option<u64>,
    /// Selected items expected to move through the Recycle Bin.
    pub recycle_bin_item_count: usize,
    /// Selected items that are currently executable after confirmation.
    pub executable_item_count: usize,
    /// Whether all selected items are independently acknowledged and have no blockers.
    pub is_confirmable: bool,
    /// Explainable safety blockers.
    pub issues: Vec<CleanupPreviewIssue>,
}

/// A confirmed operation containing raw data only the platform adapter needs.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ValidatedRecycleOperation {
    plan_id: CleanupPlanId,
    item_id: CleanupPlanItemId,
    raw_path: PathBuf,
    expected_identity: FileIdentity,
    expected_final_path: PathBuf,
    expected_node_type: NodeType,
}

impl ValidatedRecycleOperation {
    /// Plan authorizing the operation.
    pub fn plan_id(&self) -> &CleanupPlanId {
        &self.plan_id
    }

    /// Item authorizing the operation.
    pub fn item_id(&self) -> &CleanupPlanItemId {
        &self.item_id
    }

    /// Raw path for the reviewed Windows adapter only.
    pub fn raw_path(&self) -> &std::path::Path {
        &self.raw_path
    }

    /// Identity that must match immediately before the Shell call.
    pub fn expected_identity(&self) -> FileIdentity {
        self.expected_identity
    }

    /// Canonical path that must resolve from the no-follow handle immediately before the call.
    pub fn expected_final_path(&self) -> &std::path::Path {
        &self.expected_final_path
    }

    /// Kind that must match immediately before the Shell call.
    pub fn expected_node_type(&self) -> NodeType {
        self.expected_node_type
    }
}

/// Per-item terminal or transitional execution status.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum CleanupItemExecutionStatus {
    /// Not scheduled yet.
    Pending,
    /// The executor is revalidating the object or inside a Shell call.
    Running,
    /// Windows confirmed the target moved into the Recycle Bin.
    Succeeded,
    /// Revalidation detected a changed, missing, or unsafe target.
    Skipped,
    /// The platform adapter returned a failure for this item.
    Failed,
    /// Cancellation prevented this item from starting.
    Cancelled,
    /// The process ended before the in-flight adapter call reported a terminal result.
    Unknown,
}

/// Terminal status recorded for one item.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CleanupItemExecutionResult {
    /// Item associated with this result.
    pub item_id: CleanupPlanItemId,
    /// Result without reinterpretation by the UI.
    pub status: CleanupItemExecutionStatus,
}

/// Truthful aggregate derived from individual results.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CleanupExecutionSummary {
    /// Terminal plan status.
    pub status: CleanupPlanStatus,
    /// Number of successfully recycled items.
    pub succeeded: usize,
    /// Number of skipped items.
    pub skipped: usize,
    /// Number of failed items.
    pub failed: usize,
    /// Number of not-started cancelled items.
    pub cancelled: usize,
    /// Number of in-flight outcomes unknown after interruption.
    pub unknown: usize,
}

/// Planner validation error that does not reveal filesystem content.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PlanError {
    /// IDs are bounded opaque correlation tokens.
    InvalidIdentifier,
    /// Plans require at least one candidate.
    EmptyPlan,
    /// A plan cannot exceed the bounded review size.
    TooManyItems,
    /// A candidate ID was repeated in the same plan.
    DuplicateCandidate,
    /// The requested item does not belong to the plan.
    ItemNotFound,
    /// The caller used a stale plan revision.
    RevisionMismatch,
    /// The operation is unavailable in the current plan state.
    InvalidState,
    /// A confirmation challenge was absent, stale, or already consumed.
    InvalidConfirmation,
    /// The current preview contains safety blockers.
    PreviewBlocked,
    /// A requested transition would overflow the monotonic revision.
    RevisionOverflow,
}

/// Pure domain planner. It never touches the host filesystem or Windows APIs.
#[derive(Clone, Debug)]
pub struct CleanupPlanner {
    policy: ProtectionPolicy,
}

impl CleanupPlanner {
    /// Construct a planner using a trusted Space Guard policy.
    pub fn new(policy: ProtectionPolicy) -> Self {
        Self { policy }
    }

    /// Create a draft from server-authoritative candidates.
    pub fn create_draft(
        &self,
        plan_id: CleanupPlanId,
        scan_task_id: impl Into<String>,
        policy_version: u32,
        candidates: Vec<CleanupCandidate>,
    ) -> Result<CleanupPlan, PlanError> {
        if candidates.is_empty() {
            return Err(PlanError::EmptyPlan);
        }
        if candidates.len() > MAX_PLAN_ITEMS {
            return Err(PlanError::TooManyItems);
        }
        let mut seen = BTreeSet::new();
        let mut items = Vec::with_capacity(candidates.len());
        for (index, candidate) in candidates.into_iter().enumerate() {
            if !seen.insert(candidate.node_id.clone()) {
                return Err(PlanError::DuplicateCandidate);
            }
            let item_id = CleanupPlanItemId::new(format!("item-{index:04}"))?;
            items.push(CleanupPlanItem {
                id: item_id,
                candidate,
                selected: true,
                user_data_acknowledged: false,
            });
        }
        Ok(CleanupPlan {
            id: plan_id,
            scan_task_id: scan_task_id.into(),
            revision: PlanRevision(1),
            status: CleanupPlanStatus::Draft,
            policy_version,
            items,
            confirmation: None,
        })
    }

    /// Change one item's selection and invalidate any preview or confirmation.
    pub fn set_selected(
        &self,
        plan: &mut CleanupPlan,
        expected_revision: PlanRevision,
        item_id: &CleanupPlanItemId,
        selected: bool,
    ) -> Result<(), PlanError> {
        self.require_editable_revision(plan, expected_revision)?;
        let item = plan
            .items
            .iter_mut()
            .find(|item| &item.id == item_id)
            .ok_or(PlanError::ItemNotFound)?;
        if item.selected != selected {
            item.selected = selected;
            bump_revision(plan)?;
        }
        Ok(())
    }

    /// Record an independent user-data acknowledgement and invalidate preview/confirmation.
    pub fn set_user_data_acknowledged(
        &self,
        plan: &mut CleanupPlan,
        expected_revision: PlanRevision,
        item_id: &CleanupPlanItemId,
        acknowledged: bool,
    ) -> Result<(), PlanError> {
        self.require_editable_revision(plan, expected_revision)?;
        let item = plan
            .items
            .iter_mut()
            .find(|item| &item.id == item_id)
            .ok_or(PlanError::ItemNotFound)?;
        if item.user_data_acknowledged != acknowledged {
            item.user_data_acknowledged = acknowledged;
            bump_revision(plan)?;
        }
        Ok(())
    }

    /// Calculate a current preview. The supplied challenge is stored only for this revision.
    pub fn preview(
        &self,
        plan: &mut CleanupPlan,
        expected_revision: PlanRevision,
        challenge: impl Into<String>,
    ) -> Result<CleanupPreview, PlanError> {
        if plan.revision != expected_revision {
            return Err(PlanError::RevisionMismatch);
        }
        if !matches!(
            plan.status,
            CleanupPlanStatus::Draft | CleanupPlanStatus::Previewed
        ) {
            return Err(PlanError::InvalidState);
        }
        let challenge = challenge.into();
        if !is_opaque_id(&challenge) {
            return Err(PlanError::InvalidConfirmation);
        }
        let preview = self.calculate_preview(plan);
        plan.status = CleanupPlanStatus::Previewed;
        plan.confirmation = Some(PlanConfirmation {
            revision: plan.revision,
            challenge,
        });
        Ok(preview)
    }

    /// Confirm a current, blocker-free plan and expose its immutable operations.
    pub fn confirm(
        &self,
        plan: &mut CleanupPlan,
        expected_revision: PlanRevision,
        challenge: &str,
    ) -> Result<Vec<ValidatedRecycleOperation>, PlanError> {
        if plan.revision != expected_revision {
            return Err(PlanError::RevisionMismatch);
        }
        if plan.status != CleanupPlanStatus::Previewed {
            return Err(PlanError::InvalidState);
        }
        let confirmation = plan
            .confirmation
            .as_ref()
            .ok_or(PlanError::InvalidConfirmation)?;
        if confirmation.revision != plan.revision || confirmation.challenge != challenge {
            return Err(PlanError::InvalidConfirmation);
        }
        let preview = self.calculate_preview(plan);
        if !preview.is_confirmable {
            return Err(PlanError::PreviewBlocked);
        }
        let operations = plan
            .items
            .iter()
            .filter(|item| item.selected)
            .filter_map(|item| {
                item.candidate
                    .expected_identity
                    .zip(item.candidate.expected_final_path.clone())
                    .map(
                        |(expected_identity, expected_final_path)| ValidatedRecycleOperation {
                            plan_id: plan.id.clone(),
                            item_id: item.id.clone(),
                            raw_path: item.candidate.raw_path.clone(),
                            expected_identity,
                            expected_final_path,
                            expected_node_type: item.candidate.node_type,
                        },
                    )
            })
            .collect::<Vec<_>>();
        plan.status = CleanupPlanStatus::Confirmed;
        Ok(operations)
    }

    /// Mark a confirmed plan as executing. The application service must persist running logs first.
    pub fn begin_execution(
        &self,
        plan: &mut CleanupPlan,
        expected_revision: PlanRevision,
    ) -> Result<(), PlanError> {
        if plan.revision != expected_revision {
            return Err(PlanError::RevisionMismatch);
        }
        if plan.status != CleanupPlanStatus::Confirmed {
            return Err(PlanError::InvalidState);
        }
        plan.status = CleanupPlanStatus::Executing;
        plan.confirmation = None;
        Ok(())
    }

    /// Set a terminal plan status from per-item execution facts.
    pub fn finish_execution(
        &self,
        plan: &mut CleanupPlan,
        results: &[CleanupItemExecutionResult],
    ) -> Result<CleanupExecutionSummary, PlanError> {
        if plan.status != CleanupPlanStatus::Executing {
            return Err(PlanError::InvalidState);
        }
        let summary = summarize_execution(results);
        plan.status = summary.status;
        Ok(summary)
    }

    /// Expire an unexecuted plan when scan authority or policy changes.
    pub fn expire(&self, plan: &mut CleanupPlan) -> Result<(), PlanError> {
        if matches!(
            plan.status,
            CleanupPlanStatus::Executing
                | CleanupPlanStatus::Completed
                | CleanupPlanStatus::Partial
                | CleanupPlanStatus::Cancelled
                | CleanupPlanStatus::Failed
                | CleanupPlanStatus::Unknown
        ) {
            return Err(PlanError::InvalidState);
        }
        plan.status = CleanupPlanStatus::Expired;
        plan.confirmation = None;
        Ok(())
    }

    fn require_editable_revision(
        &self,
        plan: &CleanupPlan,
        expected_revision: PlanRevision,
    ) -> Result<(), PlanError> {
        if plan.revision != expected_revision {
            return Err(PlanError::RevisionMismatch);
        }
        if !matches!(
            plan.status,
            CleanupPlanStatus::Draft | CleanupPlanStatus::Previewed
        ) {
            return Err(PlanError::InvalidState);
        }
        Ok(())
    }

    fn calculate_preview(&self, plan: &CleanupPlan) -> CleanupPreview {
        let mut issues = Vec::new();
        let mut selected_logical_bytes = 0_u64;
        let mut selected = plan
            .items
            .iter()
            .filter(|item| item.selected)
            .collect::<Vec<_>>();
        selected.sort_by_key(|item| {
            path_depth(
                item.candidate
                    .guard_path
                    .as_deref()
                    .unwrap_or(&item.candidate.display_path),
            )
        });

        let mut accepted_paths = Vec::<String>::new();
        let mut accepted = Vec::<&CleanupPlanItem>::new();
        for item in selected {
            selected_logical_bytes =
                selected_logical_bytes.saturating_add(item.candidate.logical_bytes);
            if let Some(issue) = self.candidate_issue(item) {
                issues.push(issue);
                continue;
            }
            let Some(guard_path) = item.candidate.guard_path.as_deref() else {
                issues.push(issue_for(
                    item,
                    PreviewIssueCode::MissingFinalPath,
                    "目标未能完成最终路径复核；请重新扫描后再检查。",
                ));
                continue;
            };
            let Some(path) = normalized_for_comparison(guard_path) else {
                issues.push(issue_for(
                    item,
                    PreviewIssueCode::InvalidPath,
                    "目标路径无法安全规范化。",
                ));
                continue;
            };
            if let Some(parent) = accepted_paths
                .iter()
                .find(|accepted| is_same_or_descendant(&path, accepted))
            {
                issues.push(issue_for(
                    item,
                    PreviewIssueCode::OverlappingTarget,
                    format!("目标与已选择的上级路径重叠：{parent}"),
                ));
                continue;
            }
            accepted_paths.push(path);
            accepted.push(item);
        }

        let estimated_source_removal_bytes = estimated_source_removal_bytes(&accepted);
        CleanupPreview {
            revision: plan.revision,
            selected_logical_bytes,
            estimated_source_removal_bytes,
            recycle_bin_item_count: accepted.len(),
            executable_item_count: accepted.len(),
            is_confirmable: !accepted.is_empty() && issues.is_empty(),
            issues,
        }
    }

    fn candidate_issue(&self, item: &CleanupPlanItem) -> Option<CleanupPreviewIssue> {
        let candidate = &item.candidate;
        let Some(guard_path) = candidate.guard_path.as_deref() else {
            return Some(issue_for(
                item,
                PreviewIssueCode::MissingFinalPath,
                "目标未能完成最终路径复核；请重新扫描后再检查。",
            ));
        };
        let protection = self.policy.classify(guard_path);
        if protection.status == crate::protection::ProtectionStatus::Blocked {
            return Some(issue_for(
                item,
                PreviewIssueCode::ProtectedPath,
                format!("Space Guard：{}", protection.reason),
            ));
        }
        if candidate.is_scan_root {
            return Some(issue_for(
                item,
                PreviewIssueCode::ScanRoot,
                "不能将当前扫描根本身移入回收站。",
            ));
        }
        if candidate.expected_identity.is_none() {
            return Some(issue_for(
                item,
                PreviewIssueCode::MissingIdentity,
                "目标没有可复核的文件身份；请重新扫描。",
            ));
        }
        if candidate.expected_final_path.is_none() {
            return Some(issue_for(
                item,
                PreviewIssueCode::MissingFinalPath,
                "目标未能完成最终路径复核；请重新扫描后再检查。",
            ));
        }
        if candidate.node_type == NodeType::ReparsePoint {
            return Some(issue_for(
                item,
                PreviewIssueCode::ReparsePoint,
                "重解析点不能作为清理目标。",
            ));
        }
        if candidate.recycle_bin_capability != RecycleBinCapability::Supported {
            return Some(issue_for(
                item,
                PreviewIssueCode::UnsupportedVolume,
                "当前卷或文件系统不在 M3 的回收站支持范围；仅允许已确认的 NTFS/exFAT 卷。",
            ));
        }
        if candidate.scan_state != ScanState::Complete {
            return Some(issue_for(
                item,
                PreviewIssueCode::IncompleteObservation,
                "目标扫描并不完整；请重新扫描后再检查。",
            ));
        }
        if candidate.node_type == NodeType::Directory && candidate.has_reparse_descendant {
            return Some(issue_for(
                item,
                PreviewIssueCode::ReparseDescendant,
                "目录包含重解析点，不能安全地递归处理。",
            ));
        }
        if candidate.node_type == NodeType::Directory && candidate.has_incomplete_descendant {
            return Some(issue_for(
                item,
                PreviewIssueCode::IncompleteDescendant,
                "目录包含未完整观察的内容；请重新扫描后再检查。",
            ));
        }
        match candidate.category {
            FileCategory::Ordinary => None,
            FileCategory::UserData | FileCategory::Unknown => {
                if candidate.risk < RiskLevel::High {
                    Some(issue_for(
                        item,
                        PreviewIssueCode::UnsafeRisk,
                        "用户数据或未知内容必须以高风险独立确认。",
                    ))
                } else if !item.user_data_acknowledged {
                    Some(issue_for(
                        item,
                        PreviewIssueCode::MissingUserDataAcknowledgement,
                        "此项目需要独立确认；默认保留。",
                    ))
                } else {
                    None
                }
            }
            FileCategory::InstalledApplication
            | FileCategory::PortableApplication
            | FileCategory::RegenerableCache
            | FileCategory::SuspectedRemnant
            | FileCategory::SystemOrShared => Some(issue_for(
                item,
                PreviewIssueCode::UnsupportedCategory,
                "此内容类型不属于 M3 的普通回收站操作范围。",
            )),
        }
    }
}

/// Derive an aggregate plan result from the individual results without hiding partial failures.
pub fn summarize_execution(results: &[CleanupItemExecutionResult]) -> CleanupExecutionSummary {
    let mut counts = BTreeMap::<CleanupItemExecutionStatus, usize>::new();
    for result in results {
        *counts.entry(result.status).or_default() += 1;
    }
    let succeeded = count(&counts, CleanupItemExecutionStatus::Succeeded);
    let skipped = count(&counts, CleanupItemExecutionStatus::Skipped);
    let failed = count(&counts, CleanupItemExecutionStatus::Failed);
    let cancelled = count(&counts, CleanupItemExecutionStatus::Cancelled);
    let unknown = count(&counts, CleanupItemExecutionStatus::Unknown);
    let running = count(&counts, CleanupItemExecutionStatus::Running);
    let pending = count(&counts, CleanupItemExecutionStatus::Pending);
    let status = if unknown > 0 || running > 0 || pending > 0 {
        CleanupPlanStatus::Unknown
    } else if succeeded > 0 && (skipped > 0 || failed > 0 || cancelled > 0) {
        CleanupPlanStatus::Partial
    } else if succeeded > 0 {
        CleanupPlanStatus::Completed
    } else if cancelled > 0 && skipped == 0 && failed == 0 {
        CleanupPlanStatus::Cancelled
    } else {
        // Empty executions and non-successful states that are neither a pure cancellation nor
        // an explicit partial result must never be upgraded to success.
        CleanupPlanStatus::Failed
    };
    CleanupExecutionSummary {
        status,
        succeeded,
        skipped,
        failed,
        cancelled,
        unknown,
    }
}

fn count(
    counts: &BTreeMap<CleanupItemExecutionStatus, usize>,
    status: CleanupItemExecutionStatus,
) -> usize {
    counts.get(&status).copied().unwrap_or_default()
}

fn estimated_source_removal_bytes(items: &[&CleanupPlanItem]) -> Option<u64> {
    let mut result = 0_u64;
    let mut linked = BTreeMap::<FileIdentity, Vec<&CleanupPlanItem>>::new();
    for item in items {
        let candidate = &item.candidate;
        if candidate.node_type == NodeType::Directory {
            result = result.checked_add(candidate.allocated_bytes?)?;
        } else {
            let identity = candidate.expected_identity?;
            linked.entry(identity).or_default().push(item);
        }
    }
    for matching in linked.values() {
        let representative = &matching[0].candidate;
        let allocation = representative.allocated_bytes?;
        let reported = representative.hard_link_count.unwrap_or(1);
        if reported > 1
            && (representative.observed_hard_link_count != reported
                || usize::try_from(reported).ok()? != matching.len())
        {
            continue;
        }
        result = result.checked_add(allocation)?;
    }
    Some(result)
}

fn issue_for(
    item: &CleanupPlanItem,
    code: PreviewIssueCode,
    message: impl Into<String>,
) -> CleanupPreviewIssue {
    CleanupPreviewIssue {
        item_id: item.id.clone(),
        code,
        message: message.into(),
    }
}

fn bump_revision(plan: &mut CleanupPlan) -> Result<(), PlanError> {
    plan.revision.0 = plan
        .revision
        .0
        .checked_add(1)
        .ok_or(PlanError::RevisionOverflow)?;
    plan.status = CleanupPlanStatus::Draft;
    plan.confirmation = None;
    Ok(())
}

fn path_depth(path: &str) -> usize {
    path.chars()
        .filter(|character| matches!(character, '\\' | '/'))
        .count()
}

fn is_opaque_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b':'))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn planner() -> CleanupPlanner {
        CleanupPlanner::new(ProtectionPolicy::windows_defaults(
            r"C:\Windows",
            r"C:\Program Files",
            r"C:\Program Files (x86)",
            r"C:\ProgramData",
        ))
    }

    fn candidate(id: &str, path: &str) -> CleanupCandidate {
        CleanupCandidate {
            node_id: id.into(),
            raw_path: PathBuf::from(path),
            display_path: path.into(),
            guard_path: Some(path.into()),
            expected_identity: Some(FileIdentity {
                volume_serial: 1,
                file_index: id.parse().unwrap_or(1),
            }),
            expected_final_path: Some(PathBuf::from(path)),
            node_type: NodeType::File,
            logical_bytes: 100,
            allocated_bytes: Some(128),
            hard_link_count: Some(1),
            observed_hard_link_count: 1,
            category: FileCategory::Ordinary,
            risk: RiskLevel::Low,
            scan_state: ScanState::Complete,
            recycle_bin_capability: RecycleBinCapability::Supported,
            is_scan_root: false,
            has_reparse_descendant: false,
            has_incomplete_descendant: false,
        }
    }

    fn plan(candidates: Vec<CleanupCandidate>) -> CleanupPlan {
        planner()
            .create_draft(
                CleanupPlanId::new("plan-1").unwrap(),
                "scan-00000001",
                1,
                candidates,
            )
            .unwrap()
    }

    #[test]
    fn only_current_blocker_free_preview_can_be_confirmed() {
        let planner = planner();
        let mut plan = plan(vec![candidate("1", r"C:\Users\Fixture\note.txt")]);
        let preview = planner
            .preview(&mut plan, PlanRevision(1), "challenge-1")
            .unwrap();

        assert!(preview.is_confirmable);
        let operations = planner
            .confirm(&mut plan, PlanRevision(1), "challenge-1")
            .unwrap();
        assert_eq!(operations.len(), 1);
        assert_eq!(plan.status, CleanupPlanStatus::Confirmed);
        assert_eq!(
            operations[0].raw_path(),
            PathBuf::from(r"C:\Users\Fixture\note.txt")
        );
        assert_eq!(
            operations[0].expected_final_path(),
            PathBuf::from(r"C:\Users\Fixture\note.txt")
        );
    }

    #[test]
    fn mutation_invalidates_confirmation_and_advances_revision() {
        let planner = planner();
        let mut plan = plan(vec![candidate("1", r"C:\Users\Fixture\note.txt")]);
        planner
            .preview(&mut plan, PlanRevision(1), "challenge-1")
            .unwrap();
        let item_id = plan.items[0].id.clone();
        planner
            .set_selected(&mut plan, PlanRevision(1), &item_id, false)
            .unwrap();

        assert_eq!(plan.revision, PlanRevision(2));
        assert_eq!(plan.status, CleanupPlanStatus::Draft);
        assert_eq!(
            planner.confirm(&mut plan, PlanRevision(1), "challenge-1"),
            Err(PlanError::RevisionMismatch)
        );
    }

    #[test]
    fn blocks_protected_roots_reparse_and_incomplete_targets() {
        let planner = planner();
        let protected = candidate("1", r"C:\Windows\System32\kernel32.dll");
        let mut reparse = candidate("2", r"C:\Users\Fixture\link");
        reparse.node_type = NodeType::ReparsePoint;
        let mut incomplete = candidate("3", r"C:\Users\Fixture\partial.txt");
        incomplete.scan_state = ScanState::ChangedDuringScan;
        let mut plan = plan(vec![protected, reparse, incomplete]);
        let preview = planner
            .preview(&mut plan, PlanRevision(1), "challenge-1")
            .unwrap();

        assert!(!preview.is_confirmable);
        assert_eq!(preview.issues.len(), 3);
        assert!(preview
            .issues
            .iter()
            .any(|issue| issue.code == PreviewIssueCode::ProtectedPath));
        assert!(preview
            .issues
            .iter()
            .any(|issue| issue.code == PreviewIssueCode::ReparsePoint));
        assert!(preview
            .issues
            .iter()
            .any(|issue| issue.code == PreviewIssueCode::IncompleteObservation));
    }

    #[test]
    fn user_data_and_unknown_require_high_risk_acknowledgement() {
        let planner = planner();
        let mut data = candidate("1", r"C:\Users\Fixture\Documents\notes.txt");
        data.category = FileCategory::UserData;
        data.risk = RiskLevel::High;
        let mut unknown = candidate("2", r"C:\Users\Fixture\unknown.bin");
        unknown.category = FileCategory::Unknown;
        unknown.risk = RiskLevel::Low;
        let mut plan = plan(vec![data, unknown]);

        let preview = planner
            .preview(&mut plan, PlanRevision(1), "challenge-1")
            .unwrap();
        assert!(preview
            .issues
            .iter()
            .any(|issue| issue.code == PreviewIssueCode::MissingUserDataAcknowledgement));
        assert!(preview
            .issues
            .iter()
            .any(|issue| issue.code == PreviewIssueCode::UnsafeRisk));
        let item_id = plan.items[0].id.clone();
        planner
            .set_user_data_acknowledged(&mut plan, PlanRevision(1), &item_id, true)
            .unwrap();
        let preview = planner
            .preview(&mut plan, PlanRevision(2), "challenge-2")
            .unwrap();
        assert_eq!(preview.executable_item_count, 1);
    }

    #[test]
    fn unknown_or_unsupported_volume_is_blocked_before_confirmation() {
        let planner = planner();
        for capability in [
            RecycleBinCapability::Unknown,
            RecycleBinCapability::Unsupported,
        ] {
            let mut item = candidate("1", r"C:\Users\Fixture\Downloads\archive.zip");
            item.recycle_bin_capability = capability;
            let mut plan = plan(vec![item]);
            let preview = planner
                .preview(&mut plan, PlanRevision(1), "volume-capability-challenge")
                .expect("preview");
            assert!(!preview.is_confirmable);
            assert!(preview
                .issues
                .iter()
                .any(|issue| issue.code == PreviewIssueCode::UnsupportedVolume));
        }
    }

    #[test]
    fn nested_targets_are_not_double_counted() {
        let planner = planner();
        let mut parent = candidate("1", r"C:\Users\Fixture\folder");
        parent.node_type = NodeType::Directory;
        let child = candidate("2", r"C:\Users\Fixture\folder\child.txt");
        let mut plan = plan(vec![parent, child]);
        let preview = planner
            .preview(&mut plan, PlanRevision(1), "challenge-1")
            .unwrap();

        assert_eq!(preview.executable_item_count, 1);
        assert!(preview
            .issues
            .iter()
            .any(|issue| issue.code == PreviewIssueCode::OverlappingTarget));
    }

    #[test]
    fn hard_link_allocation_requires_all_observed_names() {
        let planner = planner();
        let identity = FileIdentity {
            volume_serial: 1,
            file_index: 99,
        };
        let mut first = candidate("1", r"C:\Users\Fixture\first.txt");
        first.expected_identity = Some(identity);
        first.hard_link_count = Some(2);
        first.observed_hard_link_count = 2;
        let mut second = candidate("2", r"C:\Users\Fixture\second.txt");
        second.expected_identity = Some(identity);
        second.hard_link_count = Some(2);
        second.observed_hard_link_count = 2;
        let mut all = plan(vec![first.clone(), second]);
        let complete = planner
            .preview(&mut all, PlanRevision(1), "challenge-1")
            .unwrap();
        assert_eq!(complete.estimated_source_removal_bytes, Some(128));

        let mut partial = plan(vec![first]);
        let partial = planner
            .preview(&mut partial, PlanRevision(1), "challenge-2")
            .unwrap();
        assert_eq!(partial.estimated_source_removal_bytes, Some(0));
    }

    #[test]
    fn execution_summary_never_hides_partial_or_unknown_outcomes() {
        let item = CleanupPlanItemId::new("item-0000").unwrap();
        let summary = summarize_execution(&[
            CleanupItemExecutionResult {
                item_id: item.clone(),
                status: CleanupItemExecutionStatus::Succeeded,
            },
            CleanupItemExecutionResult {
                item_id: CleanupPlanItemId::new("item-0001").unwrap(),
                status: CleanupItemExecutionStatus::Failed,
            },
        ]);
        assert_eq!(summary.status, CleanupPlanStatus::Partial);
        let unknown = summarize_execution(&[CleanupItemExecutionResult {
            item_id: item,
            status: CleanupItemExecutionStatus::Unknown,
        }]);
        assert_eq!(unknown.status, CleanupPlanStatus::Unknown);
    }
}
