//! Fixed App Paths enumeration. No PATH/DropTarget/command values are read or executed.

use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, Ordering};

use windows_sys::Win32::Foundation::{
    ERROR_ACCESS_DENIED, ERROR_FILE_NOT_FOUND, ERROR_NO_MORE_ITEMS, ERROR_SUCCESS,
};
use windows_sys::Win32::System::Registry::{
    RegEnumKeyExW, RegGetValueW, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_NOEXPAND,
    RRF_RT_REG_EXPAND_SZ, RRF_RT_REG_SZ,
};

use super::application_registry::{decode_field, open_key, wide};
use crate::application_catalog::app_paths_registry::{
    app_path_target_key, AppPathsRegistryView, RawAppPathRecord, APP_PATHS_KEY_PATH,
    MAX_APP_PATHS_ISSUES_PER_VIEW, MAX_APP_PATHS_PER_VIEW,
};
use crate::application_catalog::registry::{
    RegistryBitnessView, RegistryHive, RegistrySourceCompleteness, RegistrySourceIssue,
    MAX_STRING_FIELD_LEN,
};

fn issue(observation: &mut AppPathsRegistryView, value: RegistrySourceIssue) {
    observation.completeness = RegistrySourceCompleteness::Partial;
    if observation.issues.len() < MAX_APP_PATHS_ISSUES_PER_VIEW {
        observation.issues.push(value);
    }
}

pub(crate) fn read_app_paths_view(
    hive: RegistryHive,
    view: RegistryBitnessView,
    cancelled: &AtomicBool,
) -> AppPathsRegistryView {
    let mut observation = AppPathsRegistryView {
        hive,
        view,
        records: vec![],
        issues: vec![],
        completeness: RegistrySourceCompleteness::Complete,
    };
    if cancelled.load(Ordering::Relaxed) {
        observation.completeness = RegistrySourceCompleteness::Cancelled;
        return observation;
    }
    let root = match hive {
        RegistryHive::LocalMachine => HKEY_LOCAL_MACHINE,
        RegistryHive::CurrentUser => HKEY_CURRENT_USER,
    };
    let parent = match open_key(root, &wide(APP_PATHS_KEY_PATH), view) {
        Ok(key) => key,
        Err(ERROR_FILE_NOT_FOUND) => return observation,
        Err(code) => {
            observation.completeness = RegistrySourceCompleteness::Unavailable;
            observation.issues.push(if code == ERROR_ACCESS_DENIED {
                RegistrySourceIssue::AccessDenied { hive, view }
            } else {
                RegistrySourceIssue::ViewUnsupported { hive, view }
            });
            return observation;
        }
    };
    for index in 0..=MAX_APP_PATHS_PER_VIEW {
        if cancelled.load(Ordering::Relaxed) {
            observation.completeness = RegistrySourceCompleteness::Cancelled;
            observation.records.clear();
            return observation;
        }
        let mut name = [0_u16; 256];
        let mut length = name.len() as u32;
        // SAFETY: fixed, valid buffer; optional outputs are null; parent handle is owned.
        let status = unsafe {
            RegEnumKeyExW(
                parent.0,
                index,
                name.as_mut_ptr(),
                &mut length,
                null(),
                null_mut(),
                null_mut(),
                null_mut(),
            )
        };
        if status == ERROR_NO_MORE_ITEMS {
            return observation;
        }
        if index == MAX_APP_PATHS_PER_VIEW
            || status != ERROR_SUCCESS
            || length as usize >= name.len()
        {
            issue(
                &mut observation,
                RegistrySourceIssue::KeyReadError {
                    hive,
                    view,
                    key_name: String::new(),
                },
            );
            if index == MAX_APP_PATHS_PER_VIEW {
                break;
            }
            continue;
        }
        let Ok(executable_name) = String::from_utf16(&name[..length as usize]) else {
            issue(
                &mut observation,
                RegistrySourceIssue::InvalidFieldValue {
                    key_name: String::new(),
                    field: "keyName",
                },
            );
            continue;
        };
        // Do not use arbitrary key names as registry subpaths.
        if executable_name.is_empty()
            || executable_name.contains(['\\', '/', '\0'])
            || executable_name.chars().any(char::is_control)
        {
            issue(
                &mut observation,
                RegistrySourceIssue::InvalidFieldValue {
                    key_name: String::new(),
                    field: "keyName",
                },
            );
            continue;
        }
        let key = match open_key(parent.0, &wide(&executable_name), view) {
            Ok(key) => key,
            Err(_) => {
                issue(
                    &mut observation,
                    RegistrySourceIssue::KeyReadError {
                        hive,
                        view,
                        key_name: String::new(),
                    },
                );
                continue;
            }
        };
        let mut buffer = [0_u16; MAX_STRING_FIELD_LEN + 1];
        let mut bytes = (buffer.len() * 2) as u32;
        // SAFETY: null value name reads only (Default), with a fixed byte-sized buffer.
        // REG_EXPAND_SZ remains literal; PATH, arguments, DropTarget and COM are not consulted.
        let status = unsafe {
            RegGetValueW(
                key.0,
                null(),
                null(),
                RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ | RRF_NOEXPAND,
                null_mut(),
                buffer.as_mut_ptr().cast(),
                &mut bytes,
            )
        };
        let target = (status == ERROR_SUCCESS)
            .then(|| decode_field(&buffer, bytes))
            .flatten();
        if let Some(target_path) = target.filter(|target| app_path_target_key(target).is_some()) {
            observation.records.push(RawAppPathRecord {
                executable_name,
                target_path,
            });
        } else {
            // No raw executable name or rejected value is included in an issue.
            issue(
                &mut observation,
                RegistrySourceIssue::InvalidFieldValue {
                    key_name: String::new(),
                    field: "defaultTarget",
                },
            );
        }
    }
    observation
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn issues_remain_bounded_and_make_source_partial() {
        let mut view = AppPathsRegistryView {
            hive: RegistryHive::CurrentUser,
            view: RegistryBitnessView::View64,
            records: vec![],
            issues: vec![],
            completeness: RegistrySourceCompleteness::Complete,
        };
        for _ in 0..100 {
            issue(&mut view, RegistrySourceIssue::Cancelled);
        }
        assert_eq!(view.issues.len(), MAX_APP_PATHS_ISSUES_PER_VIEW);
        assert_eq!(view.completeness, RegistrySourceCompleteness::Partial);
    }
}
