//! Experimental product-validation IPC for the existing App Map.
//!
//! Both commands clone one completed scan's already-computed sidecar outcome, release the
//! registry lock, then map redacted display DTOs. They never scan, evaluate rules, access the
//! filesystem, write SQLite, or create Cleanup Basket state.

use std::time::Instant;

use serde::Serialize;
use tauri::State;

use crate::scan_service::{ScanRegistry, SemanticDiagnosticLookup, SemanticDiagnosticSnapshot};
use crate::semantic_dto::{
    map_storage_explanation_details_v1, map_storage_explanation_summary_v1,
    ExperimentalStorageExplanationDetailsV1, ExperimentalStorageExplanationSummaryV1,
};

const DEFAULT_DETAIL_LIMIT: usize = 50;
const MAX_DETAIL_LIMIT: usize = 200;

/// Stable, redacted command errors for the experimental product-validation boundary.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct StorageExplanationCommandErrorV1 {
    code: &'static str,
    message: &'static str,
    retryable: bool,
}

impl StorageExplanationCommandErrorV1 {
    const fn new(code: &'static str, message: &'static str, retryable: bool) -> Self {
        Self {
            code,
            message,
            retryable,
        }
    }
}

#[tauri::command]
pub(crate) async fn get_experimental_storage_explanation_summary_v1(
    registry: State<'_, ScanRegistry>,
    task_id: String,
) -> Result<ExperimentalStorageExplanationSummaryV1, StorageExplanationCommandErrorV1> {
    let snapshot = capture_exact_snapshot(registry.inner(), &task_id)?;
    let requested_task_id = task_id.clone();
    tauri::async_runtime::spawn_blocking(move || map_summary(&requested_task_id, snapshot))
        .await
        .map_err(|_| worker_error())?
}

#[tauri::command]
pub(crate) async fn get_experimental_storage_explanation_subject_details_v1(
    registry: State<'_, ScanRegistry>,
    task_id: String,
    subject_id: String,
    offset: Option<u32>,
    limit: Option<u32>,
) -> Result<ExperimentalStorageExplanationDetailsV1, StorageExplanationCommandErrorV1> {
    if !valid_subject_id(&subject_id) {
        return Err(StorageExplanationCommandErrorV1::new(
            "invalid-semantic-subject-id",
            "The requested semantic subject identifier is invalid.",
            false,
        ));
    }
    let snapshot = capture_exact_snapshot(registry.inner(), &task_id)?;
    let requested_task_id = task_id.clone();
    let offset = usize::try_from(offset.unwrap_or(0)).unwrap_or(usize::MAX);
    let limit = usize::try_from(limit.unwrap_or(DEFAULT_DETAIL_LIMIT as u32))
        .unwrap_or(MAX_DETAIL_LIMIT)
        .clamp(1, MAX_DETAIL_LIMIT);
    tauri::async_runtime::spawn_blocking(move || {
        map_details(&requested_task_id, &subject_id, offset, limit, snapshot)
    })
    .await
    .map_err(|_| worker_error())?
}

fn capture_exact_snapshot(
    registry: &ScanRegistry,
    task_id: &str,
) -> Result<SemanticDiagnosticSnapshot, StorageExplanationCommandErrorV1> {
    if !valid_task_id(task_id) {
        return Err(StorageExplanationCommandErrorV1::new(
            "invalid-semantic-task-id",
            "The requested semantic task identifier is invalid.",
            false,
        ));
    }
    match registry
        .diagnostic_semantic_snapshot(task_id)
        .map_err(|_| {
            StorageExplanationCommandErrorV1::new(
                "semantic-registry-unavailable",
                "Storage Explanation is temporarily unavailable.",
                true,
            )
        })? {
        SemanticDiagnosticLookup::Snapshot(snapshot) => Ok(*snapshot),
        SemanticDiagnosticLookup::ActiveScan => Err(StorageExplanationCommandErrorV1::new(
            "semantic-scan-not-complete",
            "The requested scan has not completed, so its explanation is not ready.",
            true,
        )),
        SemanticDiagnosticLookup::StaleTask => Err(StorageExplanationCommandErrorV1::new(
            "semantic-task-stale",
            "The requested scan is no longer current.",
            false,
        )),
        SemanticDiagnosticLookup::NotFound => Err(StorageExplanationCommandErrorV1::new(
            "semantic-task-not-found",
            "No retained semantic result exists for the requested scan.",
            false,
        )),
    }
}

fn map_summary(
    task_id: &str,
    snapshot: SemanticDiagnosticSnapshot,
) -> Result<ExperimentalStorageExplanationSummaryV1, StorageExplanationCommandErrorV1> {
    ensure_task_matches(task_id, &snapshot)?;
    let _mapper_started = Instant::now();
    map_storage_explanation_summary_v1(&snapshot.outcome).map_err(withheld)
}

fn map_details(
    task_id: &str,
    subject_id: &str,
    offset: usize,
    limit: usize,
    snapshot: SemanticDiagnosticSnapshot,
) -> Result<ExperimentalStorageExplanationDetailsV1, StorageExplanationCommandErrorV1> {
    ensure_task_matches(task_id, &snapshot)?;
    map_storage_explanation_details_v1(&snapshot.outcome, subject_id, offset, limit).map_err(
        |error| {
            if error.code() == "subject-not-found" {
                StorageExplanationCommandErrorV1::new(
                    "semantic-subject-not-found",
                    "The requested semantic subject is absent from this scan.",
                    false,
                )
            } else {
                withheld(error)
            }
        },
    )
}

fn ensure_task_matches(
    task_id: &str,
    snapshot: &SemanticDiagnosticSnapshot,
) -> Result<(), StorageExplanationCommandErrorV1> {
    (snapshot.outcome.scan_id() == task_id)
        .then_some(())
        .ok_or_else(|| {
            StorageExplanationCommandErrorV1::new(
                "semantic-task-id-mismatch",
                "The retained semantic result did not match the requested scan.",
                false,
            )
        })
}

fn withheld(
    _error: crate::semantic_dto::SemanticDtoMappingError,
) -> StorageExplanationCommandErrorV1 {
    StorageExplanationCommandErrorV1::new(
        "semantic-response-withheld",
        "Storage Explanation could not expose this result safely.",
        false,
    )
}

const fn worker_error() -> StorageExplanationCommandErrorV1 {
    StorageExplanationCommandErrorV1::new(
        "semantic-command-worker-failed",
        "Storage Explanation could not finish.",
        true,
    )
}

fn valid_task_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b':'))
}

fn valid_subject_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'_' | b'.')
        })
}

#[cfg(test)]
mod tests {
    use super::valid_subject_id;

    #[test]
    fn accepts_opaque_toolchain_subject_identifiers() {
        assert!(valid_subject_id("toolchain.pnpm"));
        assert!(valid_subject_id("toolchain.cargo"));
        assert!(!valid_subject_id("toolchain/pnpm"));
    }
}
