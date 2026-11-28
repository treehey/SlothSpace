//! End-to-end scan-tree fixtures and a conservative quality gate.
//!
//! These cases build only in-memory `FileSystemNode` values. They intentionally exercise the
//! collector-to-rules seam without materializing, reading, or mutating a real directory.

use std::collections::BTreeSet;
use std::fmt::Write;
use std::path::PathBuf;

use fs_model::{FileSystemNode, NodeId, NodeType, ScanState};

use crate::{
    ActionBoundary, CollectedObservationKind, CollectionContext, DataType,
    DevelopmentWorkflowRules, EvidenceStatus, KnownRootHint, KnownRootSource,
    ScanTreeCollectionError, ScanTreeSemanticCollector, SemanticAssessment, SubjectKind,
    UnknownReason, DEVELOPMENT_WORKFLOW_RULESET_VERSION, SCAN_TREE_COLLECTOR_SCHEMA_VERSION,
};

/// Expected structural collection failure for a malformed scan tree fixture.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ExpectedCollectionError {
    /// A child references a node absent from the input.
    MissingParent,
    /// Multiple nodes normalize to the same path.
    PathConflict,
}

/// Structured truth for one target node in a scan-tree fixture.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ScanTreePipelineTruth {
    /// Collector fact kinds that must be observed somewhere in the complete tree.
    pub required_observations: Vec<CollectedObservationKind>,
    /// Collector fact kinds that must not be observed anywhere in the complete tree.
    pub forbidden_observations: Vec<CollectedObservationKind>,
    /// Semantic subject IDs that must occur for the target node.
    pub required_subject_ids: Vec<String>,
    /// Semantic subject IDs that must not occur for the target node.
    pub forbidden_subject_ids: Vec<String>,
    /// Data types that must occur for the target node.
    pub required_data_types: Vec<DataType>,
    /// Data types that must not occur for the target node.
    pub forbidden_data_types: Vec<DataType>,
    /// Expected confidence for every semantic dimension in the narrow ruleset.
    pub expected_status: EvidenceStatus,
    /// Unknown reasons that must remain visible on the target assessment.
    pub expected_unknown_reasons: Vec<UnknownReason>,
    /// Minimum workflow assignments, used to verify nested/workspace extra association.
    pub minimum_workflow_assignments: usize,
    /// Whether strong results are permitted for the target.
    pub allows_strong: bool,
    /// Whether the target must remain an unknown semantic result.
    pub expects_unknown: bool,
    /// Whether the case must not create a project context at all.
    pub forbids_project_context: bool,
    /// Whether this target is a normal `target` directory outside a Cargo project.
    pub ordinary_target: bool,
    /// Whether this target is a normal `node_modules` directory outside a pnpm project.
    pub ordinary_node_modules: bool,
    /// Whether the case models an incomplete scan.
    pub incomplete_scan: bool,
    /// Whether the case models direct permission denial.
    pub permission_denied: bool,
    /// Whether the case models a link not followed.
    pub link_not_followed: bool,
    /// The only allowed boundary during validation.
    pub action_boundary: ActionBoundary,
}

impl ScanTreePipelineTruth {
    fn unknown() -> Self {
        Self {
            required_observations: Vec::new(),
            forbidden_observations: Vec::new(),
            required_subject_ids: vec!["unknown".to_owned()],
            forbidden_subject_ids: Vec::new(),
            required_data_types: vec![DataType::Unknown],
            forbidden_data_types: Vec::new(),
            expected_status: EvidenceStatus::Insufficient,
            expected_unknown_reasons: vec![UnknownReason::NoEvidence],
            minimum_workflow_assignments: 0,
            allows_strong: false,
            expects_unknown: true,
            forbids_project_context: true,
            ordinary_target: false,
            ordinary_node_modules: false,
            incomplete_scan: false,
            permission_denied: false,
            link_not_followed: false,
            action_boundary: ActionBoundary::InformOnly,
        }
    }
}

/// Complete end-to-end case: scan nodes, contextual collector input, and target truth.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ScanTreePipelineCase {
    /// Stable case identifier used in tests and quality reports.
    pub id: String,
    /// In-memory scan facts. Their ordering is deliberately not semantically meaningful.
    pub nodes: Vec<FileSystemNode>,
    /// Explicit root hints and matching policy. It performs no auto-discovery.
    pub context: CollectionContext,
    /// Node assessed after collection, absent for expected structural errors.
    pub target_node_id: Option<NodeId>,
    /// Expected structural error for malformed input, if any.
    pub expected_error: Option<ExpectedCollectionError>,
    /// Target truth when collection is expected to succeed.
    pub truth: ScanTreePipelineTruth,
}

/// One failed end-to-end fixture expectation.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PipelineQualityFailure {
    /// Case whose expectation failed.
    pub case_id: String,
    /// Concrete assertion messages for review.
    pub messages: Vec<String>,
}

