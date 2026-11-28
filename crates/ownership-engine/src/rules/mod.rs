//! Deterministic, validation-only development workflow rules.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use fs_model::ScanState;

use crate::{
    ActionBoundary, Consequence, DataType, EvidenceSource, EvidenceStatus, EvidenceStrength,
    KnownRootSource, ProjectContext, ProjectMarkerKind, Relation, SemanticAssessment,
    SemanticAssignment, SemanticConfidence, SemanticEvidence, SemanticEvidenceKind, SemanticFact,
    SemanticObservation, Subject, SubjectKind, UnknownReason,
};

/// Stable version identifier for this deliberately narrow validation ruleset.
pub const DEVELOPMENT_WORKFLOW_RULESET_VERSION: &str = "dev-workflows-v1";

/// Pure, read-only rules for the pnpm and Cargo validation fixtures.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct DevelopmentWorkflowRules;

impl DevelopmentWorkflowRules {
    /// Return the version used to interpret every generated evidence item.
    pub const fn version(self) -> &'static str {
        DEVELOPMENT_WORKFLOW_RULESET_VERSION
    }

    /// Assess supplied filesystem facts without reading the host filesystem or authorizing action.
    pub fn assess(self, observation: &SemanticObservation) -> SemanticAssessment {
        if !observation.completeness.is_complete {
            return unknown_assessment(
                observation,
                EvidenceStatus::IncompleteScan,
                observation.completeness.unknown_reasons.clone(),
                "An ancestor or contextual scan fact is incomplete, so this path remains unknown.",
            );
        }

        if let Some((status, reason, explanation)) = scan_uncertainty(&observation.node.scan_state)
        {
            return unknown_assessment(observation, status, vec![reason], explanation);
        }

        if let Some((left_rule_id, right_rule_id, explanation)) = conflicting_fact(observation) {
            return conflicting_assessment(observation, left_rule_id, right_rule_id, explanation);
        }

        if let Some((subject, explanation)) = user_marked_data(observation) {
            return user_data_assessment(observation, subject, explanation);
        }

        if let Some((store_root, source)) = pnpm_store_root(observation) {
            return pnpm_store_assessment(observation, store_root, source);
        }

        if let Some((cargo_home, source)) = cargo_home_root(observation) {
            if is_within(&observation.node.path, &cargo_home.join("registry")) {
                return cargo_registry_assessment(observation, cargo_home, source);
            }
            if is_within(&observation.node.path, &cargo_home.join("git")) {
                return cargo_git_assessment(observation, cargo_home, source);
            }
            if is_cargo_configuration_path(&observation.node.path, &cargo_home) {
                return cargo_configuration_assessment(observation, cargo_home, source);
            }
        }

        let pnpm_contexts = pnpm_project_contexts(observation);
        if let Some(context) = pnpm_contexts.first().copied() {
            if !context.completeness.is_complete {
                return incomplete_context_assessment(observation, context);
            }
            if is_named_path(&observation.node.path, "node_modules") {
                return pnpm_node_modules_assessment(observation, &pnpm_contexts);
            }
            if is_node_configuration_path(&observation.node.path) {
                return node_configuration_assessment(observation, context);
            }
            if is_common_node_build_output(&observation.node.path) {
                return node_build_output_assessment(observation, context);
            }
        }

        let cargo_contexts = cargo_project_contexts(observation);
        if let Some(context) = cargo_contexts.first().copied() {
            if !context.completeness.is_complete {
                return incomplete_context_assessment(observation, context);
            }
            if is_within(&observation.node.path, &context.root.join("target")) {
                return cargo_target_assessment(observation, &cargo_contexts);
            }
            if is_cargo_project_configuration_path(&observation.node.path) {
                return cargo_project_configuration_assessment(observation, context);
            }
        }

        if let Some(context) = pnpm_contexts.first().copied() {
            if !context.completeness.is_complete {
                return incomplete_context_assessment(observation, context);
            }
            return project_data_assessment(
                observation,
                context,
                "node-project-source",
                "The path is inside an observed Node project and is retained as project data.",
            );
        }

        if let Some(context) = cargo_contexts.first().copied() {
            if !context.completeness.is_complete {
                return incomplete_context_assessment(observation, context);
            }
            return project_data_assessment(
                observation,
                context,
                "cargo-project-source",
                "The path is inside an observed Rust project and is retained as project data.",
            );
        }

        unknown_assessment(
            observation,
            EvidenceStatus::Insufficient,
            vec![UnknownReason::NoEvidence],
            "No supported pnpm or Cargo evidence covers this path.",
        )
    }
}

