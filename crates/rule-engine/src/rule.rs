//! Cleanup rule domain types independent of TOML parsing.

use crate::RiskLevel;

/// Semantic content identified by a rule.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RuleCategory {
    /// Application data that can be recreated.
    RegenerableCache,
    /// User configuration or content that is retained by default.
    UserData,
    /// A suspected, not asserted, application remnant.
    SuspectedRemnant,
    /// System or shared content that is blocked.
    SystemOrShared,
}

/// Localized explanation required for every community rule.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LocalizedExplanation {
    /// Simplified Chinese explanation.
    pub zh_cn: String,
    /// English explanation.
    pub en_us: String,
    /// User-visible effect after cleanup in Simplified Chinese.
    pub impact_zh_cn: String,
    /// User-visible effect after cleanup in English.
    pub impact_en_us: String,
}

/// Paths a rule includes and explicitly excludes.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RuleMatch {
    /// Narrow, reviewable path patterns.
    pub paths: Vec<String>,
    /// Paths protected even when nested under an included path.
    pub exclude_paths: Vec<String>,
}

/// Safety properties of a proposed cleanup action.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CleanupDirective {
    /// Application must be closed before execution.
    pub requires_app_closed: bool,
    /// Planned removal goes to the Windows Recycle Bin.
    pub send_to_recycle_bin: bool,
    /// Rule may contain user data; such rules are retained by default.
    pub contains_user_data: bool,
    /// Execution would require a visible elevation flow.
    pub requires_admin: bool,
}

/// Parsed representation of a repository cleanup rule.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CleanupRule {
    /// Stable kebab-case identifier.
    pub id: String,
    /// Human-readable rule name.
    pub name: String,
    /// Semantic category.
    pub category: RuleCategory,
    /// Reviewed risk level.
    pub risk: RiskLevel,
    /// Included and excluded path patterns.
    pub matcher: RuleMatch,
    /// Operation safety properties.
    pub cleanup: CleanupDirective,
    /// Required bilingual explanation and impact.
    pub explanation: LocalizedExplanation,
}
