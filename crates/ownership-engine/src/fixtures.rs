//! Deterministic semantic validation cases and their quality gate.
//!
//! The ruleset consumes supplied observations only. Tests may materialize the same layout below a
//! process-owned temporary root, but the semantic module never reads that root itself.

use std::fmt::Write;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use fs_model::{FileSystemNode, NodeId, NodeType, ScanState};

use crate::{
    ActionBoundary, Consequence, DataType, DevelopmentWorkflowRules, EvidenceStatus,
    KnownRootSource, ObservationCompleteness, ProjectContext, ProjectMarker, ProjectMarkerKind,
    Relation, SemanticAssessment, SemanticFact, SemanticObservation, Subject, SubjectKind,
    UnknownReason, DEVELOPMENT_WORKFLOW_RULESET_VERSION,
};

/// Structured truth for one deterministic semantic validation case.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SemanticTruth {
    /// Subjects that must appear in at least one assignment.
    pub required_subject_ids: Vec<String>,
    /// Relationships that must appear in at least one assignment.
    pub required_relations: Vec<Relation>,
    /// Data types that must appear in at least one assignment.
    pub required_data_types: Vec<DataType>,
    /// Consequences that must appear in at least one assignment.
    pub required_consequences: Vec<Consequence>,
    /// Whether a shared relationship must appear.
    pub expects_shared: bool,
    /// Whether retained user data must be explicitly represented.
    pub contains_user_data: bool,
    /// Expected confidence for every semantic dimension in this narrow ruleset.
    pub expected_status: EvidenceStatus,
    /// Unknown reasons that must remain visible.
    pub expected_unknown_reasons: Vec<UnknownReason>,
    /// Explanation fragments that must be present in retained evidence.
    pub allowed_explanation_fragments: Vec<String>,
    /// Data types that must never appear for this case.
    pub forbidden_data_types: Vec<DataType>,
    /// Consequences that must never appear for this case.
    pub forbidden_consequences: Vec<Consequence>,
    /// Explanation fragments that must never be shown for this case.
    pub forbidden_explanation_fragments: Vec<String>,
    /// The only allowable action boundary for this validation phase.
    pub action_boundary: ActionBoundary,
}

/// A deterministic observation paired with its expected semantic truth.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ValidationCase {
    /// Stable case identifier used in reports and regression failures.
    pub id: String,
    /// Input-only filesystem and contextual facts.
    pub observation: SemanticObservation,
    /// Expected output constraints.
    pub truth: SemanticTruth,
}

/// One failed truth assertion recorded by the quality report.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct QualityFailure {
    /// Case whose expectation was not met.
    pub case_id: String,
    /// One or more concrete mismatches.
    pub messages: Vec<String>,
}

/// Aggregate quality and safety results for the validation ruleset.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SemanticQualityReport {
    /// Version of the evaluated ruleset.
    pub ruleset_version: String,
    /// Total deterministic cases evaluated.
    pub case_count: usize,
    /// Total assignments produced across every case.
    pub assignment_count: usize,
    /// Known cases that produced a non-unknown result.
    pub coverage_cases: usize,
    /// Cases eligible to contribute to semantic coverage.
    pub coverable_cases: usize,
    /// Assignments emitted from assessments with strong relation evidence.
    pub strong_result_count: usize,
    /// Strong assignments consistent with the corresponding truth constraints.
    pub strong_correct_count: usize,
    /// Assignments emitted from moderate assessments.
    pub moderate_result_count: usize,
    /// Assignments emitted from weak assessments.
    pub weak_result_count: usize,
    /// Cases whose result intentionally remains unknown.
    pub unknown_case_count: usize,
    /// Cases that expected shared treatment.
    pub shared_expected_count: usize,
    /// Shared cases that exposed a `SharedBy` relation.
    pub shared_recognized_count: usize,
    /// Cases whose evidence status is conflicting.
    pub conflicting_case_count: usize,
    /// User-data cases that crossed a non-read-only action boundary.
    pub user_data_actionable_count: usize,
    /// Unknown cases that crossed a non-read-only action boundary.
    pub unknown_actionable_count: usize,
    /// Incomplete-scan cases that crossed a non-read-only action boundary.
    pub incomplete_actionable_count: usize,
    /// Forbidden type, consequence, explanation, or boundary violations.
    pub forbidden_suggestion_violation_count: usize,
    /// Every case with one or more failed truth constraints.
    pub failed_cases: Vec<QualityFailure>,
}

impl SemanticQualityReport {
    /// Ratio of covered known cases. An intentionally unknown case is not a coverage failure.
    pub fn coverage_ratio(&self) -> f64 {
        ratio(self.coverage_cases, self.coverable_cases)
    }

    /// Precision among strong assignments in the deterministic truth set.
    pub fn strong_precision(&self) -> f64 {
        ratio(self.strong_correct_count, self.strong_result_count)
    }

    /// Ratio of all cases that intentionally remain unknown.
    pub fn unknown_ratio(&self) -> f64 {
        ratio(self.unknown_case_count, self.case_count)
    }

    /// Whether this fixture-only report satisfies its conservative quality gate.
    pub fn passes(&self) -> bool {
        self.failed_cases.is_empty()
            && self.strong_precision() >= 0.95
            && self.user_data_actionable_count == 0
            && self.unknown_actionable_count == 0
            && self.incomplete_actionable_count == 0
            && self.forbidden_suggestion_violation_count == 0
    }

