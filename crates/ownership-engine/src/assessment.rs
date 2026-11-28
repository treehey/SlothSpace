//! Deterministic ownership scoring.

use std::collections::HashMap;

use crate::{OwnershipEvidence, OwnershipEvidenceKind};

/// Coarse confidence shown to users alongside the supporting evidence.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Confidence {
    /// Insufficient evidence. Automatic cleanup must not be offered.
    Low,
    /// Useful but not conclusive evidence.
    Medium,
    /// Strong, independently explainable evidence.
    High,
}

/// Result for one application candidate.
#[derive(Clone, Debug, PartialEq)]
pub struct OwnershipAssessment {
    /// Application candidate being assessed.
    pub app_id: String,
    /// Score in the inclusive range 0–100.
    pub score: f32,
    /// User-facing confidence band.
    pub confidence: Confidence,
    /// Evidence for this candidate, strongest first.
    pub evidence: Vec<OwnershipEvidence>,
    /// Whether confidence is sufficient to show an automated cleanup suggestion.
    pub allows_automatic_suggestion: bool,
}

/// Assess a candidate using the strongest observation plus limited corroboration.
///
/// Only the strongest observation of each kind contributes. This prevents repeated weak matches
/// from manufacturing confidence. A known-system rule is a conservative veto.
pub fn assess_candidate(app_id: &str, all_evidence: &[OwnershipEvidence]) -> OwnershipAssessment {
    let mut evidence = all_evidence
        .iter()
        .filter(|item| item.app_id == app_id)
        .cloned()
        .collect::<Vec<_>>();

    evidence.sort_by(|left, right| right.score.total_cmp(&left.score));
    let is_known_system = evidence
        .iter()
        .any(|item| item.kind == OwnershipEvidenceKind::KnownSystemRule);

    let mut strongest_by_kind = HashMap::<OwnershipEvidenceKind, f32>::new();
    for item in &evidence {
        let score = if item.score.is_finite() {
            item.score.clamp(0.0, 100.0)
        } else {
            0.0
        };
        strongest_by_kind
            .entry(item.kind)
            .and_modify(|current| *current = current.max(score))
            .or_insert(score);
    }

    let mut distinct_scores = strongest_by_kind.values().copied().collect::<Vec<_>>();
    distinct_scores.sort_by(f32::total_cmp);
    distinct_scores.reverse();
    let strongest = distinct_scores.first().copied().unwrap_or(0.0);
    let corroboration = distinct_scores.iter().skip(1).sum::<f32>() * 0.10;
    let score = if is_known_system {
        0.0
    } else {
        (strongest + corroboration).clamp(0.0, 100.0)
    };
    let confidence = if score >= 80.0 {
        Confidence::High
    } else if score >= 60.0 {
        Confidence::Medium
    } else {
        Confidence::Low
    };

    OwnershipAssessment {
        app_id: app_id.to_owned(),
        score,
        confidence,
        evidence,
        allows_automatic_suggestion: confidence != Confidence::Low && !is_known_system,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn evidence(kind: OwnershipEvidenceKind) -> OwnershipEvidence {
        OwnershipEvidence::with_default_score(kind, "org.example.app", r"C:\Apps\Example", "test")
    }

    #[test]
    fn exact_install_location_produces_high_confidence() {
        let assessment = assess_candidate(
            "org.example.app",
            &[evidence(OwnershipEvidenceKind::ExactInstallLocation)],
        );

        assert!((assessment.score - 100.0).abs() < f32::EPSILON);
        assert_eq!(assessment.confidence, Confidence::High);
        assert!(assessment.allows_automatic_suggestion);
    }

    #[test]
    fn repeated_name_similarity_cannot_manufacture_confidence() {
        let weak = evidence(OwnershipEvidenceKind::NameSimilarity);
        let assessment = assess_candidate("org.example.app", &[weak.clone(), weak.clone(), weak]);

        assert!((assessment.score - 20.0).abs() < f32::EPSILON);
        assert_eq!(assessment.confidence, Confidence::Low);
        assert!(!assessment.allows_automatic_suggestion);
    }

    #[test]
    fn system_rule_vetoes_other_application_evidence() {
        let assessment = assess_candidate(
            "org.example.app",
            &[
                evidence(OwnershipEvidenceKind::ExactInstallLocation),
                evidence(OwnershipEvidenceKind::KnownSystemRule),
            ],
        );

        assert!(assessment.score.abs() < f32::EPSILON);
        assert_eq!(assessment.confidence, Confidence::Low);
        assert!(!assessment.allows_automatic_suggestion);
    }

    #[test]
    fn non_finite_or_out_of_range_scores_cannot_escape_bounds() {
        let mut invalid = evidence(OwnershipEvidenceKind::NameSimilarity);
        invalid.score = f32::NAN;
        let mut excessive = evidence(OwnershipEvidenceKind::PublisherSignatureMatch);
        excessive.score = 1_000.0;

        let assessment = assess_candidate("org.example.app", &[invalid, excessive]);

        assert!(assessment.score.is_finite());
        assert!((assessment.score - 100.0).abs() < f32::EPSILON);
    }
}
