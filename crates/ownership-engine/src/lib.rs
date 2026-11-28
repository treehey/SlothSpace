//! Explainable, platform-neutral ownership assessment.
//!
//! Evidence collection belongs in adapters. This crate only scores supplied observations and never
//! reads the registry, processes, shortcuts, or the filesystem.

// M4A 原有模块（保持不变）
pub mod assessment;
pub mod collector;
pub mod evidence;
pub mod fixtures;
pub mod pipeline_fixtures;
pub mod rules;
pub mod semantic;

// M4B WP1 新增模块
pub mod application;

// ── M4A 原有导出（保持兼容）────────────────────────────────────────────────

pub use assessment::{assess_candidate, Confidence, OwnershipAssessment};
pub use collector::{
    CollectedSemanticTree, CollectionContext, KnownRootHint, PathMatchingPolicy,
    ScanTreeCollectionError, ScanTreeSemanticCollector, ScannedTreeIndex,
    SCAN_TREE_COLLECTOR_SCHEMA_VERSION,
};
pub use evidence::{OwnershipEvidence, OwnershipEvidenceKind};
pub use pipeline_fixtures::{
    evaluate_scan_tree_pipeline_cases, scan_tree_pipeline_cases, ExpectedCollectionError,
    PipelineQualityFailure, ScanTreePipelineCase, ScanTreePipelineQualityReport,
    ScanTreePipelineTruth,
};
pub use rules::{DevelopmentWorkflowRules, DEVELOPMENT_WORKFLOW_RULESET_VERSION};
pub use semantic::{
    ActionBoundary, CollectedObservation, CollectedObservationKind, Consequence, DataType,
    EvidenceSource, EvidenceStatus, EvidenceStrength, KnownRootSource, ObservationCompleteness,
    ObservationSource, ProjectContext, ProjectMarker, ProjectMarkerKind, ProjectRootCandidate,
    Relation, SemanticAssessment, SemanticAssignment, SemanticConfidence, SemanticEvidence,
    SemanticEvidenceKind, SemanticFact, SemanticObservation, Subject, SubjectKind, UnknownReason,
};

// ── M4B WP1 新增导出 ────────────────────────────────────────────────────────

pub use application::{
    fuse as fuse_application_catalog,
    // classification
    ApplicationAssessment,
    // evidence
    ApplicationEvidence,
    ApplicationEvidenceKind,
    ApplicationEvidenceStatus,
    // identity
    ApplicationInstallation,
    ApplicationInstallationId,
    ApplicationInstallationScope,
    ApplicationSubject,
    ApplicationSubjectId,
    ApplicationTechnology,
    CatalogGeneration,
    ContentClass,
    // fusion (WP5)
    CorrelatedSubject,
    EvidenceId,
    EvidenceStrength as ApplicationEvidenceStrength,
    ExplanationCode,
    FusionDiagnostic,
    FusionInput,
    FusionResult,
    IdentityStability,
    InformOnlyReason,
    InstallationState,
    PathSubjectAssignment,
    RedactedPathRef,
    StableIdSource,
};
