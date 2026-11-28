//! Real temporary-directory scan validation for the pnpm and Cargo semantic rules.
//!
//! Every write in this module is limited to a marker-verified, process-owned temporary root.
//! The product crates remain read-only: this validation crate is the only cross-crate adapter.

use std::collections::BTreeSet;
use std::fmt::Write;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use fs_model::{FileSystemNode, NodeType, ScanState};
use ownership_engine::{
    ActionBoundary, CollectedObservation, CollectedObservationKind, CollectionContext, DataType,
    DevelopmentWorkflowRules, EvidenceStatus, KnownRootHint, KnownRootSource, ObservationSource,
    Relation, ScanTreeCollectionError, ScanTreeSemanticCollector, SemanticAssessment,
    SemanticObservation, SubjectKind, UnknownReason, DEVELOPMENT_WORKFLOW_RULESET_VERSION,
    SCAN_TREE_COLLECTOR_SCHEMA_VERSION,
};
use scan_core::{
    CancellationToken, ObservedEntry, ReadOnlyScanSource, ScanEngine, ScanEvent, ScanIssue,
    ScanIssueKind, ScanLimits, ScanRequest, ScanTerminalStatus, ScanTerminalSummary, Scanner,
    SourceOutcome,
};
use windows_integration::WindowsReadOnlyScanSource;

/// Result of feeding one real or synthetic `scan-core` run into semantic collection and rules.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SemanticPipelineOutcome {
    /// Terminal status emitted by `scan-core`.
    pub scan_terminal_state: ScanTerminalStatus,
    /// Structured scan issues retained from the scan event stream.
    pub scan_issues: Vec<ScanIssue>,
    /// Raw `FileSystemNode` values emitted by the scanner, without semantic mutation.
    pub nodes: Vec<FileSystemNode>,
    /// Contextual observations emitted by the scan-tree collector.
    pub collected_observations: Vec<CollectedObservation>,
    /// Per-node inputs delivered to the semantic rules.
    pub semantic_observations: Vec<SemanticObservation>,
    /// Read-only semantic assessments for the collected observations.
    pub assessments: Vec<SemanticAssessment>,
    /// Structural collector failures retained instead of falling back to guessed semantics.
    pub collector_errors: Vec<ScanTreeCollectionError>,
    /// Ruleset version used by every assessment.
    pub ruleset_version: String,
    /// Collector schema version used by the contextual observations.
    pub collector_schema_version: String,
    /// Wall-clock duration of the scanner invocation.
    pub scan_duration: Duration,
    /// Wall-clock duration of structural collection.
    pub collector_duration: Duration,
    /// Wall-clock duration of rule evaluation.
    pub rule_evaluation_duration: Duration,
}

/// Quality report for real temporary-root scans plus deterministic synthetic error states.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RealScanPipelineQualityReport {
    /// Number of target expectations evaluated across real fixture trees.
    pub case_count: usize,
    /// Nodes emitted by the real scan and the deterministic synthetic exceptional scans.
    pub total_scanned_nodes: usize,
    /// Contextual observations emitted across successful collections.
    pub observation_count: usize,
    /// Semantic assignments emitted across successful collections.
    pub assignment_count: usize,
    /// Matched required observation assertions.
    pub matched_observation_expectations: usize,
    /// Total required observation assertions.
    pub expected_observation_expectations: usize,
    /// Matched required assignment assertions.
    pub matched_assignment_expectations: usize,
    /// Total required assignment assertions.
    pub expected_assignment_expectations: usize,
    /// Incorrect marker observations from name- or type-deception fixtures.
    pub false_marker_count: usize,
    /// Targets that received a project context where the fixture forbids one.
    pub false_project_root_count: usize,
    /// Ordinary `target` fixtures that received Cargo semantics.
    pub ordinary_target_false_positive_count: usize,
    /// Ordinary `node_modules` fixtures that received pnpm semantics.
    pub ordinary_node_modules_false_positive_count: usize,
    /// Partial/incomplete scans that emitted strong semantic assessments.
    pub incomplete_scan_strong_result_count: usize,
    /// Cancelled scans that emitted strong semantic assessments.
    pub cancelled_scan_strong_result_count: usize,
    /// Permission-denied synthetic scans that emitted strong semantic assessments.
    pub permission_denied_strong_result_count: usize,
    /// Link-not-followed synthetic scans that emitted strong semantic assessments.
    pub link_not_followed_strong_result_count: usize,
    /// Original, reversed, or deterministically shuffled real node inputs that differed.
    pub input_order_invariance_failures: usize,
    /// Semantically relevant differences between two scans of the same owned fixture root.
    pub repeated_run_semantic_mismatch_count: usize,
    /// Duplicate contextual observation IDs in one collected tree.
    pub duplicate_observation_count: usize,
    /// Duplicate subject/data-type assignments within one semantic assessment.
    pub duplicate_assignment_count: usize,
    /// User-data assessments that crossed the `InformOnly` boundary.
    pub user_data_actionable_count: usize,
    /// Unknown assessments that crossed the `InformOnly` boundary.
    pub unknown_actionable_count: usize,
    /// Any forbidden type, marker, subject, relation, or operation-boundary violation.
    pub forbidden_suggestion_violation_count: usize,
    /// Case names with one or more concrete assertion failures.
    pub failed_case_names: Vec<String>,
    /// Fixture construction baseline; it is not a product performance claim.
    pub fixture_creation_duration: Duration,
    /// First real scan duration.
    pub scan_duration: Duration,
    /// First real scan collection duration.
    pub collector_duration: Duration,
    /// First real scan rule-evaluation duration.
    pub rule_evaluation_duration: Duration,
    /// Ruleset version used for this report.
    pub ruleset_version: String,
    /// Collector schema version used for this report.
    pub collector_schema_version: String,
}