fn scan_uncertainty(state: &ScanState) -> Option<(EvidenceStatus, UnknownReason, &'static str)> {
    match state {
        ScanState::Complete => None,
        ScanState::AccessDenied => Some((
            EvidenceStatus::IncompleteScan,
            UnknownReason::PermissionDenied,
            "Windows denied access, so SlothSpace cannot classify this path.",
        )),
        ScanState::LinkNotFollowed => Some((
            EvidenceStatus::IncompleteScan,
            UnknownReason::LinkNotFollowed,
            "The path is a link whose target was not followed, so its content remains unknown.",
        )),
        ScanState::ChangedDuringScan => Some((
            EvidenceStatus::IncompleteScan,
            UnknownReason::ChangedDuringScan,
            "The path changed during scanning, so its semantic result remains unknown.",
        )),
        ScanState::Disappeared => Some((
            EvidenceStatus::IncompleteScan,
            UnknownReason::IdentityUncertain,
            "The path disappeared during scanning, so its identity cannot be established.",
        )),
        ScanState::DescendantIncomplete | ScanState::Incomplete(_) => Some((
            EvidenceStatus::IncompleteScan,
            UnknownReason::IncompleteScan,
            "The scan is incomplete for this path, so SlothSpace retains an unknown result.",
        )),
    }
}

fn conflicting_fact(observation: &SemanticObservation) -> Option<(&str, &str, &str)> {
    observation.facts.iter().find_map(|fact| match fact {
        SemanticFact::ConflictingEvidence {
            left_rule_id,
            right_rule_id,
            explanation,
        } => Some((
            left_rule_id.as_str(),
            right_rule_id.as_str(),
            explanation.as_str(),
        )),
        _ => None,
    })
}

fn user_marked_data(observation: &SemanticObservation) -> Option<(Subject, &str)> {
    observation.facts.iter().find_map(|fact| match fact {
        SemanticFact::UserMarkedUserData {
            subject,
            explanation,
        } => Some((subject.clone(), explanation.as_str())),
        _ => None,
    })
}

fn pnpm_store_root(observation: &SemanticObservation) -> Option<(PathBuf, KnownRootSource)> {
    observation.facts.iter().find_map(|fact| match fact {
        SemanticFact::KnownPnpmStore { root, source }
            if is_within(&observation.node.path, root) =>
        {
            Some((root.clone(), *source))
        }
        _ => None,
    })
}

fn cargo_home_root(observation: &SemanticObservation) -> Option<(PathBuf, KnownRootSource)> {
    observation.facts.iter().find_map(|fact| match fact {
        SemanticFact::KnownCargoHome { root, source }
            if is_within(&observation.node.path, root) =>
        {
            Some((root.clone(), *source))
        }
        _ => None,
    })
}

fn pnpm_project_contexts(observation: &SemanticObservation) -> Vec<&ProjectContext> {
    project_contexts(observation, |context| {
        context.project.kind == SubjectKind::Workflow
            && (context.has_marker(ProjectMarkerKind::PnpmLockfile)
                || context.has_marker(ProjectMarkerKind::PnpmMetadata))
    })
}

fn cargo_project_contexts(observation: &SemanticObservation) -> Vec<&ProjectContext> {
    project_contexts(observation, |context| {
        context.project.kind == SubjectKind::Workflow
            && context.has_marker(ProjectMarkerKind::CargoManifest)
    })
}

fn project_contexts(
    observation: &SemanticObservation,
    predicate: impl Fn(&ProjectContext) -> bool,
) -> Vec<&ProjectContext> {
    let mut contexts = observation
        .project_contexts
        .iter()
        .filter(|context| predicate(context) && is_within(&observation.node.path, &context.root))
        .collect::<Vec<_>>();
    contexts.sort_by(|left, right| {
        path_component_count(&right.root)
            .cmp(&path_component_count(&left.root))
            .then(left.project.id.cmp(&right.project.id))
    });
    contexts
}

