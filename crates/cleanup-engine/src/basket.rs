//! Cleanup Basket preview calculation.

use fs_model::FileCategory;
use ownership_engine::Confidence;
use rule_engine::RiskLevel;

use crate::item::{CleanupItem, OperationKind, ProposalOrigin, Recoverability};
use crate::protection::{
    is_same_or_descendant, normalized_for_comparison, ProtectionPolicy, ProtectionStatus,
};

/// A non-executable collection of proposed cleanup items.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CleanupBasket {
    /// Proposed items in user-visible insertion order.
    pub items: Vec<CleanupItem>,
}

/// Why an item was excluded from the executable portion of a preview.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PreviewIssue {
    /// Plan-local item identifier.
    pub item_id: String,
    /// Explainable exclusion reason.
    pub reason: String,
}

/// Recomputed, saturating totals and safety state for a basket.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct CleanupPreview {
    /// Bytes expected from safety-valid, selected, non-overlapping items.
    pub estimated_reclaimable_bytes: u64,
    /// Bytes represented by unselected items and explicitly retained data.
    pub retained_bytes: u64,
    /// Reclaimable bytes expected to be recoverable from the Recycle Bin.
    pub recycle_bin_bytes: u64,
    /// Number of safety-valid items that could proceed after final confirmation.
    pub executable_item_count: usize,
    /// Whether any executable item requires the associated application to close.
    pub requires_app_closed: bool,
    /// Whether any executable item requires a visible elevation flow.
    pub requires_admin: bool,
    /// Blocking issues. A future executor must refuse any item listed here.
    pub issues: Vec<PreviewIssue>,
}

impl CleanupBasket {
    /// Recalculate the preview using Space Guard and domain invariants.
    pub fn preview(&self, policy: &ProtectionPolicy) -> CleanupPreview {
        let mut preview = CleanupPreview::default();
        let mut accepted_paths = Vec::<String>::new();

        let mut selected = self
            .items
            .iter()
            .filter(|item| item.selected)
            .collect::<Vec<_>>();
        selected.sort_by_key(|item| {
            item.path
                .chars()
                .filter(|character| *character == '\\' || *character == '/')
                .count()
        });

        for item in self.items.iter().filter(|item| !item.selected) {
            preview.retained_bytes = preview
                .retained_bytes
                .saturating_add(item.estimated_reclaimable_bytes)
                .saturating_add(item.retained_bytes);
        }

        for item in selected {
            preview.retained_bytes = preview.retained_bytes.saturating_add(item.retained_bytes);
            if let Some(reason) = blocked_reason(item, policy) {
                preview.issues.push(PreviewIssue {
                    item_id: item.id.clone(),
                    reason,
                });
                continue;
            }

            let Some(path) = normalized_for_comparison(&item.path) else {
                preview.issues.push(PreviewIssue {
                    item_id: item.id.clone(),
                    reason: "path cannot be normalized safely".into(),
                });
                continue;
            };
            if let Some(parent) = accepted_paths
                .iter()
                .find(|accepted| is_same_or_descendant(&path, accepted))
            {
                preview.issues.push(PreviewIssue {
                    item_id: item.id.clone(),
                    reason: format!("overlaps already counted cleanup target {parent}"),
                });
                continue;
            }

            accepted_paths.push(path);
            preview.estimated_reclaimable_bytes = preview
                .estimated_reclaimable_bytes
                .saturating_add(item.estimated_reclaimable_bytes);
            if item.recoverability == Recoverability::RecycleBin {
                preview.recycle_bin_bytes = preview
                    .recycle_bin_bytes
                    .saturating_add(item.estimated_reclaimable_bytes);
            }
            preview.executable_item_count += 1;
            preview.requires_app_closed |= item.requires_app_closed;
            preview.requires_admin |= item.requires_admin;
        }

        preview
    }
}