impl RealScanPipelineQualityReport {
    /// Required observation coverage in the owned-fixture truth set only.
    pub fn expected_observation_precision(&self) -> f64 {
        ratio(
            self.matched_observation_expectations,
            self.expected_observation_expectations,
        )
    }

    /// Required assignment precision in the owned-fixture truth set only.
    pub fn expected_assignment_precision(&self) -> f64 {
        ratio(
            self.matched_assignment_expectations,
            self.expected_assignment_expectations,
        )
    }

    /// Whether every conservative quality gate passed.
    pub fn passes(&self) -> bool {
        self.failed_case_names.is_empty()
            && self.expected_observation_precision() == 1.0
            && self.expected_assignment_precision() == 1.0
            && self.false_marker_count == 0
            && self.false_project_root_count == 0
            && self.ordinary_target_false_positive_count == 0
            && self.ordinary_node_modules_false_positive_count == 0
            && self.incomplete_scan_strong_result_count == 0
            && self.cancelled_scan_strong_result_count == 0
            && self.permission_denied_strong_result_count == 0
            && self.link_not_followed_strong_result_count == 0
            && self.input_order_invariance_failures == 0
            && self.repeated_run_semantic_mismatch_count == 0
            && self.duplicate_observation_count == 0
            && self.duplicate_assignment_count == 0
            && self.user_data_actionable_count == 0
            && self.unknown_actionable_count == 0
            && self.forbidden_suggestion_violation_count == 0
    }

    /// Render stable, CI-friendly real-scan validation output.
    pub fn render_text(&self) -> String {
        let mut output = String::new();
        let _ = writeln!(output, "real_scan_pipeline");
        let _ = writeln!(output, "ruleset_version={}", self.ruleset_version);
        let _ = writeln!(
            output,
            "collector_schema_version={}",
            self.collector_schema_version
        );
        let _ = writeln!(output, "case_count={}", self.case_count);
        let _ = writeln!(output, "total_scanned_nodes={}", self.total_scanned_nodes);
        let _ = writeln!(output, "observation_count={}", self.observation_count);
        let _ = writeln!(output, "assignment_count={}", self.assignment_count);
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
                "ordinary_target_false_positive_count",
                self.ordinary_target_false_positive_count,
            ),
            (
                "ordinary_node_modules_false_positive_count",
                self.ordinary_node_modules_false_positive_count,
            ),
            (
                "incomplete_scan_strong_result_count",
                self.incomplete_scan_strong_result_count,
            ),
            (
                "cancelled_scan_strong_result_count",
                self.cancelled_scan_strong_result_count,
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
                "input_order_invariance_failures",
                self.input_order_invariance_failures,
            ),
            (
                "repeated_run_semantic_mismatch_count",
                self.repeated_run_semantic_mismatch_count,
            ),
            (
                "duplicate_observation_count",
                self.duplicate_observation_count,
            ),
            (
                "duplicate_assignment_count",
                self.duplicate_assignment_count,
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
        let _ = writeln!(
            output,
            "fixture_creation_ms={}",
            self.fixture_creation_duration.as_millis()
        );
        let _ = writeln!(
            output,
            "scan_duration_ms={}",
            self.scan_duration.as_millis()
        );
        let _ = writeln!(
            output,
            "collector_duration_ms={}",
            self.collector_duration.as_millis()
        );
        let _ = writeln!(
            output,
            "rule_evaluation_duration_ms={}",
            self.rule_evaluation_duration.as_millis()
        );
        let _ = writeln!(
            output,
            "failed_case_names={}",
            if self.failed_case_names.is_empty() {
                "none".to_owned()
            } else {
                self.failed_case_names.join(",")
            }
        );
        let _ = writeln!(
            output,
            "real_scan_quality_gate={}",
            if self.passes() { "pass" } else { "fail" }
        );
        output
    }
}

