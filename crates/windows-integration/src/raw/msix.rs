//! Current-user WinRT package metadata only. No deployment or application-data APIs.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use windows::core::HSTRING;
use windows::ApplicationModel::{Package, PackageSignatureKind};
use windows::Management::Deployment::PackageManager;
use windows::Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED};
use windows_sys::Win32::UI::Shell::{FOLDERID_LocalAppData, KF_FLAG_DONT_VERIFY};

use crate::application_catalog::msix::{
    package_path_key, user_data_root_candidate, validated_family_key, MsixIssueCounts,
    MsixObservation, MsixPackageRecord, MAX_MSIX_PACKAGES,
};
use crate::application_catalog::registry::RegistrySourceCompleteness;

struct Apartment;
impl Apartment {
    fn initialize() -> windows::core::Result<Self> {
        // SAFETY: initialization and its balanced uninitialization stay on this worker
        // thread. A changed apartment mode fails closed; it is never uninitialized here.
        unsafe {
            RoInitialize(RO_INIT_MULTITHREADED)?;
        }
        Ok(Self)
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        // SAFETY: this guard exists only after a successful initialization on this thread.
        unsafe {
            RoUninitialize();
        }
    }
}

fn bounded(value: HSTRING, max: usize) -> Option<String> {
    if value.len() > max {
        return None;
    }
    let text = String::from_utf16(&value).ok()?;
    (!text.chars().any(char::is_control)).then_some(text)
}

fn system_signature_flag(kind: PackageSignatureKind) -> Option<bool> {
    match kind {
        PackageSignatureKind::System => Some(true),
        PackageSignatureKind::None
        | PackageSignatureKind::Developer
        | PackageSignatureKind::Enterprise
        | PackageSignatureKind::Store => Some(false),
        _ => None,
    }
}

fn read_record(
    package: &Package,
    issues: &mut MsixIssueCounts,
    local_app_data: Option<&str>,
) -> windows::core::Result<Option<MsixPackageRecord>> {
    let id = package.Id()?;
    let Some(family_name) = bounded(id.FamilyName()?, 64) else {
        return Ok(None);
    };
    let Some(full_name) = bounded(id.FullName()?, 127) else {
        return Ok(None);
    };
    if validated_family_key(&family_name, &full_name).is_none() {
        return Ok(None);
    }
    // Failure of any classification flag drops the record; unknown system/shared status
    // must never turn into an ordinary-package default.
    let is_framework = package.IsFramework()?;
    let is_resource = package.IsResourcePackage()?;
    let is_bundle = package.IsBundle()?;
    let Some(is_system) = system_signature_flag(package.SignatureKind()?) else {
        return Ok(None);
    };
    let is_development = package.IsDevelopmentMode()?;
    let display_name = package
        .DisplayName()
        .ok()
        .and_then(|name| bounded(name, 256))
        .filter(|name| {
            !name.is_empty() && !name.starts_with("ms-resource:") && !name.contains(['\\', '/'])
        })
        .unwrap_or_else(|| {
            issues.metadata = issues.metadata.saturating_add(1);
            "已注册包".into()
        });
    let mut path = |value: windows::core::Result<HSTRING>| -> Option<String> {
        match value.ok().and_then(|value| bounded(value, 1024)) {
            Some(value) if value.is_empty() => None,
            Some(value) if package_path_key(&value).is_some() => Some(value),
            _ => {
                issues.metadata = issues.metadata.saturating_add(1);
                None
            }
        }
    };
    let installed_path = path(package.InstalledPath());
    let mutable_path = path(package.MutablePath());
    let user_data_root_candidate = local_app_data.and_then(|base| {
        let candidate = user_data_root_candidate(base, &family_name, &full_name);
        if candidate.is_none() {
            issues.user_data = issues.user_data.saturating_add(1);
        }
        candidate
    });
    Ok(Some(MsixPackageRecord {
        family_name,
        full_name,
        display_name,
        installed_path,
        mutable_path,
        user_data_root_candidate,
        is_framework,
        is_resource,
        is_bundle,
        is_system,
        is_development,
    }))
}

fn should_stop(result: &mut MsixObservation, cancelled: &AtomicBool, started: Instant) -> bool {
    if cancelled.load(Ordering::Relaxed) {
        result.records.clear();
        result.issues.cancelled = 1;
        result.completeness = RegistrySourceCompleteness::Cancelled;
        true
    } else if started.elapsed() >= Duration::from_secs(3) {
        result.issues.budget = 1;
        result.completeness = RegistrySourceCompleteness::Partial;
        true
    } else {
        false
    }
}

