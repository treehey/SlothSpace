//! Bounded, current-session executable-path observations. No process command lines,
//! memory, tokens or mutation port. This is a snapshot hint, never a live running badge.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use super::app_paths_registry::app_path_target_key;
use super::registry::RegistrySourceCompleteness;

mod recheck;
pub use recheck::{recheck_process_instance, ProcessRecheckState};

/// Fixed upper bound for the PID enumeration buffer.
pub const MAX_PROCESS_IDS: usize = 8_192;
/// Maximum retained image observations in a capture.
pub const MAX_PROCESS_IMAGES: usize = 4_096;
/// Maximum native image-path buffer, including its terminator.
pub const MAX_PROCESS_PATH_UNITS: usize = 1_024;

/// Opaque process-instance observation, intentionally without Debug/Serialize.
#[derive(Clone)]
pub struct ProcessImageRecord {
    /// Rust-only PID; never an operation target or renderer identity.
    pub pid: u32,
    /// Rust-only process creation ticks from the same opened handle.
    pub creation_ticks: u64,
    /// Session checked before image-path collection.
    pub session_id: u32,
    /// Reported executable path, not proof of the loaded image's file identity.
    pub image_path: String,
}

/// Fixed-size diagnostics without PIDs, paths or native error messages.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ProcessSnapshotIssues {
    /// Current session or process enumeration unavailable.
    pub unavailable: u32,
    /// Limited query/synchronization access denied; no privilege fallback.
    pub access_denied: u32,
    /// The opened process exited during capture.
    pub exited: u32,
    /// Other read-only query failure.
    pub query_failed: u32,
    /// Missing identity/session, unsupported or malformed image path.
    pub invalid_metadata: u32,
    /// Count or cooperative time budget reached.
    pub budget: u32,
    /// Explicit cancellation.
    pub cancelled: u32,
}

impl ProcessSnapshotIssues {
    /// Saturating issue-event count, not a unique-process count.
    pub fn total(self) -> u32 {
        [
            self.unavailable,
            self.access_denied,
            self.exited,
            self.query_failed,
            self.invalid_metadata,
            self.budget,
            self.cancelled,
        ]
        .into_iter()
        .fold(0, u32::saturating_add)
    }
}

/// Rust-only source result. Identities/paths are not serialized into source diagnostics.
#[derive(Clone)]
pub struct ProcessImageSnapshot {
    /// Current-session paths successfully observed during this capture.
    pub records: Vec<ProcessImageRecord>,
    /// Aggregate issues.
    pub issues: ProcessSnapshotIssues,
    /// Completeness of this bounded capture, not live process state.
    pub completeness: RegistrySourceCompleteness,
    /// Number of PIDs returned by the bounded system enumeration.
    pub enumerated: u32,
    /// Unique non-zero PIDs examined, including other sessions.
    pub examined: u32,
    /// Other-session PIDs excluded before image-path queries.
    pub outside_session: u32,
    /// Repeated PIDs skipped without an additional query.
    pub duplicate_pids: u32,
    /// Start of capture, when the local clock is available; remains Rust-only.
    pub started_at_unix_ms: Option<u64>,
}

/// Read one current-session snapshot. No caller-provided PID/session/path is accepted.
pub fn capture_current_session_processes(cancelled: &AtomicBool) -> ProcessImageSnapshot {
    #[cfg(windows)]
    {
        capture_with(
            &crate::raw::NativeProcessImageSource,
            cancelled,
            CaptureLimits::default(),
        )
    }
    #[cfg(not(windows))]
    {
        let mut result = empty_snapshot();
        if cancelled.load(Ordering::Relaxed) {
            result.issues.cancelled = 1;
            result.completeness = RegistrySourceCompleteness::Cancelled;
        } else {
            result.issues.unavailable = 1;
            result.completeness = RegistrySourceCompleteness::Unavailable;
        }
        result
    }
}

/// Literal local executable paths only. Quotes are not command-line syntax here.
pub fn process_image_path_key(path: &str) -> Option<String> {
    if path.contains('"') || path.encode_utf16().count() >= MAX_PROCESS_PATH_UNITS {
        return None;
    }
    app_path_target_key(path)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ProcessReadError {
    Unavailable,
    AccessDenied,
    Exited,
    QueryFailed,
    InvalidMetadata,
    Budget,
    Cancelled,
}

pub(crate) struct ProcessIdBatch {
    pub(crate) ids: Vec<u32>,
    pub(crate) possibly_truncated: bool,
}
pub(crate) enum ProcessImageOutcome {
    OutsideSession,
    Image(ProcessImageRecord),
}

/// Private observation-only seam; production owns all PID/session inputs.
pub(crate) trait ProcessImageSource {
    fn current_session(&self) -> Result<u32, ProcessReadError>;
    fn process_ids(&self) -> Result<ProcessIdBatch, ProcessReadError>;
    fn image(
        &self,
        pid: u32,
        session: u32,
        control: &CaptureControl<'_>,
    ) -> Result<ProcessImageOutcome, ProcessReadError>;
}

#[derive(Clone, Copy)]
struct CaptureLimits {
    max_ids: usize,
    max_images: usize,
    budget: Duration,
}
impl Default for CaptureLimits {
    fn default() -> Self {
        Self {
            max_ids: MAX_PROCESS_IDS,
            max_images: MAX_PROCESS_IMAGES,
            budget: Duration::from_secs(3),
        }
    }
}

pub(crate) struct CaptureControl<'a> {
    cancelled: &'a AtomicBool,
    deadline: Instant,
}
impl CaptureControl<'_> {
    pub(crate) fn check(&self) -> Result<(), ProcessReadError> {
        if self.cancelled.load(Ordering::Relaxed) {
            Err(ProcessReadError::Cancelled)
        } else if Instant::now() >= self.deadline {
            Err(ProcessReadError::Budget)
        } else {
            Ok(())
        }
    }
}