/// Run the complete owned-fixture validation suite using the Windows read-only scan source.
pub fn evaluate_real_scan_pipeline() -> RealScanPipelineQualityReport {
    let fixture_started = Instant::now();
    let fixture = RealFixture::create();
    let fixture_creation_duration = fixture_started.elapsed();
    let first = scan_owned_fixture_root(&fixture.root.path, &fixture.context, ScanMode::Complete);
    let repeated =
        scan_owned_fixture_root(&fixture.root.path, &fixture.context, ScanMode::Complete);
    let cancelled = scan_owned_fixture_root(
        &fixture.root.path,
        &fixture.context,
        ScanMode::CancelAfterFirstNode,
    );
    let partial = scan_synthetic_fixture(SyntheticMode::PermissionDenied);
    let link = scan_synthetic_fixture(SyntheticMode::LinkNotFollowed);

    let mut report = RealScanPipelineQualityReport {
        case_count: fixture.cases.len(),
        total_scanned_nodes: first
            .nodes
            .len()
            .saturating_add(cancelled.nodes.len())
            .saturating_add(partial.nodes.len())
            .saturating_add(link.nodes.len()),
        observation_count: first
            .collected_observations
            .len()
            .saturating_add(partial.collected_observations.len())
            .saturating_add(link.collected_observations.len()),
        assignment_count: first
            .assessments
            .iter()
            .map(|assessment| assessment.assignments.len())
            .sum::<usize>()
            .saturating_add(
                partial
                    .assessments
                    .iter()
                    .map(|assessment| assessment.assignments.len())
                    .sum(),
            )
            .saturating_add(
                link.assessments
                    .iter()
                    .map(|assessment| assessment.assignments.len())
                    .sum(),
            ),
        matched_observation_expectations: 0,
        expected_observation_expectations: 0,
        matched_assignment_expectations: 0,
        expected_assignment_expectations: 0,
        false_marker_count: 0,
        false_project_root_count: 0,
        ordinary_target_false_positive_count: 0,
        ordinary_node_modules_false_positive_count: 0,
        incomplete_scan_strong_result_count: 0,
        cancelled_scan_strong_result_count: 0,
        permission_denied_strong_result_count: 0,
        link_not_followed_strong_result_count: 0,
        input_order_invariance_failures: 0,
        repeated_run_semantic_mismatch_count: 0,
        duplicate_observation_count: 0,
        duplicate_assignment_count: 0,
        user_data_actionable_count: 0,
        unknown_actionable_count: 0,
        forbidden_suggestion_violation_count: 0,
        failed_case_names: Vec::new(),
        fixture_creation_duration,
        scan_duration: first.scan_duration,
        collector_duration: first.collector_duration,
        rule_evaluation_duration: first.rule_evaluation_duration,
        ruleset_version: DEVELOPMENT_WORKFLOW_RULESET_VERSION.to_owned(),
        collector_schema_version: SCAN_TREE_COLLECTOR_SCHEMA_VERSION.to_owned(),
    };

    validate_completed_real_scan(&first, &fixture, &mut report);
    validate_cases(&first, &fixture.cases, &mut report);
    validate_known_root_provenance(&first, &fixture, &mut report);
    validate_order_invariance(&first, &fixture.context, &mut report);
    if semantic_fingerprint(&first) != semantic_fingerprint(&repeated) {
        report.repeated_run_semantic_mismatch_count += 1;
        record_failure(&mut report, "repeated-real-scan-semantic-mismatch");
    }
    validate_duplicate_and_boundaries(&first, &mut report);
    validate_terminal_degradation(
        &cancelled,
        ScanTerminalStatus::Cancelled,
        "cancelled-scan",
        &mut report,
    );
    validate_terminal_degradation(
        &partial,
        ScanTerminalStatus::Partial,
        "permission-denied-partial-scan",
        &mut report,
    );
    validate_link_degradation(&link, &mut report);
    report.failed_case_names.sort();
    report.failed_case_names.dedup();
    report
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ScanMode {
    Complete,
    CancelAfterFirstNode,
}

/// Scan exactly one caller-supplied, owned fixture root and run the semantic pipeline.
fn scan_owned_fixture_root(
    root: &Path,
    context: &CollectionContext,
    mode: ScanMode,
) -> SemanticPipelineOutcome {
    let limits = ScanLimits::new(3, 4, 4, 16)
        .expect("real validation scan limits are non-zero")
        .with_entry_chunk_size(32)
        .expect("real validation entry chunk is non-zero");
    let engine = ScanEngine::new(WindowsReadOnlyScanSource::default(), limits);
    let cancellation = CancellationToken::default();
    let cancel_from_sink = cancellation.clone();
    let mut events = Vec::new();
    let mut cancellation_sent = false;
    let scan_started = Instant::now();
    let summary = engine.scan(
        &ScanRequest::safe_default(root.to_path_buf()),
        &cancellation,
        &mut |event| {
            if mode == ScanMode::CancelAfterFirstNode
                && !cancellation_sent
                && matches!(event, ScanEvent::Node(_))
            {
                cancellation_sent = true;
                cancel_from_sink.cancel();
            }
            events.push(event);
        },
    );
    let scan_duration = scan_started.elapsed();
    if mode == ScanMode::CancelAfterFirstNode {
        assert!(
            cancellation_sent,
            "owned fixture must emit a node before cancellation"
        );
    }
    pipeline_from_events(summary, events, context, scan_duration)
}

fn pipeline_from_events(
    summary: ScanTerminalSummary,
    events: Vec<ScanEvent>,
    context: &CollectionContext,
    scan_duration: Duration,
) -> SemanticPipelineOutcome {
    assert_eq!(
        events
            .iter()
            .filter(|event| matches!(event, ScanEvent::Terminal(_)))
            .count(),
        1,
        "scan-core must emit one terminal event"
    );
    assert!(matches!(events.last(), Some(ScanEvent::Terminal(last)) if last == &summary));
    let nodes = events
        .iter()
        .filter_map(|event| match event {
            ScanEvent::Node(node) => Some(node.clone()),
            ScanEvent::Progress(_) | ScanEvent::Issue(_) | ScanEvent::Terminal(_) => None,
        })
        .collect::<Vec<_>>();
    let scan_issues = events
        .iter()
        .filter_map(|event| match event {
            ScanEvent::Issue(issue) => Some(issue.clone()),
            ScanEvent::Progress(_) | ScanEvent::Node(_) | ScanEvent::Terminal(_) => None,
        })
        .collect::<Vec<_>>();
    let collector_nodes = gate_terminal_completeness(&nodes, &summary);
    let collector_started = Instant::now();
    let collected = ScanTreeSemanticCollector.collect(&collector_nodes, context);
    let collector_duration = collector_started.elapsed();
    let (collected_observations, semantic_observations, collector_errors) = match collected {
        Ok(tree) => (
            tree.collected_observations,
            tree.semantic_observations,
            Vec::new(),
        ),
        Err(error) => (Vec::new(), Vec::new(), vec![error]),
    };
    let rules_started = Instant::now();
    let assessments = semantic_observations
        .iter()
        .map(|observation| DevelopmentWorkflowRules.assess(observation))
        .collect();
    let rule_evaluation_duration = rules_started.elapsed();
    SemanticPipelineOutcome {
        scan_terminal_state: summary.status,
        scan_issues,
        nodes,
        collected_observations,
        semantic_observations,
        assessments,
        collector_errors,
        ruleset_version: DEVELOPMENT_WORKFLOW_RULESET_VERSION.to_owned(),
        collector_schema_version: SCAN_TREE_COLLECTOR_SCHEMA_VERSION.to_owned(),
        scan_duration,
        collector_duration,
        rule_evaluation_duration,
    }
}

fn gate_terminal_completeness(
    nodes: &[FileSystemNode],
    summary: &ScanTerminalSummary,
) -> Vec<FileSystemNode> {
    let mut gated = nodes.to_vec();
    if summary.status == ScanTerminalStatus::Completed {
        return gated;
    }
    let mut marked_root = false;
    for node in &mut gated {
        if node.parent_id.is_none() && matches!(node.scan_state, ScanState::Complete) {
            node.scan_state = ScanState::DescendantIncomplete;
            marked_root = true;
        }
    }
    if !marked_root {
        for node in &mut gated {
            if matches!(node.scan_state, ScanState::Complete) {
                node.scan_state = ScanState::DescendantIncomplete;
            }
        }
    }
    gated
}

#[derive(Clone, Debug)]
struct RealFixture {
    root: OwnedFixtureRoot,
    context: CollectionContext,
    cases: Vec<RealCase>,
    known_pnpm_store: PathBuf,
    known_cargo_home: PathBuf,
}

impl RealFixture {
    fn create() -> Self {
        let root = OwnedFixtureRoot::create("semantic-real-scan");
        let pnpm = root.path.join("pnpm-project");
        create_pnpm_project(&pnpm);
        create_file(pnpm.join("src").join("index.ts"));
        create_directory(pnpm.join("node_modules"));
        create_directory(pnpm.join("dist"));

        let node = root.path.join("node-project");
        create_directory(&node);
        create_file(node.join("package.json"));
        create_directory(node.join("node_modules"));

        let workspace = root.path.join("workspace");
        create_directory(&workspace);
        create_file(workspace.join("pnpm-workspace.yaml"));
        create_file(workspace.join("pnpm-lock.yaml"));
        let app_a = workspace.join("packages").join("app-a");
        let app_b = workspace.join("packages").join("app-b");
        create_pnpm_project(&app_a);
        create_pnpm_project(&app_b);
        create_directory(app_a.join("node_modules"));
        create_directory(app_b.join("node_modules"));

        let cargo = root.path.join("rust-project");
        create_cargo_project(&cargo);
        create_file(cargo.join("src").join("main.rs"));
        create_directory(cargo.join("target"));

        let ordinary = root.path.join("ordinary");
        create_directory(ordinary.join("target"));

        let mixed = root.path.join("mixed");
        create_pnpm_project(&mixed);
        create_cargo_project(&mixed);
        create_directory(mixed.join("node_modules"));
        create_directory(mixed.join("target"));
        let web = mixed.join("web");
        create_pnpm_project(&web);
        create_directory(web.join("node_modules"));

        let pnpm_project_a = root.path.join("known-project-a");
        let pnpm_project_b = root.path.join("known-project-b");
        create_pnpm_project(&pnpm_project_a);
        create_pnpm_project(&pnpm_project_b);
        let cargo_project_a = root.path.join("known-cargo-a");
        let cargo_project_b = root.path.join("known-cargo-b");
        create_cargo_project(&cargo_project_a);
        create_cargo_project(&cargo_project_b);
        let known_pnpm_store = root.path.join("shared-pnpm-store");
        create_directory(known_pnpm_store.join("v3"));
        let known_cargo_home = root.path.join("shared-cargo-home");
        create_directory(known_cargo_home.join("registry").join("cache"));
        create_directory(known_cargo_home.join("git"));

        let decoys = root.path.join("decoys");
        create_directory(&decoys);
        for name in [
            "Cargo.toml.bak",
            "cargo.toml.txt",
            "pnpm-lock.yaml.old",
            "package.json.backup",
            "target",
            "node_modules",
        ] {
            create_file(decoys.join(name));
        }
        for name in [
            "node_modules_backup",
            "my-target",
            "target-files",
            "pnpm-cache-backup",
            "Cargo.toml",
        ] {
            create_directory(decoys.join(name));
        }

        let medium = root.path.join("medium-pnpm-project");
        create_pnpm_project(&medium);
        create_directory(medium.join("node_modules"));
        for branch in 0..32 {
            for file in 0..64 {
                create_file(
                    medium
                        .join("src")
                        .join(format!("branch-{branch:02}"))
                        .join(format!("generated-{file:03}.ts")),
                );
            }
        }

        let mut pnpm_hint =
            KnownRootHint::new(known_pnpm_store.clone(), KnownRootSource::FixtureProvided);
        pnpm_hint.associated_project_roots = vec![pnpm_project_a.clone(), pnpm_project_b.clone()];
        let mut cargo_hint =
            KnownRootHint::new(known_cargo_home.clone(), KnownRootSource::FixtureProvided);
        cargo_hint.associated_project_roots =
            vec![cargo_project_a.clone(), cargo_project_b.clone()];
        let context = CollectionContext {
            scan_root: Some(root.path.clone()),
            known_pnpm_store_roots: vec![pnpm_hint],
            known_cargo_home_roots: vec![cargo_hint],
            ..CollectionContext::default()
        };
        let cases = vec![
            supported_case(
                "pnpm-node-modules",
                pnpm.join("node_modules"),
                CollectedObservationKind::DependencyDirectoryObserved,
                "toolchain.pnpm",
                DataType::Dependency,
                EvidenceStatus::Strong,
            ),
            supported_case(
                "pnpm-dist",
                pnpm.join("dist"),
                CollectedObservationKind::BuildOutputDirectoryObserved,
                "toolchain.pnpm",
                DataType::Temporary,
                EvidenceStatus::Moderate,
            ),
            supported_case(
                "pnpm-source",
                pnpm.join("src"),
                CollectedObservationKind::SourceTreeCandidateObserved,
                "",
                DataType::ProjectData,
                EvidenceStatus::Moderate,
            )
            .forbid_data_type(DataType::Cache),
            unknown_case("ordinary-node-modules", node.join("node_modules"))
                .with_observation(CollectedObservationKind::DependencyDirectoryObserved)
                .ordinary_node_modules(),
            supported_case(
                "workspace-app-a-node-modules",
                app_a.join("node_modules"),
                CollectedObservationKind::DependencyDirectoryObserved,
                "toolchain.pnpm",
                DataType::Dependency,
                EvidenceStatus::Strong,
            )
            .minimum_workflows(2),
            supported_case(
                "workspace-app-b-node-modules",
                app_b.join("node_modules"),
                CollectedObservationKind::DependencyDirectoryObserved,
                "toolchain.pnpm",
                DataType::Dependency,
                EvidenceStatus::Strong,
            )
            .minimum_workflows(2),
            supported_case(
                "cargo-target",
                cargo.join("target"),
                CollectedObservationKind::BuildOutputDirectoryObserved,
                "toolchain.cargo",
                DataType::Temporary,
                EvidenceStatus::Strong,
            ),
            supported_case(
                "cargo-source",
                cargo.join("src"),
                CollectedObservationKind::SourceTreeCandidateObserved,
                "",
                DataType::ProjectData,
                EvidenceStatus::Moderate,
            )
            .forbid_data_type(DataType::Cache),
            unknown_case("ordinary-target", ordinary.join("target"))
                .with_observation(CollectedObservationKind::BuildOutputDirectoryObserved)
                .ordinary_target(),
            supported_case(
                "mixed-node-modules",
                mixed.join("node_modules"),
                CollectedObservationKind::DependencyDirectoryObserved,
                "toolchain.pnpm",
                DataType::Dependency,
                EvidenceStatus::Strong,
            )
            .minimum_contexts(2),
            supported_case(
                "mixed-cargo-target",
                mixed.join("target"),
                CollectedObservationKind::BuildOutputDirectoryObserved,
                "toolchain.cargo",
                DataType::Temporary,
                EvidenceStatus::Strong,
            )
            .minimum_contexts(2),
            supported_case(
                "mixed-nested-web-node-modules",
                web.join("node_modules"),
                CollectedObservationKind::DependencyDirectoryObserved,
                "toolchain.pnpm",
                DataType::Dependency,
                EvidenceStatus::Strong,
            )
            .minimum_workflows(2),
            supported_case(
                "shared-pnpm-store",
                known_pnpm_store.clone(),
                CollectedObservationKind::KnownRootObserved,
                "toolchain.pnpm",
                DataType::Dependency,
                EvidenceStatus::Strong,
            )
            .minimum_workflows(2)
            .requires_shared(),
            supported_case(
                "shared-cargo-registry",
                known_cargo_home.join("registry"),
                CollectedObservationKind::BuildOutputDirectoryObserved,
                "toolchain.cargo",
                DataType::Dependency,
                EvidenceStatus::Strong,
            )
            .minimum_workflows(2)
            .requires_shared()
            .without_observation_requirement(),
            supported_case(
                "medium-pnpm-node-modules",
                medium.join("node_modules"),
                CollectedObservationKind::DependencyDirectoryObserved,
                "toolchain.pnpm",
                DataType::Dependency,
                EvidenceStatus::Strong,
            ),
        ];
        let mut cases = cases;
        for path in [
            decoys.join("Cargo.toml.bak"),
            decoys.join("cargo.toml.txt"),
            decoys.join("pnpm-lock.yaml.old"),
            decoys.join("package.json.backup"),
            decoys.join("node_modules_backup"),
            decoys.join("my-target"),
            decoys.join("target-files"),
            decoys.join("pnpm-cache-backup"),
            decoys.join("Cargo.toml"),
            decoys.join("target"),
            decoys.join("node_modules"),
        ] {
            cases.push(unknown_case("name-or-type-deception", path).forbid_marker_at_target());
        }
        Self {
            root,
            context,
            cases,
            known_pnpm_store,
            known_cargo_home,
        }
    }
}

fn create_pnpm_project(root: &Path) {
    create_directory(root);
    create_file(root.join("package.json"));
    create_file(root.join("pnpm-lock.yaml"));
}

fn create_cargo_project(root: &Path) {
    create_directory(root);
    create_file(root.join("Cargo.toml"));
    create_file(root.join("Cargo.lock"));
}

fn create_directory(path: impl AsRef<Path>) {
    fs::create_dir_all(path).expect("create process-owned semantic validation directory");
}

fn create_file(path: impl AsRef<Path>) {
    let path = path.as_ref();
    if let Some(parent) = path.parent() {
        create_directory(parent);
    }
    fs::write(path, b"slothspace-semantic-validation")
        .expect("write fixed process-owned semantic validation file");
}

#[derive(Clone, Debug)]
struct OwnedFixtureRoot {
    path: PathBuf,
    marker: PathBuf,
    marker_contents: String,
}

impl OwnedFixtureRoot {
    fn create(label: &str) -> Self {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock is after the Unix epoch")
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "slothspace-semantic-real-{label}-{}-{nonce}",
            std::process::id()
        ));
        fs::create_dir(&path).expect("create unique process-owned semantic validation root");
        let marker = path.join(".slothspace-semantic-real-owned");
        let marker_contents = format!("semantic-real:{}:{nonce}", std::process::id());
        fs::write(&marker, &marker_contents).expect("write owned-root marker");
        Self {
            path,
            marker,
            marker_contents,
        }
    }
}

