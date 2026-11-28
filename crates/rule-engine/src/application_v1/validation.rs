//! Lexical checks only: no rule admission, filesystem access, or review verification.

use std::collections::BTreeSet;

use super::{
    ApplicationRuleV1, RuleContentClass, RuleIncludeScope, RuleRelation, RuleRisk, RuleRoot,
    UserDataPresence,
};
use crate::application::{is_project_component, is_reverse_domain_id, valid_windows_component};
use crate::ValidatedOwnershipManifest;

/// Privacy-preserving failure category; never contains paths or rule text.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RuleCheckError {
    /// TOML input is too large.
    InputTooLarge,
    /// TOML syntax, fields, or enum values are invalid.
    InvalidToml,
    /// The rule is not selected by the current manifest or version differs.
    ManifestMismatch,
    /// Identity, collection size, or duplicate constraints failed.
    InvalidIdentity,
    /// Literal root, component, include, or exclude constraints failed.
    InvalidPath,
    /// User-data, shared-component, or risk declarations conflict.
    UnsafeClassification,
    /// Claimed review metadata is missing or malformed.
    InvalidReview,
}

/// Parse and check an untrusted rule against a manifest without admitting it for use.
///
/// This only validates bounded syntax and conservative declarations. It does not verify
/// review evidence, fixture truth, application identity, expanded roots, filesystem identity,
/// Windows Unicode comparison, or reparse containment. No matching or operation is authorized.
pub fn check_rule_v1(
    source: &str,
    manifest: &ValidatedOwnershipManifest,
) -> Result<ApplicationRuleV1, RuleCheckError> {
    if source.len() > 64 * 1024 {
        return Err(RuleCheckError::InputTooLarge);
    }
    let rule: ApplicationRuleV1 =
        toml::from_str(source).map_err(|_| RuleCheckError::InvalidToml)?;
    let manifest = manifest.inner();
    if rule.schema_version != 1
        || rule.schema_version != manifest.schema_version
        || rule.ruleset_version != manifest.version
        || !manifest.rule_ids.contains(&rule.rule_id)
    {
        return Err(RuleCheckError::ManifestMismatch);
    }
    if !is_reverse_domain_id(&rule.rule_id)
        || !unique_identifiers(&rule.application_ids, 1, 32)
        || !unique_identifiers(&rule.fixture_ids, 4, 64)
        || !is_identifier(&rule.consequence_code)
        || rule.supported_versions.as_ref().is_some_and(|versions| {
            versions.is_empty()
                || versions.len() > 32
                || versions.iter().any(|s| !bounded_text(s, 128))
        })
    {
        return Err(RuleCheckError::InvalidIdentity);
    }
    if rule.allowed_roots.is_empty()
        || rule.allowed_roots.len() > 10
        || rule
            .allowed_roots
            .iter()
            .enumerate()
            .any(|(i, root)| rule.allowed_roots[..i].contains(root))
        || rule.include.is_empty()
        || rule.include.len() > 64
        || rule.exclude.is_empty()
        || rule.exclude.len() > 64
    {
        return Err(RuleCheckError::InvalidPath);
    }
    let includes = rule
        .include
        .iter()
        .map(|path| checked_path(path, &rule.allowed_roots, true))
        .collect::<Option<Vec<_>>>()
        .ok_or(RuleCheckError::InvalidPath)?;
    if includes.iter().collect::<BTreeSet<_>>().len() != includes.len() {
        return Err(RuleCheckError::InvalidPath);
    }
    let excludes = rule
        .exclude
        .iter()
        .map(|path| checked_path(path, &rule.allowed_roots, false))
        .collect::<Option<Vec<_>>>()
        .ok_or(RuleCheckError::InvalidPath)?;
    if excludes.iter().collect::<BTreeSet<_>>().len() != excludes.len()
        || excludes.iter().any(|exclude| match rule.include_scope {
            RuleIncludeScope::Subtree => !includes
                .iter()
                .any(|include| is_descendant(exclude, include)),
            RuleIncludeScope::Exact => {
                let near_include = includes.iter().any(|include| {
                    include
                        .rsplit_once('/')
                        .is_some_and(|(parent, _)| is_descendant(exclude, parent))
                });
                let overlaps_include = includes.iter().any(|include| {
                    exclude == include
                        || is_descendant(exclude, include)
                        || is_descendant(include, exclude)
                });
                !near_include || overlaps_include
            }
        })
    {
        return Err(RuleCheckError::InvalidPath);
    }
    if matches!(
        rule.content_class,
        RuleContentClass::UserData | RuleContentClass::ProjectData
    ) && matches!(rule.contains_user_data, UserDataPresence::No)
        || matches!(
            rule.content_class,
            RuleContentClass::Cache | RuleContentClass::GeneratedOutput
        ) && !matches!(rule.contains_user_data, UserDataPresence::No)
        || matches!(
            rule.content_class,
            RuleContentClass::SharedComponent | RuleContentClass::SystemComponent
        ) && matches!(rule.relation, RuleRelation::Associated)
        || matches!(
            rule.content_class,
            RuleContentClass::UserData
                | RuleContentClass::ProjectData
                | RuleContentClass::SharedComponent
                | RuleContentClass::Runtime
                | RuleContentClass::InstallerPackageCache
                | RuleContentClass::SystemComponent
                | RuleContentClass::Unknown
        ) && matches!(rule.risk_level, RuleRisk::Low)
    {
        return Err(RuleCheckError::UnsafeClassification);
    }
    if !bounded_text(&rule.risk_rationale, 1024)
        || !unique_identifiers(&rule.review_metadata.reviewers, 1, 16)
        || !unique_identifiers(&rule.review_metadata.evidence_refs, 1, 64)
        || !valid_date(&rule.review_metadata.reviewed_date)
    {
        return Err(RuleCheckError::InvalidReview);
    }
    Ok(rule)
}