fn empty_snapshot() -> ProcessImageSnapshot {
    ProcessImageSnapshot {
        records: vec![],
        issues: ProcessSnapshotIssues::default(),
        completeness: RegistrySourceCompleteness::Complete,
        enumerated: 0,
        examined: 0,
        outside_session: 0,
        duplicate_pids: 0,
        started_at_unix_ms: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .ok()
            .and_then(|value| value.as_millis().try_into().ok()),
    }
}

fn stop(result: &mut ProcessImageSnapshot, error: ProcessReadError) {
    match error {
        ProcessReadError::Cancelled => {
            result.records.clear();
            result.issues.cancelled = 1;
            result.completeness = RegistrySourceCompleteness::Cancelled;
        }
        ProcessReadError::Budget => {
            result.issues.budget = 1;
            result.completeness = RegistrySourceCompleteness::Partial;
        }
        _ => {
            result.records.clear();
            result.issues.unavailable = 1;
            result.completeness = RegistrySourceCompleteness::Unavailable;
        }
    }
}

fn capture_with(
    source: &impl ProcessImageSource,
    cancelled: &AtomicBool,
    limits: CaptureLimits,
) -> ProcessImageSnapshot {
    let mut result = empty_snapshot();
    let control = CaptureControl {
        cancelled,
        deadline: Instant::now() + limits.budget,
    };
    if let Err(error) = control.check() {
        stop(&mut result, error);
        return result;
    }
    let session_result = source.current_session();
    if let Err(error) = control.check() {
        stop(&mut result, error);
        return result;
    }
    let session = match session_result {
        Ok(session) => session,
        Err(error) => {
            stop(&mut result, error);
            return result;
        }
    };
    if let Err(error) = control.check() {
        stop(&mut result, error);
        return result;
    }
    let batch_result = source.process_ids();
    if let Err(error) = control.check() {
        stop(&mut result, error);
        return result;
    }
    let batch = match batch_result {
        Ok(batch) => batch,
        Err(error) => {
            stop(&mut result, error);
            return result;
        }
    };
    if let Err(error) = control.check() {
        stop(&mut result, error);
        return result;
    }
    result.enumerated = batch.ids.len().min(limits.max_ids) as u32;
    if batch.possibly_truncated || batch.ids.len() > limits.max_ids {
        result.issues.budget = 1;
    }
    let mut seen = std::collections::BTreeSet::new();
    for pid in batch
        .ids
        .into_iter()
        .take(limits.max_ids)
        .filter(|pid| *pid != 0)
    {
        if let Err(error) = control.check() {
            stop(&mut result, error);
            return result;
        }
        if !seen.insert(pid) {
            result.duplicate_pids += 1;
            continue;
        }
        if result.records.len() >= limits.max_images {
            result.issues.budget = 1;
            break;
        }
        result.examined += 1;
        let observed = source.image(pid, session, &control);
        if let Err(error) = control.check() {
            stop(&mut result, error);
            return result;
        }
        match observed {
            Ok(ProcessImageOutcome::OutsideSession) => result.outside_session += 1,
            Ok(ProcessImageOutcome::Image(record)) => {
                if record.pid != pid
                    || record.session_id != session
                    || record.creation_ticks == 0
                    || process_image_path_key(&record.image_path).is_none()
                {
                    result.issues.invalid_metadata =
                        result.issues.invalid_metadata.saturating_add(1);
                } else {
                    result.records.push(record);
                }
            }
            Err(error @ (ProcessReadError::Cancelled | ProcessReadError::Budget)) => {
                stop(&mut result, error);
                return result;
            }
            Err(ProcessReadError::AccessDenied) => {
                result.issues.access_denied = result.issues.access_denied.saturating_add(1)
            }
            Err(ProcessReadError::Exited) => {
                result.issues.exited = result.issues.exited.saturating_add(1)
            }
            Err(ProcessReadError::InvalidMetadata) => {
                result.issues.invalid_metadata = result.issues.invalid_metadata.saturating_add(1)
            }
            Err(_) => result.issues.query_failed = result.issues.query_failed.saturating_add(1),
        }
    }
    if result.issues.total() != 0 {
        result.completeness = RegistrySourceCompleteness::Partial;
    }
    result
}

#[cfg(test)]
mod tests;