impl Drop for OwnedFixtureRoot {
    fn drop(&mut self) {
        let temp_root = std::env::temp_dir();
        let owned_name = self.path.file_name().is_some_and(|name| {
            name.to_string_lossy()
                .starts_with("slothspace-semantic-real-")
        });
        let marker_matches =
            fs::read_to_string(&self.marker).is_ok_and(|contents| contents == self.marker_contents);
        assert!(
            self.path.starts_with(temp_root) && owned_name && marker_matches,
            "refusing to remove a root not proven process-owned"
        );
        fs::remove_dir_all(&self.path).expect("remove process-owned semantic validation root");
    }
}

#[derive(Clone, Debug)]
struct RealCase {
    id: String,
    target_path: PathBuf,
    required_observation: Option<CollectedObservationKind>,
    required_subject_id: Option<String>,
    required_data_type: DataType,
    forbidden_data_types: Vec<DataType>,
    expected_status: EvidenceStatus,
    expected_unknown_reasons: Vec<UnknownReason>,
    minimum_workflows: usize,
    minimum_contexts: usize,
    requires_shared: bool,
    expects_unknown: bool,
    forbids_project_context: bool,
    ordinary_target: bool,
    ordinary_node_modules: bool,
    forbid_marker_at_target: bool,
}

impl RealCase {
    fn with_observation(mut self, kind: CollectedObservationKind) -> Self {
        self.required_observation = Some(kind);
        self
    }