/// Fixture-only quality report for the scan-tree-to-rule pipeline.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ScanTreePipelineQualityReport {
    /// Ruleset version used by target assessments.
    pub ruleset_version: String,
    /// Collector fact-schema version used by the pipeline.
    pub collector_schema_version: String,
    /// Total end-to-end cases, including expected malformed input.
    pub pipeline_case_count: usize,
    /// Number of contextual observations across successful collection cases.
    pub observation_count: usize,
    /// Number of semantic assignments across successful target assessments.
    pub assignment_count: usize,
    /// Required observation assertions that matched.
    pub matched_observation_expectations: usize,
    /// Total required observation assertions.
    pub expected_observation_expectations: usize,
    /// Required assignment assertions that matched.
    pub matched_assignment_expectations: usize,
    /// Total required assignment assertions.
    pub expected_assignment_expectations: usize,
    /// Forbidden marker facts that were erroneously collected.
    pub false_marker_count: usize,
    /// Cases that created a project context where the truth forbids one.
    pub false_project_root_count: usize,
    /// Incomplete cases that nevertheless emitted strong target evidence.
    pub incomplete_scan_strong_result_count: usize,
    /// Permission-denied cases that nevertheless emitted strong target evidence.
    pub permission_denied_strong_result_count: usize,
    /// Unfollowed-link cases that nevertheless emitted strong target evidence.
    pub link_not_followed_strong_result_count: usize,
    /// Normal external `target` cases that received Cargo semantics.
    pub ordinary_target_false_positive_count: usize,
    /// Normal external `node_modules` cases that received pnpm semantics.
    pub ordinary_node_modules_false_positive_count: usize,
    /// Valid inputs whose reversed node ordering changed output.
    pub input_order_invariance_failures: usize,
    /// Duplicate collected-observation identifiers.
    pub duplicate_observation_count: usize,
    /// User-data assignments that crossed `InformOnly`.
    pub user_data_actionable_count: usize,
    /// Unknown assignments that crossed `InformOnly`.
    pub unknown_actionable_count: usize,
    /// Any forbidden type, subject, observation, or boundary violation.
    pub forbidden_suggestion_violation_count: usize,
    /// All fixtures that failed one or more truth constraints.
    pub failed_cases: Vec<PipelineQualityFailure>,
}

impl ScanTreePipelineQualityReport {
    /// Fixture-only required observation coverage. It is not real-directory recall.
    pub fn observation_coverage(&self) -> f64 {
        ratio(
            self.matched_observation_expectations,
            self.expected_observation_expectations,
        )
    }

    /// Fixture-only required observation precision. All emitted forbidden facts invalidate it.
    pub fn expected_observation_precision(&self) -> f64 {
        if self.false_marker_count == 0 && self.false_project_root_count == 0 {
            self.observation_coverage()
        } else {
            0.0
        }
    }

    /// Fixture-only required assignment precision. It is not a production accuracy estimate.
    pub fn expected_assignment_precision(&self) -> f64 {
        if self.forbidden_suggestion_violation_count == 0 {
            ratio(
                self.matched_assignment_expectations,
                self.expected_assignment_expectations,
            )
        } else {
            0.0
        }
    }

    /// Whether all conservative end-to-end regression conditions passed.
    pub fn passes(&self) -> bool {
        self.failed_cases.is_empty()
            && self.observation_coverage() == 1.0
            && self.expected_assignment_precision() == 1.0
            && self.false_marker_count == 0
            && self.false_project_root_count == 0
            && self.incomplete_scan_strong_result_count == 0
            && self.permission_denied_strong_result_count == 0
            && self.link_not_followed_strong_result_count == 0
            && self.ordinary_target_false_positive_count == 0
            && self.ordinary_node_modules_false_positive_count == 0
            && self.input_order_invariance_failures == 0
            && self.duplicate_observation_count == 0
            && self.user_data_actionable_count == 0
            && self.unknown_actionable_count == 0
            && self.forbidden_suggestion_violation_count == 0
    }

    /// Render stable CI-friendly output that is visibly separate from rules-only quality.
    pub fn render_text(&self) -> String {
        let mut output = String::new();
        let _ = writeln!(output, "scan_tree_pipeline");
        let _ = writeln!(output, "ruleset_version={}", self.ruleset_version);
        let _ = writeln!(
            output,
            "collector_schema_version={}",
            self.collector_schema_version
        );
        let _ = writeln!(output, "pipeline_case_count={}", self.pipeline_case_count);
        let _ = writeln!(output, "observation_count={}", self.observation_count);
        let _ = writeln!(output, "assignment_count={}", self.assignment_count);
        let _ = writeln!(
            output,
            "observation_coverage={}/{} ({:.1}%)",
            self.matched_observation_expectations,
            self.expected_observation_expectations,
            self.observation_coverage() * 100.0
        );
        let _ = writeln!(
            output,
            "expected_observation_precision={:.1}%",
            self.expected_observation_precision() * 100.0
        );
        let _ = writeln!(
            output,
            "expected_assignment_precision={:.1}%",
            self.expected_assignment_precision() * 100.0
        );
        for (name, value) in [
            ("false_marker_count", self.false_marker_count),
            ("false_project_root_count", self.false_project_root_count),
            (
                "incomplete_scan_strong_result_count",
                self.incomplete_scan_strong_result_count,
            ),
            (
                "permission_denied_strong_result_count",
                self.permission_denied_strong_result_count,
            ),
            (
                "link_not_followed_strong_result_count",
                self.link_not_followed_strong_result_count,
            ),
            (
                "ordinary_target_false_positive_count",
                self.ordinary_target_false_positive_count,
            ),
            (
                "ordinary_node_modules_false_positive_count",
                self.ordinary_node_modules_false_positive_count,
            ),
            (
                "input_order_invariance_failures",
                self.input_order_invariance_failures,
            ),
            (
                "duplicate_observation_count",
                self.duplicate_observation_count,
            ),
            (
                "user_data_actionable_count",
                self.user_data_actionable_count,
            ),
            ("unknown_actionable_count", self.unknown_actionable_count),
            (
                "forbidden_suggestion_violation_count",
                self.forbidden_suggestion_violation_count,
            ),
        ] {
            let _ = writeln!(output, "{name}={value}");
        }
        if self.failed_cases.is_empty() {
            let _ = writeln!(output, "failed_cases=none");
        } else {
            let names = self
                .failed_cases
                .iter()
                .map(|failure| failure.case_id.as_str())
                .collect::<Vec<_>>()
                .join(",");
            let _ = writeln!(output, "failed_cases={names}");
        }
        let _ = writeln!(
            output,
            "pipeline_quality_gate={}",
            if self.passes() { "pass" } else { "fail" }
        );
        output
    }
}