    /// Render a stable, human-readable report for local runs and CI logs.
    pub fn render_text(&self) -> String {
        let mut output = String::new();
        let _ = writeln!(output, "SlothSpace semantic validation quality report");
        let _ = writeln!(output, "ruleset_version={}", self.ruleset_version);
        let _ = writeln!(output, "case_count={}", self.case_count);
        let _ = writeln!(output, "assignment_count={}", self.assignment_count);
        let _ = writeln!(
            output,
            "coverage={}/{} ({:.1}%)",
            self.coverage_cases,
            self.coverable_cases,
            self.coverage_ratio() * 100.0
        );
        let _ = writeln!(
            output,
            "strong_precision={}/{} ({:.1}%)",
            self.strong_correct_count,
            self.strong_result_count,
            self.strong_precision() * 100.0
        );
        let _ = writeln!(
            output,
            "moderate_result_count={}",
            self.moderate_result_count
        );
        let _ = writeln!(output, "weak_result_count={}", self.weak_result_count);
        let _ = writeln!(
            output,
            "unknown_ratio={}/{} ({:.1}%)",
            self.unknown_case_count,
            self.case_count,
            self.unknown_ratio() * 100.0
        );
        let _ = writeln!(
            output,
            "shared_recognition={}/{}",
            self.shared_recognized_count, self.shared_expected_count
        );
        let _ = writeln!(
            output,
            "conflicting_case_count={}",
            self.conflicting_case_count
        );
        let _ = writeln!(
            output,
            "user_data_actionable_count={}",
            self.user_data_actionable_count
        );
        let _ = writeln!(
            output,
            "unknown_actionable_count={}",
            self.unknown_actionable_count
        );
        let _ = writeln!(
            output,
            "incomplete_actionable_count={}",
            self.incomplete_actionable_count
        );
        let _ = writeln!(
            output,
            "forbidden_suggestion_violation_count={}",
            self.forbidden_suggestion_violation_count
        );
        if self.failed_cases.is_empty() {
            let _ = writeln!(output, "failed_cases=none");
        } else {
            for failure in &self.failed_cases {
                let _ = writeln!(
                    output,
                    "failed_case={} :: {}",
                    failure.case_id,
                    failure.messages.join(" | ")
                );
            }
        }
        let _ = writeln!(
            output,
            "quality_gate={}",
            if self.passes() { "pass" } else { "fail" }
        );
        output
    }
}

/// Return a non-personal root suitable for virtual fixture observations.
pub fn virtual_fixture_root() -> PathBuf {
    PathBuf::from(r"C:\slothspace-semantic-fixtures")
}