fn path_component_count(path: &Path) -> usize {
    normalized_path(path)
        .split('/')
        .filter(|component| !component.is_empty())
        .count()
}

fn referenced_subjects(observation: &SemanticObservation) -> Vec<Subject> {
    let mut subjects = observation
        .facts
        .iter()
        .filter_map(|fact| match fact {
            SemanticFact::ReferencedBy(subject) => Some(subject.clone()),
            _ => None,
        })
        .collect::<Vec<_>>();
    subjects.sort();
    subjects.dedup();
    subjects
}

fn pnpm_store_assessment(
    observation: &SemanticObservation,
    store_root: PathBuf,
    source: KnownRootSource,
) -> SemanticAssessment {
    let mut builder = AssessmentBuilder::new(
        observation,
        SemanticConfidence::uniform(EvidenceStatus::Strong),
    );
    let references = referenced_subjects(observation);
    let shared = references.len() > 1;
    let evidence_id = builder.evidence(
        SemanticEvidenceKind::KnownFixedPath,
        source.evidence_source(),
        Some("pnpm-store-known-root"),
        store_root,
        EvidenceStrength::Strong,
        if shared {
            "An explicitly observed pnpm store root covers this shared dependency path."
        } else {
            "An explicitly observed pnpm store root covers this dependency path."
        },
        true,
    );
    let mut pnpm_relations = vec![Relation::AssociatedWith];
    if shared {
        pnpm_relations.push(Relation::SharedBy);
    }
    builder.assignment(
        Subject::pnpm_toolchain(),
        pnpm_relations,
        DataType::Dependency,
        vec![Consequence::RequiresRedownload],
        vec![evidence_id.clone()],
    );
    for subject in references {
        let mut relations = vec![Relation::AssociatedWith];
        if shared {
            relations.push(Relation::SharedBy);
        }
        builder.assignment(
            subject,
            relations,
            DataType::Dependency,
            vec![Consequence::RequiresRedownload],
            vec![evidence_id.clone()],
        );
    }
    builder.finish()
}

fn pnpm_node_modules_assessment(
    observation: &SemanticObservation,
    contexts: &[&ProjectContext],
) -> SemanticAssessment {
    let mut builder = AssessmentBuilder::new(
        observation,
        SemanticConfidence::uniform(EvidenceStatus::Strong),
    );
    let primary = contexts
        .first()
        .expect("pnpm node_modules requires a project context");
    let marker = pnpm_marker(primary).expect("pnpm context requires a pnpm marker");
    let evidence_id = builder.evidence(
        marker_evidence_kind(marker.kind),
        EvidenceSource::ProjectMarker,
        Some("pnpm-project-node-modules"),
        marker.path.clone(),
        EvidenceStrength::Strong,
        "A pnpm project marker and the node_modules structure identify generated project dependencies.",
        true,
    );
    for context in contexts {
        builder.assignment(
            context.project.clone(),
            vec![Relation::AssociatedWith],
            DataType::Dependency,
            vec![Consequence::RequiresReinstall],
            vec![evidence_id.clone()],
        );
    }
    builder.assignment(
        Subject::pnpm_toolchain(),
        vec![Relation::AssociatedWith, Relation::GeneratedBy],
        DataType::Dependency,
        vec![Consequence::RequiresReinstall],
        vec![evidence_id],
    );
    builder.finish()
}

fn node_configuration_assessment(
    observation: &SemanticObservation,
    context: &ProjectContext,
) -> SemanticAssessment {
    let mut builder = AssessmentBuilder::new(
        observation,
        SemanticConfidence::uniform(EvidenceStatus::Strong),
    );
    let marker = pnpm_marker(context).expect("pnpm context requires a pnpm marker");
    let evidence_id = builder.evidence(
        marker_evidence_kind(marker.kind),
        EvidenceSource::ProjectMarker,
        Some("node-project-configuration"),
        marker.path.clone(),
        EvidenceStrength::Strong,
        "A project marker places this file in a retained Node project configuration scope.",
        true,
    );
    builder.assignment(
        context.project.clone(),
        vec![Relation::UserOwned],
        DataType::Configuration,
        vec![Consequence::ContainsUserData, Consequence::MayLoseSettings],
        vec![evidence_id],
    );
    builder.finish()
}

