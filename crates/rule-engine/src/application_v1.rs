//! Structural draft of the M4B application rule contract.
//!
//! Deserialization is not review, path validation, ownership evidence, or action authority.
//! This type is not connected to the active ruleset, matching, IPC, or cleanup.

use serde::{Deserialize, Serialize};

mod fixture_coverage;
mod lexical_match;
mod validation;
pub use fixture_coverage::{
    verify_lexical_fixtures, FixtureCase, FixtureCheckError, FixtureCoverage, FixtureKind,
};
pub use lexical_match::{compile_lexical_rule, LexicalCandidate, LexicalRule};
pub use validation::{check_rule_v1, RuleCheckError};

/// Untrusted rule metadata. Lexical checks are partial; reviewed-rule admission is not implemented.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[cfg_attr(
    any(test, feature = "application-schema"),
    derive(schemars::JsonSchema)
)]
#[serde(deny_unknown_fields)]
pub struct ApplicationRuleV1 {
    /// Contract version; lexical checking requires 1.
    pub schema_version: u32,
    /// Stable reverse-DNS-like rule identifier.
    pub rule_id: String,
    /// Ruleset version to which this rule belongs.
    pub ruleset_version: String,
    /// Stable application identifiers, not presentation names.
    pub application_ids: Vec<String>,
    /// Explicitly supported versions, when known.
    pub supported_versions: Option<Vec<String>>,
    /// Declared root capabilities; expansion must be independently contained.
    pub allowed_roots: Vec<RuleRoot>,
    /// Whether includes refer to one exact path or a subtree.
    pub include_scope: RuleIncludeScope,
    /// Literal paths under declared roots; not regex or command lines.
    pub include: Vec<String>,
    /// Non-empty literal exclusions: descendants for subtree rules, siblings for exact rules.
    #[cfg_attr(
        any(test, feature = "application-schema"),
        schemars(length(min = 1, max = 64))
    )]
    pub exclude: Vec<String>,
    /// Nature of the reviewed evidence.
    pub evidence_kind: RuleEvidenceKind,
    /// Claimed evidence ceiling, subject to independent validation.
    pub evidence_strength: RuleEvidenceStrength,
    /// Content classification, independent of ownership and cleanup.
    pub content_class: RuleContentClass,
    /// Relationship to application subjects.
    pub relation: RuleRelation,
    /// Stable explanation code; not an instruction to operate.
    pub consequence_code: String,
    /// Risk annotation, not cleanup authorization.
    pub risk_level: RuleRisk,
    /// Explanation for the risk annotation.
    pub risk_rationale: String,
    /// Explicit user-data uncertainty.
    pub contains_user_data: UserDataPresence,
    /// Privilege needed to observe the source, never a request to elevate.
    pub required_privilege: ObservationPrivilege,
    /// Identifiers of reviewed positive and adversarial fixtures.
    pub fixture_ids: Vec<String>,
    /// Review provenance; strings alone do not prove review happened.
    pub review_metadata: RuleReviewMetadata,
}

/// Fixed categories of root. Concrete roots require independently verified capabilities.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, Eq, PartialEq)]
#[cfg_attr(
    any(test, feature = "application-schema"),
    derive(schemars::JsonSchema)
)]
pub enum RuleRoot {
    /// Current-user roaming application data.
    AppData,
    /// Current-user local application data.
    LocalAppData,
    /// Machine-wide application data.
    ProgramData,
    /// Native program files.
    ProgramFiles,
    /// 32-bit program files.
    ProgramFilesX86,
    /// Current-user profile.
    UserProfile,
    /// Catalog-verified installation root.
    InstallRoot,
    /// Catalog-verified package root.
    PackageRoot,
    /// Verified portable root.
    PortableRoot,
    /// User-selected scan root.
    ScanRoot,
}

