//! Weak snapshot-path corroboration only; no current-running state or process identity DTO.

use super::*;
use windows_integration::application_catalog::process_snapshot::ProcessImageSnapshot;

pub(super) fn corroborate(
    result: &mut ScanBoundCatalog,
    snapshot: &ProcessImageSnapshot,
    nodes: &[FileSystemNode],
    cancelled: &AtomicBool,
    verify: impl Fn(&FileSystemNode) -> bool,
) -> Option<()> {
    if cancelled.load(Ordering::Relaxed)
        || snapshot.completeness == RegistrySourceCompleteness::Cancelled
    {
        return None;
    }
    let unavailable = snapshot.completeness == RegistrySourceCompleteness::Unavailable;
    let targets: Vec<_> = if unavailable {
        vec![]
    } else {
        snapshot
            .records
            .iter()
            .map(|record| {
                (
                    "process-current-session".to_owned(),
                    record.image_path.as_str(),
                )
            })
            .collect()
    };
    super::corroborate_executables(
        result,
        &targets,
        "processSnapshotPathScannedIdentityVerified",
        nodes,
        cancelled,
        verify,
    )?;
    result
        .summary
        .source_states
        .retain(|source| source.source != "processes");
    if !unavailable {
        result
            .summary
            .unavailable_optional_sources
            .retain(|source| source != "processes");
    }
    let state = match snapshot.completeness {
        RegistrySourceCompleteness::Complete => "ready",
        RegistrySourceCompleteness::Partial => "partial",
        _ => "unavailable",
    };
    for source in ["processes", "process-current-session"] {
        result.summary.source_states.push(AppMapSourceStateV1 {
            source: source.into(),
            state: state.into(),
            issue_count: snapshot.issues.total(),
        });
    }
    // Optional dynamic hints cannot repair an unavailable installation-identity catalog.
    // Capture time, PIDs and process creation times remain Rust-only; the UI explicitly
    // describes analysis-time snapshot evidence, never a live running badge.
    (!cancelled.load(Ordering::Relaxed)).then_some(())
}

#[cfg(test)]
mod tests;