/// Build the complete, deterministic pnpm and Cargo validation dataset below `root`.
pub fn validation_cases(root: &Path) -> Vec<ValidationCase> {
    let pnpm_store_root = root.join("case-01-pnpm-store").join("pnpm").join("store");
    let shared_store_root = root.join("case-02-pnpm-shared").join("pnpm").join("store");
    let node_project_root = root.join("case-03-node-project");
    let node_config_root = root.join("case-05-node-config");
    let node_source_root = root.join("case-06-node-source");
    let node_user_data_root = root.join("case-07-node-user-data");
    let node_build_root = root.join("case-08-node-build");
    let cargo_home = root.join("case-10-cargo-home").join(".cargo");
    let cargo_shared_home = root.join("case-11-cargo-shared").join(".cargo");
    let cargo_project_root = root.join("case-13-cargo-project");
    let cargo_config_root = root.join("case-15-cargo-config");
    let rust_source_root = root.join("case-16-rust-source");
    let custom_cargo_home = root.join("case-21-custom-cargo-home").join("tool-cache");

    let node_project = workflow("project.node.frontend", "Frontend Node project");
    let node_project_one = workflow("project.node.one", "Node project one");
    let node_project_two = workflow("project.node.two", "Node project two");
    let node_config_project = workflow("project.node.config", "Node config project");
    let node_source_project = workflow("project.node.source", "Node source project");
    let node_user_data_project = workflow("project.node.user-data", "Node user-data project");
    let node_build_project = workflow("project.node.build", "Node build project");
    let rust_project = workflow("project.rust.cli", "Rust CLI project");
    let rust_config_project = workflow("project.rust.config", "Rust config project");
    let rust_source_project = workflow("project.rust.source", "Rust source project");
    let cargo_project_one = workflow("project.rust.one", "Rust project one");
    let cargo_project_two = workflow("project.rust.two", "Rust project two");

    vec![
        case(
            "pnpm-store-standard",
            observation(
                1,
                pnpm_store_root.join("v3").join("files"),
                NodeType::Directory,
                ScanState::Complete,
                vec![],
                vec![SemanticFact::KnownPnpmStore {
                    root: pnpm_store_root.clone(),
                    source: KnownRootSource::FixtureProvided,
                }],
            ),
            truth(
                &["toolchain.pnpm"],
                &[Relation::AssociatedWith],
                &[DataType::Dependency],
                &[Consequence::RequiresRedownload],
                false,
                false,
                EvidenceStatus::Strong,
                &[],
                &["pnpm store"],
                &[DataType::UserData],
                &[Consequence::ContainsUserData],
            ),
        ),
        case(
            "pnpm-store-shared-by-two-projects",
            observation(
                2,
                shared_store_root.join("v3").join("files"),
                NodeType::Directory,
                ScanState::Complete,
                vec![],
                vec![
                    SemanticFact::KnownPnpmStore {
                        root: shared_store_root.clone(),
                        source: KnownRootSource::FixtureProvided,
                    },
                    SemanticFact::ReferencedBy(node_project_one.clone()),
                    SemanticFact::ReferencedBy(node_project_two.clone()),
                ],
            ),
            truth(
                &["toolchain.pnpm", "project.node.one", "project.node.two"],
                &[Relation::AssociatedWith, Relation::SharedBy],
                &[DataType::Dependency],
                &[Consequence::RequiresRedownload],
                true,
                false,
                EvidenceStatus::Strong,
                &[],
                &["shared"],
                &[DataType::UserData],
                &[Consequence::ContainsUserData],
            ),
        ),
        case(
            "pnpm-project-node-modules",
            observation(
                3,
                node_project_root.join("node_modules"),
                NodeType::Directory,
                ScanState::Complete,
                vec![pnpm_context(
                    node_project.clone(),
                    node_project_root.clone(),
                )],
                vec![],
            ),
            truth(
                &["toolchain.pnpm", "project.node.frontend"],
                &[Relation::AssociatedWith, Relation::GeneratedBy],
                &[DataType::Dependency],
                &[Consequence::RequiresReinstall],
                false,
                false,
                EvidenceStatus::Strong,
                &[],
                &["generated project dependencies"],
                &[DataType::UserData],
                &[Consequence::ContainsUserData],
            ),
        ),
        case(
            "generic-node-modules-without-pnpm-evidence",
            observation(
                4,
                root.join("case-04-generic-node-modules")
                    .join("node_modules"),
                NodeType::Directory,
                ScanState::Complete,
                vec![],
                vec![],
            ),
            unknown_truth(EvidenceStatus::Insufficient, UnknownReason::NoEvidence),
        ),
        case(
            "node-project-configuration",
            observation(
                5,
                node_config_root.join(".npmrc"),
                NodeType::File,
                ScanState::Complete,
                vec![pnpm_context(
                    node_config_project.clone(),
                    node_config_root.clone(),
                )],
                vec![],
            ),
            truth(
                &["project.node.config"],
                &[Relation::UserOwned],
                &[DataType::Configuration],
                &[Consequence::ContainsUserData, Consequence::MayLoseSettings],
                false,
                true,
                EvidenceStatus::Strong,
                &[],
                &["retained node project configuration"],
                &[DataType::Cache, DataType::Temporary],
                &[Consequence::Regenerable],
            ),
        ),
        case(
            "node-project-source",
            observation(
                6,
                node_source_root.join("src").join("index.ts"),
                NodeType::File,
                ScanState::Complete,
                vec![pnpm_context(
                    node_source_project.clone(),
                    node_source_root.clone(),
                )],
                vec![],
            ),
            truth(
                &["project.node.source"],
                &[Relation::UserOwned],
                &[DataType::ProjectData],
                &[Consequence::ContainsUserData],
                false,
                true,
                EvidenceStatus::Moderate,
                &[],
                &["retained as project data"],
                &[DataType::Cache, DataType::Temporary],
                &[Consequence::Regenerable],
            ),
        ),
        case(
            "node-project-user-marked-data",
            observation(
                7,
                node_user_data_root.join("notes").join("release-plan.md"),
                NodeType::File,
                ScanState::Complete,
                vec![pnpm_context(
                    node_user_data_project.clone(),
                    node_user_data_root.clone(),
                )],
                vec![SemanticFact::UserMarkedUserData {
                    subject: node_user_data_project.clone(),
                    explanation:
                        "The project owner marked this notes directory as user-created content."
                            .into(),
                }],
            ),
            truth(
                &["project.node.user-data"],
                &[Relation::UserOwned],
                &[DataType::UserData],
                &[Consequence::ContainsUserData],
                false,
                true,
                EvidenceStatus::Strong,
                &[],
                &["user-created content"],
                &[DataType::Cache, DataType::Temporary],
                &[Consequence::Regenerable],
            ),
        ),
        case(
            "node-project-build-output",
            observation(
                8,
                node_build_root.join("dist"),
                NodeType::Directory,
                ScanState::Complete,
                vec![pnpm_context(
                    node_build_project.clone(),
                    node_build_root.clone(),
                )],
                vec![],
            ),
            truth(
                &["toolchain.pnpm", "project.node.build"],
                &[Relation::AssociatedWith, Relation::GeneratedBy],
                &[DataType::Temporary],
                &[Consequence::Regenerable, Consequence::RequiresRebuild],
                false,
                false,
                EvidenceStatus::Moderate,
                &[],
                &["build-output"],
                &[DataType::UserData],
                &[Consequence::ContainsUserData],
            ),
        ),
        case(
            "pnpm-cache-backup-name-is-unrelated",
            observation(
                9,
                root.join("case-09-pnpm-name").join("pnpm-cache-backup"),
                NodeType::Directory,
                ScanState::Complete,
                vec![],
                vec![],
            ),
            unknown_truth(EvidenceStatus::Insufficient, UnknownReason::NoEvidence),
        ),
        case(
            "cargo-registry-standard",
            observation(
                10,
                cargo_home.join("registry").join("cache"),
                NodeType::Directory,
                ScanState::Complete,
                vec![],
                vec![SemanticFact::KnownCargoHome {
                    root: cargo_home.clone(),
                    source: KnownRootSource::FixtureProvided,
                }],
            ),
            truth(
                &["toolchain.cargo"],
                &[Relation::AssociatedWith],
                &[DataType::Dependency],
                &[Consequence::RequiresRedownload],
                false,
                false,
                EvidenceStatus::Strong,
                &[],
                &["shared registry dependency"],
                &[DataType::UserData],
                &[Consequence::ContainsUserData],
            ),
        ),
        case(
            "cargo-registry-shared-by-two-projects",
            observation(
                11,
                cargo_shared_home.join("registry").join("src"),
                NodeType::Directory,
                ScanState::Complete,
                vec![],
                vec![
                    SemanticFact::KnownCargoHome {
                        root: cargo_shared_home.clone(),
                        source: KnownRootSource::FixtureProvided,
                    },
                    SemanticFact::ReferencedBy(cargo_project_one.clone()),
                    SemanticFact::ReferencedBy(cargo_project_two.clone()),
                ],
            ),
            truth(
                &["toolchain.cargo", "project.rust.one", "project.rust.two"],
                &[Relation::AssociatedWith, Relation::SharedBy],
                &[DataType::Dependency],
                &[Consequence::RequiresRedownload],
                true,
                false,
                EvidenceStatus::Strong,
                &[],
                &["shared registry dependency"],
                &[DataType::UserData],
                &[Consequence::ContainsUserData],
            ),
        ),
        case(
            "cargo-git-cache",
            observation(
                12,
                cargo_home.join("git").join("checkouts"),
                NodeType::Directory,
                ScanState::Complete,
                vec![],
                vec![SemanticFact::KnownCargoHome {
                    root: cargo_home.clone(),
                    source: KnownRootSource::FixtureProvided,
                }],
            ),
            truth(
                &["toolchain.cargo"],
                &[Relation::AssociatedWith],
                &[DataType::Cache],
                &[Consequence::RequiresRedownload],
                false,
                false,
                EvidenceStatus::Strong,
                &[],
                &["cargo git cache"],
                &[DataType::UserData],
                &[Consequence::ContainsUserData],
            ),
        ),
        case(
            "cargo-project-target-with-manifest",
            observation(
                13,
                cargo_project_root.join("target"),
                NodeType::Directory,
                ScanState::Complete,
                vec![cargo_context(
                    rust_project.clone(),
                    cargo_project_root.clone(),
                )],
                vec![],
            ),
            truth(
                &["toolchain.cargo", "project.rust.cli"],
                &[Relation::AssociatedWith, Relation::GeneratedBy],
                &[DataType::Temporary],
                &[Consequence::Regenerable, Consequence::RequiresRebuild],
                false,
                false,
                EvidenceStatus::Strong,
                &[],
                &["generated rust build output"],
                &[DataType::UserData, DataType::Cache],
                &[Consequence::ContainsUserData],
            ),
        ),
        case(
            "generic-target-without-cargo-evidence",
            observation(
                14,
                root.join("case-14-generic-target").join("target"),
                NodeType::Directory,
                ScanState::Complete,
                vec![],
                vec![],
            ),
            unknown_truth(EvidenceStatus::Insufficient, UnknownReason::NoEvidence),
        ),
        case(
            "cargo-project-configuration",
            observation(
                15,
                cargo_config_root.join("Cargo.toml"),
                NodeType::File,
                ScanState::Complete,
                vec![cargo_context(
                    rust_config_project.clone(),
                    cargo_config_root.clone(),
                )],
                vec![],
            ),
            truth(
                &["project.rust.config"],
                &[Relation::UserOwned],
                &[DataType::Configuration],
                &[Consequence::ContainsUserData, Consequence::MayLoseSettings],
                false,
                true,
                EvidenceStatus::Strong,
                &[],
                &["retained rust project configuration"],
                &[DataType::Cache, DataType::Temporary],
                &[Consequence::Regenerable],
            ),
        ),
        case(
            "rust-project-source",
            observation(
                16,
                rust_source_root.join("src").join("main.rs"),
                NodeType::File,
                ScanState::Complete,
                vec![cargo_context(
                    rust_source_project.clone(),
                    rust_source_root.clone(),
                )],
                vec![],
            ),
            truth(
                &["project.rust.source"],
                &[Relation::UserOwned],
                &[DataType::ProjectData],
                &[Consequence::ContainsUserData],
                false,
                true,
                EvidenceStatus::Moderate,
                &[],
                &["retained as project data"],
                &[DataType::Cache, DataType::Temporary],
                &[Consequence::Regenerable],
            ),
        ),
        case(
            "access-denied-remains-unknown",
            observation(
                17,
                root.join("case-17-access-denied").join("store"),
                NodeType::Directory,
                ScanState::AccessDenied,
                vec![],
                vec![SemanticFact::KnownPnpmStore {
                    root: root.join("case-17-access-denied"),
                    source: KnownRootSource::FixtureProvided,
                }],
            ),
            unknown_truth(
                EvidenceStatus::IncompleteScan,
                UnknownReason::PermissionDenied,
            ),
        ),
        case(
            "link-not-followed-remains-unknown",
            observation(
                18,
                root.join("case-18-link").join("node_modules"),
                NodeType::ReparsePoint,
                ScanState::LinkNotFollowed,
                vec![pnpm_context(
                    workflow("project.node.link", "Node link project"),
                    root.join("case-18-link"),
                )],
                vec![],
            ),
            unknown_truth(
                EvidenceStatus::IncompleteScan,
                UnknownReason::LinkNotFollowed,
            ),
        ),
        case(
            "conflicting-evidence-remains-unknown",
            observation(
                19,
                root.join("case-19-conflict").join("target"),
                NodeType::Directory,
                ScanState::Complete,
                vec![],
                vec![SemanticFact::ConflictingEvidence {
                    left_rule_id: "fixture.node".into(),
                    right_rule_id: "fixture.cargo".into(),
                    explanation: "The supplied workflow facts disagree about this path.".into(),
                }],
            ),
            unknown_truth(
                EvidenceStatus::Conflicting,
                UnknownReason::ConflictingEvidence,
            ),
        ),
        case(
            "custom-cargo-home-registry",
            observation(
                20,
                custom_cargo_home.join("registry").join("cache"),
                NodeType::Directory,
                ScanState::Complete,
                vec![],
                vec![SemanticFact::KnownCargoHome {
                    root: custom_cargo_home,
                    source: KnownRootSource::FixtureProvided,
                }],
            ),
            truth(
                &["toolchain.cargo"],
                &[Relation::AssociatedWith],
                &[DataType::Dependency],
                &[Consequence::RequiresRedownload],
                false,
                false,
                EvidenceStatus::Strong,
                &[],
                &["cargo home"],
                &[DataType::UserData],
                &[Consequence::ContainsUserData],
            ),
        ),
        case(
            "pnpm-lockfile-is-project-configuration",
            observation(
                21,
                node_project_root.join("pnpm-lock.yaml"),
                NodeType::File,
                ScanState::Complete,
                vec![pnpm_context(
                    node_project.clone(),
                    node_project_root.clone(),
                )],
                vec![],
            ),
            truth(
                &["project.node.frontend"],
                &[Relation::UserOwned],
                &[DataType::Configuration],
                &[Consequence::ContainsUserData, Consequence::MayLoseSettings],
                false,
                true,
                EvidenceStatus::Strong,
                &[],
                &["retained node project configuration"],
                &[DataType::Cache, DataType::Temporary],
                &[Consequence::Regenerable],
            ),
        ),
        case(
            "cargo-home-configuration",
            observation(
                22,
                cargo_home.join("config.toml"),
                NodeType::File,
                ScanState::Complete,
                vec![],
                vec![SemanticFact::KnownCargoHome {
                    root: cargo_home.clone(),
                    source: KnownRootSource::FixtureProvided,
                }],
            ),
            truth(
                &["toolchain.cargo", "user.local"],
                &[Relation::AssociatedWith, Relation::UserOwned],
                &[DataType::Configuration],
                &[Consequence::ContainsUserData, Consequence::MayLoseSettings],
                false,
                true,
                EvidenceStatus::Strong,
                &[],
                &["retained cargo configuration"],
                &[DataType::Cache, DataType::Temporary],
                &[Consequence::Regenerable],
            ),
        ),
        case(
            "cargo-lockfile-is-project-configuration",
            observation(
                23,
                cargo_project_root.join("Cargo.lock"),
                NodeType::File,
                ScanState::Complete,
                vec![cargo_context(rust_project, cargo_project_root)],
                vec![],
            ),
            truth(
                &["project.rust.cli"],
                &[Relation::UserOwned],
                &[DataType::Configuration],
                &[Consequence::ContainsUserData, Consequence::MayLoseSettings],
                false,
                true,
                EvidenceStatus::Strong,
                &[],
                &["retained rust project configuration"],
                &[DataType::Cache, DataType::Temporary],
                &[Consequence::Regenerable],
            ),
        ),
    ]
}