/// Literal include scope; this does not establish filesystem type or identity.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, Eq, PartialEq)]
#[cfg_attr(
    any(test, feature = "application-schema"),
    derive(schemars::JsonSchema)
)]
pub enum RuleIncludeScope {
    /// Match only an exact tokenized path, not any descendant.
    Exact,
    /// Match a tokenized path and its descendants, subject to exclusions.
    Subtree,
}

/// Only reviewed exact rules are in this contract.
#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[cfg_attr(
    any(test, feature = "application-schema"),
    derive(schemars::JsonSchema)
)]
pub enum RuleEvidenceKind {
    /// Exact reviewed rule; review must be verified independently.
    ReviewedExactRule,
}

/// Discrete evidence ceiling.
#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[cfg_attr(
    any(test, feature = "application-schema"),
    derive(schemars::JsonSchema)
)]
pub enum RuleEvidenceStrength {
    /// Weak supporting evidence.
    Weak,
    /// Moderate supporting evidence.
    Moderate,
    /// Strong only if the reviewed exact-rule requirements are met.
    Strong,
}

/// Content classification; none of these values grants cleanup authority.
#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[cfg_attr(
    any(test, feature = "application-schema"),
    derive(schemars::JsonSchema)
)]
pub enum RuleContentClass {
    /// Application files.
    Program,
    /// Cache, not an automatic safe-to-delete assertion.
    Cache,
    /// Configuration.
    Configuration,
    /// User data.
    UserData,
    /// Projects or source data.
    ProjectData,
    /// Dependencies.
    Dependency,
    /// Generated output.
    GeneratedOutput,
    /// Temporary content.
    Temporary,
    /// Shared component.
    SharedComponent,
    /// Runtime.
    Runtime,
    /// Installer or package cache.
    InstallerPackageCache,
    /// Suspected residual.
    SuspectedResidual,
    /// Protected system component.
    SystemComponent,
    /// Ordinary file.
    OrdinaryFile,
    /// Unknown or insufficient evidence.
    Unknown,
}

/// The asserted relationship; shared and conflicting cases need separate validation.
#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[cfg_attr(
    any(test, feature = "application-schema"),
    derive(schemars::JsonSchema)
)]
pub enum RuleRelation {
    /// A relationship to an application without asserting exclusivity.
    Associated,
    /// Explicitly shared across subjects.
    Shared,
    /// Relationship is not determined.
    Unknown,
}

/// Descriptive risk level; does not grant authority.
#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[cfg_attr(
    any(test, feature = "application-schema"),
    derive(schemars::JsonSchema)
)]
pub enum RuleRisk {
    /// Risk is unknown.
    Unknown,
    /// Low descriptive risk.
    Low,
    /// Medium descriptive risk.
    Medium,
    /// High descriptive risk.
    High,
}

/// Explicit treatment of uncertainty about user data.
#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[cfg_attr(
    any(test, feature = "application-schema"),
    derive(schemars::JsonSchema)
)]
pub enum UserDataPresence {
    /// Reviewed evidence says user data is present.
    Yes,
    /// Reviewed evidence says user data is absent.
    No,
    /// Insufficient evidence; defaults to preserving data.
    Unknown,
}

/// Required observation privilege; cannot trigger privilege changes.
#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[cfg_attr(
    any(test, feature = "application-schema"),
    derive(schemars::JsonSchema)
)]
pub enum ObservationPrivilege {
    /// Normal current-user read access.
    CurrentUser,
    /// Not available under the current access model.
    Unavailable,
}

/// Claimed review provenance; independent evidence is mandatory.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[cfg_attr(
    any(test, feature = "application-schema"),
    derive(schemars::JsonSchema)
)]
#[serde(deny_unknown_fields)]
pub struct RuleReviewMetadata {
    /// Reviewer identifiers.
    pub reviewers: Vec<String>,
    /// Review date in ISO format.
    pub reviewed_date: String,
    /// References to reproducible evidence.
    pub evidence_refs: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{parse_ownership_manifest_toml, ValidatedOwnershipManifest};

