//! Pure lexical filtering. Results are not file ownership, review, or operation authority.

use super::validation::{check_rule_v1, checked_path, RuleCheckError};
use super::{RuleIncludeScope, RuleRoot};
use crate::application::is_project_component;
use crate::ValidatedOwnershipManifest;

/// A syntactically checked rule for lexical filtering only.
///
/// It retains untrusted path patterns privately and does not implement `Debug` or serialization.
/// It is not proof of review, root identity, containment, ownership, or cleanup authority.
pub struct LexicalRule {
    roots: Vec<RuleRoot>,
    include_scope: RuleIncludeScope,
    includes: Vec<String>,
    excludes: Vec<String>,
    pub(super) fixture_ids: Vec<String>,
}

/// Result of comparing one tokenized path with the rule's literal patterns.
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize)]
pub enum LexicalCandidate {
    /// Within an include and no exclude by the limited lexical comparison.
    Potential,
    /// Within an explicit exclusion.
    Excluded,
    /// Proven outside all includes by the limited lexical comparison.
    Outside,
    /// Invalid input or a non-ASCII comparison requires an authoritative Windows check.
    Indeterminate,
}

/// Compile bounded, manifest-selected rule syntax for pure lexical filtering.
/// No filesystem is accessed, no review is verified, and no rule is admitted for use.
pub fn compile_lexical_rule(
    source: &str,
    manifest: &ValidatedOwnershipManifest,
) -> Result<LexicalRule, RuleCheckError> {
    let rule = check_rule_v1(source, manifest)?;
    let includes = rule
        .include
        .iter()
        .map(|path| checked_path(path, &rule.allowed_roots, true))
        .collect::<Option<Vec<_>>>()
        .ok_or(RuleCheckError::InvalidPath)?;
    let excludes = rule
        .exclude
        .iter()
        .map(|path| checked_path(path, &rule.allowed_roots, false))
        .collect::<Option<Vec<_>>>()
        .ok_or(RuleCheckError::InvalidPath)?;
    Ok(LexicalRule {
        roots: rule.allowed_roots,
        include_scope: rule.include_scope,
        includes,
        excludes,
        fixture_ids: rule.fixture_ids,
    })
}

impl LexicalRule {
    /// Compare a tokenized candidate; full paths and filesystem identities are not accepted.
    ///
    /// `Potential` is not an ownership assertion. Before any production mapping, an adapter
    /// must bind the token to the current verified root, verify identities and reparse behavior,
    /// and apply authoritative Windows name comparison and reviewed rule admission.
    pub fn classify_tokenized(&self, path: &str) -> LexicalCandidate {
        let Some(candidate) = checked_path(path, &self.roots, false) else {
            return LexicalCandidate::Indeterminate;
        };
        let mut within = false;
        let mut unknown = false;
        for include in &self.includes {
            if self.include_scope == RuleIncludeScope::Exact
                && include.split('/').count() != candidate.split('/').count()
            {
                continue;
            }
            match prefix_relation(include, &candidate) {
                Prefix::Yes => within = true,
                Prefix::Unknown => unknown = true,
                Prefix::No => {}
            }
        }
        if !within {
            // Exact-file rules may explicitly protect a sibling subtree. Report a definite
            // exclusion even though that path is already outside the exact include.
            if self
                .excludes
                .iter()
                .any(|exclude| matches!(prefix_relation(exclude, &candidate), Prefix::Yes))
            {
                return LexicalCandidate::Excluded;
            }
            return if unknown {
                LexicalCandidate::Indeterminate
            } else {
                LexicalCandidate::Outside
            };
        }
        for exclude in &self.excludes {
            match prefix_relation(exclude, &candidate) {
                Prefix::Yes => return LexicalCandidate::Excluded,
                Prefix::Unknown => return LexicalCandidate::Indeterminate,
                Prefix::No => {}
            }
        }
        if candidate.split('/').skip(1).any(is_project_component) {
            return LexicalCandidate::Indeterminate;
        }
        LexicalCandidate::Potential
    }
}

#[derive(Clone, Copy)]
enum Prefix {
    Yes,
    No,
    Unknown,
}

fn prefix_relation(prefix: &str, candidate: &str) -> Prefix {
    let mut candidate_parts = candidate.split('/');
    let mut unknown = false;
    for expected in prefix.split('/') {
        let Some(actual) = candidate_parts.next() else {
            return Prefix::No;
        };
        if expected == actual {
            continue;
        }
        if expected.is_ascii() && actual.is_ascii() {
            return Prefix::No;
        }
        unknown = true;
    }
    if unknown {
        Prefix::Unknown
    } else {
        Prefix::Yes
    }
}