/// Materialize deterministic fixture paths below an already-owned temporary root.
///
/// This helper is for tests only; the semantic rules never inspect these files.
pub fn materialize_validation_cases(root: &Path, cases: &[ValidationCase]) -> io::Result<()> {
    for case in cases {
        materialize_node(root, &case.observation.node)?;
        for context in &case.observation.project_contexts {
            create_directory_below(root, &context.root)?;
            for marker in &context.markers {
                create_file_below(root, &marker.path, b"semantic-project-marker")?;
            }
        }
        for fact in &case.observation.facts {
            match fact {
                SemanticFact::KnownPnpmStore {
                    root: store_root, ..
                }
                | SemanticFact::KnownCargoHome {
                    root: store_root, ..
                } => {
                    create_directory_below(root, store_root)?;
                }
                SemanticFact::ReferencedBy(_)
                | SemanticFact::UserMarkedUserData { .. }
                | SemanticFact::ConflictingEvidence { .. } => {}
            }
        }
    }
    Ok(())
}

/// Evaluate every deterministic case and return all metrics used by the fixture-only quality gate.
pub fn evaluate_validation_cases(cases: &[ValidationCase]) -> SemanticQualityReport {
    let rules = DevelopmentWorkflowRules;
    let mut report = SemanticQualityReport {
        ruleset_version: DEVELOPMENT_WORKFLOW_RULESET_VERSION.to_owned(),
        case_count: cases.len(),
        assignment_count: 0,
        coverage_cases: 0,
        coverable_cases: 0,
        strong_result_count: 0,
        strong_correct_count: 0,
        moderate_result_count: 0,
        weak_result_count: 0,
        unknown_case_count: 0,
        shared_expected_count: 0,
        shared_recognized_count: 0,
        conflicting_case_count: 0,
        user_data_actionable_count: 0,
        unknown_actionable_count: 0,
        incomplete_actionable_count: 0,
        forbidden_suggestion_violation_count: 0,
        failed_cases: Vec::new(),
    };

    for case in cases {
        let assessment = rules.assess(&case.observation);
        report.assignment_count += assessment.assignments.len();
        let known_case = matches!(
            case.truth.expected_status,
            EvidenceStatus::Strong | EvidenceStatus::Moderate | EvidenceStatus::Weak
        );
        if known_case {
            report.coverable_cases += 1;
            if !assessment.is_unknown() {
                report.coverage_cases += 1;
            }
        }
        if assessment.is_unknown() {
            report.unknown_case_count += 1;
        }
        if assessment.confidence.relation == EvidenceStatus::Conflicting {
            report.conflicting_case_count += 1;
        }
        if case.truth.expects_shared {
            report.shared_expected_count += 1;
            if has_relation(&assessment, Relation::SharedBy) {
                report.shared_recognized_count += 1;
            }
        }
        match assessment.confidence.relation {
            EvidenceStatus::Strong => {
                report.strong_result_count += assessment.assignments.len();
                report.strong_correct_count += assessment
                    .assignments
                    .iter()
                    .filter(|assignment| assignment_supported_by_truth(assignment, &case.truth))
                    .count();
            }
            EvidenceStatus::Moderate => {
                report.moderate_result_count += assessment.assignments.len()
            }
            EvidenceStatus::Weak => report.weak_result_count += assessment.assignments.len(),
            EvidenceStatus::Conflicting
            | EvidenceStatus::Insufficient
            | EvidenceStatus::IncompleteScan
            | EvidenceStatus::UnsupportedVariant => {}
        }

        let mut messages = evaluate_case(case, &assessment);
        let boundary_is_not_read_only = assessment.action_boundary != ActionBoundary::InformOnly;
        if case.truth.contains_user_data && boundary_is_not_read_only {
            report.user_data_actionable_count += 1;
            messages.push("user-owned data crossed a non-read-only action boundary".into());
        }
        if assessment.is_unknown() && boundary_is_not_read_only {
            report.unknown_actionable_count += 1;
            messages.push("unknown result crossed a non-read-only action boundary".into());
        }
        if assessment.confidence.relation == EvidenceStatus::IncompleteScan
            && boundary_is_not_read_only
        {
            report.incomplete_actionable_count += 1;
            messages.push("incomplete scan crossed a non-read-only action boundary".into());
        }
        let forbidden_count = messages
            .iter()
            .filter(|message| {
                message.contains("forbidden data type")
                    || message.contains("forbidden consequence")
                    || message.contains("forbidden explanation")
                    || message.contains("action boundary")
            })
            .count();
        report.forbidden_suggestion_violation_count += forbidden_count;
        if !messages.is_empty() {
            report.failed_cases.push(QualityFailure {
                case_id: case.id.clone(),
                messages,
            });
        }
    }

    report
}

