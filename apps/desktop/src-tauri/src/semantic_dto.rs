//! Experimental, redacted DTOs for a future debug-only semantic read surface.
//!
//! This module is intentionally a one-way seam: it maps the internal semantic sidecar outcome
//! into versioned display data. It has no Tauri command, filesystem access, cleanup dependency,
//! or reverse conversion into domain or operation types.

#![allow(
    dead_code,
    reason = "The experimental DTO seam is only reached by the opt-in debug command and its Rust tests."
)]

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::Path;

use ownership_engine::{
    ActionBoundary, Consequence, DataType, EvidenceSource, EvidenceStatus, Relation,
    SemanticAssessment, Subject, SubjectKind, UnknownReason,
};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::semantic_sidecar::{
    SemanticAnalysisFailed, SemanticAnalysisFailureKind, SemanticAnalysisOutcome,
    SemanticAnalysisReady, SemanticAnalysisUnavailable, SemanticUnavailableReason,
};

/// The only schema version emitted by this experimental response module.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct SemanticSchemaVersionV1;

impl Serialize for SemanticSchemaVersionV1 {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_u8(1)
    }
}

impl<'de> Deserialize<'de> for SemanticSchemaVersionV1 {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let version = u8::deserialize(deserializer)?;
        if version == 1 {
            Ok(Self)
        } else {
            Err(serde::de::Error::custom(
                "unsupported semantic schema version",
            ))
        }
    }
}

/// A caller-provided RFC 3339 UTC timestamp. The mapper deliberately does not read a clock.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct GeneratedAtRfc3339V1(String);

impl GeneratedAtRfc3339V1 {
    pub(crate) fn parse(value: impl Into<String>) -> Result<Self, SemanticDtoMappingError> {
        let value = value.into();
        if is_rfc3339_utc(&value) {
            Ok(Self(value))
        } else {
            Err(SemanticDtoMappingError::new(
                "invalid-generated-at",
                "generated_at must be an RFC 3339 UTC timestamp",
            ))
        }
    }

    fn as_str(&self) -> &str {
        &self.0
    }
}

/// Explicit mapper input that contains no filesystem or operation capability.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct SemanticDtoGenerationContextV1 {
    generated_at: GeneratedAtRfc3339V1,
}

impl SemanticDtoGenerationContextV1 {
    pub(crate) fn new(generated_at: GeneratedAtRfc3339V1) -> Self {
        Self { generated_at }
    }
}

/// Versioned, experimental display envelope. It is not registered as a Tauri command payload.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ExperimentalSemanticResponseV1 {
    schema_version: SemanticSchemaVersionV1,
    feature_status: ExperimentalFeatureStatusV1,
    access_mode: InformOnlyAccessModeV1,
    scan_id: String,
    generated_at: String,
    ruleset_version: Option<String>,
    collector_schema_version: Option<String>,
    privacy_mode: SemanticPrivacyModeV1,
    #[serde(flatten)]
    state_payload: SemanticResponseStateDtoV1,
}

/// The response cannot be serialized as a stable feature in V1.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum ExperimentalFeatureStatusV1 {
    Experimental,
}

/// The response cannot convey an executable action in V1.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum InformOnlyAccessModeV1 {
    InformOnly,
}

/// The response cannot opt out of backend path redaction in V1.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum SemanticPrivacyModeV1 {
    Redacted,
}