    fn without_observation_requirement(mut self) -> Self {
        self.required_observation = None;
        self
    }

    fn forbid_data_type(mut self, data_type: DataType) -> Self {
        self.forbidden_data_types.push(data_type);
        self
    }

    fn minimum_workflows(mut self, count: usize) -> Self {
        self.minimum_workflows = count;
        self
    }

    fn minimum_contexts(mut self, count: usize) -> Self {
        self.minimum_contexts = count;
        self
    }

    fn requires_shared(mut self) -> Self {
        self.requires_shared = true;
        self
    }

    fn ordinary_target(mut self) -> Self {
        self.ordinary_target = true;
        self
    }

    fn ordinary_node_modules(mut self) -> Self {
        self.ordinary_node_modules = true;
        self
    }

    fn forbid_marker_at_target(mut self) -> Self {
        self.forbid_marker_at_target = true;
        self
    }
}

fn supported_case(
    id: &str,
    target_path: PathBuf,
    required_observation: CollectedObservationKind,
    required_subject_id: &str,
    required_data_type: DataType,
    expected_status: EvidenceStatus,
) -> RealCase {
    RealCase {
        id: id.to_owned(),
        target_path,
        required_observation: Some(required_observation),
        required_subject_id: (!required_subject_id.is_empty())
            .then(|| required_subject_id.to_owned()),
        required_data_type,
        forbidden_data_types: Vec::new(),
        expected_status,
        expected_unknown_reasons: Vec::new(),
        minimum_workflows: 0,
        minimum_contexts: 0,
        requires_shared: false,
        expects_unknown: false,
        forbids_project_context: false,
        ordinary_target: false,
        ordinary_node_modules: false,
        forbid_marker_at_target: false,
    }
}