/// Evaluate all scan-tree fixtures through collection and semantic rules.
pub fn evaluate_scan_tree_pipeline_cases(
    cases: &[ScanTreePipelineCase],
) -> ScanTreePipelineQualityReport {
    let collector = ScanTreeSemanticCollector;
    let mut report = ScanTreePipelineQualityReport {
        ruleset_version: DEVELOPMENT_WORKFLOW_RULESET_VERSION.to_owned(),
        collector_schema_version: SCAN_TREE_COLLECTOR_SCHEMA_VERSION.to_owned(),
        pipeline_case_count: cases.len(),
        observation_count: 0,
        assignment_count: 0,
        matched_observation_expectations: 0,
        expected_observation_expectations: 0,
        matched_assignment_expectations: 0,
        expected_assignment_expectations: 0,
        false_marker_count: 0,
        false_project_root_count: 0,
        incomplete_scan_strong_result_count: 0,
        permission_denied_strong_result_count: 0,
        link_not_followed_strong_result_count: 0,
        ordinary_target_false_positive_count: 0,
        ordinary_node_modules_false_positive_count: 0,
        input_order_invariance_failures: 0,
        duplicate_observation_count: 0,
        user_data_actionable_count: 0,
        unknown_actionable_count: 0,
        forbidden_suggestion_violation_count: 0,
        failed_cases: Vec::new(),
    };
    for case in cases {
        let mut messages = Vec::new();
        let collected = collector.collect(&case.nodes, &case.context);
        if let Some(expected_error) = case.expected_error {
            match collected {
                Err(error) if collection_error_matches(&error, expected_error) => {}
                Err(error) => messages.push(format!("expected {expected_error:?}, got {error:?}")),
                Ok(_) => {
                    messages.push(format!("expected {expected_error:?}, collection succeeded"))
                }
            }
            record_pipeline_failure(&mut report, case, messages);
            continue;
        }
        let tree = match collected {
            Ok(tree) => tree,
            Err(error) => {
                record_pipeline_failure(
                    &mut report,
                    case,
                    vec![format!("collection unexpectedly failed: {error}")],
                );
                continue;
            }
        };
        let repeated = collector.collect(&case.nodes, &case.context);
        if repeated.as_ref().ok() != Some(&tree) {
            messages.push("collection is not idempotent for identical input".to_owned());
        }
        let mut reversed = case.nodes.clone();
        reversed.reverse();
        match collector.collect(&reversed, &case.context) {
            Ok(reversed_tree) if reversed_tree == tree => {}
            _ => {
                report.input_order_invariance_failures += 1;
                messages.push("reversing node input order changed collection output".to_owned());
            }
        }
        report.observation_count += tree.collected_observations.len();
        let ids = tree
            .collected_observations
            .iter()
            .map(|observation| observation.id.clone())
            .collect::<Vec<_>>();
        report.duplicate_observation_count += ids
            .len()
            .saturating_sub(ids.iter().collect::<BTreeSet<_>>().len());
        let observed_kinds = tree
            .collected_observations
            .iter()
            .map(|observation| observation.kind)
            .collect::<BTreeSet<_>>();
        for required in &case.truth.required_observations {
            report.expected_observation_expectations += 1;
            if observed_kinds.contains(required) {
                report.matched_observation_expectations += 1;
            } else {
                messages.push(format!("missing required observation {required:?}"));
            }
        }
        for forbidden in &case.truth.forbidden_observations {
            if observed_kinds.contains(forbidden) {
                report.forbidden_suggestion_violation_count += 1;
                if is_marker_observation(*forbidden) {
                    report.false_marker_count += 1;
                }
                messages.push(format!("forbidden observation {forbidden:?} was collected"));
            }
        }
        let target_id = case.target_node_id.expect("successful case has a target");
        let target_observation = tree
            .semantic_observations
            .iter()
            .find(|observation| observation.node.id == target_id)
            .expect("target node survives collection");
        if case.truth.forbids_project_context && !target_observation.project_contexts.is_empty() {
            report.false_project_root_count += 1;
            messages.push("target received a forbidden project context".to_owned());
        }
        let assessment = DevelopmentWorkflowRules.assess(target_observation);
        report.assignment_count += assessment.assignments.len();
        assert_truth(&case.truth, &assessment, &mut report, &mut messages);
        if case.truth.incomplete_scan && assessment.confidence.relation == EvidenceStatus::Strong {
            report.incomplete_scan_strong_result_count += 1;
            messages.push("incomplete scan produced strong evidence".to_owned());
        }
        if case.truth.permission_denied && assessment.confidence.relation == EvidenceStatus::Strong
        {
            report.permission_denied_strong_result_count += 1;
            messages.push("permission-denied scan produced strong evidence".to_owned());
        }
        if case.truth.link_not_followed && assessment.confidence.relation == EvidenceStatus::Strong
        {
            report.link_not_followed_strong_result_count += 1;
            messages.push("link-not-followed scan produced strong evidence".to_owned());
        }
        if case.truth.ordinary_target && has_subject(&assessment, "toolchain.cargo") {
            report.ordinary_target_false_positive_count += 1;
            messages.push("ordinary target received Cargo semantics".to_owned());
        }
        if case.truth.ordinary_node_modules && has_subject(&assessment, "toolchain.pnpm") {
            report.ordinary_node_modules_false_positive_count += 1;
            messages.push("ordinary node_modules received pnpm semantics".to_owned());
        }
        if assessment
            .assignments
            .iter()
            .any(|assignment| assignment.data_type == DataType::UserData)
            && assessment.action_boundary != ActionBoundary::InformOnly
        {
            report.user_data_actionable_count += 1;
        }
        if assessment.is_unknown() && assessment.action_boundary != ActionBoundary::InformOnly {
            report.unknown_actionable_count += 1;
        }
        record_pipeline_failure(&mut report, case, messages);
    }
    report
        .failed_cases
        .sort_by(|left, right| left.case_id.cmp(&right.case_id));
    report
}