/// The state and its payload are serialized together to prevent mismatched combinations.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "state", content = "payload", rename_all = "snake_case")]
enum SemanticResponseStateDtoV1 {
    Ready(Box<SemanticReadyPayloadDtoV1>),
    Unavailable(SemanticUnavailablePayloadDtoV1),
    Failed(SemanticFailedPayloadDtoV1),
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SemanticReadyPayloadDtoV1 {
    summary: SemanticAnalysisSummaryDtoV1,
    subject_groups: Vec<SemanticSubjectGroupDtoV1>,
    semantic_items: Vec<SemanticItemDtoV1>,
    unknown_summary: SemanticUnknownSummaryDtoV1,
    scan_issue_count: String,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SemanticUnavailablePayloadDtoV1 {
    reason: SemanticUnavailableReasonDtoV1,
    message: String,
    can_retry_by_rescanning: bool,
    scan_issue_count: String,
    /// Explicitly empty: incomplete scan data never crosses this seam as partial assignments.
    semantic_items: Vec<SemanticItemDtoV1>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SemanticFailedPayloadDtoV1 {
    code: SemanticFailureCodeDtoV1,
    message: String,
    retryable: bool,
    diagnostic_id: Option<String>,
    scan_issue_count: String,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SemanticAnalysisSummaryDtoV1 {
    subject_count: String,
    semantic_item_count: String,
    unknown_item_count: String,
    conflicting_item_count: String,
    incomplete_item_count: String,
    scan_issue_count: String,
    analyzed_node_count: String,
    analysis_duration_ms: String,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SemanticUnknownSummaryDtoV1 {
    unknown_item_count: String,
    reason_counts: Vec<SemanticUnknownReasonCountDtoV1>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SemanticUnknownReasonCountDtoV1 {
    reason: SemanticUnknownReasonDtoV1,
    count: String,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SemanticSubjectGroupDtoV1 {
    id: String,
    display_name: String,
    kind: SemanticSubjectKindDtoV1,
    item_ids: Vec<String>,
    item_count: String,
    size: SemanticSubjectSizeDtoV1,
    evidence_status: SemanticEvidenceStatusSummaryDtoV1,
    has_user_data: bool,
    has_unknown_items: bool,
}

/// Logical size values are associated and may overlap. They are never reclaimable-space claims.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SemanticSubjectSizeDtoV1 {
    associated_logical_bytes: String,
    shared_logical_bytes: String,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SemanticItemDtoV1 {
    id: String,
    subject_references: Vec<SemanticSubjectReferenceDtoV1>,
    logical_bytes: String,
    evidence_status: SemanticEvidenceStatusSummaryDtoV1,
    unknown_reasons: Vec<SemanticUnknownReasonDtoV1>,
    shared: bool,
    contains_user_data: bool,
    source_scopes: Vec<SemanticSourceScopeDtoV1>,
    display_path: RedactedPathDtoV1,
    evidence: EvidenceSummaryDtoV1,
    explanation: String,
    action_boundary: InformOnlyAccessModeV1,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SemanticSubjectReferenceDtoV1 {
    subject_id: String,
    relations: Vec<SemanticRelationDtoV1>,
    data_type: SemanticDataTypeDtoV1,
    consequences: Vec<SemanticConsequenceDtoV1>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SemanticEvidenceStatusSummaryDtoV1 {
    relation: SemanticEvidenceStatusDtoV1,
    data_type: SemanticEvidenceStatusDtoV1,
    consequence: SemanticEvidenceStatusDtoV1,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct EvidenceSummaryDtoV1 {
    status: SemanticEvidenceStatusDtoV1,
    reasons: Vec<SemanticUnknownReasonDtoV1>,
    source_kinds: Vec<SemanticSourceScopeDtoV1>,
    explanation: String,
    conflicting: bool,
    incomplete: bool,
}

/// A display path has already been redacted before it reaches any prospective frontend consumer.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RedactedPathDtoV1 {
    display_path: String,
    redaction_level: SemanticPathRedactionLevelDtoV1,
    root_kind: SemanticPathRootKindDtoV1,
    stable_scope_id: String,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum SemanticUnavailableReasonDtoV1 {
    AnalysisNotStarted,
    ScanCancelled,
    ScanPartial,
    ScanFailed,
    MissingNodeSet,
    UnsupportedScope,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum SemanticFailureCodeDtoV1 {
    CollectorRejected,
    InformOnlyInvariant,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum SemanticSubjectKindDtoV1 {
    Application,
    Workflow,
    Toolchain,
    System,
    User,
    Unknown,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum SemanticRelationDtoV1 {
    OwnedBy,
    AssociatedWith,
    SharedBy,
    GeneratedBy,
    SystemManaged,
    UserOwned,
    Unknown,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum SemanticDataTypeDtoV1 {
    Program,
    Cache,
    Configuration,
    UserData,
    ProjectData,
    Runtime,
    Dependency,
    Log,
    Temporary,
    DownloadedAsset,
    SharedComponent,
    SystemData,
    Unknown,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum SemanticConsequenceDtoV1 {
    Regenerable,
    RequiresRedownload,
    RequiresRebuild,
    RequiresReinstall,
    MaySignOut,
    MayLoseSettings,
    ContainsUserData,
    OfficialUninstallOnly,
    DoNotHandle,
    Unknown,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum SemanticEvidenceStatusDtoV1 {
    Strong,
    Moderate,
    Weak,
    Conflicting,
    Insufficient,
    IncompleteScan,
    UnsupportedVariant,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum SemanticUnknownReasonDtoV1 {
    NoEvidence,
    SharedPath,
    ConflictingEvidence,
    PermissionDenied,
    LinkNotFollowed,
    ChangedDuringScan,
    UnsupportedLayout,
    IdentityUncertain,
    IncompleteScan,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum SemanticSourceScopeDtoV1 {
    RuleEvidence,
    ProjectMarker,
    UserContext,
    FilesystemObservation,
    CallerProvidedContext,
    FixtureProvidedContext,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum SemanticPathRedactionLevelDtoV1 {
    #[serde(rename = "fully_redacted")]
    Full,
    #[serde(rename = "user_segment_redacted")]
    UserSegment,
    #[serde(rename = "scope_redacted")]
    Scope,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum SemanticPathRootKindDtoV1 {
    WindowsUserHome,
    WindowsDrive,
    Unc,
    LongPath,
    Unknown,
}

/// A structured mapper error kept internal to Rust tests and future debug-only callers.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct SemanticDtoMappingError {
    code: &'static str,
    message: &'static str,
}

impl SemanticDtoMappingError {
    const fn new(code: &'static str, message: &'static str) -> Self {
        Self { code, message }
    }

    pub(crate) const fn code(&self) -> &'static str {
        self.code
    }
}

impl fmt::Display for SemanticDtoMappingError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}: {}", self.code, self.message)
    }
}

/// The single interface for mapping an internal outcome into an experimental response.
pub(crate) struct ExperimentalSemanticDtoMapperV1;

impl ExperimentalSemanticDtoMapperV1 {
    pub(crate) fn map(
        outcome: &SemanticAnalysisOutcome,
        context: &SemanticDtoGenerationContextV1,
    ) -> Result<ExperimentalSemanticResponseV1, SemanticDtoMappingError> {
        let scan_id = validated_scan_id(outcome.scan_id())?.to_owned();
        let (ruleset_version, collector_schema_version, state_payload) = match outcome {
            SemanticAnalysisOutcome::Ready(ready) => {
                let payload = map_ready(ready, &scan_id)?;
                (
                    Some(validated_version(
                        &ready.ruleset_version,
                        "ruleset-version",
                    )?),
                    Some(validated_version(
                        &ready.collector_schema_version,
                        "collector-schema-version",
                    )?),
                    SemanticResponseStateDtoV1::Ready(Box::new(payload)),
                )
            }
            SemanticAnalysisOutcome::Unavailable(unavailable) => (
                None,
                None,
                SemanticResponseStateDtoV1::Unavailable(map_unavailable(unavailable)),
            ),
            SemanticAnalysisOutcome::Failed(failed) => (
                None,
                None,
                SemanticResponseStateDtoV1::Failed(map_failed(failed)),
            ),
        };

        Ok(ExperimentalSemanticResponseV1 {
            schema_version: SemanticSchemaVersionV1,
            feature_status: ExperimentalFeatureStatusV1::Experimental,
            access_mode: InformOnlyAccessModeV1::InformOnly,
            scan_id,
            generated_at: context.generated_at.as_str().to_owned(),
            ruleset_version,
            collector_schema_version,
            privacy_mode: SemanticPrivacyModeV1::Redacted,
            state_payload,
        })
    }
}

#[derive(Clone, Debug)]
struct MappedItem {
    dto: SemanticItemDtoV1,
    raw_subject_ids: Vec<String>,
    logical_bytes: u64,
    shared_by_subject: BTreeSet<String>,
    has_user_data: bool,
    is_unknown: bool,
    statuses: SemanticEvidenceStatusSummaryDtoV1,
}

fn map_ready(
    ready: &SemanticAnalysisReady,
    scan_id: &str,
) -> Result<SemanticReadyPayloadDtoV1, SemanticDtoMappingError> {
    validate_ready(ready)?;
    let subjects = public_subjects(&ready.subjects)?;
    let mut mapped_items = ready
        .assignments
        .iter()
        .map(|assessment| map_item(assessment, ready, scan_id, &subjects))
        .collect::<Result<Vec<_>, _>>()?;
    mapped_items.sort_by(|left, right| left.dto.id.cmp(&right.dto.id));

    let semantic_items = mapped_items
        .iter()
        .map(|item| item.dto.clone())
        .collect::<Vec<_>>();
    let subject_groups = map_subject_groups(&subjects, &mapped_items);
    let unknown_item_count = mapped_items.iter().filter(|item| item.is_unknown).count();
    let conflicting_item_count = mapped_items
        .iter()
        .filter(|item| has_status(&item.statuses, SemanticEvidenceStatusDtoV1::Conflicting))
        .count();
    let incomplete_item_count = mapped_items
        .iter()
        .filter(|item| has_status(&item.statuses, SemanticEvidenceStatusDtoV1::IncompleteScan))
        .count();
    let analysis_duration_ms = ready
        .performance
        .collector_duration
        .saturating_add(ready.performance.rule_evaluation_duration)
        .as_millis()
        .to_string();

    Ok(SemanticReadyPayloadDtoV1 {
        summary: SemanticAnalysisSummaryDtoV1 {
            subject_count: ready.subjects.len().to_string(),
            semantic_item_count: semantic_items.len().to_string(),
            unknown_item_count: unknown_item_count.to_string(),
            conflicting_item_count: conflicting_item_count.to_string(),
            incomplete_item_count: incomplete_item_count.to_string(),
            scan_issue_count: ready.scan_issue_summary.total_count.to_string(),
            analyzed_node_count: ready.performance.node_count.to_string(),
            analysis_duration_ms,
        },
        subject_groups,
        semantic_items,
        unknown_summary: SemanticUnknownSummaryDtoV1 {
            unknown_item_count: ready.unknown_summary.unknown_assessment_count.to_string(),
            reason_counts: ready
                .unknown_summary
                .reason_counts
                .iter()
                .map(|(reason, count)| SemanticUnknownReasonCountDtoV1 {
                    reason: map_unknown_reason(*reason),
                    count: count.to_string(),
                })
                .collect(),
        },
        scan_issue_count: ready.scan_issue_summary.total_count.to_string(),
    })
}

fn map_item(
    assessment: &SemanticAssessment,
    ready: &SemanticAnalysisReady,
    scan_id: &str,
    subjects: &BTreeMap<String, PublicSubject>,
) -> Result<MappedItem, SemanticDtoMappingError> {
    if assessment.action_boundary != ActionBoundary::InformOnly {
        return Err(SemanticDtoMappingError::new(
            "non-inform-only-assignment",
            "semantic assignments must remain inform_only",
        ));
    }
    let logical_bytes = *ready
        .node_logical_bytes
        .get(&assessment.node_id)
        .ok_or_else(|| {
            SemanticDtoMappingError::new(
                "missing-node-size",
                "every semantic assessment must retain a scan-local logical size",
            )
        })?;
    let mut raw_subject_ids = Vec::with_capacity(assessment.assignments.len());
    let mut shared_by_subject = BTreeSet::new();
    let mut has_user_data = false;
    let mut subject_references = assessment
        .assignments
        .iter()
        .map(|assignment| {
            let public_subject = subjects.get(&assignment.subject.id).ok_or_else(|| {
                SemanticDtoMappingError::new(
                    "assignment-subject-missing",
                    "every assignment subject must be declared by the ready outcome",
                )
            })?;
            raw_subject_ids.push(assignment.subject.id.clone());
            if assignment.relations.contains(&Relation::SharedBy) {
                shared_by_subject.insert(assignment.subject.id.clone());
            }
            has_user_data |= assignment.data_type == DataType::UserData
                || assignment
                    .consequences
                    .contains(&Consequence::ContainsUserData);
            Ok(SemanticSubjectReferenceDtoV1 {
                subject_id: public_subject.id.clone(),
                relations: assignment
                    .relations
                    .iter()
                    .copied()
                    .map(map_relation)
                    .collect(),
                data_type: map_data_type(assignment.data_type),
                consequences: assignment
                    .consequences
                    .iter()
                    .copied()
                    .map(map_consequence)
                    .collect(),
            })
        })
        .collect::<Result<Vec<_>, SemanticDtoMappingError>>()?;
    subject_references.sort_by(|left, right| left.subject_id.cmp(&right.subject_id));
    raw_subject_ids.sort();
    raw_subject_ids.dedup();

    let statuses = map_statuses(assessment);
    let unknown_reasons = assessment
        .unknown_reasons
        .iter()
        .copied()
        .map(map_unknown_reason)
        .collect::<Vec<_>>();
    let source_scopes = assessment
        .evidence
        .iter()
        .map(|evidence| map_evidence_source(evidence.source))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>();
    let representative_path = assessment
        .evidence
        .first()
        .map(|evidence| evidence.observed_path.as_path());
    let display_path = representative_path.map_or_else(
        || fully_redacted_path(scan_id),
        |path| redact_path(path, scan_id),
    );
    let evidence = EvidenceSummaryDtoV1 {
        status: aggregate_status(&statuses),
        reasons: unknown_reasons.clone(),
        source_kinds: source_scopes.clone(),
        explanation: explanatory_text(assessment),
        conflicting: has_status(&statuses, SemanticEvidenceStatusDtoV1::Conflicting)
            || assessment
                .unknown_reasons
                .contains(&UnknownReason::ConflictingEvidence),
        incomplete: has_status(&statuses, SemanticEvidenceStatusDtoV1::IncompleteScan)
            || assessment
                .unknown_reasons
                .contains(&UnknownReason::IncompleteScan),
    };

    Ok(MappedItem {
        dto: SemanticItemDtoV1 {
            id: opaque_id("item", &format!("{scan_id}:{}", assessment.node_id.0)),
            subject_references,
            logical_bytes: logical_bytes.to_string(),
            evidence_status: statuses.clone(),
            unknown_reasons,
            shared: !shared_by_subject.is_empty(),
            contains_user_data: has_user_data,
            source_scopes,
            display_path,
            evidence,
            explanation: explanatory_text(assessment),
            action_boundary: InformOnlyAccessModeV1::InformOnly,
        },
        raw_subject_ids,
        logical_bytes,
        shared_by_subject,
        has_user_data,
        is_unknown: assessment.is_unknown() || !assessment.unknown_reasons.is_empty(),
        statuses,
    })
}

fn map_subject_groups(
    subjects: &BTreeMap<String, PublicSubject>,
    items: &[MappedItem],
) -> Vec<SemanticSubjectGroupDtoV1> {
    subjects
        .iter()
        .map(|(raw_subject_id, subject)| {
            let matching_items = items
                .iter()
                .filter(|item| item.raw_subject_ids.iter().any(|id| id == raw_subject_id))
                .collect::<Vec<_>>();
            let associated_logical_bytes = matching_items.iter().fold(0_u128, |total, item| {
                total.saturating_add(u128::from(item.logical_bytes))
            });
            let shared_logical_bytes = matching_items.iter().fold(0_u128, |total, item| {
                if item.shared_by_subject.contains(raw_subject_id) {
                    total.saturating_add(u128::from(item.logical_bytes))
                } else {
                    total
                }
            });
            let statuses = matching_items
                .iter()
                .map(|item| item.statuses.clone())
                .collect::<Vec<_>>();
            SemanticSubjectGroupDtoV1 {
                id: subject.id.clone(),
                display_name: subject.display_name.clone(),
                kind: subject.kind,
                item_ids: matching_items
                    .iter()
                    .map(|item| item.dto.id.clone())
                    .collect(),
                item_count: matching_items.len().to_string(),
                size: SemanticSubjectSizeDtoV1 {
                    associated_logical_bytes: associated_logical_bytes.to_string(),
                    shared_logical_bytes: shared_logical_bytes.to_string(),
                },
                evidence_status: aggregate_status_summaries(&statuses),
                has_user_data: matching_items.iter().any(|item| item.has_user_data),
                has_unknown_items: matching_items.iter().any(|item| item.is_unknown),
            }
        })
        .collect()
}

#[derive(Clone, Debug)]
struct PublicSubject {
    id: String,
    display_name: String,
    kind: SemanticSubjectKindDtoV1,
}

fn public_subjects(
    subjects: &[Subject],
) -> Result<BTreeMap<String, PublicSubject>, SemanticDtoMappingError> {
    let mut mapped = BTreeMap::new();
    for subject in subjects {
        if subject.id.trim().is_empty() {
            return Err(SemanticDtoMappingError::new(
                "empty-subject-id",
                "semantic subjects require a stable identifier",
            ));
        }
        let public = PublicSubject {
            id: public_subject_id(subject),
            display_name: public_subject_display_name(subject),
            kind: map_subject_kind(subject.kind),
        };
        if mapped.insert(subject.id.clone(), public).is_some() {
            return Err(SemanticDtoMappingError::new(
                "duplicate-subject-id",
                "semantic subject identifiers must be unique",
            ));
        }
    }
    Ok(mapped)
}

fn validate_ready(ready: &SemanticAnalysisReady) -> Result<(), SemanticDtoMappingError> {
    let _ = validated_scan_id(&ready.scan_id)?;
    if ready.ruleset_version.trim().is_empty() || ready.collector_schema_version.trim().is_empty() {
        return Err(SemanticDtoMappingError::new(
            "missing-version",
            "ready outcomes require ruleset and collector schema versions",
        ));
    }
    let mut node_ids = BTreeSet::new();
    for assessment in &ready.assignments {
        if !node_ids.insert(assessment.node_id) {
            return Err(SemanticDtoMappingError::new(
                "duplicate-semantic-item",
                "semantic assessment node identities must be unique",
            ));
        }
        if assessment.action_boundary != ActionBoundary::InformOnly {
            return Err(SemanticDtoMappingError::new(
                "non-inform-only-assignment",
                "semantic assignments must remain inform_only",
            ));
        }
        if assessment.is_unknown() && assessment.unknown_reasons.is_empty() {
            return Err(SemanticDtoMappingError::new(
                "unknown-without-reason",
                "unknown semantic items must retain an explicit reason",
            ));
        }
        if !unknown_reasons_match_status(assessment) {
            return Err(SemanticDtoMappingError::new(
                "unknown-status-mismatch",
                "unknown reasons must retain a compatible evidence status",
            ));
        }
    }
    Ok(())
}

fn unknown_reasons_match_status(assessment: &SemanticAssessment) -> bool {
    let statuses = [
        assessment.confidence.relation,
        assessment.confidence.data_type,
        assessment.confidence.consequence,
    ];
    let has = |status| statuses.contains(&status);
    assessment
        .unknown_reasons
        .iter()
        .all(|reason| match reason {
            UnknownReason::ConflictingEvidence => has(EvidenceStatus::Conflicting),
            UnknownReason::IncompleteScan => has(EvidenceStatus::IncompleteScan),
            UnknownReason::UnsupportedLayout => has(EvidenceStatus::UnsupportedVariant),
            UnknownReason::NoEvidence
            | UnknownReason::SharedPath
            | UnknownReason::PermissionDenied
            | UnknownReason::LinkNotFollowed
            | UnknownReason::ChangedDuringScan
            | UnknownReason::IdentityUncertain => statuses.iter().any(|status| {
                matches!(
                    status,
                    EvidenceStatus::Weak
                        | EvidenceStatus::Insufficient
                        | EvidenceStatus::IncompleteScan
                        | EvidenceStatus::UnsupportedVariant
                        | EvidenceStatus::Conflicting
                )
            }),
        })
}

fn map_unavailable(unavailable: &SemanticAnalysisUnavailable) -> SemanticUnavailablePayloadDtoV1 {
    let (reason, message, can_retry_by_rescanning) = match unavailable.reason {
        SemanticUnavailableReason::NotStarted => (
            SemanticUnavailableReasonDtoV1::AnalysisNotStarted,
            "Semantic analysis has not completed for this scan.",
            true,
        ),
        SemanticUnavailableReason::ScanCancelled => (
            SemanticUnavailableReasonDtoV1::ScanCancelled,
            "The source scan was cancelled, so no semantic items are available.",
            true,
        ),
        SemanticUnavailableReason::ScanPartial => (
            SemanticUnavailableReasonDtoV1::ScanPartial,
            "The source scan was incomplete, so no semantic items are available.",
            true,
        ),
        SemanticUnavailableReason::ScanFailed => (
            SemanticUnavailableReasonDtoV1::ScanFailed,
            "The source scan failed, so no semantic items are available.",
            true,
        ),
        SemanticUnavailableReason::MissingNodeSet => (
            SemanticUnavailableReasonDtoV1::MissingNodeSet,
            "The completed scan did not retain a semantic node set.",
            true,
        ),
        SemanticUnavailableReason::MissingCompleteRoot => (
            SemanticUnavailableReasonDtoV1::UnsupportedScope,
            "The selected scan scope cannot be interpreted conservatively.",
            true,
        ),
    };
    SemanticUnavailablePayloadDtoV1 {
        reason,
        message: message.to_owned(),
        can_retry_by_rescanning,
        scan_issue_count: unavailable.scan_issue_summary.total_count.to_string(),
        semantic_items: Vec::new(),
    }
}

fn map_failed(failed: &SemanticAnalysisFailed) -> SemanticFailedPayloadDtoV1 {
    let (code, message, retryable) = match failed.kind {
        SemanticAnalysisFailureKind::CollectorRejected => (
            SemanticFailureCodeDtoV1::CollectorRejected,
            "Semantic analysis could not validate the completed scan structure.",
            true,
        ),
        SemanticAnalysisFailureKind::InformOnlyInvariant => (
            SemanticFailureCodeDtoV1::InformOnlyInvariant,
            "Semantic analysis was withheld because its read-only boundary could not be verified.",
            false,
        ),
    };
    SemanticFailedPayloadDtoV1 {
        code,
        message: message.to_owned(),
        retryable,
        diagnostic_id: None,
        scan_issue_count: failed.scan_issue_summary.total_count.to_string(),
    }
}

fn map_statuses(assessment: &SemanticAssessment) -> SemanticEvidenceStatusSummaryDtoV1 {
    SemanticEvidenceStatusSummaryDtoV1 {
        relation: map_evidence_status(assessment.confidence.relation),
        data_type: map_evidence_status(assessment.confidence.data_type),
        consequence: map_evidence_status(assessment.confidence.consequence),
    }
}

fn aggregate_status_summaries(
    summaries: &[SemanticEvidenceStatusSummaryDtoV1],
) -> SemanticEvidenceStatusSummaryDtoV1 {
    let statuses = summaries
        .iter()
        .flat_map(|summary| [summary.relation, summary.data_type, summary.consequence])
        .collect::<Vec<_>>();
    let aggregate = aggregate_status_values(&statuses);
    SemanticEvidenceStatusSummaryDtoV1 {
        relation: aggregate,
        data_type: aggregate,
        consequence: aggregate,
    }
}

fn aggregate_status(summary: &SemanticEvidenceStatusSummaryDtoV1) -> SemanticEvidenceStatusDtoV1 {
    aggregate_status_values(&[summary.relation, summary.data_type, summary.consequence])
}

fn aggregate_status_values(
    statuses: &[SemanticEvidenceStatusDtoV1],
) -> SemanticEvidenceStatusDtoV1 {
    let mut selected = SemanticEvidenceStatusDtoV1::Strong;
    for candidate in statuses {
        if evidence_status_rank(*candidate) > evidence_status_rank(selected) {
            selected = *candidate;
        }
    }
    selected
}

fn evidence_status_rank(status: SemanticEvidenceStatusDtoV1) -> u8 {
    match status {
        SemanticEvidenceStatusDtoV1::Strong => 0,
        SemanticEvidenceStatusDtoV1::Moderate => 1,
        SemanticEvidenceStatusDtoV1::Weak => 2,
        SemanticEvidenceStatusDtoV1::Insufficient => 3,
        SemanticEvidenceStatusDtoV1::UnsupportedVariant => 4,
        SemanticEvidenceStatusDtoV1::IncompleteScan => 5,
        SemanticEvidenceStatusDtoV1::Conflicting => 6,
    }
}

fn has_status(
    summary: &SemanticEvidenceStatusSummaryDtoV1,
    expected: SemanticEvidenceStatusDtoV1,
) -> bool {
    [summary.relation, summary.data_type, summary.consequence].contains(&expected)
}

fn explanatory_text(assessment: &SemanticAssessment) -> String {
    if assessment.is_unknown() || !assessment.unknown_reasons.is_empty() {
        "Evidence is incomplete or insufficient; this item remains informational only.".to_owned()
    } else {
        "Read-only semantic interpretation derived from scanned structure.".to_owned()
    }
}

fn redact_path(path: &Path, scan_id: &str) -> RedactedPathDtoV1 {
    let raw = path.to_string_lossy().replace('/', "\\");
    let is_long_path = raw.starts_with(r"\\?\");
    let normalized = raw.trim_start_matches(r"\\?\");
    let parts = normalized
        .split('\\')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>();
    let safe_tail = safe_tail(&parts);
    let suffix = safe_tail.map_or_else(String::new, |tail| format!("\\{tail}"));
    let stable_scope_id = opaque_id("scope", scan_id);

    if is_long_path {
        return RedactedPathDtoV1 {
            display_path: format!("<long-path>\\<private>{suffix}"),
            redaction_level: SemanticPathRedactionLevelDtoV1::Scope,
            root_kind: SemanticPathRootKindDtoV1::LongPath,
            stable_scope_id,
        };
    }
    if raw.starts_with(r"\\") {
        return RedactedPathDtoV1 {
            display_path: format!("\\\\<network>\\<share>\\<private>{suffix}"),
            redaction_level: SemanticPathRedactionLevelDtoV1::Scope,
            root_kind: SemanticPathRootKindDtoV1::Unc,
            stable_scope_id,
        };
    }
    if let Some(drive) = parts.first().filter(|part| part.ends_with(':')) {
        if parts
            .get(1)
            .is_some_and(|part| part.eq_ignore_ascii_case("users"))
            && parts.len() >= 3
        {
            return RedactedPathDtoV1 {
                display_path: format!("{drive}\\Users\\<user>\\<private>{suffix}"),
                redaction_level: SemanticPathRedactionLevelDtoV1::UserSegment,
                root_kind: SemanticPathRootKindDtoV1::WindowsUserHome,
                stable_scope_id,
            };
        }
        return RedactedPathDtoV1 {
            display_path: format!("{drive}\\<scope>{suffix}"),
            redaction_level: SemanticPathRedactionLevelDtoV1::Scope,
            root_kind: SemanticPathRootKindDtoV1::WindowsDrive,
            stable_scope_id,
        };
    }
    fully_redacted_path(scan_id)
}

fn fully_redacted_path(scan_id: &str) -> RedactedPathDtoV1 {
    RedactedPathDtoV1 {
        display_path: "<redacted>".to_owned(),
        redaction_level: SemanticPathRedactionLevelDtoV1::Full,
        root_kind: SemanticPathRootKindDtoV1::Unknown,
        stable_scope_id: opaque_id("scope", scan_id),
    }
}

fn safe_tail<'a>(parts: &'a [&'a str]) -> Option<&'a str> {
    const SAFE_COMPONENTS: &[&str] = &[
        "package.json",
        "pnpm-lock.yaml",
        "pnpm-workspace.yaml",
        "cargo.toml",
        "cargo.lock",
        "node_modules",
        "target",
        "dist",
        "build",
        ".next",
        "src",
    ];
    parts.last().copied().filter(|part| {
        SAFE_COMPONENTS
            .iter()
            .any(|safe| part.eq_ignore_ascii_case(safe))
    })
}

fn opaque_id(prefix: &str, source: &str) -> String {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in prefix.bytes().chain(*b":").chain(source.bytes()) {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{prefix}_{hash:016x}")
}

fn validated_scan_id(scan_id: &str) -> Result<&str, SemanticDtoMappingError> {
    if scan_id.is_empty() || scan_id.len() > 128 || !scan_id.bytes().all(is_scan_id_byte) {
        Err(SemanticDtoMappingError::new(
            "invalid-scan-id",
            "semantic outcomes require a bounded scan identifier",
        ))
    } else {
        Ok(scan_id)
    }
}

fn is_scan_id_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b':')
}

fn validated_version(value: &str, code: &'static str) -> Result<String, SemanticDtoMappingError> {
    if value.trim().is_empty() || value.len() > 128 {
        Err(SemanticDtoMappingError::new(
            code,
            "semantic version identifiers must be bounded and non-empty",
        ))
    } else {
        Ok(value.to_owned())
    }
}

fn is_rfc3339_utc(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.len() >= 20
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && bytes[10] == b'T'
        && bytes[13] == b':'
        && bytes[16] == b':'
        && bytes.last() == Some(&b'Z')
        && bytes[..19]
            .iter()
            .enumerate()
            .all(|(index, byte)| matches!(index, 4 | 7 | 10 | 13 | 16) || byte.is_ascii_digit())
        && bytes[19..bytes.len() - 1]
            .iter()
            .all(|byte| byte.is_ascii_digit() || *byte == b'.')
}

fn public_subject_id(subject: &Subject) -> String {
    match subject.id.as_str() {
        "toolchain.pnpm" | "toolchain.cargo" | "user.local" | "unknown" => subject.id.clone(),
        _ => opaque_id("subject", &subject.id),
    }
}

fn public_subject_display_name(subject: &Subject) -> String {
    match subject.id.as_str() {
        "toolchain.pnpm" => "pnpm".to_owned(),
        "toolchain.cargo" => "Cargo".to_owned(),
        "user.local" => "User-owned data".to_owned(),
        "unknown" => "Unknown".to_owned(),
        _ => match subject.kind {
            SubjectKind::Application => "Application".to_owned(),
            SubjectKind::Workflow => "Workflow".to_owned(),
            SubjectKind::Toolchain => "Toolchain".to_owned(),
            SubjectKind::System => "System-managed subject".to_owned(),
            SubjectKind::User => "User-owned data".to_owned(),
            SubjectKind::Unknown => "Unknown".to_owned(),
        },
    }
}

fn map_subject_kind(kind: SubjectKind) -> SemanticSubjectKindDtoV1 {
    match kind {
        SubjectKind::Application => SemanticSubjectKindDtoV1::Application,
        SubjectKind::Workflow => SemanticSubjectKindDtoV1::Workflow,
        SubjectKind::Toolchain => SemanticSubjectKindDtoV1::Toolchain,
        SubjectKind::System => SemanticSubjectKindDtoV1::System,
        SubjectKind::User => SemanticSubjectKindDtoV1::User,
        SubjectKind::Unknown => SemanticSubjectKindDtoV1::Unknown,
    }
}

fn map_relation(relation: Relation) -> SemanticRelationDtoV1 {
    match relation {
        Relation::OwnedBy => SemanticRelationDtoV1::OwnedBy,
        Relation::AssociatedWith => SemanticRelationDtoV1::AssociatedWith,
        Relation::SharedBy => SemanticRelationDtoV1::SharedBy,
        Relation::GeneratedBy => SemanticRelationDtoV1::GeneratedBy,
        Relation::SystemManaged => SemanticRelationDtoV1::SystemManaged,
        Relation::UserOwned => SemanticRelationDtoV1::UserOwned,
        Relation::Unknown => SemanticRelationDtoV1::Unknown,
    }
}

fn map_data_type(data_type: DataType) -> SemanticDataTypeDtoV1 {
    match data_type {
        DataType::Program => SemanticDataTypeDtoV1::Program,
        DataType::Cache => SemanticDataTypeDtoV1::Cache,
        DataType::Configuration => SemanticDataTypeDtoV1::Configuration,
        DataType::UserData => SemanticDataTypeDtoV1::UserData,
        DataType::ProjectData => SemanticDataTypeDtoV1::ProjectData,
        DataType::Runtime => SemanticDataTypeDtoV1::Runtime,
        DataType::Dependency => SemanticDataTypeDtoV1::Dependency,
        DataType::Log => SemanticDataTypeDtoV1::Log,
        DataType::Temporary => SemanticDataTypeDtoV1::Temporary,
        DataType::DownloadedAsset => SemanticDataTypeDtoV1::DownloadedAsset,
        DataType::SharedComponent => SemanticDataTypeDtoV1::SharedComponent,
        DataType::SystemData => SemanticDataTypeDtoV1::SystemData,
        DataType::Unknown => SemanticDataTypeDtoV1::Unknown,
    }
}

fn map_consequence(consequence: Consequence) -> SemanticConsequenceDtoV1 {
    match consequence {
        Consequence::Regenerable => SemanticConsequenceDtoV1::Regenerable,
        Consequence::RequiresRedownload => SemanticConsequenceDtoV1::RequiresRedownload,
        Consequence::RequiresRebuild => SemanticConsequenceDtoV1::RequiresRebuild,
        Consequence::RequiresReinstall => SemanticConsequenceDtoV1::RequiresReinstall,
        Consequence::MaySignOut => SemanticConsequenceDtoV1::MaySignOut,
        Consequence::MayLoseSettings => SemanticConsequenceDtoV1::MayLoseSettings,
        Consequence::ContainsUserData => SemanticConsequenceDtoV1::ContainsUserData,
        Consequence::OfficialUninstallOnly => SemanticConsequenceDtoV1::OfficialUninstallOnly,
        Consequence::DoNotHandle => SemanticConsequenceDtoV1::DoNotHandle,
        Consequence::Unknown => SemanticConsequenceDtoV1::Unknown,
    }
}

fn map_evidence_status(status: EvidenceStatus) -> SemanticEvidenceStatusDtoV1 {
    match status {
        EvidenceStatus::Strong => SemanticEvidenceStatusDtoV1::Strong,
        EvidenceStatus::Moderate => SemanticEvidenceStatusDtoV1::Moderate,
        EvidenceStatus::Weak => SemanticEvidenceStatusDtoV1::Weak,
        EvidenceStatus::Conflicting => SemanticEvidenceStatusDtoV1::Conflicting,
        EvidenceStatus::Insufficient => SemanticEvidenceStatusDtoV1::Insufficient,
        EvidenceStatus::IncompleteScan => SemanticEvidenceStatusDtoV1::IncompleteScan,
        EvidenceStatus::UnsupportedVariant => SemanticEvidenceStatusDtoV1::UnsupportedVariant,
    }
}

fn map_unknown_reason(reason: UnknownReason) -> SemanticUnknownReasonDtoV1 {
    match reason {
        UnknownReason::NoEvidence => SemanticUnknownReasonDtoV1::NoEvidence,
        UnknownReason::SharedPath => SemanticUnknownReasonDtoV1::SharedPath,
        UnknownReason::ConflictingEvidence => SemanticUnknownReasonDtoV1::ConflictingEvidence,
        UnknownReason::PermissionDenied => SemanticUnknownReasonDtoV1::PermissionDenied,
        UnknownReason::LinkNotFollowed => SemanticUnknownReasonDtoV1::LinkNotFollowed,
        UnknownReason::ChangedDuringScan => SemanticUnknownReasonDtoV1::ChangedDuringScan,
        UnknownReason::UnsupportedLayout => SemanticUnknownReasonDtoV1::UnsupportedLayout,
        UnknownReason::IdentityUncertain => SemanticUnknownReasonDtoV1::IdentityUncertain,
        UnknownReason::IncompleteScan => SemanticUnknownReasonDtoV1::IncompleteScan,
    }
}

fn map_evidence_source(source: EvidenceSource) -> SemanticSourceScopeDtoV1 {
    match source {
        EvidenceSource::BuiltInRule => SemanticSourceScopeDtoV1::RuleEvidence,
        EvidenceSource::ProjectMarker => SemanticSourceScopeDtoV1::ProjectMarker,
        EvidenceSource::UserContext => SemanticSourceScopeDtoV1::UserContext,
        EvidenceSource::FilesystemObservation => SemanticSourceScopeDtoV1::FilesystemObservation,
        EvidenceSource::CallerProvidedContext => SemanticSourceScopeDtoV1::CallerProvidedContext,
        EvidenceSource::FixtureProvidedContext => SemanticSourceScopeDtoV1::FixtureProvidedContext,
    }
}

/// Lightweight, product-validation-only App Map response. It deliberately omits every semantic
/// item and evidence record; callers must request one redacted subject page separately.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ExperimentalStorageExplanationSummaryV1 {
    schema_version: SemanticSchemaVersionV1,
    feature_status: ExperimentalFeatureStatusV1,
    access_mode: InformOnlyAccessModeV1,
    privacy_mode: SemanticPrivacyModeV1,
    scan_id: String,
    ruleset_version: Option<String>,
    collector_schema_version: Option<String>,
    #[serde(flatten)]
    state_payload: StorageExplanationSummaryStateV1,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(tag = "state", content = "payload", rename_all = "snake_case")]
enum StorageExplanationSummaryStateV1 {
    Ready(StorageExplanationReadySummaryV1),
    Unavailable(StorageExplanationUnavailableV1),
    Failed(StorageExplanationFailedV1),
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct StorageExplanationReadySummaryV1 {
    analysis_duration_ms: String,
    analyzed_node_count: String,
    total_subject_count: String,
    semantic_item_count: String,
    unknown_count: String,
    shared_count: String,
    conflict_count: String,
    incomplete_count: String,
    issue_count: String,
    subject_groups: Vec<StorageExplanationSubjectSummaryV1>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct StorageExplanationSubjectSummaryV1 {
    id: String,
    display_name: String,
    kind: SemanticSubjectKindDtoV1,
    associated_logical_bytes: String,
    item_count: String,
    unknown_count: String,
    shared_item_count: String,
    evidence_status: SemanticEvidenceStatusSummaryDtoV1,
    has_user_data: bool,
    has_conflict: bool,
    has_incomplete: bool,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct StorageExplanationUnavailableV1 {
    reason: SemanticUnavailableReasonDtoV1,
    message: String,
    can_retry_by_rescanning: bool,
    issue_count: String,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct StorageExplanationFailedV1 {
    code: SemanticFailureCodeDtoV1,
    message: String,
    retryable: bool,
    issue_count: String,
}

/// One bounded, redacted detail page for a subject from the exact same scan as its summary.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ExperimentalStorageExplanationDetailsV1 {
    schema_version: SemanticSchemaVersionV1,
    feature_status: ExperimentalFeatureStatusV1,
    access_mode: InformOnlyAccessModeV1,
    privacy_mode: SemanticPrivacyModeV1,
    scan_id: String,
    ruleset_version: Option<String>,
    collector_schema_version: Option<String>,
    #[serde(flatten)]
    state_payload: StorageExplanationDetailsStateV1,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(tag = "state", content = "payload", rename_all = "snake_case")]
enum StorageExplanationDetailsStateV1 {
    Ready(StorageExplanationReadyDetailsV1),
    Unavailable(StorageExplanationUnavailableV1),
    Failed(StorageExplanationFailedV1),
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct StorageExplanationReadyDetailsV1 {
    subject: StorageExplanationSubjectSummaryV1,
    items: Vec<SemanticItemDtoV1>,
    total_count: String,
    offset: String,
    limit: String,
    has_more: bool,
}

pub(crate) fn map_storage_explanation_summary_v1(
    outcome: &SemanticAnalysisOutcome,
) -> Result<ExperimentalStorageExplanationSummaryV1, SemanticDtoMappingError> {
    let scan_id = validated_scan_id(outcome.scan_id())?.to_owned();
    let (ruleset_version, collector_schema_version, state_payload) = match outcome {
        SemanticAnalysisOutcome::Ready(ready) => {
            let payload = map_ready(ready, &scan_id)?;
            let subject_groups = payload
                .subject_groups
                .iter()
                .map(|group| storage_subject_summary(group, &payload.semantic_items))
                .collect();
            let shared_count = payload
                .semantic_items
                .iter()
                .filter(|item| item.shared)
                .count();
            (
                Some(validated_version(
                    &ready.ruleset_version,
                    "ruleset-version",
                )?),
                Some(validated_version(
                    &ready.collector_schema_version,
                    "collector-schema-version",
                )?),
                StorageExplanationSummaryStateV1::Ready(StorageExplanationReadySummaryV1 {
                    analysis_duration_ms: payload.summary.analysis_duration_ms,
                    analyzed_node_count: payload.summary.analyzed_node_count,
                    total_subject_count: payload.summary.subject_count,
                    semantic_item_count: payload.summary.semantic_item_count,
                    unknown_count: payload.summary.unknown_item_count,
                    shared_count: shared_count.to_string(),
                    conflict_count: payload.summary.conflicting_item_count,
                    incomplete_count: payload.summary.incomplete_item_count,
                    issue_count: payload.summary.scan_issue_count,
                    subject_groups,
                }),
            )
        }
        SemanticAnalysisOutcome::Unavailable(unavailable) => (
            None,
            None,
            StorageExplanationSummaryStateV1::Unavailable(storage_unavailable(unavailable)),
        ),
        SemanticAnalysisOutcome::Failed(failed) => (
            None,
            None,
            StorageExplanationSummaryStateV1::Failed(storage_failed(failed)),
        ),
    };
    Ok(ExperimentalStorageExplanationSummaryV1 {
        schema_version: SemanticSchemaVersionV1,
        feature_status: ExperimentalFeatureStatusV1::Experimental,
        access_mode: InformOnlyAccessModeV1::InformOnly,
        privacy_mode: SemanticPrivacyModeV1::Redacted,
        scan_id,
        ruleset_version,
        collector_schema_version,
        state_payload,
    })
}

pub(crate) fn map_storage_explanation_details_v1(
    outcome: &SemanticAnalysisOutcome,
    subject_id: &str,
    offset: usize,
    limit: usize,
) -> Result<ExperimentalStorageExplanationDetailsV1, SemanticDtoMappingError> {
    let scan_id = validated_scan_id(outcome.scan_id())?.to_owned();
    let (ruleset_version, collector_schema_version, state_payload) = match outcome {
        SemanticAnalysisOutcome::Ready(ready) => {
            let payload = map_ready(ready, &scan_id)?;
            let group = payload
                .subject_groups
                .iter()
                .find(|group| group.id == subject_id)
                .ok_or_else(|| {
                    SemanticDtoMappingError::new("subject-not-found", "subject is absent")
                })?;
            let subject = storage_subject_summary(group, &payload.semantic_items);
            let matching = payload
                .semantic_items
                .iter()
                .filter(|item| group.item_ids.contains(&item.id))
                .cloned()
                .collect::<Vec<_>>();
            let total_count = matching.len();
            let start = offset.min(total_count);
            let end = start.saturating_add(limit).min(total_count);
            (
                Some(validated_version(
                    &ready.ruleset_version,
                    "ruleset-version",
                )?),
                Some(validated_version(
                    &ready.collector_schema_version,
                    "collector-schema-version",
                )?),
                StorageExplanationDetailsStateV1::Ready(StorageExplanationReadyDetailsV1 {
                    subject,
                    items: matching[start..end].to_vec(),
                    total_count: total_count.to_string(),
                    offset: start.to_string(),
                    limit: limit.to_string(),
                    has_more: end < total_count,
                }),
            )
        }
        SemanticAnalysisOutcome::Unavailable(unavailable) => (
            None,
            None,
            StorageExplanationDetailsStateV1::Unavailable(storage_unavailable(unavailable)),
        ),
        SemanticAnalysisOutcome::Failed(failed) => (
            None,
            None,
            StorageExplanationDetailsStateV1::Failed(storage_failed(failed)),
        ),
    };
    Ok(ExperimentalStorageExplanationDetailsV1 {
        schema_version: SemanticSchemaVersionV1,
        feature_status: ExperimentalFeatureStatusV1::Experimental,
        access_mode: InformOnlyAccessModeV1::InformOnly,
        privacy_mode: SemanticPrivacyModeV1::Redacted,
        scan_id,
        ruleset_version,
        collector_schema_version,
        state_payload,
    })
}

fn storage_subject_summary(
    group: &SemanticSubjectGroupDtoV1,
    items: &[SemanticItemDtoV1],
) -> StorageExplanationSubjectSummaryV1 {
    let subject_items = items
        .iter()
        .filter(|item| group.item_ids.contains(&item.id))
        .collect::<Vec<_>>();
    StorageExplanationSubjectSummaryV1 {
        id: group.id.clone(),
        display_name: group.display_name.clone(),
        kind: group.kind,
        associated_logical_bytes: group.size.associated_logical_bytes.clone(),
        item_count: group.item_count.clone(),
        unknown_count: subject_items
            .iter()
            .filter(|item| !item.unknown_reasons.is_empty())
            .count()
            .to_string(),
        shared_item_count: subject_items
            .iter()
            .filter(|item| item.shared)
            .count()
            .to_string(),
        evidence_status: group.evidence_status.clone(),
        has_user_data: group.has_user_data,
        has_conflict: subject_items.iter().any(|item| item.evidence.conflicting),
        has_incomplete: subject_items.iter().any(|item| item.evidence.incomplete),
    }
}

fn storage_unavailable(
    unavailable: &SemanticAnalysisUnavailable,
) -> StorageExplanationUnavailableV1 {
    let payload = map_unavailable(unavailable);
    StorageExplanationUnavailableV1 {
        reason: payload.reason,
        message: payload.message,
        can_retry_by_rescanning: payload.can_retry_by_rescanning,
        issue_count: payload.scan_issue_count,
    }
}

fn storage_failed(failed: &SemanticAnalysisFailed) -> StorageExplanationFailedV1 {
    let payload = map_failed(failed);
    StorageExplanationFailedV1 {
        code: payload.code,
        message: payload.message,
        retryable: payload.retryable,
        issue_count: payload.scan_issue_count,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::path::PathBuf;
    use std::time::Duration;

    use fs_model::{FileSystemNode, NodeId, NodeType, ScanState};
    use ownership_engine::{
        EvidenceStrength, SemanticAssignment, SemanticConfidence, SemanticEvidence,
        SemanticEvidenceKind,
    };
    use serde_json::Value;

    use super::{
        map_storage_explanation_details_v1, map_storage_explanation_summary_v1, Consequence,
        DataType, EvidenceSource, EvidenceStatus, ExperimentalSemanticDtoMapperV1,
        GeneratedAtRfc3339V1, Relation, SemanticAnalysisFailed, SemanticAnalysisFailureKind,
        SemanticAnalysisOutcome, SemanticAnalysisReady, SemanticAnalysisUnavailable,
        SemanticDtoGenerationContextV1, SemanticUnavailableReason, Subject, UnknownReason,
    };
    use crate::semantic_sidecar::{
        analyze_completed_scan, ScanIssueSummary, SemanticAnalysisInput,
        SemanticAnalysisPerformance, SemanticUnknownSummary,
    };

    const GENERATED_AT: &str = "2026-07-29T03:34:31Z";

    #[derive(Clone)]
    struct FixtureCase {
        name: &'static str,
        outcome: SemanticAnalysisOutcome,
    }

    fn context() -> SemanticDtoGenerationContextV1 {
        SemanticDtoGenerationContextV1::new(
            GeneratedAtRfc3339V1::parse(GENERATED_AT).expect("fixed RFC 3339 timestamp"),
        )
    }

    fn assignment(
        subject: Subject,
        relations: Vec<Relation>,
        data_type: DataType,
        consequences: Vec<Consequence>,
    ) -> SemanticAssignment {
        SemanticAssignment {
            subject,
            relations,
            data_type,
            consequences,
            evidence_ids: vec!["internal-evidence-should-not-serialize".to_owned()],
        }
    }

    fn assessment(
        node_id: u64,
        assignments: Vec<SemanticAssignment>,
        status: EvidenceStatus,
        unknown_reasons: Vec<UnknownReason>,
        path: impl Into<PathBuf>,
        source: EvidenceSource,
    ) -> ownership_engine::SemanticAssessment {
        ownership_engine::SemanticAssessment {
            node_id: NodeId(node_id),
            assignments,
            evidence: vec![SemanticEvidence {
                id: "internal-evidence-should-not-serialize".to_owned(),
                kind: SemanticEvidenceKind::ProjectManifest,
                source,
                rule_id: Some("internal::unstable_rule".to_owned()),
                observed_path: path.into(),
                strength: EvidenceStrength::Moderate,
                explanation: "Internal explanation with ExampleUser and DemoProject.".to_owned(),
                ruleset_version: "internal-ruleset".to_owned(),
                conflicts_with: Vec::new(),
                requires_complete_scan: true,
            }],
            confidence: SemanticConfidence::uniform(status),
            unknown_reasons,
            action_boundary: ownership_engine::ActionBoundary::InformOnly,
        }
    }

    fn ready(
        scan_id: &str,
        subjects: Vec<Subject>,
        entries: Vec<(ownership_engine::SemanticAssessment, u64)>,
    ) -> SemanticAnalysisOutcome {
        let mut reason_counts = BTreeMap::new();
        for (semantic_assessment, _) in &entries {
            for reason in &semantic_assessment.unknown_reasons {
                *reason_counts.entry(*reason).or_insert(0) += 1;
            }
        }
        let unknown_assessment_count = entries
            .iter()
            .filter(|(semantic_assessment, _)| {
                semantic_assessment.is_unknown() || !semantic_assessment.unknown_reasons.is_empty()
            })
            .count();
        let node_logical_bytes = entries
            .iter()
            .map(|(semantic_assessment, logical_bytes)| {
                (semantic_assessment.node_id, *logical_bytes)
            })
            .collect();
        SemanticAnalysisOutcome::Ready(SemanticAnalysisReady {
            scan_id: scan_id.to_owned(),
            ruleset_version: "dev-workflows-v1".to_owned(),
            collector_schema_version: "scan-tree-context-v1".to_owned(),
            subjects,
            observations: Vec::new(),
            assignments: entries
                .iter()
                .map(|(semantic_assessment, _)| semantic_assessment.clone())
                .collect(),
            node_logical_bytes,
            unknown_summary: SemanticUnknownSummary {
                unknown_assessment_count,
                reason_counts,
            },
            scan_issue_summary: ScanIssueSummary { total_count: 2 },
            performance: SemanticAnalysisPerformance {
                node_count: entries.len(),
                temporary_node_clone_struct_bytes_lower_bound: 0,
                collector_duration: Duration::from_millis(7),
                rule_evaluation_duration: Duration::from_millis(3),
            },
        })
    }

    fn pnpm_subject() -> Subject {
        Subject::pnpm_toolchain()
    }

    fn cargo_subject() -> Subject {
        Subject::cargo_toolchain()
    }

    fn pnpm_entry(node_id: u64, path: &str) -> (ownership_engine::SemanticAssessment, u64) {
        (
            assessment(
                node_id,
                vec![assignment(
                    pnpm_subject(),
                    vec![Relation::AssociatedWith],
                    DataType::Dependency,
                    vec![Consequence::RequiresRedownload],
                )],
                EvidenceStatus::Moderate,
                Vec::new(),
                path,
                EvidenceSource::ProjectMarker,
            ),
            262_144,
        )
    }

    fn fixture_cases() -> Vec<FixtureCase> {
        let pnpm_path = r"C:\Users\ExampleUser\DemoProject\node_modules";
        let cargo_path = r"D:\Workspace\SampleProject\target";
        let pnpm = pnpm_entry(1, pnpm_path);
        let cargo = (
            assessment(
                2,
                vec![assignment(
                    cargo_subject(),
                    vec![Relation::GeneratedBy],
                    DataType::Temporary,
                    vec![Consequence::RequiresRebuild],
                )],
                EvidenceStatus::Moderate,
                Vec::new(),
                cargo_path,
                EvidenceSource::ProjectMarker,
            ),
            524_288,
        );
        let shared = (
            assessment(
                3,
                vec![
                    assignment(
                        pnpm_subject(),
                        vec![Relation::SharedBy],
                        DataType::SharedComponent,
                        vec![Consequence::RequiresRedownload],
                    ),
                    assignment(
                        cargo_subject(),
                        vec![Relation::SharedBy],
                        DataType::SharedComponent,
                        vec![Consequence::RequiresRebuild],
                    ),
                ],
                EvidenceStatus::Weak,
                vec![UnknownReason::SharedPath],
                r"\\server\engineering\shared\target",
                EvidenceSource::CallerProvidedContext,
            ),
            1_024,
        );
        let user_data = (
            assessment(
                4,
                vec![assignment(
                    Subject::user(),
                    vec![Relation::UserOwned],
                    DataType::UserData,
                    vec![Consequence::ContainsUserData],
                )],
                EvidenceStatus::Moderate,
                Vec::new(),
                r"C:\Users\示例用户\示例项目\settings.json",
                EvidenceSource::UserContext,
            ),
            512,
        );
        let unknown = (
            assessment(
                5,
                vec![assignment(
                    Subject::unknown(),
                    vec![Relation::Unknown],
                    DataType::Unknown,
                    vec![Consequence::Unknown],
                )],
                EvidenceStatus::Insufficient,
                vec![UnknownReason::NoEvidence],
                r"C:\Users\ExampleUser\DemoProject\ordinary.bin",
                EvidenceSource::FilesystemObservation,
            ),
            7,
        );
        let conflicting = (
            assessment(
                6,
                vec![assignment(
                    pnpm_subject(),
                    vec![Relation::AssociatedWith],
                    DataType::Dependency,
                    vec![Consequence::Unknown],
                )],
                EvidenceStatus::Conflicting,
                vec![UnknownReason::ConflictingEvidence],
                r"C:\Users\ExampleUser\DemoProject\conflict\target",
                EvidenceSource::BuiltInRule,
            ),
            9,
        );
        let incomplete = (
            assessment(
                7,
                vec![assignment(
                    cargo_subject(),
                    vec![Relation::AssociatedWith],
                    DataType::Temporary,
                    vec![Consequence::Unknown],
                )],
                EvidenceStatus::IncompleteScan,
                vec![UnknownReason::IncompleteScan],
                r"\\?\C:\Users\ExampleUser\DemoProject\target",
                EvidenceSource::FilesystemObservation,
            ),
            10,
        );
        let oversized = (
            assessment(
                8,
                vec![assignment(
                    pnpm_subject(),
                    vec![Relation::AssociatedWith],
                    DataType::Dependency,
                    Vec::new(),
                )],
                EvidenceStatus::Strong,
                Vec::new(),
                pnpm_path,
                EvidenceSource::ProjectMarker,
            ),
            u64::MAX,
        );
        let multi_subject = (
            assessment(
                9,
                vec![
                    assignment(
                        pnpm_subject(),
                        vec![Relation::AssociatedWith],
                        DataType::Dependency,
                        Vec::new(),
                    ),
                    assignment(
                        cargo_subject(),
                        vec![Relation::AssociatedWith],
                        DataType::Dependency,
                        Vec::new(),
                    ),
                ],
                EvidenceStatus::Weak,
                vec![UnknownReason::SharedPath],
                r"D:\Company\ClientProject\workspace\node_modules",
                EvidenceSource::FixtureProvidedContext,
            ),
            2_048,
        );

        vec![
            FixtureCase {
                name: "ready-pnpm",
                outcome: ready("scan-ready-pnpm", vec![pnpm_subject()], vec![pnpm.clone()]),
            },
            FixtureCase {
                name: "ready-cargo",
                outcome: ready(
                    "scan-ready-cargo",
                    vec![cargo_subject()],
                    vec![cargo.clone()],
                ),
            },
            FixtureCase {
                name: "ready-mixed",
                outcome: ready(
                    "scan-ready-mixed",
                    vec![pnpm_subject(), cargo_subject()],
                    vec![pnpm.clone(), cargo.clone()],
                ),
            },
            FixtureCase {
                name: "ready-shared",
                outcome: ready(
                    "scan-ready-shared",
                    vec![pnpm_subject(), cargo_subject()],
                    vec![shared],
                ),
            },
            FixtureCase {
                name: "ready-user-data",
                outcome: ready(
                    "scan-ready-user-data",
                    vec![Subject::user()],
                    vec![user_data],
                ),
            },
            FixtureCase {
                name: "ready-unknown",
                outcome: ready(
                    "scan-ready-unknown",
                    vec![Subject::unknown()],
                    vec![unknown],
                ),
            },
            FixtureCase {
                name: "ready-conflicting",
                outcome: ready(
                    "scan-ready-conflicting",
                    vec![pnpm_subject()],
                    vec![conflicting],
                ),
            },
            FixtureCase {
                name: "ready-incomplete",
                outcome: ready(
                    "scan-ready-incomplete",
                    vec![cargo_subject()],
                    vec![incomplete],
                ),
            },
            FixtureCase {
                name: "unavailable-cancelled",
                outcome: SemanticAnalysisOutcome::Unavailable(SemanticAnalysisUnavailable {
                    scan_id: "scan-unavailable-cancelled".to_owned(),
                    reason: SemanticUnavailableReason::ScanCancelled,
                    scan_issue_summary: ScanIssueSummary { total_count: 3 },
                }),
            },
            FixtureCase {
                name: "unavailable-partial",
                outcome: SemanticAnalysisOutcome::Unavailable(SemanticAnalysisUnavailable {
                    scan_id: "scan-unavailable-partial".to_owned(),
                    reason: SemanticUnavailableReason::ScanPartial,
                    scan_issue_summary: ScanIssueSummary { total_count: 4 },
                }),
            },
            FixtureCase {
                name: "unavailable-unsupported-scope",
                outcome: SemanticAnalysisOutcome::Unavailable(SemanticAnalysisUnavailable {
                    scan_id: "scan-unavailable-scope".to_owned(),
                    reason: SemanticUnavailableReason::MissingCompleteRoot,
                    scan_issue_summary: ScanIssueSummary { total_count: 0 },
                }),
            },
            FixtureCase {
                name: "failed-collector",
                outcome: SemanticAnalysisOutcome::Failed(SemanticAnalysisFailed {
                    scan_id: "scan-failed-collector".to_owned(),
                    kind: SemanticAnalysisFailureKind::CollectorRejected,
                    scan_issue_summary: ScanIssueSummary { total_count: 5 },
                    collector_duration: Duration::from_millis(11),
                }),
            },
            FixtureCase {
                name: "ready-path-redaction",
                outcome: ready(
                    "scan-path-redaction",
                    vec![pnpm_subject()],
                    vec![pnpm.clone()],
                ),
            },
            FixtureCase {
                name: "ready-oversized-bytes",
                outcome: ready(
                    "scan-ready-oversized",
                    vec![pnpm_subject()],
                    vec![oversized],
                ),
            },
            FixtureCase {
                name: "ready-empty",
                outcome: ready("scan-ready-empty", Vec::new(), Vec::new()),
            },
            FixtureCase {
                name: "ready-multi-subject",
                outcome: ready(
                    "scan-ready-multi-subject",
                    vec![pnpm_subject(), cargo_subject()],
                    vec![multi_subject],
                ),
            },
        ]
    }

    fn expected_fixture(name: &str) -> &'static str {
        match name {
            "ready-pnpm" => include_str!("../../../../fixtures/ipc/semantic/v1/ready-pnpm.json"),
            "ready-cargo" => include_str!("../../../../fixtures/ipc/semantic/v1/ready-cargo.json"),
            "ready-mixed" => include_str!("../../../../fixtures/ipc/semantic/v1/ready-mixed.json"),
            "ready-shared" => {
                include_str!("../../../../fixtures/ipc/semantic/v1/ready-shared.json")
            }
            "ready-user-data" => {
                include_str!("../../../../fixtures/ipc/semantic/v1/ready-user-data.json")
            }
            "ready-unknown" => {
                include_str!("../../../../fixtures/ipc/semantic/v1/ready-unknown.json")
            }
            "ready-conflicting" => {
                include_str!("../../../../fixtures/ipc/semantic/v1/ready-conflicting.json")
            }
            "ready-incomplete" => {
                include_str!("../../../../fixtures/ipc/semantic/v1/ready-incomplete.json")
            }
            "unavailable-cancelled" => {
                include_str!("../../../../fixtures/ipc/semantic/v1/unavailable-cancelled.json")
            }
            "unavailable-partial" => {
                include_str!("../../../../fixtures/ipc/semantic/v1/unavailable-partial.json")
            }
            "unavailable-unsupported-scope" => include_str!(
                "../../../../fixtures/ipc/semantic/v1/unavailable-unsupported-scope.json"
            ),
            "failed-collector" => {
                include_str!("../../../../fixtures/ipc/semantic/v1/failed-collector.json")
            }
            "ready-path-redaction" => {
                include_str!("../../../../fixtures/ipc/semantic/v1/ready-path-redaction.json")
            }
            "ready-oversized-bytes" => {
                include_str!("../../../../fixtures/ipc/semantic/v1/ready-oversized-bytes.json")
            }
            "ready-empty" => include_str!("../../../../fixtures/ipc/semantic/v1/ready-empty.json"),
            "ready-multi-subject" => {
                include_str!("../../../../fixtures/ipc/semantic/v1/ready-multi-subject.json")
            }
            _ => panic!("unexpected semantic fixture name: {name}"),
        }
    }

    fn serialize_case(case: &FixtureCase) -> String {
        let dto = ExperimentalSemanticDtoMapperV1::map(&case.outcome, &context())
            .expect("fixture outcome maps into experimental DTO");
        serde_json::to_string_pretty(&dto).expect("DTO serializes")
    }

    #[test]
    fn versioned_json_fixtures_match_real_mapper_output() {
        for case in fixture_cases() {
            let actual: Value = serde_json::from_str(&serialize_case(&case))
                .expect("mapper output remains valid JSON");
            let expected: Value = serde_json::from_str(expected_fixture(case.name))
                .expect("checked-in semantic fixture remains valid JSON");
            assert_eq!(
                actual, expected,
                "fixture {} changed; review this V1 protocol change explicitly",
                case.name
            );
        }
    }

    #[test]
    fn fixture_responses_round_trip_and_ignore_future_fields() {
        for case in fixture_cases() {
            let encoded = serialize_case(&case);
            let mut value: Value = serde_json::from_str(&encoded).expect("valid JSON");
            value
                .as_object_mut()
                .expect("envelope object")
                .insert("futureExtension".to_owned(), Value::Bool(true));
            let decoded: super::ExperimentalSemanticResponseV1 =
                serde_json::from_value(value).expect("unknown future fields are ignored");
            let reencoded = serde_json::to_string(&decoded).expect("round-trip serializes");
            assert!(reencoded.contains("\"schemaVersion\":1"));
        }
    }

    #[test]
    fn defaults_are_experimental_inform_only_and_free_of_operation_fields() {
        for case in fixture_cases() {
            let value: Value = serde_json::from_str(&serialize_case(&case)).expect("valid JSON");
            assert_eq!(value["schemaVersion"], 1);
            assert_eq!(value["featureStatus"], "experimental");
            assert_eq!(value["accessMode"], "inform_only");
            assert_eq!(value["privacyMode"], "redacted");
            assert_no_operation_keys(&value);
        }
    }

    #[test]
    fn unavailable_never_serializes_assignments_and_failures_hide_internal_diagnostics() {
        for case in fixture_cases() {
            let encoded = serialize_case(&case);
            if case.name.starts_with("unavailable-") {
                assert!(encoded.contains("\"semanticItems\": []"));
                assert!(!encoded.contains("subjectReferences"));
            }
            if case.name.starts_with("failed-") {
                assert!(!encoded.contains("ExampleUser"));
                assert!(!encoded.contains("backtrace"));
                assert!(!encoded.contains("internal::"));
            }
        }
    }

    #[test]
    fn paths_and_internal_rule_details_are_redacted_before_serialization() {
        for case in fixture_cases() {
            let encoded = serialize_case(&case);
            for forbidden in [
                "ExampleUser",
                "DemoProject",
                "SampleProject",
                "示例项目",
                "示例用户",
                "internal::unstable_rule",
                "internal-evidence-should-not-serialize",
                "Internal explanation",
            ] {
                assert!(
                    !encoded.contains(forbidden),
                    "fixture {} leaked {forbidden}",
                    case.name
                );
            }
        }
        for path in [
            PathBuf::from(r"C:\Users\ExampleUser\DemoProject\target"),
            PathBuf::from(r"c:\users\EXAMPLEUSER\DemoProject\target"),
            PathBuf::from(r"C:\Users\示例用户\示例项目\Cargo.toml"),
            PathBuf::from(r"\\server\share\DemoProject\target"),
            PathBuf::from(r"\\?\C:\Users\ExampleUser\DemoProject\target"),
            PathBuf::from(r"E:\Workspace\DemoProject\target"),
        ] {
            let redacted = super::redact_path(&path, "scan-path-privacy");
            let encoded = serde_json::to_string(&redacted).expect("redacted path serializes");
            assert!(!encoded.contains("ExampleUser"));
            assert!(!encoded.contains("DemoProject"));
            assert!(!encoded.contains("示例项目"));
            assert!(!encoded.contains("示例用户"));
        }
    }

    #[test]
    fn mapper_fails_closed_for_missing_subject_references() {
        let invalid = ready(
            "scan-invalid-subject",
            Vec::new(),
            vec![pnpm_entry(1, r"C:\Users\ExampleUser\DemoProject\target")],
        );
        let error = ExperimentalSemanticDtoMapperV1::map(&invalid, &context())
            .expect_err("undeclared assignment subjects must not cross the DTO seam");
        assert_eq!(error.code(), "assignment-subject-missing");
    }

    #[test]
    fn maps_an_actual_completed_sidecar_outcome_without_exposing_its_path() {
        let root = PathBuf::from(r"C:\Users\ExampleUser\DemoProject");
        let nodes = vec![
            FileSystemNode {
                id: NodeId(1),
                parent_id: None,
                path: root.clone(),
                name: "DemoProject".into(),
                node_type: NodeType::Directory,
                logical_size: 0,
                allocated_size: Some(0),
                storage_flags: None,
                file_count: 1,
                directory_count: 1,
                modified_at: None,
                created_at: None,
                file_id: None,
                hard_link_count: None,
                reparse_tag: None,
                extension: None,
                category: None,
                scan_state: ScanState::Complete,
            },
            FileSystemNode {
                id: NodeId(2),
                parent_id: Some(NodeId(1)),
                path: root.join("node_modules"),
                name: "node_modules".into(),
                node_type: NodeType::Directory,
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
                scan_state: ScanState::Complete,
            },
        ];
        let outcome = analyze_completed_scan(SemanticAnalysisInput {
            scan_id: "scan-real-sidecar-output".to_owned(),
            nodes,
            scan_issue_count: 0,
        });
        let dto = ExperimentalSemanticDtoMapperV1::map(&outcome, &context())
            .expect("real completed sidecar output maps through the DTO seam");
        let encoded = serde_json::to_string(&dto).expect("DTO serializes");
        assert!(encoded.contains("\"state\":\"ready\""));
        assert!(encoded.contains("\"logicalBytes\":\"4096\""));
        assert!(!encoded.contains("ExampleUser"));
        assert!(!encoded.contains("DemoProject"));
    }

    #[test]
    fn storage_explanation_splits_redacted_summary_from_bounded_subject_details() {
        let outcome = fixture_cases().into_iter().next().expect("fixture").outcome;
        let summary = map_storage_explanation_summary_v1(&outcome).expect("summary maps");
        let summary_json = serde_json::to_value(&summary).expect("summary serializes");
        assert_eq!(summary_json["schemaVersion"], 1);
        assert_eq!(summary_json["featureStatus"], "experimental");
        assert_eq!(summary_json["accessMode"], "inform_only");
        assert_eq!(summary_json["privacyMode"], "redacted");
        assert!(summary_json.pointer("/payload/semanticItems").is_none());
        assert_no_operation_keys(&summary_json);

        let subject_id = summary_json["payload"]["subjectGroups"][0]["id"]
            .as_str()
            .expect("summary exposes an opaque subject ID");
        let details = map_storage_explanation_details_v1(&outcome, subject_id, 0, 1)
            .expect("bounded details map");
        let details_json = serde_json::to_value(&details).expect("details serialize");
        assert_eq!(details_json["schemaVersion"], 1);
        assert_eq!(details_json["featureStatus"], "experimental");
        assert_eq!(details_json["accessMode"], "inform_only");
        assert_eq!(details_json["privacyMode"], "redacted");
        assert!(details_json["rulesetVersion"].is_string());
        assert!(details_json["collectorSchemaVersion"].is_string());
        assert_eq!(details_json["payload"]["limit"], "1");
        assert!(details_json["payload"]["items"]
            .as_array()
            .is_some_and(|items| items.len() <= 1));
        assert!(details_json.to_string().contains("<user>"));
        assert!(!details_json.to_string().contains("ExampleUser"));
        assert_no_operation_keys(&details_json);
    }

    #[test]
    #[ignore = "fixture authoring helper; run explicitly with --ignored --nocapture"]
    fn prints_real_mapper_json_for_fixture_review() {
        for case in fixture_cases() {
            println!("<<<FIXTURE:{}>>>", case.name);
            println!("{}", serialize_case(&case));
            println!("<<<END_FIXTURE>>>");
        }
    }

    fn assert_no_operation_keys(value: &Value) {
        match value {
            Value::Object(object) => {
                for (key, nested) in object {
                    let lower = key.to_ascii_lowercase();
                    for forbidden in ["delete", "cleanup", "uninstall", "execute", "confirm"] {
                        assert!(
                            !lower.contains(forbidden),
                            "forbidden operation field crossed DTO seam: {key}"
                        );
                    }
                    assert_no_operation_keys(nested);
                }
            }
            Value::Array(values) => values.iter().for_each(assert_no_operation_keys),
            Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => {}
        }
    }
}