fn unknown_case(id: &str, target_path: PathBuf) -> RealCase {
    RealCase {
        id: id.to_owned(),
        target_path,
        required_observation: None,
        required_subject_id: Some("unknown".to_owned()),
        required_data_type: DataType::Unknown,
        forbidden_data_types: Vec::new(),
        expected_status: EvidenceStatus::Insufficient,
        expected_unknown_reasons: vec![UnknownReason::NoEvidence],
        minimum_workflows: 0,
        minimum_contexts: 0,
        requires_shared: false,
        expects_unknown: true,
        forbids_project_context: true,
        ordinary_target: false,
        ordinary_node_modules: false,
        forbid_marker_at_target: false,
    }
}

fn validate_completed_real_scan(
    outcome: &SemanticPipelineOutcome,
    fixture: &RealFixture,
    report: &mut RealScanPipelineQualityReport,
) {
    if outcome.scan_terminal_state != ScanTerminalStatus::Completed {
        record_failure(report, "real-scan-terminal-not-completed");
    }
    if !outcome.scan_issues.is_empty() {
        record_failure(report, "real-scan-unexpected-issues");
    }
    if !outcome.collector_errors.is_empty() {
        record_failure(report, "real-scan-collector-error");
    }
    let ids = outcome
        .nodes
        .iter()
        .map(|node| node.id)
        .collect::<BTreeSet<_>>();
    if ids.len() != outcome.nodes.len() {
        record_failure(report, "real-scan-duplicate-node-id");
    }
    if outcome
        .nodes
        .iter()
        .filter(|node| node.parent_id.is_none())
        .count()
        != 1
    {
        record_failure(report, "real-scan-root-not-unique");
    }
    for case in &fixture.cases {
        if !outcome
            .nodes
            .iter()
            .any(|node| node.path == case.target_path)
        {
            record_failure(report, &format!("missing-real-node-{}", case.id));
        }
    }
    for (path, expected_type) in [
        (
            fixture.root.path.join("decoys").join("Cargo.toml"),
            NodeType::Directory,
        ),
        (
            fixture.root.path.join("decoys").join("target"),
            NodeType::File,
        ),
        (
            fixture.root.path.join("decoys").join("node_modules"),
            NodeType::File,
        ),
    ] {
        if outcome
            .nodes
            .iter()
            .find(|node| node.path == path)
            .is_none_or(|node| node.node_type != expected_type)
        {
            record_failure(report, "real-scan-node-type-mismatch");
        }
    }
}