fn node_build_output_assessment(
    observation: &SemanticObservation,
    context: &ProjectContext,
) -> SemanticAssessment {
    let mut builder = AssessmentBuilder::new(
        observation,
        SemanticConfidence::uniform(EvidenceStatus::Moderate),
    );
    let marker = pnpm_marker(context).expect("pnpm context requires a pnpm marker");
    let evidence_id = builder.evidence(
        SemanticEvidenceKind::DirectoryStructure,
        EvidenceSource::BuiltInRule,
        Some("node-project-build-output"),
        observation.node.path.clone(),
        EvidenceStrength::Moderate,
        "A common build-output directory appears inside an observed Node project.",
        true,
    );
    let marker_evidence_id = builder.evidence(
        marker_evidence_kind(marker.kind),
        EvidenceSource::ProjectMarker,
        Some("node-project-build-output"),
        marker.path.clone(),
        EvidenceStrength::Strong,
        "A pnpm project marker connects the build output to this project workflow.",
        true,
    );
    builder.assignment(
        context.project.clone(),
        vec![Relation::GeneratedBy],
        DataType::Temporary,
        vec![Consequence::Regenerable, Consequence::RequiresRebuild],
        vec![evidence_id, marker_evidence_id.clone()],
    );
    builder.assignment(
        Subject::pnpm_toolchain(),
        vec![Relation::AssociatedWith, Relation::GeneratedBy],
        DataType::Temporary,
        vec![Consequence::Regenerable, Consequence::RequiresRebuild],
        vec![marker_evidence_id],
    );
    builder.finish()
}

fn cargo_registry_assessment(
    observation: &SemanticObservation,
    cargo_home: PathBuf,
    source: KnownRootSource,
) -> SemanticAssessment {
    let mut builder = AssessmentBuilder::new(
        observation,
        SemanticConfidence::uniform(EvidenceStatus::Strong),
    );
    let evidence_id = builder.evidence(
        SemanticEvidenceKind::KnownFixedPath,
        source.evidence_source(),
        Some("cargo-registry-known-home"),
        cargo_home.join("registry"),
        EvidenceStrength::Strong,
        "An explicitly observed Cargo home covers this shared registry dependency path.",
        true,
    );
    let references = referenced_subjects(observation);
    let shared = references.len() > 1;
    let mut cargo_relations = vec![Relation::AssociatedWith];
    if shared {
        cargo_relations.push(Relation::SharedBy);
    }
    builder.assignment(
        Subject::cargo_toolchain(),
        cargo_relations,
        DataType::Dependency,
        vec![Consequence::RequiresRedownload],
        vec![evidence_id.clone()],
    );
    for subject in references {
        let mut relations = vec![Relation::AssociatedWith];
        if shared {
            relations.push(Relation::SharedBy);
        }
        builder.assignment(
            subject,
            relations,
            DataType::Dependency,
            vec![Consequence::RequiresRedownload],
            vec![evidence_id.clone()],
        );
    }
    builder.finish()
}

fn cargo_git_assessment(
    observation: &SemanticObservation,
    cargo_home: PathBuf,
    source: KnownRootSource,
) -> SemanticAssessment {
    let mut builder = AssessmentBuilder::new(
        observation,
        SemanticConfidence::uniform(EvidenceStatus::Strong),
    );
    let evidence_id = builder.evidence(
        SemanticEvidenceKind::KnownFixedPath,
        source.evidence_source(),
        Some("cargo-git-known-home"),
        cargo_home.join("git"),
        EvidenceStrength::Strong,
        "An explicitly observed Cargo home covers this Cargo git cache path.",
        true,
    );
    builder.assignment(
        Subject::cargo_toolchain(),
        vec![Relation::AssociatedWith],
        DataType::Cache,
        vec![Consequence::RequiresRedownload],
        vec![evidence_id],
    );
    builder.finish()
}