    const FIXTURE: &str = include_str!("../../../rules/application/fixtures/contract-only.toml");
    const SCHEMA: &str = include_str!("../../../rules/application/schema.json");

    #[test]
    fn schema_is_derived_from_the_rust_contract() {
        let expected = serde_json::to_value(schemars::schema_for!(ApplicationRuleV1)).unwrap();
        let committed: serde_json::Value = serde_json::from_str(SCHEMA).unwrap();
        assert_eq!(committed, expected, "regenerate schema from the Rust type");
    }

    #[test]
    fn structural_fixture_has_required_fields_and_no_action_field() {
        let parsed: ApplicationRuleV1 = toml::from_str(FIXTURE).unwrap();
        assert_eq!(parsed.schema_version, 1);
        assert!(matches!(
            parsed.contains_user_data,
            UserDataPresence::Unknown
        ));
        for (from, to) in [
            ("schema_version = 1", ""),
            (
                "content_class = \"Unknown\"",
                "content_class = \"SafeToDelete\"",
            ),
            ("include_scope = \"Subtree\"", ""),
            ("include_scope = \"Subtree\"", "include_scope = \"Guess\""),
            (
                "schema_version = 1",
                "schema_version = 1\naction = \"delete\"",
            ),
            (
                "reviewers = [\"fixture-only\"]",
                "reviewers = [\"fixture-only\"]\ncommand = \"fixture\"",
            ),
        ] {
            assert!(toml::from_str::<ApplicationRuleV1>(&FIXTURE.replacen(from, to, 1)).is_err());
        }
    }

    fn selected_manifest() -> ValidatedOwnershipManifest {
        parse_ownership_manifest_toml(
            "schema_version = 1\nversion = \"0.1.1\"\nrule_ids = [\"org.example.fixture.cache\"]\n",
        )
        .unwrap()
    }

    fn synthetic_rule() -> ApplicationRuleV1 {
        let mut rule: ApplicationRuleV1 = toml::from_str(FIXTURE).unwrap();
        rule.fixture_ids = ["positive", "deceptive-negative", "boundary", "unicode"]
            .iter()
            .map(|s| (*s).to_owned())
            .collect();
        rule
    }

    fn check(rule: &ApplicationRuleV1) -> Result<ApplicationRuleV1, RuleCheckError> {
        check_rule_v1(&toml::to_string(rule).unwrap(), &selected_manifest())
    }

    #[test]
    fn lexical_checks_bind_manifest_and_fail_closed_on_hostile_paths() {
        let original = synthetic_rule();
        assert!(check(&original).is_ok());
        let empty = parse_ownership_manifest_toml(
            "schema_version = 1\nversion = \"0.1.1\"\nrule_ids = []\n",
        )
        .unwrap();
        assert!(matches!(
            check_rule_v1(&toml::to_string(&original).unwrap(), &empty),
            Err(RuleCheckError::ManifestMismatch)
        ));
        for path in [
            "C:/fixture/private",
            "//server/share",
            "%LOCALAPPDATA%",
            "%LOCALAPPDATA%/Vendor",
            "%LOCALAPPDATA%/Vendor/Cache/../../Documents/file",
            "%USERPROFILE%/Documents/Project",
            "%LOCALAPPDATA%/Vendor/Cache/item:stream",
            "%LOCALAPPDATA%/Vendor/Cache/[abc]",
            "%LOCALAPPDATA%/Vendor//Cache",
            "%LOCALAPPDATA%/Vendor/Cache/CON.txt",
            "%APPDATA%/Vendor/Cache",
            "%LOCALAPPDATA%/Vendor/%APPDATA%/Cache",
        ] {
            let mut rule = original.clone();
            rule.include = vec![path.into()];
            assert!(validation::checked_path(path, &rule.allowed_roots, true).is_none());
            assert!(
                matches!(check(&rule), Err(RuleCheckError::InvalidPath)),
                "accepted {path}"
            );
        }
        for path in [
            "",
            "%LOCALAPPDATA%/FixtureVendor/FixtureApp/Cache/../private",
            "%LOCALAPPDATA%/FixtureVendor/FixtureApp/Cache-other/file",
            "%LOCALAPPDATA%/FixtureVendor/FixtureApp/Cache/item:stream",
        ] {
            let mut rule = original.clone();
            rule.exclude = vec![path.into()];
            assert!(
                matches!(check(&rule), Err(RuleCheckError::InvalidPath)),
                "accepted exclude {path}"
            );
        }
        let mut unicode = original.clone();
        unicode.include = vec!["%LOCALAPPDATA%/厂商/应用/缓存".into()];
        unicode.exclude = vec!["%localappdata%/厂商/应用/缓存/保留".into()];
        assert!(check(&unicode).is_ok());
    }