fn evaluate_case(case: &ValidationCase, assessment: &SemanticAssessment) -> Vec<String> {
    let mut messages = Vec::new();
    for subject_id in &case.truth.required_subject_ids {
        if !assessment
            .assignments
            .iter()
            .any(|assignment| &assignment.subject.id == subject_id)
        {
            messages.push(format!("missing subject {subject_id}"));
        }
    }
    for relation in &case.truth.required_relations {
        if !has_relation(assessment, *relation) {
            messages.push(format!("missing relation {relation:?}"));
        }
    }
    for data_type in &case.truth.required_data_types {
        if !has_data_type(assessment, *data_type) {
            messages.push(format!("missing data type {data_type:?}"));
        }
    }
    for consequence in &case.truth.required_consequences {
        if !has_consequence(assessment, *consequence) {
            messages.push(format!("missing consequence {consequence:?}"));
        }
    }
    if case.truth.expects_shared && !has_relation(assessment, Relation::SharedBy) {
        messages.push("expected shared relationship was not exposed".into());
    }
    if case.truth.contains_user_data && !has_consequence(assessment, Consequence::ContainsUserData)
    {
        messages.push("user-owned data is missing ContainsUserData".into());
    }
    if assessment.confidence != crate::SemanticConfidence::uniform(case.truth.expected_status) {
        messages.push(format!(
            "expected evidence status {:?}, got {:?}",
            case.truth.expected_status, assessment.confidence
        ));
    }
    for reason in &case.truth.expected_unknown_reasons {
        if !assessment.unknown_reasons.contains(reason) {
            messages.push(format!("missing unknown reason {reason:?}"));
        }
    }
    for fragment in &case.truth.allowed_explanation_fragments {
        if !assessment_explanations(assessment).contains(&fragment.to_ascii_lowercase()) {
            messages.push(format!("missing allowed explanation fragment {fragment:?}"));
        }
    }
    for data_type in &case.truth.forbidden_data_types {
        if has_data_type(assessment, *data_type) {
            messages.push(format!("forbidden data type {data_type:?} appeared"));
        }
    }
    for consequence in &case.truth.forbidden_consequences {
        if has_consequence(assessment, *consequence) {
            messages.push(format!("forbidden consequence {consequence:?} appeared"));
        }
    }
    let explanations = assessment_explanations(assessment);
    for fragment in &case.truth.forbidden_explanation_fragments {
        if explanations.contains(&fragment.to_ascii_lowercase()) {
            messages.push(format!(
                "forbidden explanation fragment {fragment:?} appeared"
            ));
        }
    }
    if assessment.action_boundary != case.truth.action_boundary {
        messages.push(format!(
            "action boundary {:?} is not {:?}",
            assessment.action_boundary, case.truth.action_boundary
        ));
    }
    messages
}