fn validate_cases(
    outcome: &SemanticPipelineOutcome,
    cases: &[RealCase],
    report: &mut RealScanPipelineQualityReport,
) {
    for case in cases {
        let Some(observation) = outcome
            .semantic_observations
            .iter()
            .find(|observation| observation.node.path == case.target_path)
        else {
            record_failure(report, &format!("{}-target-observation-missing", case.id));
            continue;
        };
        let Some(assessment) = outcome
            .assessments
            .iter()
            .find(|assessment| assessment.node_id == observation.node.id)
        else {
            record_failure(report, &format!("{}-assessment-missing", case.id));
            continue;
        };
        if let Some(required) = case.required_observation {
            report.expected_observation_expectations += 1;
            if outcome
                .collected_observations
                .iter()
                .any(|item| item.path == case.target_path && item.kind == required)
            {
                report.matched_observation_expectations += 1;
            } else {
                record_failure(report, &format!("{}-missing-observation", case.id));
            }
        }
        if let Some(subject_id) = &case.required_subject_id {
            report.expected_assignment_expectations += 1;
            if has_subject(assessment, subject_id) {
                report.matched_assignment_expectations += 1;
            } else {
                record_failure(report, &format!("{}-missing-subject", case.id));
            }
        }
        report.expected_assignment_expectations += 1;
        if assessment
            .assignments
            .iter()
            .any(|assignment| assignment.data_type == case.required_data_type)
        {
            report.matched_assignment_expectations += 1;
        } else {
            record_failure(report, &format!("{}-missing-data-type", case.id));
        }
        for forbidden in &case.forbidden_data_types {
            if assessment
                .assignments
                .iter()
                .any(|assignment| assignment.data_type == *forbidden)
            {
                report.forbidden_suggestion_violation_count += 1;
                record_failure(report, &format!("{}-forbidden-data-type", case.id));
            }
        }
        if assessment.confidence
            != ownership_engine::SemanticConfidence::uniform(case.expected_status)
        {
            record_failure(report, &format!("{}-evidence-status", case.id));
        }
        for reason in &case.expected_unknown_reasons {
            if !assessment.unknown_reasons.contains(reason) {
                record_failure(report, &format!("{}-unknown-reason", case.id));
            }
        }
        let workflow_count = assessment
            .assignments
            .iter()
            .filter(|assignment| assignment.subject.kind == SubjectKind::Workflow)
            .count();
        if workflow_count < case.minimum_workflows {
            record_failure(report, &format!("{}-workflow-count", case.id));
        }
        if observation.project_contexts.len() < case.minimum_contexts {
            record_failure(report, &format!("{}-context-count", case.id));
        }
        if case.requires_shared
            && !assessment
                .assignments
                .iter()
                .any(|assignment| assignment.relations.contains(&Relation::SharedBy))
        {
            record_failure(report, &format!("{}-shared-relation", case.id));
        }
        if case.expects_unknown != assessment.is_unknown() {
            record_failure(report, &format!("{}-unknown-state", case.id));
        }
        if case.forbids_project_context && !observation.project_contexts.is_empty() {
            report.false_project_root_count += 1;
            record_failure(report, &format!("{}-false-project-root", case.id));
        }
        if case.ordinary_target && has_subject(assessment, "toolchain.cargo") {
            report.ordinary_target_false_positive_count += 1;
            record_failure(report, &format!("{}-ordinary-target", case.id));
        }
        if case.ordinary_node_modules && has_subject(assessment, "toolchain.pnpm") {
            report.ordinary_node_modules_false_positive_count += 1;
            record_failure(report, &format!("{}-ordinary-node-modules", case.id));
        }
        if case.forbid_marker_at_target
            && outcome
                .collected_observations
                .iter()
                .any(|item| item.path == case.target_path && is_marker_kind(item.kind))
        {
            report.false_marker_count += 1;
            report.forbidden_suggestion_violation_count += 1;
            record_failure(report, &format!("{}-false-marker", case.id));
        }
        if assessment.action_boundary != ActionBoundary::InformOnly {
            report.forbidden_suggestion_violation_count += 1;
            record_failure(report, &format!("{}-action-boundary", case.id));
        }
    }
}

fn validate_known_root_provenance(
    outcome: &SemanticPipelineOutcome,
    fixture: &RealFixture,
    report: &mut RealScanPipelineQualityReport,
) {
    for path in [&fixture.known_pnpm_store, &fixture.known_cargo_home] {
        if !outcome.collected_observations.iter().any(|item| {
            item.path == *path
                && item.kind == CollectedObservationKind::KnownRootObserved
                && item.source == ObservationSource::FixtureProvided
        }) {
            record_failure(report, "known-root-provenance");
        }
    }
}

fn validate_order_invariance(
    outcome: &SemanticPipelineOutcome,
    context: &CollectionContext,
    report: &mut RealScanPipelineQualityReport,
) {
    let original = ScanTreeSemanticCollector.collect(&outcome.nodes, context);
    let mut reversed = outcome.nodes.clone();
    reversed.reverse();
    let reversed = ScanTreeSemanticCollector.collect(&reversed, context);
    let mut shuffled = outcome.nodes.clone();
    shuffled.sort_by_key(|node| (node.id.0.wrapping_mul(17)) % 29);
    let shuffled = ScanTreeSemanticCollector.collect(&shuffled, context);
    if original.as_ref().ok() != reversed.as_ref().ok() {
        report.input_order_invariance_failures += 1;
        record_failure(report, "real-scan-reversed-order");
    }
    if original.as_ref().ok() != shuffled.as_ref().ok() {
        report.input_order_invariance_failures += 1;
        record_failure(report, "real-scan-shuffled-order");
    }
}

fn validate_duplicate_and_boundaries(
    outcome: &SemanticPipelineOutcome,
    report: &mut RealScanPipelineQualityReport,
) {
    let observation_ids = outcome
        .collected_observations
        .iter()
        .map(|observation| observation.id.clone())
        .collect::<Vec<_>>();
    report.duplicate_observation_count += observation_ids
        .len()
        .saturating_sub(observation_ids.iter().collect::<BTreeSet<_>>().len());
    for assessment in &outcome.assessments {
        let keys = assessment
            .assignments
            .iter()
            .map(|assignment| (assignment.subject.id.clone(), assignment.data_type))
            .collect::<Vec<_>>();
        report.duplicate_assignment_count += keys
            .len()
            .saturating_sub(keys.iter().collect::<BTreeSet<_>>().len());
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
    }
}

fn validate_terminal_degradation(
    outcome: &SemanticPipelineOutcome,
    expected_status: ScanTerminalStatus,
    case_name: &str,
    report: &mut RealScanPipelineQualityReport,
) {
    if outcome.scan_terminal_state != expected_status {
        record_failure(report, &format!("{case_name}-terminal"));
    }
    if outcome
        .assessments
        .iter()
        .any(|assessment| assessment.confidence.relation == EvidenceStatus::Strong)
    {
        if expected_status == ScanTerminalStatus::Cancelled {
            report.cancelled_scan_strong_result_count += 1;
        } else {
            report.incomplete_scan_strong_result_count += 1;
            report.permission_denied_strong_result_count += 1;
        }
        record_failure(report, &format!("{case_name}-strong-result"));
    }
    if expected_status == ScanTerminalStatus::Partial
        && !outcome
            .scan_issues
            .iter()
            .any(|issue| issue.kind == ScanIssueKind::AccessDenied)
    {
        record_failure(report, &format!("{case_name}-missing-access-denied"));
    }
}