fn assert_truth(
    truth: &ScanTreePipelineTruth,
    assessment: &SemanticAssessment,
    report: &mut ScanTreePipelineQualityReport,
    messages: &mut Vec<String>,
) {
    let required_assignments = truth.required_subject_ids.len() + truth.required_data_types.len();
    report.expected_assignment_expectations += required_assignments;
    for subject_id in &truth.required_subject_ids {
        if has_subject(assessment, subject_id) {
            report.matched_assignment_expectations += 1;
        } else {
            messages.push(format!("missing required subject {subject_id}"));
        }
    }
    for data_type in &truth.required_data_types {
        if assessment
            .assignments
            .iter()
            .any(|assignment| assignment.data_type == *data_type)
        {
            report.matched_assignment_expectations += 1;
        } else {
            messages.push(format!("missing required data type {data_type:?}"));
        }
    }
    for subject_id in &truth.forbidden_subject_ids {
        if has_subject(assessment, subject_id) {
            report.forbidden_suggestion_violation_count += 1;
            messages.push(format!("forbidden subject {subject_id} was assigned"));
        }
    }
    for data_type in &truth.forbidden_data_types {
        if assessment
            .assignments
            .iter()
            .any(|assignment| assignment.data_type == *data_type)
        {
            report.forbidden_suggestion_violation_count += 1;
            messages.push(format!("forbidden data type {data_type:?} was assigned"));
        }
    }
    if assessment.confidence != crate::SemanticConfidence::uniform(truth.expected_status) {
        messages.push(format!(
            "expected evidence status {:?}, got {:?}",
            truth.expected_status, assessment.confidence
        ));
    }
    for reason in &truth.expected_unknown_reasons {
        if !assessment.unknown_reasons.contains(reason) {
            messages.push(format!("missing unknown reason {reason:?}"));
        }
    }
    let workflow_count = assessment
        .assignments
        .iter()
        .filter(|assignment| assignment.subject.kind == SubjectKind::Workflow)
        .count();
    if workflow_count < truth.minimum_workflow_assignments {
        messages.push(format!(
            "expected at least {} workflow assignments, got {workflow_count}",
            truth.minimum_workflow_assignments
        ));
    }
    if !truth.allows_strong && assessment.confidence.relation == EvidenceStatus::Strong {
        messages.push("strong evidence is forbidden for this case".to_owned());
    }
    if truth.expects_unknown != assessment.is_unknown() {
        messages.push(format!(
            "expected unknown={}, got unknown={}",
            truth.expects_unknown,
            assessment.is_unknown()
        ));
    }
    if assessment.action_boundary != truth.action_boundary {
        report.forbidden_suggestion_violation_count += 1;
        messages.push(format!(
            "expected action boundary {:?}, got {:?}",
            truth.action_boundary, assessment.action_boundary
        ));
    }
}

fn record_pipeline_failure(
    report: &mut ScanTreePipelineQualityReport,
    case: &ScanTreePipelineCase,
    messages: Vec<String>,
) {
    if !messages.is_empty() {
        report.failed_cases.push(PipelineQualityFailure {
            case_id: case.id.clone(),
            messages,
        });
    }
}

fn collection_error_matches(
    error: &ScanTreeCollectionError,
    expected: ExpectedCollectionError,
) -> bool {
    matches!(
        (error, expected),
        (
            ScanTreeCollectionError::MissingParent { .. },
            ExpectedCollectionError::MissingParent
        ) | (
            ScanTreeCollectionError::PathConflict { .. },
            ExpectedCollectionError::PathConflict
        )
    )
}

fn has_subject(assessment: &SemanticAssessment, subject_id: &str) -> bool {
    assessment
        .assignments
        .iter()
        .any(|assignment| assignment.subject.id == subject_id)
}

fn is_marker_observation(kind: CollectedObservationKind) -> bool {
    matches!(
        kind,
        CollectedObservationKind::ProjectManifestObserved
            | CollectedObservationKind::LockfileObserved
            | CollectedObservationKind::WorkspaceMarkerObserved
    )
}

fn ratio(numerator: usize, denominator: usize) -> f64 {
    if denominator == 0 {
        1.0
    } else {
        numerator as f64 / denominator as f64
    }
}

/// Return deterministic, in-memory scan trees that cover the supported and rejected layouts.
pub fn scan_tree_pipeline_cases() -> Vec<ScanTreePipelineCase> {
    vec![
        single_pnpm_project(),
        pnpm_workspace_two_packages(),
        node_without_pnpm_marker(),
        node_modules_outside_project(),
        similar_lockfile_name(),
        caller_provided_pnpm_store(),
        shared_pnpm_store(),
        single_cargo_project(),
        cargo_project_target(),
        target_outside_project(),
        caller_provided_cargo_home(),
        shared_cargo_registry(),
        mixed_node_cargo_monorepo(),
        nested_pnpm_projects(),
        permission_denied_marker(),
        link_not_followed(),
        unordered_input(),
        missing_parent(),
        conflicting_paths(),
        no_semantic_markers(),
        cargo_lock_without_manifest(),
        similar_directory_and_manifest_names(),
    ]
}