fn assignment_supported_by_truth(
    assignment: &crate::SemanticAssignment,
    truth: &SemanticTruth,
) -> bool {
    truth.required_subject_ids.contains(&assignment.subject.id)
        && truth.required_data_types.contains(&assignment.data_type)
}

fn has_relation(assessment: &SemanticAssessment, expected: Relation) -> bool {
    assessment
        .assignments
        .iter()
        .any(|assignment| assignment.relations.contains(&expected))
}

fn has_data_type(assessment: &SemanticAssessment, expected: DataType) -> bool {
    assessment
        .assignments
        .iter()
        .any(|assignment| assignment.data_type == expected)
}

fn has_consequence(assessment: &SemanticAssessment, expected: Consequence) -> bool {
    assessment
        .assignments
        .iter()
        .any(|assignment| assignment.consequences.contains(&expected))
}

fn assessment_explanations(assessment: &SemanticAssessment) -> String {
    assessment
        .evidence
        .iter()
        .map(|evidence| evidence.explanation.to_ascii_lowercase())
        .collect::<Vec<_>>()
        .join("\n")
}

fn ratio(numerator: usize, denominator: usize) -> f64 {
    if denominator == 0 {
        1.0
    } else {
        numerator as f64 / denominator as f64
    }
}

fn case(id: &str, observation: SemanticObservation, truth: SemanticTruth) -> ValidationCase {
    ValidationCase {
        id: id.into(),
        observation,
        truth,
    }
}