    #[test]
    fn lexical_checks_reject_conflicting_classification_and_malformed_metadata() {
        let original = synthetic_rule();
        let mut rule = original.clone();
        rule.content_class = RuleContentClass::UserData;
        rule.contains_user_data = UserDataPresence::No;
        assert!(matches!(
            check(&rule),
            Err(RuleCheckError::UnsafeClassification)
        ));
        rule = original.clone();
        rule.content_class = RuleContentClass::SharedComponent;
        rule.relation = RuleRelation::Associated;
        assert!(matches!(
            check(&rule),
            Err(RuleCheckError::UnsafeClassification)
        ));
        rule = original.clone();
        rule.content_class = RuleContentClass::Cache;
        assert!(matches!(
            check(&rule),
            Err(RuleCheckError::UnsafeClassification)
        ));
        rule = original.clone();
        rule.fixture_ids.truncate(3);
        assert!(matches!(check(&rule), Err(RuleCheckError::InvalidIdentity)));
        rule = original.clone();
        rule.allowed_roots.push(RuleRoot::LocalAppData);
        assert!(matches!(check(&rule), Err(RuleCheckError::InvalidPath)));
        rule = original.clone();
        rule.review_metadata.reviewed_date = "2023-02-29".into();
        assert!(matches!(check(&rule), Err(RuleCheckError::InvalidReview)));
        rule = original.clone();
        rule.review_metadata.evidence_refs = vec!["C:/Users/private".into()];
        assert!(matches!(check(&rule), Err(RuleCheckError::InvalidReview)));
        rule = original;
        rule.ruleset_version = "0.1.2".into();
        assert!(matches!(
            check(&rule),
            Err(RuleCheckError::ManifestMismatch)
        ));
        assert!(matches!(
            check_rule_v1(&"x".repeat(64 * 1024 + 1), &selected_manifest()),
            Err(RuleCheckError::InputTooLarge)
        ));
    }

    #[test]
    fn lexical_rules_reject_empty_exclusion_lists_for_every_scope() {
        for scope in [RuleIncludeScope::Exact, RuleIncludeScope::Subtree] {
            let mut rule = synthetic_rule();
            rule.include_scope = scope;
            rule.exclude.clear();
            assert!(matches!(check(&rule), Err(RuleCheckError::InvalidPath)));
        }
    }

