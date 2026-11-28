//! On-demand read-only app identities for one current-user package.
//!
//! Results are source observations only; they are not yet fused, rendered, or actionable.

#[cfg(any(windows, test))]
use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, Ordering};
#[cfg(any(windows, test))]
use std::time::{Duration, Instant};

use super::MsixPackageRecord;

#[cfg(any(windows, test))]
const MAX_ENTRIES: u32 = 100;
#[cfg(any(windows, test))]
const BUDGET: Duration = Duration::from_secs(3);
static ACTIVE: AtomicBool = AtomicBool::new(false);

/// One opaque application identity; never Debug or serialized to a renderer.
#[derive(Clone)]
pub struct PackageAppId(String);
impl PackageAppId {
    /// Rust-only untrusted identity. Do not log or treat as a launch command.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Outcome of the fixed on-demand read.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AppEntryState {
    /// The OS enumeration completed without known issues.
    Ready,
    /// Some entries or work were omitted or failed.
    Partial,
    /// Package, API or identity could not be verified.
    Unavailable,
    /// Caller cancellation; no identities are retained.
    Cancelled,
    /// A previous native read is still active.
    Busy,
}

/// Path- and identity-free error counts.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct AppEntryIssues {
    /// Metadata errors, invalid IDs, or duplicate IDs.
    pub metadata: u32,
    /// Count or cooperative time budget reached.
    pub budget: u32,
}

/// Bounded identities and state for one package; deliberately no Debug/Serialize.
#[derive(Clone)]
pub struct AppEntryObservation {
    /// Untrusted local identities for this package, not launch or cleanup authority.
    pub entries: Vec<PackageAppId>,
    /// State of this on-demand read.
    pub state: AppEntryState,
    /// Aggregated, redacted issue counts.
    pub issues: AppEntryIssues,
    /// Number of entries attempted, bounded to 100.
    pub visited: u32,
}

impl AppEntryObservation {
    pub(crate) fn empty(state: AppEntryState) -> Self {
        Self {
            entries: vec![],
            state,
            issues: AppEntryIssues::default(),
            visited: 0,
        }
    }
}

pub(super) struct ActiveGuard;
impl ActiveGuard {
    pub(super) fn acquire() -> Option<Self> {
        ACTIVE
            .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
            .ok()
            .map(|_| Self)
    }
}
impl Drop for ActiveGuard {
    fn drop(&mut self) {
        ACTIVE.store(false, Ordering::Release);
    }
}

/// Read identities for one ordinary-package record, without launching it.
///
/// This synchronous function never spawns a worker. If a native call blocks, the fixed global
/// slot stays busy until it returns; the 3-second budget is cooperative, not a hard timeout.
/// The caller must supply a current-generation catalog record, retain its task until completion,
/// and discard stale generation results. This function cannot prove the record's provenance.
pub fn collect_package_app_entries(
    record: &MsixPackageRecord,
    cancelled: &AtomicBool,
) -> AppEntryObservation {
    if cancelled.load(Ordering::Relaxed) {
        return AppEntryObservation::empty(AppEntryState::Cancelled);
    }
    if !record.eligible_for_install_mapping() {
        return AppEntryObservation::empty(AppEntryState::Unavailable);
    }
    let Some(_guard) = ActiveGuard::acquire() else {
        return AppEntryObservation::empty(AppEntryState::Busy);
    };
    if cancelled.load(Ordering::Relaxed) {
        return AppEntryObservation::empty(AppEntryState::Cancelled);
    }
    #[cfg(windows)]
    {
        crate::raw::read_package_app_entries(record, cancelled, Instant::now())
    }
    #[cfg(not(windows))]
    {
        AppEntryObservation::empty(AppEntryState::Unavailable)
    }
}

#[cfg(any(windows, test))]
pub(crate) fn check_stop(cancelled: &AtomicBool, started: Instant) -> Option<AppEntryState> {
    if cancelled.load(Ordering::Relaxed) {
        Some(AppEntryState::Cancelled)
    } else if started.elapsed() >= BUDGET {
        Some(AppEntryState::Partial)
    } else {
        None
    }
}

#[cfg(any(windows, test))]
pub(crate) fn stopped(state: AppEntryState) -> AppEntryObservation {
    let mut result = AppEntryObservation::empty(state);
    if state == AppEntryState::Partial {
        result.issues.budget = 1;
    }
    result
}

#[cfg(any(windows, test))]
pub(crate) fn same_package_identity(record: &MsixPackageRecord, family: &str, full: &str) -> bool {
    record.eligible_for_install_mapping()
        && family.eq_ignore_ascii_case(&record.family_name)
        && full.eq_ignore_ascii_case(&record.full_name)
}

/// Generic bounded collector shared by the Windows adapter and synthetic tests.
#[cfg(any(windows, test))]
pub(crate) fn collect_entries(
    family: &str,
    count: u32,
    cancelled: &AtomicBool,
    started: Instant,
    mut read: impl FnMut(u32) -> Result<String, ()>,
) -> AppEntryObservation {
    let mut result = AppEntryObservation::empty(AppEntryState::Ready);
    let mut seen = BTreeSet::new();
    if count > MAX_ENTRIES {
        result.issues.budget = 1;
    }
    for index in 0..count.min(MAX_ENTRIES) {
        if let Some(state) = check_stop(cancelled, started) {
            if state == AppEntryState::Cancelled {
                return AppEntryObservation::empty(state);
            }
            result.issues.budget = 1;
            break;
        }
        result.visited += 1;
        let entry = read(index);
        if let Some(state) = check_stop(cancelled, started) {
            if state == AppEntryState::Cancelled {
                return AppEntryObservation::empty(state);
            }
            result.issues.budget = 1;
            break;
        }
        match entry.ok().and_then(|id| validated_app_id(family, &id)) {
            Some(id) if seen.insert(id.to_ascii_lowercase()) => {
                result.entries.push(PackageAppId(id))
            }
            _ => result.issues.metadata = result.issues.metadata.saturating_add(1),
        }
    }
    if cancelled.load(Ordering::Relaxed) {
        return AppEntryObservation::empty(AppEntryState::Cancelled);
    }
    if result.issues.metadata != 0 || result.issues.budget != 0 {
        result.state = AppEntryState::Partial;
    }
    result
}

#[cfg(any(windows, test))]
fn validated_app_id(family: &str, raw: &str) -> Option<String> {
    if raw.len() > 129 || !raw.is_ascii() {
        return None;
    }
    let (prefix, relative) = raw.split_once('!')?;
    if !prefix.eq_ignore_ascii_case(family) || relative.is_empty() || relative.len() > 64 {
        return None;
    }
    for field in relative.split('.') {
        if field.is_empty()
            || !field.as_bytes()[0].is_ascii_alphabetic()
            || !field.bytes().all(|b| b.is_ascii_alphanumeric())
        {
            return None;
        }
        let lower = field.to_ascii_lowercase();
        if matches!(
            lower.as_str(),
            "con"
                | "prn"
                | "aux"
                | "nul"
                | "com1"
                | "com2"
                | "com3"
                | "com4"
                | "com5"
                | "com6"
                | "com7"
                | "com8"
                | "com9"
                | "lpt1"
                | "lpt2"
                | "lpt3"
                | "lpt4"
                | "lpt5"
                | "lpt6"
                | "lpt7"
                | "lpt8"
                | "lpt9"
        ) {
            return None;
        }
    }
    Some(raw.to_owned())
}

#[cfg(test)]
mod tests;