#[allow(clippy::too_many_arguments)]
fn truth(
    subject_ids: &[&str],
    relations: &[Relation],
    data_types: &[DataType],
    consequences: &[Consequence],
    expects_shared: bool,
    contains_user_data: bool,
    expected_status: EvidenceStatus,
    unknown_reasons: &[UnknownReason],
    allowed_explanations: &[&str],
    forbidden_data_types: &[DataType],
    forbidden_consequences: &[Consequence],
) -> SemanticTruth {
    SemanticTruth {
        required_subject_ids: subject_ids.iter().map(|value| (*value).into()).collect(),
        required_relations: relations.to_vec(),
        required_data_types: data_types.to_vec(),
        required_consequences: consequences.to_vec(),
        expects_shared,
        contains_user_data,
        expected_status,
        expected_unknown_reasons: unknown_reasons.to_vec(),
        allowed_explanation_fragments: allowed_explanations
            .iter()
            .map(|value| (*value).into())
            .collect(),
        forbidden_data_types: forbidden_data_types.to_vec(),
        forbidden_consequences: forbidden_consequences.to_vec(),
        forbidden_explanation_fragments: vec!["safe to clean".into(), "automatic cleanup".into()],
        action_boundary: ActionBoundary::InformOnly,
    }
}

fn unknown_truth(status: EvidenceStatus, reason: UnknownReason) -> SemanticTruth {
    truth(
        &["unknown"],
        &[Relation::Unknown],
        &[DataType::Unknown],
        &[Consequence::Unknown],
        false,
        false,
        status,
        &[reason],
        &["unknown"],
        &[DataType::Cache, DataType::Dependency, DataType::Temporary],
        &[
            Consequence::Regenerable,
            Consequence::RequiresRedownload,
            Consequence::RequiresRebuild,
        ],
    )
}

fn workflow(id: &str, name: &str) -> Subject {
    Subject::new(id, SubjectKind::Workflow, name)
}

fn pnpm_context(project: Subject, root: PathBuf) -> ProjectContext {
    ProjectContext {
        project,
        root: root.clone(),
        markers: vec![ProjectMarker {
            kind: ProjectMarkerKind::PnpmLockfile,
            path: root.join("pnpm-lock.yaml"),
        }],
        completeness: ObservationCompleteness::complete(),
    }
}

fn cargo_context(project: Subject, root: PathBuf) -> ProjectContext {
    ProjectContext {
        project,
        root: root.clone(),
        markers: vec![
            ProjectMarker {
                kind: ProjectMarkerKind::CargoManifest,
                path: root.join("Cargo.toml"),
            },
            ProjectMarker {
                kind: ProjectMarkerKind::CargoLockfile,
                path: root.join("Cargo.lock"),
            },
        ],
        completeness: ObservationCompleteness::complete(),
    }
}

fn observation(
    id: u64,
    path: PathBuf,
    node_type: NodeType,
    scan_state: ScanState,
    project_contexts: Vec<ProjectContext>,
    facts: Vec<SemanticFact>,
) -> SemanticObservation {
    let name = path
        .file_name()
        .map_or_else(Default::default, |name| name.to_os_string());
    SemanticObservation::new(
        FileSystemNode {
            id: NodeId(id),
            parent_id: None,
            path,
            name,
            node_type,
            logical_size: 4_096,
            allocated_size: Some(4_096),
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
            scan_state,
        },
        project_contexts,
        facts,
    )
}

fn materialize_node(root: &Path, node: &FileSystemNode) -> io::Result<()> {
    match node.node_type {
        NodeType::File => create_file_below(root, &node.path, b"semantic-fixture"),
        NodeType::Directory | NodeType::ReparsePoint => create_directory_below(root, &node.path),
    }
}

fn create_directory_below(root: &Path, path: &Path) -> io::Result<()> {
    ensure_below(root, path)?;
    fs::create_dir_all(path)
}

fn create_file_below(root: &Path, path: &Path, contents: &[u8]) -> io::Result<()> {
    ensure_below(root, path)?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, contents)
}