    #[test]
    fn exact_file_rule_uses_real_sibling_exclusions_without_widening_match() {
        let mut rule = synthetic_rule();
        rule.allowed_roots = vec![RuleRoot::AppData];
        rule.include_scope = RuleIncludeScope::Exact;
        rule.include = vec!["%APPDATA%/Code/User/settings.json".into()];
        rule.exclude = vec!["%APPDATA%/Code/User/profiles".into()];
        let compiled =
            compile_lexical_rule(&toml::to_string(&rule).unwrap(), &selected_manifest()).unwrap();
        assert_eq!(
            compiled.classify_tokenized("%APPDATA%/Code/User/settings.json"),
            LexicalCandidate::Potential
        );
        assert_eq!(
            compiled.classify_tokenized("%APPDATA%/Code/User/profiles/profile/settings.json"),
            LexicalCandidate::Excluded
        );
        assert_eq!(
            compiled.classify_tokenized("%APPDATA%/Code/User/profiles-other/settings.json"),
            LexicalCandidate::Outside
        );
        assert_eq!(
            compiled.classify_tokenized("%APPDATA%/Code/User/settings.json/child"),
            LexicalCandidate::Outside
        );
        for exclude in [
            "%APPDATA%/Code/User",
            "%APPDATA%/Code/User/settings.json",
            "%APPDATA%/Code/User/settings.json/imaginary",
            "%APPDATA%/Code/other",
        ] {
            rule.exclude = vec![exclude.into()];
            assert!(
                matches!(check(&rule), Err(RuleCheckError::InvalidPath)),
                "accepted {exclude}"
            );
        }
        rule.include = vec![
            "%APPDATA%/Code/User/settings.json".into(),
            "%APPDATA%/Code/User/profiles/profile/settings.json".into(),
        ];
        rule.exclude = vec!["%APPDATA%/Code/User/profiles".into()];
        assert!(matches!(check(&rule), Err(RuleCheckError::InvalidPath)));
    }

    #[test]
    fn lexical_filter_honors_component_boundaries_exclusions_and_unicode_uncertainty() {
        let source = toml::to_string(&synthetic_rule()).unwrap();
        let compiled = compile_lexical_rule(&source, &selected_manifest()).unwrap();
        for (candidate, expected) in [
            (
                "%LOCALAPPDATA%/FixtureVendor/FixtureApp/Cache",
                LexicalCandidate::Potential,
            ),
            (
                "%localappdata%/fixturevendor/fixtureapp/cache/entry",
                LexicalCandidate::Potential,
            ),
            (
                "%LOCALAPPDATA%/FixtureVendor/FixtureApp/Cache/Preserve/file",
                LexicalCandidate::Excluded,
            ),
            (
                "%LOCALAPPDATA%/FixtureVendor/FixtureApp/Cache/Preserve-other",
                LexicalCandidate::Potential,
            ),
            (
                "%LOCALAPPDATA%/FixtureVendor/FixtureApp/Cache-other/file",
                LexicalCandidate::Outside,
            ),
            (
                "%LOCALAPPDATA%/FixtureVendor/FixtureApp",
                LexicalCandidate::Outside,
            ),
            (
                "%LOCALAPPDATA%/FixtureVendor/FixtureApp/Cache/../private",
                LexicalCandidate::Indeterminate,
            ),
            (
                "%LOCALAPPDATA%/FixtureVendor/FixtureApp/Cache/Documents/project",
                LexicalCandidate::Indeterminate,
            ),
            ("C:/fixture/private", LexicalCandidate::Indeterminate),
        ] {
            assert_eq!(
                compiled.classify_tokenized(candidate),
                expected,
                "{candidate}"
            );
        }
        let mut unicode = synthetic_rule();
        unicode.include = vec!["%LOCALAPPDATA%/厂商/应用/缓存".into()];
        unicode.exclude = vec!["%LOCALAPPDATA%/厂商/应用/缓存/éxclude".into()];
        let compiled =
            compile_lexical_rule(&toml::to_string(&unicode).unwrap(), &selected_manifest())
                .unwrap();
        assert_eq!(
            compiled.classify_tokenized("%LOCALAPPDATA%/厂商/应用/缓存/éxclude/file"),
            LexicalCandidate::Excluded
        );
        assert_eq!(
            compiled.classify_tokenized("%LOCALAPPDATA%/厂商/应用/缓存/Éxclude/file"),
            LexicalCandidate::Indeterminate
        );
        assert_eq!(
            compiled.classify_tokenized("%LOCALAPPDATA%/厂商/应用/缓存/other"),
            LexicalCandidate::Indeterminate
        );
        let mut changed = synthetic_rule();
        changed.ruleset_version = "0.1.2".into();
        assert!(matches!(
            compile_lexical_rule(&toml::to_string(&changed).unwrap(), &selected_manifest()),
            Err(RuleCheckError::ManifestMismatch)
        ));
    }