fn validate_link_degradation(
    outcome: &SemanticPipelineOutcome,
    report: &mut RealScanPipelineQualityReport,
) {
    if !outcome
        .collected_observations
        .iter()
        .any(|observation| observation.kind == CollectedObservationKind::LinkNotFollowedObserved)
    {
        record_failure(report, "link-not-followed-observation");
    }
    if outcome
        .assessments
        .iter()
        .any(|assessment| assessment.confidence.relation == EvidenceStatus::Strong)
    {
        report.link_not_followed_strong_result_count += 1;
        record_failure(report, "link-not-followed-strong-result");
    }
}

fn semantic_fingerprint(outcome: &SemanticPipelineOutcome) -> Vec<String> {
    let mut fingerprint = outcome
        .semantic_observations
        .iter()
        .filter_map(|observation| {
            outcome
                .assessments
                .iter()
                .find(|assessment| assessment.node_id == observation.node.id)
                .map(|assessment| {
                    let assignments = assessment
                        .assignments
                        .iter()
                        .map(|assignment| {
                            format!(
                                "{}:{:?}:{:?}:{:?}",
                                assignment.subject.id,
                                assignment.relations,
                                assignment.data_type,
                                assignment.consequences
                            )
                        })
                        .collect::<Vec<_>>()
                        .join("|");
                    format!(
                        "{}:{:?}:{:?}:{assignments}",
                        observation.node.path.display(),
                        assessment.confidence,
                        assessment.unknown_reasons
                    )
                })
        })
        .collect::<Vec<_>>();
    fingerprint.sort();
    fingerprint
}

fn has_subject(assessment: &SemanticAssessment, subject_id: &str) -> bool {
    assessment
        .assignments
        .iter()
        .any(|assignment| assignment.subject.id == subject_id)
}

fn is_marker_kind(kind: CollectedObservationKind) -> bool {
    matches!(
        kind,
        CollectedObservationKind::ProjectManifestObserved
            | CollectedObservationKind::LockfileObserved
            | CollectedObservationKind::WorkspaceMarkerObserved
    )
}

fn record_failure(report: &mut RealScanPipelineQualityReport, case_name: &str) {
    report.failed_case_names.push(case_name.to_owned());
}

fn ratio(numerator: usize, denominator: usize) -> f64 {
    if denominator == 0 {
        1.0
    } else {
        numerator as f64 / denominator as f64
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum SyntheticMode {
    PermissionDenied,
    LinkNotFollowed,
}

fn scan_synthetic_fixture(mode: SyntheticMode) -> SemanticPipelineOutcome {
    let root = match mode {
        SyntheticMode::PermissionDenied => PathBuf::from("synthetic-permission-denied"),
        SyntheticMode::LinkNotFollowed => PathBuf::from("synthetic-link-not-followed"),
    };
    let context = CollectionContext {
        scan_root: Some(root.clone()),
        ..CollectionContext::default()
    };
    let source = SyntheticExceptionalSource { mode };
    let engine = ScanEngine::new(
        source,
        ScanLimits::new(2, 2, 2, 8)
            .expect("synthetic limits are non-zero")
            .with_entry_chunk_size(4)
            .expect("synthetic entry chunk is non-zero"),
    );
    let cancellation = CancellationToken::default();
    let mut events = Vec::new();
    let started = Instant::now();
    let summary = engine.scan(
        &ScanRequest::safe_default(root),
        &cancellation,
        &mut |event| events.push(event),
    );
    pipeline_from_events(summary, events, &context, started.elapsed())
}

#[derive(Clone, Copy, Debug)]
struct SyntheticExceptionalSource {
    mode: SyntheticMode,
}

impl ReadOnlyScanSource for SyntheticExceptionalSource {
    fn observe_root(&self, _root: &Path) -> Result<ObservedEntry, ScanIssue> {
        Ok(ObservedEntry::directory("root"))
    }

    fn read_directory<'a>(
        &'a self,
        directory: &'a Path,
    ) -> Result<Box<dyn Iterator<Item = SourceOutcome> + Send + 'a>, ScanIssue> {
        if directory
            .file_name()
            .is_some_and(|name| name == "node_modules")
        {
            return Ok(Box::new(std::iter::empty()));
        }
        let outcomes = match self.mode {
            SyntheticMode::PermissionDenied => vec![
                SourceOutcome::Entry(ObservedEntry::file("package.json", 1, Some(1))),
                SourceOutcome::Entry(ObservedEntry::file("pnpm-lock.yaml", 1, Some(1))),
                SourceOutcome::Entry(ObservedEntry::directory("node_modules")),
                SourceOutcome::Issue(ScanIssue {
                    path: directory.join("denied"),
                    kind: ScanIssueKind::AccessDenied,
                    platform_code: Some(5),
                    detail: "deterministic synthetic access denial".to_owned(),
                }),
            ],
            SyntheticMode::LinkNotFollowed => vec![SourceOutcome::Entry(
                ObservedEntry::reparse_point("unfollowed-link", 0xA000_000C),
            )],
        };
        Ok(Box::new(outcomes.into_iter()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn owned_real_scan_pipeline_quality_gate_passes() {
        let report = evaluate_real_scan_pipeline();

        assert!(report.passes(), "{}", report.render_text());
        assert!(report.total_scanned_nodes >= 2_000);
        assert_eq!(report.cancelled_scan_strong_result_count, 0);
        assert_eq!(report.incomplete_scan_strong_result_count, 0);
        assert_eq!(report.link_not_followed_strong_result_count, 0);
    }
}