fn cargo_configuration_assessment(
    observation: &SemanticObservation,
    cargo_home: PathBuf,
    source: KnownRootSource,
) -> SemanticAssessment {
    let mut builder = AssessmentBuilder::new(
        observation,
        SemanticConfidence::uniform(EvidenceStatus::Strong),
    );
    let evidence_id = builder.evidence(
        SemanticEvidenceKind::KnownFixedPath,
        source.evidence_source(),
        Some("cargo-home-configuration"),
        cargo_home,
        EvidenceStrength::Strong,
        "An explicitly observed Cargo home contains retained Cargo configuration.",
        true,
    );
    builder.assignment(
        Subject::user(),
        vec![Relation::UserOwned],
        DataType::Configuration,
        vec![Consequence::ContainsUserData, Consequence::MayLoseSettings],
        vec![evidence_id.clone()],
    );
    builder.assignment(
        Subject::cargo_toolchain(),
        vec![Relation::AssociatedWith],
        DataType::Configuration,
        vec![Consequence::ContainsUserData, Consequence::MayLoseSettings],
        vec![evidence_id],
    );
    builder.finish()
}

fn cargo_target_assessment(
    observation: &SemanticObservation,
    contexts: &[&ProjectContext],
) -> SemanticAssessment {
    let mut builder = AssessmentBuilder::new(
        observation,
        SemanticConfidence::uniform(EvidenceStatus::Strong),
    );
    let primary = contexts
        .first()
        .expect("Cargo target requires a project context");
    let marker = cargo_manifest(primary).expect("Cargo context requires a manifest");
    let evidence_id = builder.evidence(
        SemanticEvidenceKind::CargoMetadata,
        EvidenceSource::ProjectMarker,
        Some("cargo-project-target"),
        marker.path.clone(),
        EvidenceStrength::Strong,
        "A Cargo manifest and the target directory structure identify generated Rust build output.",
        true,
    );
    for context in contexts {
        builder.assignment(
            context.project.clone(),
            vec![Relation::GeneratedBy],
            DataType::Temporary,
            vec![Consequence::Regenerable, Consequence::RequiresRebuild],
            vec![evidence_id.clone()],
        );
    }
    builder.assignment(
        Subject::cargo_toolchain(),
        vec![Relation::AssociatedWith, Relation::GeneratedBy],
        DataType::Temporary,
        vec![Consequence::Regenerable, Consequence::RequiresRebuild],
        vec![evidence_id],
    );
    builder.finish()
}

fn cargo_project_configuration_assessment(
    observation: &SemanticObservation,
    context: &ProjectContext,
) -> SemanticAssessment {
    let mut builder = AssessmentBuilder::new(
        observation,
        SemanticConfidence::uniform(EvidenceStatus::Strong),
    );
    let marker = cargo_manifest(context).expect("Cargo context requires a manifest");
    let evidence_id = builder.evidence(
        SemanticEvidenceKind::CargoMetadata,
        EvidenceSource::ProjectMarker,
        Some("cargo-project-configuration"),
        marker.path.clone(),
        EvidenceStrength::Strong,
        "A Cargo manifest places this file in retained Rust project configuration.",
        true,
    );
    builder.assignment(
        context.project.clone(),
        vec![Relation::UserOwned],
        DataType::Configuration,
        vec![Consequence::ContainsUserData, Consequence::MayLoseSettings],
        vec![evidence_id],
    );
    builder.finish()
}

fn project_data_assessment(
    observation: &SemanticObservation,
    context: &ProjectContext,
    rule_id: &'static str,
    explanation: &'static str,
) -> SemanticAssessment {
    let mut builder = AssessmentBuilder::new(
        observation,
        SemanticConfidence::uniform(EvidenceStatus::Moderate),
    );
    let evidence_id = builder.evidence(
        SemanticEvidenceKind::DirectoryStructure,
        EvidenceSource::BuiltInRule,
        Some(rule_id),
        context.root.clone(),
        EvidenceStrength::Moderate,
        explanation,
        true,
    );
    builder.assignment(
        context.project.clone(),
        vec![Relation::UserOwned],
        DataType::ProjectData,
        vec![Consequence::ContainsUserData],
        vec![evidence_id],
    );
    builder.finish()
}

fn incomplete_context_assessment(
    observation: &SemanticObservation,
    context: &ProjectContext,
) -> SemanticAssessment {
    unknown_assessment(
        observation,
        EvidenceStatus::IncompleteScan,
        context.completeness.unknown_reasons.clone(),
        "A required project marker or its ancestor chain was incompletely scanned, so this path remains unknown.",
    )
}

