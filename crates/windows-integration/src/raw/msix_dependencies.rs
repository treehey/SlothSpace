//! Bounded current-user static package graph inspection. No package paths are read or exposed.

use std::mem::{size_of, size_of_val};
use std::ptr::{null_mut, read_unaligned};
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use windows_sys::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, ERROR_SUCCESS};
use windows_sys::Win32::Storage::Packaging::Appx::{
    ClosePackageInfo, GetPackageInfo, OpenPackageInfoByFullName, _PACKAGE_INFO_REFERENCE,
    PACKAGE_FILTER_DIRECT, PACKAGE_FILTER_OPTIONAL, PACKAGE_FILTER_RESOURCE, PACKAGE_INFO,
};

use crate::application_catalog::msix::dependencies::{
    check_stop, collect_records, stopped, DependencyObservation, DependencyState, RawDependency,
    MAX_DEPENDENCIES,
};
use crate::application_catalog::msix::MsixPackageRecord;

const MAX_BUFFER: usize = 1024 * 1024;
const FILTERS: u32 = PACKAGE_FILTER_DIRECT | PACKAGE_FILTER_RESOURCE | PACKAGE_FILTER_OPTIONAL;

struct PackageRef(*mut _PACKAGE_INFO_REFERENCE);
impl Drop for PackageRef {
    fn drop(&mut self) {
        // SAFETY: this guard owns one successful, non-null package information reference.
        unsafe {
            ClosePackageInfo(self.0);
        }
    }
}

pub(crate) fn read_package_dependencies(
    record: &MsixPackageRecord,
    cancelled: &AtomicBool,
    started: Instant,
) -> DependencyObservation {
    macro_rules! checkpoint {
        () => {
            if let Some(state) = check_stop(cancelled, started) {
                return stopped(state);
            }
        };
    }
    let unavailable = || DependencyObservation::empty(DependencyState::Unavailable);
    let wide: Vec<u16> = record.full_name.encode_utf16().chain([0]).collect();
    let mut reference: *mut _PACKAGE_INFO_REFERENCE = null_mut();
    // SAFETY: the validated full name is NUL-terminated; reserved is zero and output is writable.
    let status = unsafe { OpenPackageInfoByFullName(wide.as_ptr(), 0, &mut reference) };
    let guard = if status == ERROR_SUCCESS && !reference.is_null() {
        Some(PackageRef(reference))
    } else {
        None
    };
    checkpoint!();
    let Some(guard) = guard else {
        return unavailable();
    };
    let mut size = 0_u32;
    let mut count = 0_u32;
    // SAFETY: null buffer requests size only; out parameters and reference are valid.
    let status = unsafe { GetPackageInfo(guard.0, FILTERS, &mut size, null_mut(), &mut count) };
    checkpoint!();
    if status == ERROR_SUCCESS && size == 0 && count == 0 {
        return DependencyObservation::empty(DependencyState::Ready);
    }
    if status != ERROR_INSUFFICIENT_BUFFER || size == 0 {
        return unavailable();
    }
    if size as usize > MAX_BUFFER || count > MAX_DEPENDENCIES {
        return stopped(DependencyState::Partial);
    }
    let words = (size as usize).div_ceil(size_of::<usize>());
    let mut buffer = vec![0_usize; words];
    let capacity = size_of_val(buffer.as_slice());
    // SAFETY: buffer is initialized, aligned, writable, and its byte capacity covers size.
    let status = unsafe {
        GetPackageInfo(
            guard.0,
            FILTERS,
            &mut size,
            buffer.as_mut_ptr().cast(),
            &mut count,
        )
    };
    checkpoint!();
    if status == ERROR_INSUFFICIENT_BUFFER {
        return stopped(DependencyState::Partial);
    }
    if status != ERROR_SUCCESS || size as usize > capacity {
        return unavailable();
    }
    if count > MAX_DEPENDENCIES {
        return stopped(DependencyState::Partial);
    }
    let used = size as usize;
    let Some(records_bytes) = (count as usize).checked_mul(size_of::<PACKAGE_INFO>()) else {
        return unavailable();
    };
    if records_bytes > used {
        return unavailable();
    }
    // SAFETY: `buffer` is initialized and alive; `used` was checked against its byte capacity.
    let bytes = unsafe { std::slice::from_raw_parts(buffer.as_ptr().cast::<u8>(), used) };
    collect_records(&record.full_name, count, cancelled, started, |index| {
        parse_entry(bytes, records_bytes, index as usize).ok_or(())
    })
}

/// Validate every returned pointer before reading only the two identity fields.
fn parse_entry(bytes: &[u8], records_bytes: usize, index: usize) -> Option<RawDependency> {
    let offset = index.checked_mul(size_of::<PACKAGE_INFO>())?;
    if offset.checked_add(size_of::<PACKAGE_INFO>())? > records_bytes || records_bytes > bytes.len()
    {
        return None;
    }
    // SAFETY: the full structure lies within the initialized slice. PACKAGE_INFO is a C POD
    // with integer and pointer fields; read_unaligned handles its packed Windows layout.
    let info = unsafe { read_unaligned(bytes.as_ptr().add(offset).cast::<PACKAGE_INFO>()) };
    let family = read_identity(bytes, records_bytes, info.packageFamilyName as usize, 64)?;
    let full = read_identity(bytes, records_bytes, info.packageFullName as usize, 127)?;
    Some(RawDependency {
        family,
        full,
        flags: info.flags,
    })
}

fn read_identity(
    bytes: &[u8],
    records_bytes: usize,
    address: usize,
    max_units: usize,
) -> Option<String> {
    let start = address.checked_sub(bytes.as_ptr() as usize)?;
    if start < records_bytes || start % 2 != 0 || start >= bytes.len() {
        return None;
    }
    let mut units = Vec::new();
    for index in 0..=max_units {
        let offset = start.checked_add(index.checked_mul(2)?)?;
        let pair = bytes.get(offset..offset.checked_add(2)?)?;
        let unit = u16::from_ne_bytes([pair[0], pair[1]]);
        if unit == 0 {
            return String::from_utf16(&units).ok();
        }
        if index == max_units {
            return None;
        }
        units.push(unit);
    }
    None
}

#[cfg(test)]
mod tests;
