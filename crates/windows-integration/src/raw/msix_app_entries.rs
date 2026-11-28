//! Fixed current-user WinRT app-entry observation. Never launches an app.

use std::sync::atomic::AtomicBool;
use std::time::Instant;

use windows::core::HSTRING;
use windows::Management::Deployment::PackageManager;
use windows::Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED};

use crate::application_catalog::msix::app_entries::{
    check_stop, collect_entries, same_package_identity, stopped, AppEntryObservation, AppEntryState,
};
use crate::application_catalog::msix::MsixPackageRecord;

struct Apartment;
impl Apartment {
    fn initialize() -> windows::core::Result<Self> {
        // SAFETY: initialized and uninitialized on this same synchronous worker thread.
        unsafe {
            RoInitialize(RO_INIT_MULTITHREADED)?;
        }
        Ok(Self)
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        // SAFETY: the guard exists only after successful initialization.
        unsafe {
            RoUninitialize();
        }
    }
}

pub(crate) fn read_package_app_entries(
    record: &MsixPackageRecord,
    cancelled: &AtomicBool,
    started: Instant,
) -> AppEntryObservation {
    macro_rules! checkpoint {
        () => {
            if let Some(state) = check_stop(cancelled, started) {
                return stopped(state);
            }
        };
    }
    let unavailable = || AppEntryObservation::empty(AppEntryState::Unavailable);
    let Ok(_apartment) = Apartment::initialize() else {
        return check_stop(cancelled, started)
            .map(stopped)
            .unwrap_or_else(unavailable);
    };
    checkpoint!();
    let Ok(manager) = PackageManager::new() else {
        return check_stop(cancelled, started)
            .map(stopped)
            .unwrap_or_else(unavailable);
    };
    checkpoint!();
    // Empty SID means the current user. The full name came from the supplied catalog record.
    let Ok(package) = manager.FindPackageByUserSecurityIdPackageFullName(
        &HSTRING::new(),
        &HSTRING::from(&record.full_name),
    ) else {
        return check_stop(cancelled, started)
            .map(stopped)
            .unwrap_or_else(unavailable);
    };
    checkpoint!();
    let identity = package
        .Id()
        .and_then(|id| Ok((id.FamilyName()?, id.FullName()?)));
    checkpoint!();
    let Ok((family, full)) = identity else {
        return unavailable();
    };
    if family.len() > 64 || full.len() > 127 {
        return unavailable();
    }
    let Ok(family) = String::from_utf16(&family) else {
        return unavailable();
    };
    let Ok(full) = String::from_utf16(&full) else {
        return unavailable();
    };
    if !same_package_identity(record, &family, &full) {
        return unavailable();
    }
    let Ok(entries) = package.GetAppListEntries() else {
        return check_stop(cancelled, started)
            .map(stopped)
            .unwrap_or_else(unavailable);
    };
    checkpoint!();
    let Ok(count) = entries.Size() else {
        return check_stop(cancelled, started)
            .map(stopped)
            .unwrap_or_else(unavailable);
    };
    checkpoint!();
    collect_entries(&family, count, cancelled, started, |index| {
        let id = entries
            .GetAt(index)
            .and_then(|entry| entry.AppUserModelId())
            .map_err(|_| ())?;
        if id.len() > 129 {
            return Err(());
        }
        String::from_utf16(&id).map_err(|_| ())
    })
}
