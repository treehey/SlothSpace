//! Opt-in Tauri diagnostics for the already-computed, redacted semantic DTO.
//!
//! This module is compiled only with `experimental-semantic-debug`. It reads one retained outcome
//! from `ScanRegistry`, releases the registry lock, then maps that clone through the V1 redaction
//! seam. It never starts a scan, reruns the collector, reads the filesystem, or reaches cleanup.

use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::State;
use time::{format_description::well_known::Rfc3339, OffsetDateTime};

use crate::scan_service::{ScanRegistry, SemanticDiagnosticLookup, SemanticDiagnosticSnapshot};
use crate::semantic_dto::{
    ExperimentalSemanticDtoMapperV1, ExperimentalSemanticResponseV1, GeneratedAtRfc3339V1,
    SemanticDtoGenerationContextV1,
};

/// The non-product, development-only Tauri command name.
#[cfg(test)]
pub(crate) const DEBUG_EXPERIMENTAL_SEMANTIC_COMMAND_NAME: &str =
    "debug_get_experimental_semantic_v1";

/// Stable, redacted command errors. These are transport errors, not semantic `failed` payloads.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ExperimentalSemanticCommandErrorV1 {
    code: &'static str,
    message: &'static str,
    retryable: bool,
}

impl ExperimentalSemanticCommandErrorV1 {
    const fn new(code: &'static str, message: &'static str, retryable: bool) -> Self {
        Self {
            code,
            message,
            retryable,
        }
    }

    #[cfg(test)]
    pub(crate) const fn code(&self) -> &'static str {
        self.code
    }
}

/// Measurements gathered without extending the registry lock across mapping or serialization.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct ExperimentalSemanticDebugMetrics {
    pub(crate) registry_lookup_duration: Duration,
    pub(crate) outcome_clone_duration: Duration,
    pub(crate) mapper_duration: Duration,
}

/// A mapped response plus diagnostic measurements for Rust-only development tests.
#[derive(Debug)]
pub(crate) struct ExperimentalSemanticDebugRead {
    pub(crate) response: ExperimentalSemanticResponseV1,
    #[allow(
        dead_code,
        reason = "Measurements are intentionally consumed by feature-gated Rust tests, never the Tauri payload."
    )]
    pub(crate) metrics: ExperimentalSemanticDebugMetrics,
}

/// Read and map an exact retained result without invoking Tauri or creating a window.
#[cfg(test)]
pub(crate) fn read_experimental_semantic_v1(
    registry: &ScanRegistry,
    task_id: &str,
    context: SemanticDtoGenerationContextV1,
) -> Result<ExperimentalSemanticDebugRead, ExperimentalSemanticCommandErrorV1> {
    let snapshot = capture_exact_snapshot(registry, task_id)?;
    map_captured_snapshot(task_id, snapshot, context)
}

/// Tauri-only shell around the pure read service.
///
/// The registry lock is released before `spawn_blocking` begins V1 mapping. Tauri serializes the
/// returned DTO afterwards; no raw domain object or operation capability crosses this boundary.
#[tauri::command]
pub(crate) async fn debug_get_experimental_semantic_v1(
    registry: State<'_, ScanRegistry>,
    task_id: String,
) -> Result<ExperimentalSemanticResponseV1, ExperimentalSemanticCommandErrorV1> {
    let context = current_generation_context()?;
    let snapshot = capture_exact_snapshot(registry.inner(), &task_id)?;
    let requested_task_id = task_id.clone();
    let mapped = tauri::async_runtime::spawn_blocking(move || {
        map_captured_snapshot(&requested_task_id, snapshot, context)
    })
    .await
    .map_err(|_| {
        ExperimentalSemanticCommandErrorV1::new(
            "semantic-command-worker-failed",
            "The experimental semantic diagnostic could not finish.",
            true,
        )
    })??;
    Ok(mapped.response)
}

fn capture_exact_snapshot(
    registry: &ScanRegistry,
    task_id: &str,
) -> Result<SemanticDiagnosticSnapshot, ExperimentalSemanticCommandErrorV1> {
    if !valid_task_id(task_id) {
        return Err(ExperimentalSemanticCommandErrorV1::new(
            "invalid-semantic-task-id",
            "The requested semantic task identifier is invalid.",
            false,
        ));
    }

    match registry
        .diagnostic_semantic_snapshot(task_id)
        .map_err(|_| {
            ExperimentalSemanticCommandErrorV1::new(
                "semantic-registry-unavailable",
                "The experimental semantic diagnostic is temporarily unavailable.",
                true,
            )
        })? {
        SemanticDiagnosticLookup::Snapshot(snapshot) => Ok(*snapshot),
        SemanticDiagnosticLookup::ActiveScan => Err(ExperimentalSemanticCommandErrorV1::new(
            "semantic-scan-not-complete",
            "The requested scan has not completed, so no semantic result is available.",
            true,
        )),
        SemanticDiagnosticLookup::StaleTask => Err(ExperimentalSemanticCommandErrorV1::new(
            "semantic-task-stale",
            "The requested semantic result is no longer retained.",
            false,
        )),
        SemanticDiagnosticLookup::NotFound => Err(ExperimentalSemanticCommandErrorV1::new(
            "semantic-task-not-found",
            "No retained semantic result exists for the requested task.",
            false,
        )),
    }
}

