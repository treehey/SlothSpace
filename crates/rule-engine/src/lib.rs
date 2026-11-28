//! Reviewable cleanup-rule model and conservative validation.
//!
//! Parsing files and expanding environment variables are adapter responsibilities. M0 validates
//! already parsed rules only and performs no filesystem operations.

pub mod risk;
pub mod rule;
pub mod validation;

// M4B WP6：应用归属规则（与 CleanupRule 类型不互换）
pub mod application;
/// Draft versioned M4B rule shape; parsing it does not confer reviewed status.
pub mod application_v1;

// WP6 ruleset parity 集成测试（仅在 test 构建中编译）
#[cfg(test)]
mod application_parity_tests;

pub use risk::RiskLevel;
pub use rule::{CleanupDirective, CleanupRule, LocalizedExplanation, RuleCategory, RuleMatch};
pub use validation::{validate_rule, RuleValidationError};

// WP6 导出（独立命名空间，防止与 cleanup 规则混淆）
pub use application::OwnershipRuleReview;
pub use application::{
    parse_ownership_manifest_toml, parse_ownership_rule_toml, validate_ownership_rule,
    ApplicationOwnershipRule, OwnershipEvidenceClass, OwnershipManifestError,
    OwnershipRuleParseError, OwnershipRuleValidationError, OwnershipRulesetManifest,
    UserDataHandling, ValidatedOwnershipManifest, ValidatedOwnershipRule, ALLOWED_OWNERSHIP_TOKENS,
};