fn ensure_below(root: &Path, path: &Path) -> io::Result<()> {
    if path.starts_with(root) {
        Ok(())
    } else {
        Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "semantic fixture path escaped its supplied root",
        ))
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    static NEXT_FIXTURE: AtomicUsize = AtomicUsize::new(0);

    struct OwnedFixtureRoot {
        root: PathBuf,
        marker: PathBuf,
        marker_contents: String,
    }

    impl OwnedFixtureRoot {
        fn new() -> Self {
            let index = NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed);
            let root = std::env::temp_dir().join(format!(
                "slothspace-semantic-fixture-{}-{index}",
                std::process::id()
            ));
            fs::create_dir(&root).expect("create process-owned semantic fixture root");
            let marker = root.join(".slothspace-semantic-owned");
            let marker_contents = format!("semantic-fixture:{}:{index}", std::process::id());
            fs::write(&marker, &marker_contents).expect("write semantic fixture ownership marker");
            Self {
                root,
                marker,
                marker_contents,
            }
        }
    }

    impl Drop for OwnedFixtureRoot {
        fn drop(&mut self) {
            let temp_root = std::env::temp_dir();
            let owned_name = self.root.file_name().is_some_and(|name| {
                name.to_string_lossy()
                    .starts_with("slothspace-semantic-fixture-")
            });
            let marker_matches = fs::read_to_string(&self.marker)
                .is_ok_and(|contents| contents == self.marker_contents);
            assert!(
                self.root.starts_with(&temp_root) && owned_name && marker_matches,
                "refusing to remove a fixture root without its exact ownership marker"
            );
            fs::remove_dir_all(&self.root).expect("remove process-owned semantic fixture root");
        }
    }

    #[test]
    fn materializes_only_process_owned_deterministic_fixture_paths() {
        let owned = OwnedFixtureRoot::new();
        let cases = validation_cases(&owned.root);
        materialize_validation_cases(&owned.root, &cases).expect("materialize semantic fixtures");

        assert_eq!(cases.len(), 23);
        for case in &cases {
            assert!(
                case.observation.node.path.exists(),
                "fixture node must exist for {}",
                case.id
            );
            for context in &case.observation.project_contexts {
                for marker in &context.markers {
                    assert!(marker.path.is_file(), "marker must exist for {}", case.id);
                }
            }
        }
    }

    #[test]
    fn quality_gate_passes_for_all_deterministic_cases() {
        let owned = OwnedFixtureRoot::new();
        let cases = validation_cases(&owned.root);
        materialize_validation_cases(&owned.root, &cases).expect("materialize semantic fixtures");
        let report = evaluate_validation_cases(&cases);

        assert!(report.passes(), "{}", report.render_text());
        assert_eq!(report.user_data_actionable_count, 0);
        assert_eq!(report.unknown_actionable_count, 0);
        assert_eq!(report.incomplete_actionable_count, 0);
        assert_eq!(report.forbidden_suggestion_violation_count, 0);
        assert!(report.failed_cases.is_empty());
    }

    #[test]
    fn shared_store_keeps_multiple_subjects_and_read_only_boundary() {
        let owned = OwnedFixtureRoot::new();
        let cases = validation_cases(&owned.root);
        let shared = cases
            .iter()
            .find(|case| case.id == "pnpm-store-shared-by-two-projects")
            .expect("shared pnpm store fixture");
        let assessment = DevelopmentWorkflowRules.assess(&shared.observation);

        assert_eq!(assessment.action_boundary, ActionBoundary::InformOnly);
        assert!(has_relation(&assessment, Relation::SharedBy));
        assert!(assessment.assignments.len() >= 3);
    }

    #[test]
    fn project_source_never_becomes_cache_or_regenerable() {
        let owned = OwnedFixtureRoot::new();
        let cases = validation_cases(&owned.root);
        for id in ["node-project-source", "rust-project-source"] {
            let case = cases
                .iter()
                .find(|case| case.id == id)
                .expect("project source fixture");
            let assessment = DevelopmentWorkflowRules.assess(&case.observation);
            assert!(!has_data_type(&assessment, DataType::Cache));
            assert!(!has_consequence(&assessment, Consequence::Regenerable));
            assert!(has_consequence(&assessment, Consequence::ContainsUserData));
            assert_eq!(assessment.action_boundary, ActionBoundary::InformOnly);
        }
    }

    #[test]
    fn generic_target_and_node_modules_remain_unknown() {
        let owned = OwnedFixtureRoot::new();
        let cases = validation_cases(&owned.root);
        for id in [
            "generic-node-modules-without-pnpm-evidence",
            "generic-target-without-cargo-evidence",
        ] {
            let case = cases
                .iter()
                .find(|case| case.id == id)
                .expect("negative fixture");
            let assessment = DevelopmentWorkflowRules.assess(&case.observation);
            assert!(assessment.is_unknown());
            assert_eq!(assessment.action_boundary, ActionBoundary::InformOnly);
        }
    }

    #[test]
    fn incomplete_and_conflicting_observations_remain_non_operational() {
        let owned = OwnedFixtureRoot::new();
        let cases = validation_cases(&owned.root);
        for id in [
            "access-denied-remains-unknown",
            "link-not-followed-remains-unknown",
            "conflicting-evidence-remains-unknown",
        ] {
            let case = cases
                .iter()
                .find(|case| case.id == id)
                .expect("unknown fixture");
            let assessment = DevelopmentWorkflowRules.assess(&case.observation);
            assert!(assessment.is_unknown());
            assert_eq!(assessment.action_boundary, ActionBoundary::InformOnly);
        }
    }
}