fn map_captured_snapshot(
    requested_task_id: &str,
    snapshot: SemanticDiagnosticSnapshot,
    context: SemanticDtoGenerationContextV1,
) -> Result<ExperimentalSemanticDebugRead, ExperimentalSemanticCommandErrorV1> {
    if snapshot.outcome.scan_id() != requested_task_id {
        return Err(ExperimentalSemanticCommandErrorV1::new(
            "semantic-task-id-mismatch",
            "The retained semantic result did not match the requested task.",
            false,
        ));
    }

    let mapper_started = Instant::now();
    let response =
        ExperimentalSemanticDtoMapperV1::map(&snapshot.outcome, &context).map_err(|_| {
            ExperimentalSemanticCommandErrorV1::new(
                "semantic-response-withheld",
                "The experimental semantic result could not be exposed safely.",
                false,
            )
        })?;
    Ok(ExperimentalSemanticDebugRead {
        response,
        metrics: ExperimentalSemanticDebugMetrics {
            registry_lookup_duration: snapshot.registry_lookup_duration,
            outcome_clone_duration: snapshot.outcome_clone_duration,
            mapper_duration: mapper_started.elapsed(),
        },
    })
}

fn current_generation_context(
) -> Result<SemanticDtoGenerationContextV1, ExperimentalSemanticCommandErrorV1> {
    let generated_at = OffsetDateTime::now_utc().format(&Rfc3339).map_err(|_| {
        ExperimentalSemanticCommandErrorV1::new(
            "semantic-clock-unavailable",
            "The experimental semantic diagnostic timestamp is unavailable.",
            true,
        )
    })?;
    let generated_at = GeneratedAtRfc3339V1::parse(generated_at).map_err(|_| {
        ExperimentalSemanticCommandErrorV1::new(
            "semantic-clock-unavailable",
            "The experimental semantic diagnostic timestamp is unavailable.",
            true,
        )
    })?;
    Ok(SemanticDtoGenerationContextV1::new(generated_at))
}

fn valid_task_id(task_id: &str) -> bool {
    !task_id.is_empty()
        && task_id.len() <= 128
        && task_id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b':'))
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use serde_json::Value;

    use super::{
        current_generation_context, map_captured_snapshot, read_experimental_semantic_v1,
        ExperimentalSemanticCommandErrorV1, DEBUG_EXPERIMENTAL_SEMANTIC_COMMAND_NAME,
    };
    use crate::scan_service::{ScanRegistry, SemanticDiagnosticSnapshot};
    use crate::semantic_dto::{GeneratedAtRfc3339V1, SemanticDtoGenerationContextV1};
    use crate::semantic_sidecar::{SemanticAnalysisOutcome, SemanticUnavailableReason};

    fn context() -> SemanticDtoGenerationContextV1 {
        SemanticDtoGenerationContextV1::new(
            GeneratedAtRfc3339V1::parse("2026-07-29T00:00:00Z").expect("fixed timestamp"),
        )
    }

    fn error_json(error: ExperimentalSemanticCommandErrorV1) -> Value {
        serde_json::to_value(error).expect("command errors serialize")
    }

    #[test]
    fn direct_service_rejects_invalid_and_unknown_task_ids_without_raw_details() {
        let registry = ScanRegistry::default();
        let invalid = read_experimental_semantic_v1(&registry, "scan/escape", context())
            .expect_err("invalid IDs fail before lookup");
        assert_eq!(
            error_json(invalid),
            serde_json::json!({
                "code": "invalid-semantic-task-id",
                "message": "The requested semantic task identifier is invalid.",
                "retryable": false
            })
        );

        let unknown = read_experimental_semantic_v1(&registry, "scan-00000001", context())
            .expect_err("missing task is a command error");
        assert_eq!(
            error_json(unknown),
            serde_json::json!({
                "code": "semantic-task-not-found",
                "message": "No retained semantic result exists for the requested task.",
                "retryable": false
            })
        );
    }

    #[test]
    fn mismatched_outcome_is_withheld_before_mapping() {
        let snapshot = SemanticDiagnosticSnapshot {
            outcome: SemanticAnalysisOutcome::unavailable(
                "scan-00000002".to_owned(),
                SemanticUnavailableReason::NotStarted,
                0,
            ),
            registry_lookup_duration: Duration::ZERO,
            outcome_clone_duration: Duration::ZERO,
        };
        let error = map_captured_snapshot("scan-00000001", snapshot, context())
            .expect_err("cross-task result must fail closed");
        assert_eq!(
            error_json(error),
            serde_json::json!({
                "code": "semantic-task-id-mismatch",
                "message": "The retained semantic result did not match the requested task.",
                "retryable": false
            })
        );
    }

    #[test]
    fn debug_command_name_is_explicitly_experimental() {
        assert_eq!(
            DEBUG_EXPERIMENTAL_SEMANTIC_COMMAND_NAME,
            "debug_get_experimental_semantic_v1"
        );
    }

    #[test]
    fn command_generation_context_uses_a_valid_utc_timestamp() {
        assert!(current_generation_context().is_ok());
    }
}