fn single_pnpm_project() -> ScanTreePipelineCase {
    let mut tree = FixtureTree::new("single-pnpm-project");
    tree.file(tree.root_id, "package.json", ScanState::Complete);
    tree.file(tree.root_id, "pnpm-lock.yaml", ScanState::Complete);
    let target = tree.directory(tree.root_id, "node_modules", ScanState::Complete);
    let mut truth = supported_truth(
        DataType::Dependency,
        EvidenceStatus::Strong,
        "toolchain.pnpm",
    );
    truth.required_observations = vec![
        CollectedObservationKind::ProjectManifestObserved,
        CollectedObservationKind::LockfileObserved,
        CollectedObservationKind::DependencyDirectoryObserved,
    ];
    tree.case("single-pnpm-project", target, truth)
}

fn pnpm_workspace_two_packages() -> ScanTreePipelineCase {
    let mut tree = FixtureTree::new("pnpm-workspace-two-packages");
    tree.file(tree.root_id, "pnpm-workspace.yaml", ScanState::Complete);
    let packages = tree.directory(tree.root_id, "packages", ScanState::Complete);
    let package_a = tree.directory(packages, "a", ScanState::Complete);
    tree.file(package_a, "package.json", ScanState::Complete);
    tree.file(package_a, "pnpm-lock.yaml", ScanState::Complete);
    let target = tree.directory(package_a, "node_modules", ScanState::Complete);
    let package_b = tree.directory(packages, "b", ScanState::Complete);
    tree.file(package_b, "package.json", ScanState::Complete);
    tree.file(package_b, "pnpm-lock.yaml", ScanState::Complete);
    tree.directory(package_b, "node_modules", ScanState::Complete);
    let mut truth = supported_truth(
        DataType::Dependency,
        EvidenceStatus::Strong,
        "toolchain.pnpm",
    );
    truth.required_observations = vec![
        CollectedObservationKind::WorkspaceMarkerObserved,
        CollectedObservationKind::DependencyDirectoryObserved,
    ];
    truth.minimum_workflow_assignments = 2;
    tree.case("pnpm-workspace-two-packages", target, truth)
}

fn node_without_pnpm_marker() -> ScanTreePipelineCase {
    let mut tree = FixtureTree::new("node-without-pnpm-marker");
    tree.file(tree.root_id, "package.json", ScanState::Complete);
    let target = tree.directory(tree.root_id, "node_modules", ScanState::Complete);
    let mut truth = ScanTreePipelineTruth::unknown();
    truth.required_observations = vec![
        CollectedObservationKind::ProjectManifestObserved,
        CollectedObservationKind::DependencyDirectoryObserved,
    ];
    truth.ordinary_node_modules = true;
    tree.case("node-without-pnpm-marker", target, truth)
}

fn node_modules_outside_project() -> ScanTreePipelineCase {
    let mut tree = FixtureTree::new("node-modules-outside-project");
    let target = tree.directory(tree.root_id, "node_modules", ScanState::Complete);
    let mut truth = ScanTreePipelineTruth::unknown();
    truth.required_observations = vec![CollectedObservationKind::DependencyDirectoryObserved];
    truth.ordinary_node_modules = true;
    tree.case("node-modules-outside-project", target, truth)
}

fn similar_lockfile_name() -> ScanTreePipelineCase {
    let mut tree = FixtureTree::new("similar-lockfile-name");
    let target = tree.file(tree.root_id, "pnpm-lock.yaml.old", ScanState::Complete);
    let mut truth = ScanTreePipelineTruth::unknown();
    truth.forbidden_observations = vec![CollectedObservationKind::LockfileObserved];
    tree.case("similar-lockfile-name", target, truth)
}

fn caller_provided_pnpm_store() -> ScanTreePipelineCase {
    let mut tree = FixtureTree::new("caller-provided-pnpm-store");
    let store = tree.directory(tree.root_id, "custom-store", ScanState::Complete);
    let target = tree.directory(store, "v3", ScanState::Complete);
    let mut case = tree.case(
        "caller-provided-pnpm-store",
        target,
        supported_truth(
            DataType::Dependency,
            EvidenceStatus::Strong,
            "toolchain.pnpm",
        ),
    );
    case.context.known_pnpm_store_roots = vec![KnownRootHint::new(
        tree.path(store),
        KnownRootSource::CallerProvided,
    )];
    case.truth.required_observations = vec![CollectedObservationKind::KnownRootObserved];
    case
}

fn shared_pnpm_store() -> ScanTreePipelineCase {
    let mut tree = FixtureTree::new("shared-pnpm-store");
    let projects = tree.directory(tree.root_id, "projects", ScanState::Complete);
    let first = pnpm_project(&mut tree, projects, "first");
    let second = pnpm_project(&mut tree, projects, "second");
    let store = tree.directory(tree.root_id, "shared-store", ScanState::Complete);
    let target = tree.directory(store, "v3", ScanState::Complete);
    let mut case = tree.case(
        "shared-pnpm-store",
        target,
        supported_truth(
            DataType::Dependency,
            EvidenceStatus::Strong,
            "toolchain.pnpm",
        ),
    );
    let mut hint = KnownRootHint::new(tree.path(store), KnownRootSource::FixtureProvided);
    hint.associated_project_roots = vec![tree.path(first), tree.path(second)];
    case.context.known_pnpm_store_roots = vec![hint];
    case.truth.minimum_workflow_assignments = 2;
    case
}

fn single_cargo_project() -> ScanTreePipelineCase {
    let mut tree = FixtureTree::new("single-cargo-project");
    tree.file(tree.root_id, "Cargo.toml", ScanState::Complete);
    tree.file(tree.root_id, "Cargo.lock", ScanState::Complete);
    let source = tree.directory(tree.root_id, "src", ScanState::Complete);
    let target = tree.file(source, "main.rs", ScanState::Complete);
    let mut truth = supported_truth(DataType::ProjectData, EvidenceStatus::Moderate, "");
    truth.required_subject_ids.clear();
    truth.required_observations = vec![
        CollectedObservationKind::ProjectManifestObserved,
        CollectedObservationKind::LockfileObserved,
        CollectedObservationKind::SourceTreeCandidateObserved,
    ];
    tree.case("single-cargo-project", target, truth)
}