fn blocked_reason(item: &CleanupItem, policy: &ProtectionPolicy) -> Option<String> {
    let protection = policy.classify(&item.path);
    if protection.status == ProtectionStatus::Blocked {
        return Some(format!("Space Guard: {}", protection.reason));
    }
    if item.risk == RiskLevel::Blocked || item.category == FileCategory::SystemOrShared {
        return Some("system or shared content cannot be directly cleaned".into());
    }
    if item.category == FileCategory::InstalledApplication
        && item.operation != OperationKind::OfficialUninstall
    {
        return Some("installed applications must use official uninstall".into());
    }
    if item.operation == OperationKind::OfficialUninstall
        && item.category != FileCategory::InstalledApplication
    {
        return Some("official uninstall requires an installed-application target".into());
    }
    if (item.category == FileCategory::RegenerableCache)
        != (item.operation == OperationKind::ClearRegenerableCache)
    {
        return Some("regenerable cache must use its dedicated cleanup flow".into());
    }
    if (item.category == FileCategory::PortableApplication)
        != (item.operation == OperationKind::RemovePortableApplication)
    {
        return Some("portable applications must use their dedicated removal flow".into());
    }
    if item.category == FileCategory::UserData && !item.user_data_confirmed {
        return Some("user data requires separate explicit confirmation".into());
    }
    if item.category == FileCategory::UserData && item.risk < RiskLevel::High {
        return Some("user data must be classified as high risk".into());
    }
    if item.origin == ProposalOrigin::RuleSuggestion
        && item.ownership_confidence == Some(Confidence::Low)
    {
        return Some("low-confidence ownership cannot produce an automatic suggestion".into());
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn policy() -> ProtectionPolicy {
        ProtectionPolicy::windows_defaults(
            r"C:\Windows",
            r"C:\Program Files",
            r"C:\Program Files (x86)",
            r"C:\ProgramData",
        )
    }

    fn item(id: &str, path: &str, bytes: u64) -> CleanupItem {
        CleanupItem {
            id: id.into(),
            path: path.into(),
            estimated_reclaimable_bytes: bytes,
            retained_bytes: 0,
            operation: OperationKind::MoveToRecycleBin,
            category: FileCategory::Ordinary,
            risk: RiskLevel::Low,
            recoverability: Recoverability::RecycleBin,
            selected: true,
            user_data_confirmed: false,
            ownership_confidence: None,
            origin: ProposalOrigin::UserSelected,
            requires_app_closed: false,
            requires_admin: false,
        }
    }

    #[test]
    fn sums_only_selected_safe_items_and_keeps_retained_bytes_visible() {
        let selected = item("a", r"C:\Users\A\Downloads\old.iso", 8_000);
        let mut retained = item("b", r"C:\Users\A\Projects\film", 4_000);
        retained.selected = false;
        retained.retained_bytes = 500;
        let preview = CleanupBasket {
            items: vec![selected, retained],
        }
        .preview(&policy());

        assert_eq!(preview.estimated_reclaimable_bytes, 8_000);
        assert_eq!(preview.recycle_bin_bytes, 8_000);
        assert_eq!(preview.retained_bytes, 4_500);
        assert_eq!(preview.executable_item_count, 1);
        assert!(preview.issues.is_empty());
    }

    #[test]
    fn does_not_double_count_nested_targets() {
        let preview = CleanupBasket {
            items: vec![
                item("parent", r"C:\Users\A\Downloads\old", 9_000),
                item("child", r"C:\Users\A\Downloads\old\archive", 4_000),
            ],
        }
        .preview(&policy());

        assert_eq!(preview.estimated_reclaimable_bytes, 9_000);
        assert_eq!(preview.executable_item_count, 1);
        assert_eq!(preview.issues.len(), 1);
        assert_eq!(preview.issues[0].item_id, "child");
    }

    #[test]
    fn blocks_system_paths_and_direct_deletion_of_installed_apps() {
        let mut installed = item("app", r"C:\Apps\Example", 2_000);
        installed.category = FileCategory::InstalledApplication;
        let preview = CleanupBasket {
            items: vec![item("system", r"C:\Windows\Temp", 1_000), installed],
        }
        .preview(&policy());

        assert_eq!(preview.estimated_reclaimable_bytes, 0);
        assert_eq!(preview.issues.len(), 2);
    }

    #[test]
    fn enforces_typed_application_and_cache_operations() {
        let mut cache = item("cache", r"C:\Users\A\AppData\Local\Example\Cache", 2_000);
        cache.category = FileCategory::RegenerableCache;
        let mut fake_uninstall = item("ordinary", r"C:\Users\A\Downloads\archive", 1_000);
        fake_uninstall.operation = OperationKind::OfficialUninstall;

        let preview = CleanupBasket {
            items: vec![cache, fake_uninstall],
        }
        .preview(&policy());

        assert_eq!(preview.executable_item_count, 0);
        assert_eq!(preview.issues.len(), 2);
    }

    #[test]
    fn saturates_totals_instead_of_overflowing() {
        let preview = CleanupBasket {
            items: vec![
                item("a", r"C:\Users\A\one", u64::MAX),
                item("b", r"C:\Users\A\two", 1),
            ],
        }
        .preview(&policy());

        assert_eq!(preview.estimated_reclaimable_bytes, u64::MAX);
    }
}