fn is_descendant(path: &str, parent: &str) -> bool {
    path.strip_prefix(parent)
        .is_some_and(|suffix| suffix.starts_with('/'))
}

pub(super) fn checked_path(path: &str, roots: &[RuleRoot], include: bool) -> Option<String> {
    if path.encode_utf16().count() > 4096 {
        return None;
    }
    let path = path.replace('\\', "/");
    let mut components = path.split('/');
    let token = components.next()?.to_ascii_uppercase();
    let (root, minimum) = match token.as_str() {
        "%APPDATA%" => (RuleRoot::AppData, 2),
        "%LOCALAPPDATA%" => (RuleRoot::LocalAppData, 2),
        "%PROGRAMDATA%" => (RuleRoot::ProgramData, 2),
        "%PROGRAMFILES%" => (RuleRoot::ProgramFiles, 2),
        "%PROGRAMFILES(X86)%" => (RuleRoot::ProgramFilesX86, 2),
        "%USERPROFILE%" => (RuleRoot::UserProfile, 2),
        "%INSTALLROOT%" => (RuleRoot::InstallRoot, 1),
        "%PACKAGEROOT%" => (RuleRoot::PackageRoot, 1),
        "%PORTABLEROOT%" => (RuleRoot::PortableRoot, 1),
        "%SCANROOT%" => (RuleRoot::ScanRoot, 1),
        _ => return None,
    };
    if !roots.contains(&root) {
        return None;
    }
    let parts: Vec<_> = components.collect();
    if parts.len() < minimum
        || parts
            .iter()
            .any(|part| !valid_windows_component(part) || (include && is_project_component(part)))
    {
        return None;
    }
    Some(path.to_ascii_uppercase())
}

fn is_identifier(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value.bytes().all(|b| {
            b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_' | b':' | b'{' | b'}' | b'!')
        })
}

fn unique_identifiers(values: &[String], min: usize, max: usize) -> bool {
    values.len() >= min
        && values.len() <= max
        && values.iter().all(|value| is_identifier(value))
        && values.iter().collect::<BTreeSet<_>>().len() == values.len()
}

fn bounded_text(value: &str, max: usize) -> bool {
    !value.trim().is_empty() && value.len() <= max && !value.chars().any(char::is_control)
}

fn valid_date(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.len() != 10
        || bytes[4] != b'-'
        || bytes[7] != b'-'
        || bytes
            .iter()
            .enumerate()
            .any(|(i, b)| i != 4 && i != 7 && !b.is_ascii_digit())
    {
        return false;
    }
    let year = value[0..4].parse::<u32>().unwrap_or(0);
    let month = value[5..7].parse::<u32>().unwrap_or(0);
    let day = value[8..10].parse::<u32>().unwrap_or(0);
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => 0,
    };
    year != 0 && day > 0 && day <= days
}