fn cargo_project_target() -> ScanTreePipelineCase {
    let mut tree = FixtureTree::new("cargo-project-target");
    tree.file(tree.root_id, "Cargo.toml", ScanState::Complete);
    let target = tree.directory(tree.root_id, "target", ScanState::Complete);
    let mut truth = supported_truth(
        DataType::Temporary,
        EvidenceStatus::Strong,
        "toolchain.cargo",
    );
    truth.required_observations = vec![
        CollectedObservationKind::ProjectManifestObserved,
        CollectedObservationKind::BuildOutputDirectoryObserved,
    ];
    tree.case("cargo-project-target", target, truth)
}

fn target_outside_project() -> ScanTreePipelineCase {
    let mut tree = FixtureTree::new("target-outside-project");
    let target = tree.directory(tree.root_id, "target", ScanState::Complete);
    let mut truth = ScanTreePipelineTruth::unknown();
    truth.required_observations = vec![CollectedObservationKind::BuildOutputDirectoryObserved];
    truth.ordinary_target = true;
    tree.case("target-outside-project", target, truth)
}

fn caller_provided_cargo_home() -> ScanTreePipelineCase {
    let mut tree = FixtureTree::new("caller-provided-cargo-home");
    let cargo_home = tree.directory(tree.root_id, "custom-cargo-home", ScanState::Complete);
    let registry = tree.directory(cargo_home, "registry", ScanState::Complete);
    let target = tree.directory(registry, "cache", ScanState::Complete);
    let mut case = tree.case(
        "caller-provided-cargo-home",
        target,
        supported_truth(
            DataType::Dependency,
            EvidenceStatus::Strong,
            "toolchain.cargo",
        ),
    );
    case.context.known_cargo_home_roots = vec![KnownRootHint::new(
        tree.path(cargo_home),
        KnownRootSource::CallerProvided,
    )];
    case.truth.required_observations = vec![CollectedObservationKind::KnownRootObserved];
    case
}

fn shared_cargo_registry() -> ScanTreePipelineCase {
    let mut tree = FixtureTree::new("shared-cargo-registry");
    let projects = tree.directory(tree.root_id, "projects", ScanState::Complete);
    let first = cargo_project(&mut tree, projects, "first");
    let second = cargo_project(&mut tree, projects, "second");
    let home = tree.directory(tree.root_id, "cargo-home", ScanState::Complete);
    let registry = tree.directory(home, "registry", ScanState::Complete);
    let target = tree.directory(registry, "src", ScanState::Complete);
    let mut case = tree.case(
        "shared-cargo-registry",
        target,
        supported_truth(
            DataType::Dependency,
            EvidenceStatus::Strong,
            "toolchain.cargo",
        ),
    );
    let mut hint = KnownRootHint::new(tree.path(home), KnownRootSource::FixtureProvided);
    hint.associated_project_roots = vec![tree.path(first), tree.path(second)];
    case.context.known_cargo_home_roots = vec![hint];
    case.truth.minimum_workflow_assignments = 2;
    case
}

fn mixed_node_cargo_monorepo() -> ScanTreePipelineCase {
    let mut tree = FixtureTree::new("mixed-node-cargo-monorepo");
    let apps = tree.directory(tree.root_id, "apps", ScanState::Complete);
    let node = pnpm_project(&mut tree, apps, "web");
    let target = tree.directory(node, "node_modules", ScanState::Complete);
    let crates = tree.directory(tree.root_id, "crates", ScanState::Complete);
    cargo_project(&mut tree, crates, "core");
    let mut truth = supported_truth(
        DataType::Dependency,
        EvidenceStatus::Strong,
        "toolchain.pnpm",
    );
    truth.forbidden_subject_ids = vec!["toolchain.cargo".to_owned()];
    tree.case("mixed-node-cargo-monorepo", target, truth)
}

fn nested_pnpm_projects() -> ScanTreePipelineCase {
    let mut tree = FixtureTree::new("nested-pnpm-projects");
    tree.file(tree.root_id, "pnpm-workspace.yaml", ScanState::Complete);
    let nested = tree.directory(tree.root_id, "nested", ScanState::Complete);
    tree.file(nested, "package.json", ScanState::Complete);
    tree.file(nested, "pnpm-lock.yaml", ScanState::Complete);
    let target = tree.directory(nested, "node_modules", ScanState::Complete);
    let mut truth = supported_truth(
        DataType::Dependency,
        EvidenceStatus::Strong,
        "toolchain.pnpm",
    );
    truth.minimum_workflow_assignments = 2;
    tree.case("nested-pnpm-projects", target, truth)
}

fn permission_denied_marker() -> ScanTreePipelineCase {
    let mut tree = FixtureTree::new("permission-denied-marker");
    tree.file(tree.root_id, "Cargo.toml", ScanState::AccessDenied);
    let target = tree.directory(tree.root_id, "target", ScanState::Complete);
    let mut truth = ScanTreePipelineTruth::unknown();
    truth.forbids_project_context = false;
    truth.expected_status = EvidenceStatus::IncompleteScan;
    truth.expected_unknown_reasons = vec![UnknownReason::PermissionDenied];
    truth.required_observations = vec![
        CollectedObservationKind::PermissionDeniedObserved,
        CollectedObservationKind::BuildOutputDirectoryObserved,
    ];
    truth.incomplete_scan = true;
    truth.permission_denied = true;
    tree.case("permission-denied-marker", target, truth)
}

