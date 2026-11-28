//! Read-only, scan-local semantic analysis kept outside the M3 cleanup boundary.
//!
//! This module consumes only the completed scan's already-retained `FileSystemNode` values. It
//! has no Tauri command, filesystem adapter, registry access, or cleanup dependency. Its result
//! is explanatory data for the core-value validation branch, never an operation capability.

use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

use fs_model::{FileSystemNode, NodeType, ScanState};
use ownership_engine::{
    ActionBoundary, CollectedObservation, CollectionContext, DevelopmentWorkflowRules,
    ScanTreeSemanticCollector, SemanticAssessment, Subject, UnknownReason,
    DEVELOPMENT_WORKFLOW_RULESET_VERSION, SCAN_TREE_COLLECTOR_SCHEMA_VERSION,
};

/// Input copied from one exact completed scan before background semantic analysis starts.
#[derive(Clone, Debug)]
pub(crate) struct SemanticAnalysisInput {
    /// The existing M3 task ID. It is the scan-local semantic result identity.
    pub(crate) scan_id: String,
    /// Complete raw nodes already retained by the M3 scan registry.
    pub(crate) nodes: Vec<FileSystemNode>,
    /// Count reported by the original scan terminal, without retaining issue paths.
    pub(crate) scan_issue_count: u64,
}

/// Internal, read-only result for one scan ID.
#[derive(Clone, Debug)]
pub(crate) enum SemanticAnalysisOutcome {
    /// The collector and all validation-only rules completed successfully.
    Ready(SemanticAnalysisReady),
    /// The original scan or its retained input cannot support semantic interpretation.
    Unavailable(SemanticAnalysisUnavailable),
    /// The semantic sidecar itself rejected or failed to interpret otherwise completed input.
    Failed(SemanticAnalysisFailed),
}

impl SemanticAnalysisOutcome {
    /// Build a result that intentionally carries no semantic assignments.
    pub(crate) fn unavailable(
        scan_id: String,
        reason: SemanticUnavailableReason,
        scan_issue_count: u64,
    ) -> Self {
        Self::Unavailable(SemanticAnalysisUnavailable {
            scan_id,
            reason,
            scan_issue_summary: ScanIssueSummary {
                total_count: scan_issue_count,
            },
        })
    }

    /// Return the only scan ID to which this outcome belongs.
    pub(crate) fn scan_id(&self) -> &str {
        match self {
            Self::Ready(ready) => &ready.scan_id,
            Self::Unavailable(unavailable) => &unavailable.scan_id,
            Self::Failed(failed) => &failed.scan_id,
        }
    }

    /// Semantic data may only cross the validation boundary as explanations.
    pub(crate) fn assignments_are_inform_only(&self) -> bool {
        match self {
            Self::Ready(ready) => ready
                .assignments
                .iter()
                .all(|assessment| assessment.action_boundary == ActionBoundary::InformOnly),
            Self::Unavailable(_) | Self::Failed(_) => true,
        }
    }
}

/// Successful explanatory data produced for one completed scan.
#[allow(
    dead_code,
    reason = "The validation-only outcome is retained for internal tests and a later debug-only surface; this task intentionally adds no production IPC consumer."
)]
#[derive(Clone, Debug)]
pub(crate) struct SemanticAnalysisReady {
    /// Existing M3 task ID; this result is invalid for every other scan.
    pub(crate) scan_id: String,
    /// Version of the narrow semantic ruleset that produced the assessments.
    pub(crate) ruleset_version: String,
    /// Version of the collector fact schema.
    pub(crate) collector_schema_version: String,
    /// All distinct subjects mentioned by the assessment assignments.
    pub(crate) subjects: Vec<Subject>,
    /// Read-only observations retained for explanation and future validation.
    pub(crate) observations: Vec<CollectedObservation>,
    /// Per-node semantic assessments. Every assessment is `InformOnly`.
    pub(crate) assignments: Vec<SemanticAssessment>,
    /// Logical byte measurements retained from the completed scan for display-only aggregation.
    ///
    /// These measurements remain scan-local facts. They are not reclaimable-space estimates and
    /// must never be interpreted as a cleanup authorization.
    pub(crate) node_logical_bytes: BTreeMap<fs_model::NodeId, u64>,
    /// Conservative count summary for assessments that remain unknown.
    pub(crate) unknown_summary: SemanticUnknownSummary,
    /// Original scan issue count, intentionally without issue paths.
    pub(crate) scan_issue_summary: ScanIssueSummary,
    /// Measured sidecar work and lower-bound temporary node-copy cost.
    pub(crate) performance: SemanticAnalysisPerformance,
}

/// Why a semantic sidecar result intentionally has no assignments.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum SemanticUnavailableReason {
    /// A completed scan's sidecar has not run yet.
    NotStarted,
    /// The source scan was cancelled and therefore is not a complete semantic input.
    ScanCancelled,
    /// The source scan completed partially and therefore is not a complete semantic input.
    ScanPartial,
    /// The source scan failed or had no trustworthy terminal.
    ScanFailed,
    /// The completed scan did not retain any nodes.
    MissingNodeSet,
    /// The retained scan did not expose one complete directory root.
    MissingCompleteRoot,
}

