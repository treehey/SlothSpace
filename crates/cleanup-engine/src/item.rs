//! Planned cleanup item types.

use fs_model::FileCategory;
use ownership_engine::Confidence;
use rule_engine::RiskLevel;

/// Operation vocabulary allowed in a cleanup plan.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OperationKind {
    /// Move ordinary content to the Windows Recycle Bin.
    MoveToRecycleBin,
    /// Clean a reviewed regenerable-cache location through its dedicated flow.
    ClearRegenerableCache,
    /// Invoke an official uninstall command obtained from trusted system metadata.
    OfficialUninstall,
    /// Close a portable app and move its program directory to the Recycle Bin.
    RemovePortableApplication,
}

/// How an item entered the basket.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProposalOrigin {
    /// A user explicitly selected a visible path.
    UserSelected,
    /// A reviewed rule produced a suggestion; it is still never executed automatically.
    RuleSuggestion,
}

/// Recovery expectation shown before confirmation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Recoverability {
    /// Expected to be recoverable from the Recycle Bin.
    RecycleBin,
    /// Application may recreate the data, but the exact bytes are not restored.
    Regenerable,
    /// The operation is managed by an external official uninstaller.
    ManagedByUninstaller,
    /// Recovery cannot be promised.
    Unknown,
}

/// One proposed operation. This is input to preview, not permission to execute.
#[derive(Clone, Debug, PartialEq)]
pub struct CleanupItem {
    /// Stable plan-local identifier.
    pub id: String,
    /// Full Windows path displayed to the user.
    pub path: String,
    /// Conservative estimate of bytes potentially reclaimed.
    pub estimated_reclaimable_bytes: u64,
    /// Estimated bytes explicitly retained by this choice.
    pub retained_bytes: u64,
    /// Planned operation.
    pub operation: OperationKind,
    /// Semantic content category.
    pub category: FileCategory,
    /// Reviewed risk level.
    pub risk: RiskLevel,
    /// Recovery expectation.
    pub recoverability: Recoverability,
    /// Whether the user currently includes the item in the preview.
    pub selected: bool,
    /// Whether a separate, explicit user-data confirmation has occurred.
    pub user_data_confirmed: bool,
    /// Application ownership confidence when the operation depends on ownership.
    pub ownership_confidence: Option<Confidence>,
    /// How this item entered the basket.
    pub origin: ProposalOrigin,
    /// Application must be closed first.
    pub requires_app_closed: bool,
    /// Operation would require a visible elevation flow.
    pub requires_admin: bool,
}