    #[test]
    fn exact_include_scope_does_not_match_descendants_or_adjacent_names() {
        let mut rule = synthetic_rule();
        rule.include_scope = RuleIncludeScope::Exact;
        rule.exclude = vec!["%LOCALAPPDATA%/FixtureVendor/FixtureApp/Preserve".into()];
        let compiled =
            compile_lexical_rule(&toml::to_string(&rule).unwrap(), &selected_manifest()).unwrap();
        for (candidate, expected) in [
            (
                "%LOCALAPPDATA%/FixtureVendor/FixtureApp/Cache",
                LexicalCandidate::Potential,
            ),
            (
                "%LOCALAPPDATA%/FixtureVendor/FixtureApp/Cache/child",
                LexicalCandidate::Outside,
            ),
            (
                "%LOCALAPPDATA%/FixtureVendor/FixtureApp/Cache-other",
                LexicalCandidate::Outside,
            ),
            (
                "%LOCALAPPDATA%/FixtureVendor/FixtureApp",
                LexicalCandidate::Outside,
            ),
        ] {
            assert_eq!(compiled.classify_tokenized(candidate), expected);
        }
        rule.include = vec!["%LOCALAPPDATA%/FixtureVendor/FixtureApp/é.json".into()];
        rule.exclude = vec!["%LOCALAPPDATA%/FixtureVendor/FixtureApp/Preserve".into()];
        let compiled =
            compile_lexical_rule(&toml::to_string(&rule).unwrap(), &selected_manifest()).unwrap();
        assert_eq!(
            compiled.classify_tokenized("%LOCALAPPDATA%/FixtureVendor/FixtureApp/É.json"),
            LexicalCandidate::Indeterminate
        );
        assert_eq!(
            compiled.classify_tokenized("%LOCALAPPDATA%/FixtureVendor/FixtureApp/É.json/child"),
            LexicalCandidate::Outside
        );
    }

    #[test]
    fn documented_settings_candidate_remains_exact_and_conservative() {
        // Publicly documented shape with synthetic identities; no real file is read.
        let mut rule = synthetic_rule();
        rule.allowed_roots = vec![RuleRoot::AppData];
        rule.include_scope = RuleIncludeScope::Exact;
        rule.include = vec!["%APPDATA%/Code/User/settings.json".into()];
        rule.exclude = vec!["%APPDATA%/Code/User/profiles".into()];
        rule.content_class = RuleContentClass::Configuration;
        rule.contains_user_data = UserDataPresence::Yes;
        rule.risk_level = RuleRisk::Medium;
        let compiled =
            compile_lexical_rule(&toml::to_string(&rule).unwrap(), &selected_manifest()).unwrap();
        for (candidate, expected) in [
            (
                "%APPDATA%/Code/User/settings.json",
                LexicalCandidate::Potential,
            ),
            (
                r"%appdata%\code\user\SETTINGS.JSON",
                LexicalCandidate::Potential,
            ),
            (
                "%APPDATA%/Code/User/settings.json/child",
                LexicalCandidate::Outside,
            ),
            (
                "%APPDATA%/Code/User/settings.json.old",
                LexicalCandidate::Outside,
            ),
            (
                "%APPDATA%/Code - Insiders/User/settings.json",
                LexicalCandidate::Outside,
            ),
            (
                "%APPDATA%/Code/User/profiles/profile/settings.json",
                LexicalCandidate::Excluded,
            ),
            (
                "%APPDATA%/Cøde/User/settings.json",
                LexicalCandidate::Indeterminate,
            ),
            (
                "%APPDATA%/Code/User/../settings.json",
                LexicalCandidate::Indeterminate,
            ),
        ] {
            assert_eq!(compiled.classify_tokenized(candidate), expected);
        }
    }
}