fn user_data_assessment(
    observation: &SemanticObservation,
    subject: Subject,
    explanation: &str,
) -> SemanticAssessment {
    let mut builder = AssessmentBuilder::new(
        observation,
        SemanticConfidence::uniform(EvidenceStatus::Strong),
    );
    let evidence_id = builder.evidence(
        SemanticEvidenceKind::UserMarker,
        EvidenceSource::UserContext,
        None,
        observation.node.path.clone(),
        EvidenceStrength::Strong,
        explanation,
        false,
    );
    builder.assignment(
        subject,
        vec![Relation::UserOwned],
        DataType::UserData,
        vec![Consequence::ContainsUserData],
        vec![evidence_id],
    );
    builder.finish()
}

fn unknown_assessment(
    observation: &SemanticObservation,
    status: EvidenceStatus,
    unknown_reasons: Vec<UnknownReason>,
    explanation: &str,
) -> SemanticAssessment {
    let mut builder = AssessmentBuilder::new(observation, SemanticConfidence::uniform(status));
    let evidence_id = builder.evidence(
        SemanticEvidenceKind::ScanState,
        EvidenceSource::FilesystemObservation,
        None,
        observation.node.path.clone(),
        EvidenceStrength::Weak,
        format!("Unknown: {explanation}"),
        false,
    );
    builder.unknown_reasons.extend(unknown_reasons);
    builder.assignment(
        Subject::unknown(),
        vec![Relation::Unknown],
        DataType::Unknown,
        vec![Consequence::Unknown],
        vec![evidence_id],
    );
    builder.finish()
}

fn conflicting_assessment(
    observation: &SemanticObservation,
    left_rule_id: &str,
    right_rule_id: &str,
    explanation: &str,
) -> SemanticAssessment {
    let mut builder = AssessmentBuilder::new(
        observation,
        SemanticConfidence::uniform(EvidenceStatus::Conflicting),
    );
    let first = builder.evidence(
        SemanticEvidenceKind::Conflict,
        EvidenceSource::FilesystemObservation,
        Some(left_rule_id),
        observation.node.path.clone(),
        EvidenceStrength::Weak,
        format!("Unknown: {explanation}"),
        false,
    );
    let second = builder.evidence(
        SemanticEvidenceKind::Conflict,
        EvidenceSource::FilesystemObservation,
        Some(right_rule_id),
        observation.node.path.clone(),
        EvidenceStrength::Weak,
        format!("Unknown: {explanation}"),
        false,
    );
    for evidence in &mut builder.evidence {
        if evidence.id == first {
            evidence.conflicts_with.push(second.clone());
        } else if evidence.id == second {
            evidence.conflicts_with.push(first.clone());
        }
    }
    builder
        .unknown_reasons
        .push(UnknownReason::ConflictingEvidence);
    builder.assignment(
        Subject::unknown(),
        vec![Relation::Unknown],
        DataType::Unknown,
        vec![Consequence::Unknown],
        vec![first, second],
    );
    builder.finish()
}

fn pnpm_marker(context: &ProjectContext) -> Option<&crate::ProjectMarker> {
    context.markers.iter().find(|marker| {
        matches!(
            marker.kind,
            ProjectMarkerKind::PnpmLockfile | ProjectMarkerKind::PnpmMetadata
        )
    })
}

fn cargo_manifest(context: &ProjectContext) -> Option<&crate::ProjectMarker> {
    context
        .markers
        .iter()
        .find(|marker| marker.kind == ProjectMarkerKind::CargoManifest)
}

fn marker_evidence_kind(kind: ProjectMarkerKind) -> SemanticEvidenceKind {
    match kind {
        ProjectMarkerKind::PnpmLockfile => SemanticEvidenceKind::ProjectManifest,
        ProjectMarkerKind::PnpmMetadata => SemanticEvidenceKind::PnpmMetadata,
        ProjectMarkerKind::CargoManifest | ProjectMarkerKind::CargoLockfile => {
            SemanticEvidenceKind::CargoMetadata
        }
    }
}

fn is_within(path: &Path, root: &Path) -> bool {
    let path = normalized_path(path);
    let root = normalized_path(root);
    path == root || path.strip_prefix(&(root + "/")).is_some()
}

fn is_named_path(path: &Path, name: &str) -> bool {
    path.file_name()
        .is_some_and(|segment| segment.to_string_lossy().eq_ignore_ascii_case(name))
}

