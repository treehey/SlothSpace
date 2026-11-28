//! Current-user static package dependency observations; not exclusive ownership or action.

#[cfg(any(windows, test))]
use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, Ordering};
#[cfg(any(windows, test))]
use std::time::{Duration, Instant};

use super::app_entries::ActiveGuard;
#[cfg(any(windows, test))]
use super::validated_family_key;
use super::MsixPackageRecord;

#[cfg(any(windows, test))]
pub(crate) const MAX_DEPENDENCIES: u32 = 640;
#[cfg(any(windows, test))]
pub(crate) const BUDGET: Duration = Duration::from_secs(3);

/// Fixed source state for static dependency observation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DependencyState {
    /// Requested static graph subset was read without known errors.
    Ready,
    /// Some data is missing, unsupported, or exceeded a bound.
    Partial,
    /// Package or API could not be read.
    Unavailable,
    /// Caller cancelled; retained identities are cleared.
    Cancelled,
    /// Another package metadata request has not yet returned.
    Busy,
}

/// OS-reported dependency identity. No Debug/Serialize and no path or operation authority.
#[derive(Clone)]
pub struct PackageDependency {
    /// Untrusted family identity retained in Rust only.
    pub family_name: String,
    /// Untrusted full identity retained in Rust only.
    pub full_name: String,
    /// OS framework flag; does not establish exclusive ownership.
    pub is_framework: bool,
    /// OS resource-package flag.
    pub is_resource: bool,
    /// OS optional-package flag.
    pub is_optional: bool,
    /// OS bundle flag.
    pub is_bundle: bool,
    /// OS development-mode flag.
    pub is_development: bool,
    /// OS static graph flag, when supplied.
    pub is_static: bool,
    /// OS dynamic graph flag, when supplied.
    pub is_dynamic: bool,
    /// OS host-runtime flag, when supplied.
    pub is_host_runtime: bool,
    /// OS related-set flag, when supplied.
    pub is_related_set: bool,
    /// Other OS flags exist and require separate interpretation.
    pub has_uninterpreted_flags: bool,
    /// Unrecognized fixed flag bits; not a package identity or path.
    pub uninterpreted_flags: u32,
}

/// Path-free diagnostics for this source.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct DependencyIssues {
    /// Invalid metadata, duplicates, self-reference or uninterpreted flags.
    pub metadata: u32,
    /// Count, buffer or cooperative time bound reached.
    pub budget: u32,
}

/// Static dependency subset; no Debug/Serialize or path fields.
#[derive(Clone)]
pub struct DependencyObservation {
    /// Raw dependency observations for this one package.
    pub dependencies: Vec<PackageDependency>,
    /// Completion state for this bounded static subset.
    pub state: DependencyState,
    /// Redacted issue counts.
    pub issues: DependencyIssues,
    /// Number of attempted records.
    pub visited: u32,
}
impl DependencyObservation {
    pub(crate) fn empty(state: DependencyState) -> Self {
        Self {
            dependencies: vec![],
            state,
            issues: DependencyIssues::default(),
            visited: 0,
        }
    }
}

/// Query static package dependencies for one current-user package observation.
///
/// No worker is created. This shares the single native slot with package-entry queries and
/// holds it until native calls return. Cancellation and the time budget are cooperative.
/// The caller must bind its input/result to the current catalog generation.
pub fn collect_package_dependencies(
    record: &MsixPackageRecord,
    cancelled: &AtomicBool,
) -> DependencyObservation {
    if cancelled.load(Ordering::Relaxed) {
        return DependencyObservation::empty(DependencyState::Cancelled);
    }
    if !record.eligible_for_install_mapping() {
        return DependencyObservation::empty(DependencyState::Unavailable);
    }
    let Some(_guard) = ActiveGuard::acquire() else {
        return DependencyObservation::empty(DependencyState::Busy);
    };
    if cancelled.load(Ordering::Relaxed) {
        return DependencyObservation::empty(DependencyState::Cancelled);
    }
    #[cfg(windows)]
    {
        crate::raw::read_package_dependencies(record, cancelled, Instant::now())
    }
    #[cfg(not(windows))]
    {
        DependencyObservation::empty(DependencyState::Unavailable)
    }
}