pub(crate) fn read_current_user_packages(cancelled: &AtomicBool) -> MsixObservation {
    let mut result = MsixObservation {
        records: vec![],
        issues: MsixIssueCounts::default(),
        completeness: RegistrySourceCompleteness::Complete,
        visited: 0,
    };
    let started = Instant::now();
    let unavailable = |mut result: MsixObservation| {
        if cancelled.load(Ordering::Relaxed) {
            result.issues.cancelled = 1;
            result.completeness = RegistrySourceCompleteness::Cancelled;
        } else {
            result.issues.unavailable = 1;
            result.completeness = RegistrySourceCompleteness::Unavailable;
        }
        result
    };
    let Ok(_apartment) = Apartment::initialize() else {
        return unavailable(result);
    };
    if should_stop(&mut result, cancelled, started) {
        return result;
    }
    let Ok(manager) = PackageManager::new() else {
        return unavailable(result);
    };
    if should_stop(&mut result, cancelled, started) {
        return result;
    }
    // Empty SID means current caller. Never use FindPackages(), AllUsers, provisioned
    // packages, an arbitrary SID, or elevation as a fallback.
    let Ok(packages) = manager.FindPackagesByUserSecurityId(&HSTRING::new()) else {
        return unavailable(result);
    };
    if should_stop(&mut result, cancelled, started) {
        return result;
    }
    let Ok(iterator) = packages.First() else {
        return unavailable(result);
    };
    if should_stop(&mut result, cancelled, started) {
        return result;
    }
    // This asks Windows for the current user's Known Folder without verifying its
    // existence. It never consults the process environment or creates/probes paths.
    let local_app_data =
        super::known_folder_path_with_flags(&FOLDERID_LocalAppData, KF_FLAG_DONT_VERIFY as u32)
            .ok()
            .filter(|path| package_path_key(path).is_some());
    if local_app_data.is_none() {
        result.issues.user_data = 1;
    }
    if should_stop(&mut result, cancelled, started) {
        return result;
    }
    loop {
        if cancelled.load(Ordering::Relaxed) {
            result.records.clear();
            result.issues.cancelled = 1;
            result.completeness = RegistrySourceCompleteness::Cancelled;
            return result;
        }
        if started.elapsed() >= Duration::from_secs(3) {
            result.issues.budget = 1;
            break;
        }
        let Ok(has_current) = iterator.HasCurrent() else {
            result.issues.enumeration = 1;
            break;
        };
        if !has_current {
            break;
        }
        if result.visited as usize >= MAX_MSIX_PACKAGES {
            result.issues.budget = 1;
            break;
        }
        result.visited += 1;
        let record = iterator.Current().and_then(|package| {
            read_record(&package, &mut result.issues, local_app_data.as_deref())
        });
        if cancelled.load(Ordering::Relaxed) {
            continue;
        }
        if started.elapsed() >= Duration::from_secs(3) {
            result.issues.budget = 1;
            break;
        }
        match record {
            Ok(Some(record)) => result.records.push(record),
            _ => result.issues.metadata = result.issues.metadata.saturating_add(1),
        }
        if cancelled.load(Ordering::Relaxed) {
            continue;
        }
        if iterator.MoveNext().is_err() {
            result.issues.enumeration = 1;
            break;
        }
    }
    // All calls are synchronous/cooperatively bounded. A blocked native call is not
    // hard-preempted; the existing single-generation worker remains occupied until return.
    if cancelled.load(Ordering::Relaxed) {
        result.records.clear();
        result.issues.cancelled = 1;
        result.completeness = RegistrySourceCompleteness::Cancelled;
    } else if result.issues.total() != 0 {
        result.completeness = RegistrySourceCompleteness::Partial;
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_bounds_reject_invalid_utf16_controls_and_overflow_without_truncation() {
        assert!(bounded(HSTRING::from_wide(&[0xd800]), 64).is_none());
        assert!(bounded(HSTRING::from("name\nsecret"), 64).is_none());
        assert!(bounded(HSTRING::from("C:\\fixture\\too-long"), 4).is_none());
        assert_eq!(
            bounded(HSTRING::from("程序包"), 3).as_deref(),
            Some("程序包")
        );
    }

    #[test]
    fn setup_checkpoints_distinguish_cancellation_from_cooperative_budget() {
        let mut result = MsixObservation {
            records: vec![],
            issues: MsixIssueCounts::default(),
            completeness: RegistrySourceCompleteness::Complete,
            visited: 1,
        };
        assert!(!should_stop(
            &mut result,
            &AtomicBool::new(false),
            Instant::now()
        ));
        assert!(should_stop(
            &mut result,
            &AtomicBool::new(false),
            Instant::now() - Duration::from_secs(4)
        ));
        assert_eq!(result.issues.budget, 1);
        assert_eq!(result.completeness, RegistrySourceCompleteness::Partial);
        assert!(should_stop(
            &mut result,
            &AtomicBool::new(true),
            Instant::now()
        ));
        assert_eq!(result.completeness, RegistrySourceCompleteness::Cancelled);
        assert_eq!(result.issues.cancelled, 1);
    }

    #[test]
    fn unknown_signature_categories_never_default_to_ordinary_packages() {
        assert_eq!(
            system_signature_flag(PackageSignatureKind::System),
            Some(true)
        );
        assert_eq!(
            system_signature_flag(PackageSignatureKind::Store),
            Some(false)
        );
        assert_eq!(system_signature_flag(PackageSignatureKind(99)), None);
    }
}
