//! On-demand recheck of a previously observed process instance; no application authority.

use std::sync::atomic::{AtomicBool, Ordering};
#[cfg(any(windows, test))]
use std::time::{Duration, Instant};

use super::{process_image_path_key, ProcessImageRecord};
#[cfg(any(windows, test))]
use super::{CaptureControl, ProcessImageOutcome, ProcessImageSource, ProcessReadError};

static ACTIVE: AtomicBool = AtomicBool::new(false);

/// Result at one observation point, not a live app status or a cleanup decision.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProcessRecheckState {
    /// The same PID, creation time, session, and reported image path were observed.
    Observed,
    /// The original instance was not observed; this does not prove the app stopped.
    NotObserved,
    /// A different process instance, session, or reported image path was observed.
    Changed,
    /// The process or session could not be queried; no absence is inferred.
    Unavailable,
    /// Caller cancelled before the result was accepted.
    Cancelled,
    /// A prior recheck remains in progress.
    Busy,
    /// The cooperative time budget was exceeded.
    BudgetExceeded,
}

struct Slot;
impl Slot {
    fn acquire() -> Option<Self> {
        ACTIVE
            .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
            .ok()
            .map(|_| Self)
    }
}
impl Drop for Slot {
    fn drop(&mut self) {
        ACTIVE.store(false, Ordering::Release);
    }
}

/// Recheck one prior Rust-only observation, without process control or a PID IPC port.
///
/// This synchronous function does not spawn a worker. The caller must bind the record and
/// response to its current scan/catalog generation, run off the UI thread, and discard stale
/// results. A blocked native call holds the one recheck slot until it actually returns; the
/// three-second deadline is cooperative. `Observed` does not prove loaded-image file identity,
/// app ownership, continued liveness after the call, or permission to perform an operation.
pub fn recheck_process_instance(
    record: &ProcessImageRecord,
    cancelled: &AtomicBool,
) -> ProcessRecheckState {
    if cancelled.load(Ordering::Relaxed) {
        return ProcessRecheckState::Cancelled;
    }
    if record.pid == 0
        || record.creation_ticks == 0
        || process_image_path_key(&record.image_path).is_none()
    {
        return ProcessRecheckState::Unavailable;
    }
    let Some(_slot) = Slot::acquire() else {
        return if cancelled.load(Ordering::Relaxed) {
            ProcessRecheckState::Cancelled
        } else {
            ProcessRecheckState::Busy
        };
    };
    #[cfg(windows)]
    {
        recheck_with(
            &crate::raw::NativeProcessImageSource,
            record,
            cancelled,
            Duration::from_secs(3),
        )
    }
    #[cfg(not(windows))]
    {
        if cancelled.load(Ordering::Relaxed) {
            ProcessRecheckState::Cancelled
        } else {
            ProcessRecheckState::Unavailable
        }
    }
}

#[cfg(any(windows, test))]
fn stop(error: ProcessReadError) -> ProcessRecheckState {
    match error {
        ProcessReadError::Cancelled => ProcessRecheckState::Cancelled,
        ProcessReadError::Budget => ProcessRecheckState::BudgetExceeded,
        ProcessReadError::Exited => ProcessRecheckState::NotObserved,
        _ => ProcessRecheckState::Unavailable,
    }
}

#[cfg(any(windows, test))]
fn recheck_with(
    source: &impl ProcessImageSource,
    prior: &ProcessImageRecord,
    cancelled: &AtomicBool,
    budget: Duration,
) -> ProcessRecheckState {
    let control = CaptureControl {
        cancelled,
        deadline: Instant::now() + budget,
    };
    if let Err(error) = control.check() {
        return stop(error);
    }
    let Some(prior_path) = process_image_path_key(&prior.image_path) else {
        return ProcessRecheckState::Unavailable;
    };
    if prior.pid == 0 || prior.creation_ticks == 0 {
        return ProcessRecheckState::Unavailable;
    }
    let session = source.current_session();
    if let Err(error) = control.check() {
        return stop(error);
    }
    let session = match session {
        Ok(session) => session,
        Err(error @ (ProcessReadError::Cancelled | ProcessReadError::Budget)) => {
            return stop(error)
        }
        Err(_) => return ProcessRecheckState::Unavailable,
    };
    if session != prior.session_id {
        return ProcessRecheckState::Changed;
    }
    let observed = source.image(prior.pid, session, &control);
    if let Err(error) = control.check() {
        return stop(error);
    }
    match observed {
        Ok(ProcessImageOutcome::OutsideSession) => ProcessRecheckState::Changed,
        Ok(ProcessImageOutcome::Image(current)) => {
            let Some(current_path) = process_image_path_key(&current.image_path) else {
                return ProcessRecheckState::Unavailable;
            };
            if current.pid != prior.pid
                || current.creation_ticks != prior.creation_ticks
                || current.session_id != prior.session_id
                || current_path != prior_path
            {
                ProcessRecheckState::Changed
            } else {
                ProcessRecheckState::Observed
            }
        }
        Err(error) => stop(error),
    }
}

#[cfg(test)]
mod tests;