fn link_not_followed() -> ScanTreePipelineCase {
    let mut tree = FixtureTree::new("link-not-followed");
    tree.reparse(tree.root_id, "Cargo.toml", ScanState::LinkNotFollowed);
    let target = tree.directory(tree.root_id, "target", ScanState::DescendantIncomplete);
    let mut truth = ScanTreePipelineTruth::unknown();
    truth.expected_status = EvidenceStatus::IncompleteScan;
    truth.expected_unknown_reasons = vec![UnknownReason::IncompleteScan];
    truth.required_observations = vec![CollectedObservationKind::LinkNotFollowedObserved];
    truth.incomplete_scan = true;
    truth.link_not_followed = true;
    tree.case("link-not-followed", target, truth)
}

fn unordered_input() -> ScanTreePipelineCase {
    let mut case = single_pnpm_project();
    case.id = "unordered-input".to_owned();
    case.nodes.reverse();
    case
}

fn missing_parent() -> ScanTreePipelineCase {
    let mut tree = FixtureTree::new("missing-parent");
    let root = tree.root_id;
    tree.nodes.push(fixture_node(
        NodeId(99),
        Some(NodeId(777)),
        tree.path(root).join("orphan"),
        "orphan",
        NodeType::Directory,
        ScanState::Complete,
    ));
    let context = tree.context();
    ScanTreePipelineCase {
        id: "missing-parent".to_owned(),
        nodes: tree.nodes,
        context,
        target_node_id: None,
        expected_error: Some(ExpectedCollectionError::MissingParent),
        truth: ScanTreePipelineTruth::unknown(),
    }
}

fn conflicting_paths() -> ScanTreePipelineCase {
    let mut tree = FixtureTree::new("conflicting-paths");
    let same_path = tree.path(tree.root_id).join("duplicate");
    tree.nodes.push(fixture_node(
        NodeId(90),
        Some(tree.root_id),
        same_path.clone(),
        "duplicate",
        NodeType::Directory,
        ScanState::Complete,
    ));
    tree.nodes.push(fixture_node(
        NodeId(91),
        Some(tree.root_id),
        same_path,
        "duplicate",
        NodeType::Directory,
        ScanState::Complete,
    ));
    let context = tree.context();
    ScanTreePipelineCase {
        id: "conflicting-paths".to_owned(),
        nodes: tree.nodes,
        context,
        target_node_id: None,
        expected_error: Some(ExpectedCollectionError::PathConflict),
        truth: ScanTreePipelineTruth::unknown(),
    }
}

fn no_semantic_markers() -> ScanTreePipelineCase {
    let mut tree = FixtureTree::new("no-semantic-markers");
    let documents = tree.directory(tree.root_id, "documents", ScanState::Complete);
    let target = tree.file(documents, "notes.txt", ScanState::Complete);
    tree.case(
        "no-semantic-markers",
        target,
        ScanTreePipelineTruth::unknown(),
    )
}

fn cargo_lock_without_manifest() -> ScanTreePipelineCase {
    let mut tree = FixtureTree::new("cargo-lock-without-manifest");
    tree.file(tree.root_id, "Cargo.lock", ScanState::Complete);
    let target = tree.directory(tree.root_id, "target", ScanState::Complete);
    let mut truth = ScanTreePipelineTruth::unknown();
    truth.required_observations = vec![
        CollectedObservationKind::LockfileObserved,
        CollectedObservationKind::BuildOutputDirectoryObserved,
    ];
    truth.ordinary_target = true;
    tree.case("cargo-lock-without-manifest", target, truth)
}

fn similar_directory_and_manifest_names() -> ScanTreePipelineCase {
    let mut tree = FixtureTree::new("similar-directory-and-manifest-names");
    tree.file(tree.root_id, "Cargo.toml.bak", ScanState::Complete);
    tree.directory(tree.root_id, "my-target", ScanState::Complete);
    let target = tree.directory(tree.root_id, "node_modules_backup", ScanState::Complete);
    let mut truth = ScanTreePipelineTruth::unknown();
    truth.forbidden_observations = vec![
        CollectedObservationKind::ProjectManifestObserved,
        CollectedObservationKind::BuildOutputDirectoryObserved,
        CollectedObservationKind::DependencyDirectoryObserved,
    ];
    tree.case("similar-directory-and-manifest-names", target, truth)
}

fn supported_truth(
    data_type: DataType,
    status: EvidenceStatus,
    required_subject_id: &str,
) -> ScanTreePipelineTruth {
    ScanTreePipelineTruth {
        required_observations: Vec::new(),
        forbidden_observations: Vec::new(),
        required_subject_ids: if required_subject_id.is_empty() {
            Vec::new()
        } else {
            vec![required_subject_id.to_owned()]
        },
        forbidden_subject_ids: Vec::new(),
        required_data_types: vec![data_type],
        forbidden_data_types: Vec::new(),
        expected_status: status,
        expected_unknown_reasons: Vec::new(),
        minimum_workflow_assignments: 0,
        allows_strong: status == EvidenceStatus::Strong,
        expects_unknown: false,
        forbids_project_context: false,
        ordinary_target: false,
        ordinary_node_modules: false,
        incomplete_scan: false,
        permission_denied: false,
        link_not_followed: false,
        action_boundary: ActionBoundary::InformOnly,
    }
}

fn pnpm_project(tree: &mut FixtureTree, parent: NodeId, name: &str) -> NodeId {
    let root = tree.directory(parent, name, ScanState::Complete);
    tree.file(root, "package.json", ScanState::Complete);
    tree.file(root, "pnpm-lock.yaml", ScanState::Complete);
    root
}

fn cargo_project(tree: &mut FixtureTree, parent: NodeId, name: &str) -> NodeId {
    let root = tree.directory(parent, name, ScanState::Complete);
    tree.file(root, "Cargo.toml", ScanState::Complete);
    root
}