#[cfg(any(windows, test))]
pub(crate) fn check_stop(cancelled: &AtomicBool, started: Instant) -> Option<DependencyState> {
    if cancelled.load(Ordering::Relaxed) {
        Some(DependencyState::Cancelled)
    } else if started.elapsed() >= BUDGET {
        Some(DependencyState::Partial)
    } else {
        None
    }
}

#[cfg(any(windows, test))]
pub(crate) fn stopped(state: DependencyState) -> DependencyObservation {
    let mut result = DependencyObservation::empty(state);
    if state == DependencyState::Partial {
        result.issues.budget = 1;
    }
    result
}

/// One untrusted OS record before common validation. Never logged or serialized.
#[cfg(any(windows, test))]
pub(crate) struct RawDependency {
    pub(crate) family: String,
    pub(crate) full: String,
    pub(crate) flags: u32,
}

/// Bounded normalization without treating a dependency as exclusive or safe to remove.
#[cfg(any(windows, test))]
pub(crate) fn collect_records(
    source_full: &str,
    count: u32,
    cancelled: &AtomicBool,
    started: Instant,
    mut read: impl FnMut(u32) -> Result<RawDependency, ()>,
) -> DependencyObservation {
    const FRAMEWORK: u32 = 1;
    const RESOURCE: u32 = 2;
    const BUNDLE: u32 = 4;
    const OPTIONAL: u32 = 8;
    const DEVELOPMENT: u32 = 0x0001_0000;
    const RELATED: u32 = 0x0004_0000;
    const STATIC: u32 = 0x0008_0000;
    const DYNAMIC: u32 = 0x0010_0000;
    const HOST: u32 = 0x0020_0000;
    let mut result = DependencyObservation::empty(DependencyState::Ready);
    if count > MAX_DEPENDENCIES {
        result.issues.budget = 1;
    }
    let mut seen = BTreeSet::new();
    for index in 0..count.min(MAX_DEPENDENCIES) {
        if let Some(state) = check_stop(cancelled, started) {
            if state == DependencyState::Cancelled {
                return DependencyObservation::empty(state);
            }
            result.issues.budget = 1;
            break;
        }
        result.visited += 1;
        let item = read(index);
        if let Some(state) = check_stop(cancelled, started) {
            if state == DependencyState::Cancelled {
                return DependencyObservation::empty(state);
            }
            result.issues.budget = 1;
            break;
        }
        let Ok(item) = item else {
            result.issues.metadata = result.issues.metadata.saturating_add(1);
            continue;
        };
        if validated_family_key(&item.family, &item.full).is_none()
            || item.full.eq_ignore_ascii_case(source_full)
            || (item.full.split('_').nth(3) == Some("~")) != (item.flags & BUNDLE != 0)
            || !seen.insert(item.full.to_ascii_lowercase())
        {
            result.issues.metadata = result.issues.metadata.saturating_add(1);
            continue;
        }
        let unknown_bits = item.flags
            & !(FRAMEWORK
                | RESOURCE
                | BUNDLE
                | OPTIONAL
                | DEVELOPMENT
                | RELATED
                | STATIC
                | DYNAMIC
                | HOST);
        let unknown = unknown_bits != 0;
        if unknown {
            result.issues.metadata = result.issues.metadata.saturating_add(1);
        }
        result.dependencies.push(PackageDependency {
            family_name: item.family,
            full_name: item.full,
            is_framework: item.flags & FRAMEWORK != 0,
            is_resource: item.flags & RESOURCE != 0,
            is_optional: item.flags & OPTIONAL != 0,
            is_bundle: item.flags & BUNDLE != 0,
            is_development: item.flags & DEVELOPMENT != 0,
            is_static: item.flags & STATIC != 0,
            is_dynamic: item.flags & DYNAMIC != 0,
            is_host_runtime: item.flags & HOST != 0,
            is_related_set: item.flags & RELATED != 0,
            has_uninterpreted_flags: unknown,
            uninterpreted_flags: unknown_bits,
        });
    }
    if cancelled.load(Ordering::Relaxed) {
        return DependencyObservation::empty(DependencyState::Cancelled);
    }
    if result.issues.metadata != 0 || result.issues.budget != 0 {
        result.state = DependencyState::Partial;
    }
    result
}

#[cfg(test)]
mod tests;
