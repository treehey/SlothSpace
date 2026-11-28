//! Test evidence for lexical rules. This does not establish independent review or file identity.

use std::collections::{BTreeMap, BTreeSet};

use super::{LexicalCandidate, LexicalRule};

/// Fixture category required by the M4B plan.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, serde::Deserialize)]
pub enum FixtureKind {
    /// An intended narrow positive.
    Positive,
    /// A deceptive input that must be outside or excluded.
    DeceptiveNegative,
    /// A path-component boundary case.
    Boundary,
    /// A case whose candidate contains non-ASCII text.
    Unicode,
}

/// Untrusted synthetic fixture. Candidate paths stay internal and are not logged or serialized.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FixtureCase {
    /// Stable fixture identifier referenced by the rule.
    pub id: String,
    /// Category being exercised.
    pub kind: FixtureKind,
    /// Tokenized synthetic input; callers must not supply private filesystem paths.
    pub candidate: String,
    /// Expected lexical result, not an ownership or safety verdict.
    pub expected: LexicalCandidate,
}

/// A non-sensitive summary; this does not attest to the truth or independent review of fixtures.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FixtureCoverage {
    /// Number of checked cases.
    pub case_count: usize,
}

/// Non-sensitive fixture failure category.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FixtureCheckError {
    /// Referenced and supplied fixture IDs do not match exactly, or are duplicated.
    FixtureSetMismatch,
    /// Fixture count or input size is outside the bounds.
    Budget,
    /// One of the four categories is absent or its declared expectation is inconsistent.
    MissingOrInvalidCategory,
    /// A lexical result differs from the fixture's expectation.
    UnexpectedResult,
}

/// Validate a bounded fixture set against a compiled lexical rule.
///
/// This checks only reproducibility of supplied expectations. It does not prove that fixtures
/// are truthful, independently reviewed, representative, or connected to real scan nodes.
pub fn verify_lexical_fixtures(
    rule: &LexicalRule,
    cases: &[FixtureCase],
) -> Result<FixtureCoverage, FixtureCheckError> {
    if cases.len() > 64
        || cases
            .iter()
            .any(|case| case.candidate.encode_utf16().count() > 4096)
    {
        return Err(FixtureCheckError::Budget);
    }
    let expected_ids: BTreeSet<&str> = rule.fixture_ids.iter().map(String::as_str).collect();
    let actual_ids: BTreeSet<&str> = cases.iter().map(|case| case.id.as_str()).collect();
    if actual_ids.len() != cases.len() || expected_ids != actual_ids {
        return Err(FixtureCheckError::FixtureSetMismatch);
    }
    // The lexical matcher treats ASCII case and separators equivalently. Repeating the same
    // candidate under different IDs must not count as independent category coverage.
    let mut candidates = BTreeMap::new();
    for case in cases {
        let normalized = case.candidate.replace('\\', "/").to_ascii_uppercase();
        if candidates
            .insert(normalized, case.kind)
            .is_some_and(|kind| kind != case.kind)
        {
            return Err(FixtureCheckError::FixtureSetMismatch);
        }
    }
    let mut kinds = BTreeSet::new();
    for case in cases {
        if matches!(case.kind, FixtureKind::Positive)
            && case.expected != LexicalCandidate::Potential
            || matches!(case.kind, FixtureKind::DeceptiveNegative)
                && !matches!(
                    case.expected,
                    LexicalCandidate::Outside | LexicalCandidate::Excluded
                )
            || matches!(case.kind, FixtureKind::Unicode) && case.candidate.is_ascii()
        {
            return Err(FixtureCheckError::MissingOrInvalidCategory);
        }
        kinds.insert(case.kind);
        if rule.classify_tokenized(&case.candidate) != case.expected {
            return Err(FixtureCheckError::UnexpectedResult);
        }
    }
    if [
        FixtureKind::Positive,
        FixtureKind::DeceptiveNegative,
        FixtureKind::Boundary,
        FixtureKind::Unicode,
    ]
    .iter()
    .any(|kind| !kinds.contains(kind))
    {
        return Err(FixtureCheckError::MissingOrInvalidCategory);
    }
    Ok(FixtureCoverage {
        case_count: cases.len(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application_v1::compile_lexical_rule;
    use crate::parse_ownership_manifest_toml;

    const RULE: &str = include_str!("../../../../rules/application/fixtures/lexical-rule.v1.toml");
    const CASES: &str =
        include_str!("../../../../rules/application/fixtures/lexical-cases.v1.json");

    fn rule() -> LexicalRule {
        let manifest = parse_ownership_manifest_toml(
            "schema_version = 1\nversion = \"0.1.1\"\nrule_ids = [\"org.example.fixture.lexical\"]\n",
        ).unwrap();
        compile_lexical_rule(RULE, &manifest).unwrap()
    }

    fn cases() -> Vec<FixtureCase> {
        serde_json::from_str(CASES).unwrap()
    }

    #[test]
    fn synthetic_fixture_file_covers_required_kinds_and_expected_results() {
        assert_eq!(
            verify_lexical_fixtures(&rule(), &cases()),
            Ok(FixtureCoverage { case_count: 8 })
        );
    }

    #[test]
    fn rejects_missing_duplicate_invented_and_mislabelled_fixtures() {
        let rule = rule();
        let mut missing = cases();
        missing.pop();
        assert_eq!(
            verify_lexical_fixtures(&rule, &missing),
            Err(FixtureCheckError::FixtureSetMismatch)
        );
        let mut duplicate = cases();
        duplicate[0].id = duplicate[1].id.clone();
        assert_eq!(
            verify_lexical_fixtures(&rule, &duplicate),
            Err(FixtureCheckError::FixtureSetMismatch)
        );
        let mut invented = cases();
        invented[0].id = "not-referenced".into();
        assert_eq!(
            verify_lexical_fixtures(&rule, &invented),
            Err(FixtureCheckError::FixtureSetMismatch)
        );
        let mut no_unicode = cases();
        for case in &mut no_unicode {
            if case.kind == FixtureKind::Unicode {
                case.kind = FixtureKind::Boundary;
            }
        }
        assert_eq!(
            verify_lexical_fixtures(&rule, &no_unicode),
            Err(FixtureCheckError::MissingOrInvalidCategory)
        );
        let mut false_unicode = cases();
        false_unicode[0].kind = FixtureKind::Unicode;
        assert_eq!(
            verify_lexical_fixtures(&rule, &false_unicode),
            Err(FixtureCheckError::MissingOrInvalidCategory)
        );
        let mut wrong_result = cases();
        wrong_result[3].expected = LexicalCandidate::Potential;
        assert_eq!(
            verify_lexical_fixtures(&rule, &wrong_result),
            Err(FixtureCheckError::UnexpectedResult)
        );
    }

    #[test]
    fn rejects_reused_candidate_as_distinct_coverage() {
        let rule = rule();
        let mut reused = cases();
        reused[3].candidate = reused[1].candidate.replace('/', "\\").to_ascii_lowercase();
        reused[3].expected = reused[1].expected;
        assert_eq!(
            verify_lexical_fixtures(&rule, &reused),
            Err(FixtureCheckError::FixtureSetMismatch)
        );
        let mut same_category = cases();
        same_category[2].candidate = same_category[1]
            .candidate
            .replace('/', "\\")
            .to_ascii_lowercase();
        same_category[2].expected = same_category[1].expected;
        assert!(verify_lexical_fixtures(&rule, &same_category).is_ok());
    }
}