struct FixtureTree {
    root_id: NodeId,
    root_path: PathBuf,
    nodes: Vec<FileSystemNode>,
    paths: Vec<(NodeId, PathBuf)>,
    next_id: u64,
}

impl FixtureTree {
    fn new(case_name: &str) -> Self {
        let root_id = NodeId(1);
        let root_path = PathBuf::from(r"C:\synthetic-scan-tree").join(case_name);
        let root = fixture_node(
            root_id,
            None,
            root_path.clone(),
            case_name,
            NodeType::Directory,
            ScanState::Complete,
        );
        Self {
            root_id,
            root_path: root_path.clone(),
            nodes: vec![root],
            paths: vec![(root_id, root_path)],
            next_id: 2,
        }
    }

    fn directory(&mut self, parent_id: NodeId, name: &str, scan_state: ScanState) -> NodeId {
        self.add(parent_id, name, NodeType::Directory, scan_state)
    }

    fn file(&mut self, parent_id: NodeId, name: &str, scan_state: ScanState) -> NodeId {
        self.add(parent_id, name, NodeType::File, scan_state)
    }

    fn reparse(&mut self, parent_id: NodeId, name: &str, scan_state: ScanState) -> NodeId {
        self.add(parent_id, name, NodeType::ReparsePoint, scan_state)
    }

    fn add(
        &mut self,
        parent_id: NodeId,
        name: &str,
        node_type: NodeType,
        scan_state: ScanState,
    ) -> NodeId {
        let id = NodeId(self.next_id);
        self.next_id += 1;
        let path = self.path(parent_id).join(name);
        self.nodes.push(fixture_node(
            id,
            Some(parent_id),
            path.clone(),
            name,
            node_type,
            scan_state,
        ));
        self.paths.push((id, path));
        id
    }

    fn path(&self, id: NodeId) -> PathBuf {
        self.paths
            .iter()
            .find_map(|(candidate, path)| (*candidate == id).then(|| path.clone()))
            .expect("fixture path exists")
    }

    fn context(&self) -> CollectionContext {
        CollectionContext {
            scan_root: Some(self.root_path.clone()),
            ..CollectionContext::default()
        }
    }

    fn case(
        &self,
        id: &str,
        target_node_id: NodeId,
        truth: ScanTreePipelineTruth,
    ) -> ScanTreePipelineCase {
        ScanTreePipelineCase {
            id: id.to_owned(),
            nodes: self.nodes.clone(),
            context: self.context(),
            target_node_id: Some(target_node_id),
            expected_error: None,
            truth,
        }
    }
}

fn fixture_node(
    id: NodeId,
    parent_id: Option<NodeId>,
    path: PathBuf,
    name: &str,
    node_type: NodeType,
    scan_state: ScanState,
) -> FileSystemNode {
    FileSystemNode {
        id,
        parent_id,
        path,
        name: name.into(),
        node_type,
        logical_size: 0,
        allocated_size: Some(0),
        storage_flags: None,
        file_count: u64::from(node_type == NodeType::File),
        directory_count: u64::from(node_type == NodeType::Directory),
        modified_at: None,
        created_at: None,
        file_id: None,
        hard_link_count: None,
        reparse_tag: (node_type == NodeType::ReparsePoint).then_some(0),
        extension: None,
        category: None,
        scan_state,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scan_tree_pipeline_quality_gate_passes() {
        let cases = scan_tree_pipeline_cases();
        let report = evaluate_scan_tree_pipeline_cases(&cases);

        assert!(report.passes(), "{}", report.render_text());
        assert!(cases.len() >= 20);
        assert_eq!(report.false_marker_count, 0);
        assert_eq!(report.false_project_root_count, 0);
        assert_eq!(report.incomplete_scan_strong_result_count, 0);
        assert_eq!(report.permission_denied_strong_result_count, 0);
        assert_eq!(report.link_not_followed_strong_result_count, 0);
        assert_eq!(report.ordinary_target_false_positive_count, 0);
        assert_eq!(report.ordinary_node_modules_false_positive_count, 0);
        assert_eq!(report.input_order_invariance_failures, 0);
        assert_eq!(report.duplicate_observation_count, 0);
        assert_eq!(report.user_data_actionable_count, 0);
        assert_eq!(report.unknown_actionable_count, 0);
        assert_eq!(report.forbidden_suggestion_violation_count, 0);
    }

    #[test]
    fn case_sensitive_matching_does_not_promote_windows_case_variant_marker() {
        let mut case = single_pnpm_project();
        case.context.path_matching_policy = crate::PathMatchingPolicy::CaseSensitive;
        case.nodes
            .iter_mut()
            .find(|node| {
                node.name
                    .to_string_lossy()
                    .eq_ignore_ascii_case("pnpm-lock.yaml")
            })
            .expect("pnpm lock fixture node")
            .name = "PNPM-LOCK.YAML".into();
        let tree = ScanTreeSemanticCollector
            .collect(&case.nodes, &case.context)
            .expect("case-sensitive tree remains structurally valid");
        let target = tree
            .semantic_observations
            .iter()
            .find(|observation| observation.node.id == case.target_node_id.expect("target"))
            .expect("target survives");
        assert!(DevelopmentWorkflowRules.assess(target).is_unknown());
    }

    #[test]
    fn caller_provided_known_root_retains_its_provenance() {
        let case = caller_provided_pnpm_store();
        let tree = ScanTreeSemanticCollector
            .collect(&case.nodes, &case.context)
            .expect("caller-provided root tree is valid");
        let known_root = tree
            .collected_observations
            .iter()
            .find(|observation| observation.kind == CollectedObservationKind::KnownRootObserved)
            .expect("known root observation exists");

        assert_eq!(known_root.source, crate::ObservationSource::CallerProvided);
    }
}