/// A no-assignment semantic state for an unsupported source scan.
#[allow(
    dead_code,
    reason = "The validation-only outcome is retained for internal tests and a later debug-only surface; this task intentionally adds no production IPC consumer."
)]
#[derive(Clone, Debug)]
pub(crate) struct SemanticAnalysisUnavailable {
    /// Existing M3 task ID.
    pub(crate) scan_id: String,
    /// Stable reason that no result may be consumed.
    pub(crate) reason: SemanticUnavailableReason,
    /// Original scan issue count only.
    pub(crate) scan_issue_summary: ScanIssueSummary,
}

/// Stable semantic-sidecar failure category without logging a real path.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum SemanticAnalysisFailureKind {
    /// The collector rejected an internally inconsistent retained scan tree.
    CollectorRejected,
    /// A semantic assessment crossed its validation-only operation-boundary invariant.
    InformOnlyInvariant,
}

/// A sidecar failure that never changes the original scan terminal state.
#[allow(
    dead_code,
    reason = "The validation-only outcome is retained for internal tests and a later debug-only surface; this task intentionally adds no production IPC consumer."
)]
#[derive(Clone, Debug)]
pub(crate) struct SemanticAnalysisFailed {
    /// Existing M3 task ID.
    pub(crate) scan_id: String,
    /// Stable sidecar-only failure category.
    pub(crate) kind: SemanticAnalysisFailureKind,
    /// Original scan issue count only.
    pub(crate) scan_issue_summary: ScanIssueSummary,
    /// Time spent before the sidecar failed.
    pub(crate) collector_duration: Duration,
}

/// Summary of unknown outcomes without exposing paths in any diagnostic surface.
#[derive(Clone, Debug, Default)]
pub(crate) struct SemanticUnknownSummary {
    /// Assessments whose only conservative outcome remains unknown.
    pub(crate) unknown_assessment_count: usize,
    /// Occurrences of each retained unknown reason.
    pub(crate) reason_counts: BTreeMap<UnknownReason, usize>,
}

/// Original scan issue summary intentionally limited to a count.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct ScanIssueSummary {
    /// Number of issues reported by the M3 scan terminal.
    pub(crate) total_count: u64,
}

/// Measured background work for one semantic sidecar run.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct SemanticAnalysisPerformance {
    /// Count of nodes supplied by the completed M3 scan.
    pub(crate) node_count: usize,
    /// Size of the `FileSystemNode` structs in the temporary clone, excluding heap allocations.
    pub(crate) temporary_node_clone_struct_bytes_lower_bound: usize,
    /// Wall-clock structural collection duration.
    pub(crate) collector_duration: Duration,
    /// Wall-clock validation-only rule evaluation duration.
    pub(crate) rule_evaluation_duration: Duration,
}

/// Analyze one complete scan without reading the filesystem or changing M3 state.
pub(crate) fn analyze_completed_scan(input: SemanticAnalysisInput) -> SemanticAnalysisOutcome {
    if input.nodes.is_empty() {
        return SemanticAnalysisOutcome::unavailable(
            input.scan_id,
            SemanticUnavailableReason::MissingNodeSet,
            input.scan_issue_count,
        );
    }

    let roots = input
        .nodes
        .iter()
        .filter(|node| node.parent_id.is_none())
        .collect::<Vec<_>>();
    let Some(root) = (roots.len() == 1).then(|| roots[0]) else {
        return SemanticAnalysisOutcome::unavailable(
            input.scan_id,
            SemanticUnavailableReason::MissingCompleteRoot,
            input.scan_issue_count,
        );
    };
    if root.node_type != NodeType::Directory || root.scan_state != ScanState::Complete {
        return SemanticAnalysisOutcome::unavailable(
            input.scan_id,
            SemanticUnavailableReason::MissingCompleteRoot,
            input.scan_issue_count,
        );
    }

    let context = CollectionContext {
        scan_root: Some(root.path.clone()),
        ..CollectionContext::default()
    };
    let collector_started = Instant::now();
    let collected = ScanTreeSemanticCollector.collect(&input.nodes, &context);
    let collector_duration = collector_started.elapsed();
    let collected = match collected {
        Ok(collected) => collected,
        Err(_) => {
            return SemanticAnalysisOutcome::Failed(SemanticAnalysisFailed {
                scan_id: input.scan_id,
                kind: SemanticAnalysisFailureKind::CollectorRejected,
                scan_issue_summary: ScanIssueSummary {
                    total_count: input.scan_issue_count,
                },
                collector_duration,
            });
        }
    };

    let rules_started = Instant::now();
    let assignments = collected
        .semantic_observations
        .iter()
        .map(|observation| DevelopmentWorkflowRules.assess(observation))
        .collect::<Vec<_>>();
    let rule_evaluation_duration = rules_started.elapsed();
    if assignments
        .iter()
        .any(|assessment| assessment.action_boundary != ActionBoundary::InformOnly)
    {
        return SemanticAnalysisOutcome::Failed(SemanticAnalysisFailed {
            scan_id: input.scan_id,
            kind: SemanticAnalysisFailureKind::InformOnlyInvariant,
            scan_issue_summary: ScanIssueSummary {
                total_count: input.scan_issue_count,
            },
            collector_duration,
        });
    }

    let subjects = assignments
        .iter()
        .flat_map(|assessment| {
            assessment
                .assignments
                .iter()
                .map(|assignment| assignment.subject.clone())
        })
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let unknown_summary = unknown_summary(&assignments);
    let node_logical_bytes = input
        .nodes
        .iter()
        .map(|node| (node.id, node.logical_size))
        .collect();
    SemanticAnalysisOutcome::Ready(SemanticAnalysisReady {
        scan_id: input.scan_id,
        ruleset_version: DEVELOPMENT_WORKFLOW_RULESET_VERSION.to_owned(),
        collector_schema_version: SCAN_TREE_COLLECTOR_SCHEMA_VERSION.to_owned(),
        subjects,
        observations: collected.collected_observations,
        assignments,
        node_logical_bytes,
        unknown_summary,
        scan_issue_summary: ScanIssueSummary {
            total_count: input.scan_issue_count,
        },
        performance: SemanticAnalysisPerformance {
            node_count: input.nodes.len(),
            temporary_node_clone_struct_bytes_lower_bound: input
                .nodes
                .len()
                .saturating_mul(std::mem::size_of::<FileSystemNode>()),
            collector_duration,
            rule_evaluation_duration,
        },
    })
}