fn is_node_configuration_path(path: &Path) -> bool {
    path.file_name().is_some_and(|name| {
        matches!(
            name.to_string_lossy().to_ascii_lowercase().as_str(),
            "pnpm-lock.yaml" | "pnpm-workspace.yaml" | ".npmrc" | "package.json"
        )
    })
}

fn is_common_node_build_output(path: &Path) -> bool {
    path.file_name().is_some_and(|name| {
        matches!(
            name.to_string_lossy().to_ascii_lowercase().as_str(),
            "dist" | "build" | ".next"
        )
    })
}

fn is_cargo_configuration_path(path: &Path, cargo_home: &Path) -> bool {
    is_within(path, &cargo_home.join("config")) || is_within(path, &cargo_home.join("config.toml"))
}

fn is_cargo_project_configuration_path(path: &Path) -> bool {
    path.file_name().is_some_and(|name| {
        matches!(
            name.to_string_lossy().to_ascii_lowercase().as_str(),
            "cargo.toml" | "cargo.lock"
        )
    })
}

fn normalized_path(path: &Path) -> String {
    path.to_string_lossy()
        .replace('\\', "/")
        .trim_end_matches('/')
        .to_ascii_lowercase()
}

struct AssessmentBuilder {
    node_id: fs_model::NodeId,
    assignments: Vec<SemanticAssignment>,
    evidence: Vec<SemanticEvidence>,
    confidence: SemanticConfidence,
    unknown_reasons: Vec<UnknownReason>,
}

impl AssessmentBuilder {
    fn new(observation: &SemanticObservation, confidence: SemanticConfidence) -> Self {
        Self {
            node_id: observation.node.id,
            assignments: Vec::new(),
            evidence: Vec::new(),
            confidence,
            unknown_reasons: Vec::new(),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn evidence(
        &mut self,
        kind: SemanticEvidenceKind,
        source: EvidenceSource,
        rule_id: Option<&str>,
        observed_path: PathBuf,
        strength: EvidenceStrength,
        explanation: impl Into<String>,
        requires_complete_scan: bool,
    ) -> String {
        let id = format!(
            "{}:{}",
            rule_id.unwrap_or("observation"),
            self.evidence.len() + 1
        );
        self.evidence.push(SemanticEvidence {
            id: id.clone(),
            kind,
            source,
            rule_id: rule_id.map(str::to_owned),
            observed_path,
            strength,
            explanation: explanation.into(),
            ruleset_version: DEVELOPMENT_WORKFLOW_RULESET_VERSION.to_owned(),
            conflicts_with: Vec::new(),
            requires_complete_scan,
        });
        id
    }

    fn assignment(
        &mut self,
        subject: Subject,
        relations: Vec<Relation>,
        data_type: DataType,
        consequences: Vec<Consequence>,
        evidence_ids: Vec<String>,
    ) {
        if let Some(existing) = self.assignments.iter_mut().find(|assignment| {
            assignment.subject.id == subject.id && assignment.data_type == data_type
        }) {
            existing.relations = merged(existing.relations.clone(), relations);
            existing.consequences = merged(existing.consequences.clone(), consequences);
            existing.evidence_ids = merged(existing.evidence_ids.clone(), evidence_ids);
            return;
        }
        self.assignments.push(SemanticAssignment {
            subject,
            relations: merged(Vec::new(), relations),
            data_type,
            consequences: merged(Vec::new(), consequences),
            evidence_ids: merged(Vec::new(), evidence_ids),
        });
    }

    fn finish(mut self) -> SemanticAssessment {
        self.assignments.sort_by(|left, right| {
            left.subject
                .id
                .cmp(&right.subject.id)
                .then(left.data_type.cmp(&right.data_type))
        });
        self.evidence.sort_by(|left, right| left.id.cmp(&right.id));
        self.unknown_reasons.sort();
        self.unknown_reasons.dedup();
        SemanticAssessment {
            node_id: self.node_id,
            assignments: self.assignments,
            evidence: self.evidence,
            confidence: self.confidence,
            unknown_reasons: self.unknown_reasons,
            action_boundary: ActionBoundary::InformOnly,
        }
    }
}

fn merged<T: Ord>(left: Vec<T>, right: Vec<T>) -> Vec<T> {
    left.into_iter()
        .chain(right)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}
