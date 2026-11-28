//! Cleanup planning and preview invariants.
//!
//! This domain crate intentionally contains no platform executor. M3 can produce a private,
//! immutable `ValidatedRecycleOperation` only after preview and confirmation; the crate itself
//! cannot delete files, invoke uninstallers, elevate privileges or access the Recycle Bin.

pub mod basket;
pub mod item;
pub mod plan;
pub mod protection;

pub use basket::{CleanupBasket, CleanupPreview, PreviewIssue};
pub use item::{CleanupItem, OperationKind, ProposalOrigin, Recoverability};
pub use plan::{
    summarize_execution, CleanupCandidate, CleanupExecutionSummary, CleanupItemExecutionResult,
    CleanupItemExecutionStatus, CleanupPlan, CleanupPlanId, CleanupPlanItem, CleanupPlanItemId,
    CleanupPlanStatus, CleanupPlanner, CleanupPreview as CleanupPlanPreview, CleanupPreviewIssue,
    PlanError, PlanRevision, PreviewIssueCode, RecycleBinCapability, ValidatedRecycleOperation,
    MAX_PLAN_ITEMS,
};
pub use protection::{ProtectionDecision, ProtectionPolicy, ProtectionStatus};