fn unknown_summary(assignments: &[SemanticAssessment]) -> SemanticUnknownSummary {
    let mut summary = SemanticUnknownSummary::default();
    for assessment in assignments {
        if assessment.is_unknown() {
            summary.unknown_assessment_count = summary.unknown_assessment_count.saturating_add(1);
        }
        for reason in &assessment.unknown_reasons {
            *summary.reason_counts.entry(*reason).or_default() += 1;
        }
    }
    summary
}

#[cfg(test)]
mod tests {
    use super::{analyze_completed_scan, SemanticAnalysisInput, SemanticAnalysisOutcome};
    use fs_model::{FileSystemNode, NodeId, NodeType, ScanState};

    fn scale_fixture(node_count: usize) -> Vec<FileSystemNode> {
        let root =
            std::path::PathBuf::from(r"C:\semantic-sidecar-scale").join(node_count.to_string());
        let mut nodes = Vec::with_capacity(node_count);
        nodes.push(FileSystemNode {
            id: NodeId(1),
            parent_id: None,
            path: root.clone(),
            name: "scale-root".into(),
            node_type: NodeType::Directory,
            logical_size: 0,
            allocated_size: Some(0),
            storage_flags: None,
            file_count: 0,
            directory_count: 0,
            modified_at: None,
            created_at: None,
            file_id: None,
            hard_link_count: None,
            reparse_tag: None,
            extension: None,
            category: None,
            scan_state: ScanState::Complete,
        });
        for offset in 1..node_count {
            let name = format!("ordinary-{offset:06}.bin");
            nodes.push(FileSystemNode {
                id: NodeId(u64::try_from(offset).expect("fixture index") + 1),
                parent_id: Some(NodeId(1)),
                path: root.join(&name),
                name: name.into(),
                node_type: NodeType::File,
                logical_size: 0,
                allocated_size: Some(0),
                storage_flags: None,
                file_count: 1,
                directory_count: 0,
                modified_at: None,
                created_at: None,
                file_id: None,
                hard_link_count: None,
                reparse_tag: None,
                extension: None,
                category: None,
                scan_state: ScanState::Complete,
            });
        }
        nodes
    }

    #[test]
    #[ignore = "measurement-only; run explicitly with --ignored --nocapture"]
    fn records_10k_and_100k_completed_scan_sidecar_costs() {
        for node_count in [10_000, 100_000] {
            let outcome = analyze_completed_scan(SemanticAnalysisInput {
                scan_id: format!("scan-scale-{node_count}"),
                nodes: scale_fixture(node_count),
                scan_issue_count: 0,
            });
            let SemanticAnalysisOutcome::Ready(ready) = outcome else {
                panic!("complete synthetic scale fixture must be semantically available");
            };
            assert_eq!(ready.performance.node_count, node_count);
            eprintln!(
                "semantic_sidecar_nodes={node_count} collector_ms={} rules_ms={} temporary_node_clone_struct_bytes_lower_bound={}",
                ready.performance.collector_duration.as_millis(),
                ready.performance.rule_evaluation_duration.as_millis(),
                ready.performance.temporary_node_clone_struct_bytes_lower_bound,
            );
        }
    }
}
