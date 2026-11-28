//! 固定 Uninstall 路径的 Win32 读取；所有 handle 由 RAII 关闭。

use std::collections::HashSet;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, Ordering};

use windows_sys::Win32::Foundation::{
    ERROR_ACCESS_DENIED, ERROR_FILE_NOT_FOUND, ERROR_MORE_DATA, ERROR_NO_MORE_ITEMS, ERROR_SUCCESS,
};
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW, RegQueryValueExW, HKEY,
    HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_32KEY, KEY_WOW64_64KEY,
    RRF_NOEXPAND, RRF_RT_REG_DWORD, RRF_RT_REG_EXPAND_SZ, RRF_RT_REG_SZ,
};

use crate::application_catalog::registry::{
    RawRegistryRecord, RegistryBitnessView, RegistryHive, RegistrySourceCompleteness,
    RegistrySourceIssue, RegistryViewObservation, MAX_REGISTRY_ISSUES_PER_VIEW,
    MAX_REGISTRY_KEYS_PER_VIEW, MAX_STRING_FIELD_LEN, UNINSTALL_KEY_PATH,
};

pub(super) struct ReadKey(pub(super) HKEY);

impl Drop for ReadKey {
    fn drop(&mut self) {
        // SAFETY: 仅拥有 RegOpenKeyExW 成功返回的 handle，每个 handle 关闭一次。
        unsafe { RegCloseKey(self.0) };
    }
}

pub(super) fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(Some(0)).collect()
}

pub(super) fn open_key(
    parent: HKEY,
    path: &[u16],
    view: RegistryBitnessView,
) -> Result<ReadKey, u32> {
    let mut key = null_mut();
    let alternate_view = match view {
        RegistryBitnessView::View64 => KEY_WOW64_64KEY,
        RegistryBitnessView::View32 => KEY_WOW64_32KEY,
    };
    // SAFETY: path 是 NUL 结尾的 owned buffer；只请求 KEY_READ。
    let status = unsafe {
        RegOpenKeyExW(
            parent,
            path.as_ptr(),
            0,
            KEY_READ | alternate_view,
            &mut key,
        )
    };
    if status == ERROR_SUCCESS {
        Ok(ReadKey(key))
    } else {
        Err(status)
    }
}

fn issue(observation: &mut RegistryViewObservation, value: RegistrySourceIssue) {
    observation.completeness = RegistrySourceCompleteness::Partial;
    if observation.issues.len() < MAX_REGISTRY_ISSUES_PER_VIEW {
        observation.issues.push(value);
    }
}

fn read_if_not_cancelled<T>(cancelled: &AtomicBool, read: impl FnOnce() -> T) -> Option<T> {
    if cancelled.load(Ordering::Relaxed) {
        return None;
    }
    let value = read();
    (!cancelled.load(Ordering::Relaxed)).then_some(value)
}

fn record_new_key(
    seen: &mut HashSet<String>,
    key_name: &str,
    observation: &mut RegistryViewObservation,
) -> bool {
    if seen.insert(key_name.to_ascii_lowercase()) {
        true
    } else {
        issue(
            observation,
            RegistrySourceIssue::DuplicateKey {
                hive: observation.hive,
                view: observation.view,
            },
        );
        false
    }
}

pub(super) fn decode_field(units: &[u16], byte_length: u32) -> Option<String> {
    let length = usize::try_from(byte_length).ok()?;
    if length % 2 != 0 || length < 2 || length / 2 > units.len() {
        return None;
    }
    let slice = &units[..length / 2];
    if slice.last() != Some(&0) || slice[..slice.len() - 1].contains(&0) {
        return None;
    }
    let text = String::from_utf16(&slice[..slice.len() - 1]).ok()?;
    (!text.chars().any(char::is_control)).then_some(text)
}

fn string_field(
    key: &ReadKey,
    name: &'static str,
    key_name: &str,
    observation: &mut RegistryViewObservation,
) -> Option<String> {
    let field = wide(name);
    let mut buffer = [0_u16; MAX_STRING_FIELD_LEN + 1];
    let mut bytes = (buffer.len() * 2) as u32;
    // SAFETY: 固定 buffer 的字节长度与 pcbData 一致；不展开 REG_EXPAND_SZ。
    let status = unsafe {
        RegGetValueW(
            key.0,
            null(),
            field.as_ptr(),
            RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ | RRF_NOEXPAND,
            null_mut(),
            buffer.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    decode_string_result(status, &buffer, bytes, name, key_name, observation)
}

fn decode_string_result(
    status: u32,
    buffer: &[u16],
    bytes: u32,
    name: &'static str,
    key_name: &str,
    observation: &mut RegistryViewObservation,
) -> Option<String> {
    if status == ERROR_FILE_NOT_FOUND {
        return None;
    }
    if status == ERROR_SUCCESS {
        if let Some(value) = decode_field(buffer, bytes) {
            return Some(value);
        }
    }
    // 结构字段绝不截断后继续使用，避免变成另一个有效路径或身份。
    issue(
        observation,
        if status == ERROR_MORE_DATA {
            RegistrySourceIssue::FieldTruncated {
                key_name: key_name.into(),
                field: name,
                max_len: MAX_STRING_FIELD_LEN,
            }
        } else if status == ERROR_SUCCESS {
            RegistrySourceIssue::InvalidFieldValue {
                key_name: key_name.into(),
                field: name,
            }
        } else {
            RegistrySourceIssue::FieldReadError {
                key_name: key_name.into(),
                field: name,
                status,
            }
        },
    );
    None
}

fn dword_field(
    key: &ReadKey,
    name: &'static str,
    key_name: &str,
    observation: &mut RegistryViewObservation,
) -> Option<u32> {
    let field = wide(name);
    let mut value = 0_u32;
    let mut bytes = 4;
    // SAFETY: value 是对齐的 4-byte u32，严格限制 REG_DWORD。
    let status = unsafe {
        RegGetValueW(
            key.0,
            null(),
            field.as_ptr(),
            RRF_RT_REG_DWORD,
            null_mut(),
            (&mut value as *mut u32).cast(),
            &mut bytes,
        )
    };
    decode_dword_result(status, value, bytes, name, key_name, observation)
}

fn decode_dword_result(
    status: u32,
    value: u32,
    bytes: u32,
    name: &'static str,
    key_name: &str,
    observation: &mut RegistryViewObservation,
) -> Option<u32> {
    match status {
        ERROR_SUCCESS if bytes == 4 => Some(value),
        ERROR_FILE_NOT_FOUND => None,
        _ => {
            issue(
                observation,
                if status == ERROR_SUCCESS {
                    RegistrySourceIssue::InvalidFieldValue {
                        key_name: key_name.into(),
                        field: name,
                    }
                } else {
                    RegistrySourceIssue::FieldReadError {
                        key_name: key_name.into(),
                        field: name,
                        status,
                    }
                },
            );
            None
        }
    }
}

fn value_exists(
    key: &ReadKey,
    name: &'static str,
    key_name: &str,
    observation: &mut RegistryViewObservation,
) -> bool {
    let field = wide(name);
    // SAFETY: 只查询字段是否存在，不申请、读取或记录卸载命令正文。
    let status = unsafe {
        RegQueryValueExW(
            key.0,
            field.as_ptr(),
            null(),
            null_mut(),
            null_mut(),
            null_mut(),
        )
    };
    value_exists_from_status(status, name, key_name, observation)
}

fn value_exists_from_status(
    status: u32,
    name: &'static str,
    key_name: &str,
    observation: &mut RegistryViewObservation,
) -> bool {
    match status {
        ERROR_SUCCESS => true,
        ERROR_FILE_NOT_FOUND => false,
        _ => {
            issue(
                observation,
                RegistrySourceIssue::FieldReadError {
                    key_name: key_name.into(),
                    field: name,
                    status,
                },
            );
            false
        }
    }
}

pub(crate) fn read_uninstall_view(
    hive: RegistryHive,
    view: RegistryBitnessView,
    cancelled: &AtomicBool,
) -> RegistryViewObservation {
    if cancelled.load(Ordering::Relaxed) {
        return RegistryViewObservation::cancelled(hive, view);
    }
    let mut observation = RegistryViewObservation {
        hive,
        view,
        records: Vec::new(),
        issues: Vec::new(),
        completeness: RegistrySourceCompleteness::Complete,
    };
    let root = match hive {
        RegistryHive::LocalMachine => HKEY_LOCAL_MACHINE,
        RegistryHive::CurrentUser => HKEY_CURRENT_USER,
    };
    let parent = match open_key(root, &wide(UNINSTALL_KEY_PATH), view) {
        Ok(key) => key,
        Err(ERROR_FILE_NOT_FOUND) => return observation,
        Err(ERROR_ACCESS_DENIED) => return RegistryViewObservation::access_denied(hive, view),
        Err(_) => return RegistryViewObservation::unsupported(hive, view),
    };
    let mut seen = HashSet::new();
    for index in 0..=MAX_REGISTRY_KEYS_PER_VIEW {
        if cancelled.load(Ordering::Relaxed) {
            observation.completeness = RegistrySourceCompleteness::Cancelled;
            observation.records.clear();
            return observation;
        }
        let mut name_buffer = [0_u16; 256];
        let mut name_length = name_buffer.len() as u32;
        // SAFETY: buffer 有 256 UTF-16 units；可选输出为 null。
        let status = unsafe {
            RegEnumKeyExW(
                parent.0,
                index,
                name_buffer.as_mut_ptr(),
                &mut name_length,
                null(),
                null_mut(),
                null_mut(),
                null_mut(),
            )
        };
        if cancelled.load(Ordering::Relaxed) {
            return RegistryViewObservation::cancelled(hive, view);
        }
        if status == ERROR_NO_MORE_ITEMS {
            return observation;
        }
        if index == MAX_REGISTRY_KEYS_PER_VIEW {
            issue(
                &mut observation,
                RegistrySourceIssue::KeyReadError {
                    hive,
                    view,
                    key_name: String::new(),
                },
            );
            return observation;
        }
        if status != ERROR_SUCCESS || name_length as usize >= name_buffer.len() {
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
        let Ok(key_name) = String::from_utf16(&name_buffer[..name_length as usize]) else {
            issue(
                &mut observation,
                RegistrySourceIssue::InvalidFieldValue {
                    key_name: String::new(),
                    field: "keyName",
                },
            );
            continue;
        };
        if !record_new_key(&mut seen, &key_name, &mut observation) {
            continue;
        }
        let key = match open_key(parent.0, &wide(&key_name), view) {
            Ok(key) => key,
            Err(_) => {
                issue(
                    &mut observation,
                    RegistrySourceIssue::KeyReadError {
                        hive,
                        view,
                        key_name,
                    },
                );
                continue;
            }
        };
        // Native calls are synchronous. Check between fields so cancellation does not start
        // another query after the current one returns.
        macro_rules! checked_field {
            ($read:expr) => {{
                match read_if_not_cancelled(cancelled, || $read) {
                    Some(value) => value,
                    None => return RegistryViewObservation::cancelled(hive, view),
                }
            }};
        }
        let record = RawRegistryRecord {
            display_name: checked_field!(string_field(
                &key,
                "DisplayName",
                &key_name,
                &mut observation
            )),
            display_version: checked_field!(string_field(
                &key,
                "DisplayVersion",
                &key_name,
                &mut observation
            )),
            publisher: checked_field!(string_field(&key, "Publisher", &key_name, &mut observation)),
            install_location: checked_field!(string_field(
                &key,
                "InstallLocation",
                &key_name,
                &mut observation
            )),
            display_icon_path: checked_field!(string_field(
                &key,
                "DisplayIcon",
                &key_name,
                &mut observation
            )),
            windows_installer: checked_field!(dword_field(
                &key,
                "WindowsInstaller",
                &key_name,
                &mut observation
            )),
            system_component: checked_field!(dword_field(
                &key,
                "SystemComponent",
                &key_name,
                &mut observation
            )),
            release_type: checked_field!(string_field(
                &key,
                "ReleaseType",
                &key_name,
                &mut observation
            )),
            parent_key_name: checked_field!(string_field(
                &key,
                "ParentKeyName",
                &key_name,
                &mut observation
            )),
            estimated_size_kib: checked_field!(dword_field(
                &key,
                "EstimatedSize",
                &key_name,
                &mut observation
            )),
            has_uninstall_string: checked_field!(value_exists(
                &key,
                "UninstallString",
                &key_name,
                &mut observation,
            )),
            has_quiet_uninstall_string: checked_field!(value_exists(
                &key,
                "QuietUninstallString",
                &key_name,
                &mut observation,
            )),
            key_name,
        };
        observation.records.push(record);
    }
    observation
}

#[cfg(test)]
mod tests {
    use super::*;

    fn empty_observation() -> RegistryViewObservation {
        RegistryViewObservation {
            hive: RegistryHive::CurrentUser,
            view: RegistryBitnessView::View64,
            records: vec![],
            issues: vec![],
            completeness: RegistrySourceCompleteness::Complete,
        }
    }

    #[test]
    fn duplicate_keys_degrade_one_view_without_exposing_names() {
        let mut observation = empty_observation();
        let mut seen = HashSet::new();
        assert!(record_new_key(&mut seen, "FixtureApp", &mut observation));
        assert!(!record_new_key(&mut seen, "fixtureapp", &mut observation));
        assert_eq!(
            observation.completeness,
            RegistrySourceCompleteness::Partial
        );
        assert!(matches!(
            observation.issues.as_slice(),
            [RegistrySourceIssue::DuplicateKey {
                hive: RegistryHive::CurrentUser,
                view: RegistryBitnessView::View64
            }]
        ));
        assert!(!format!("{:?}", observation.issues).contains("FixtureApp"));
        assert!(record_new_key(&mut seen, "应用", &mut observation));
        assert!(!record_new_key(&mut seen, "应用", &mut observation));
        let mut other_view = empty_observation();
        let mut other_seen = HashSet::new();
        assert!(record_new_key(
            &mut other_seen,
            "fixtureapp",
            &mut other_view
        ));
        assert_eq!(
            other_view.completeness,
            RegistrySourceCompleteness::Complete
        );
    }

    #[test]
    fn registry_field_results_keep_unicode_and_fail_closed_on_hostile_values() {
        let mut observation = empty_observation();
        let unicode: Vec<u16> = "C:\\应用\\工具".encode_utf16().chain(Some(0)).collect();
        assert_eq!(
            decode_string_result(
                ERROR_SUCCESS,
                &unicode,
                (unicode.len() * 2) as u32,
                "InstallLocation",
                "fixture",
                &mut observation
            )
            .as_deref(),
            Some("C:\\应用\\工具")
        );
        assert_eq!(
            decode_string_result(
                ERROR_FILE_NOT_FOUND,
                &[],
                0,
                "InstallLocation",
                "fixture",
                &mut observation
            ),
            None
        );
        assert_eq!(
            observation.completeness,
            RegistrySourceCompleteness::Complete
        );
        let oversized: Vec<u16> = "A"
            .repeat(MAX_STRING_FIELD_LEN)
            .encode_utf16()
            .chain(Some(0))
            .collect();
        assert_eq!(
            decode_string_result(
                ERROR_MORE_DATA,
                &oversized,
                (oversized.len() * 2 + 2) as u32,
                "InstallLocation",
                "fixture",
                &mut observation
            ),
            None
        );
        assert!(matches!(
            observation.issues.last(),
            Some(RegistrySourceIssue::FieldTruncated { .. })
        ));
        assert_eq!(
            observation.completeness,
            RegistrySourceCompleteness::Partial
        );
        for (status, buffer, bytes) in [
            (ERROR_SUCCESS, vec![0xd800, 0], 4),
            (ERROR_SUCCESS, vec![65, 0, 66, 0], 8),
            (ERROR_ACCESS_DENIED, vec![65, 0], 4),
        ] {
            assert_eq!(
                decode_string_result(
                    status,
                    &buffer,
                    bytes,
                    "InstallLocation",
                    "fixture",
                    &mut observation
                ),
                None
            );
            if status == ERROR_SUCCESS {
                assert!(matches!(
                    observation.issues.last(),
                    Some(RegistrySourceIssue::InvalidFieldValue { .. })
                ));
            } else {
                assert!(
                    matches!(observation.issues.last(), Some(RegistrySourceIssue::FieldReadError { status: actual, .. }) if *actual == status)
                );
            }
        }
    }

    #[test]
    fn registry_dword_results_reject_bad_type_and_length() {
        use windows_sys::Win32::Foundation::ERROR_UNSUPPORTED_TYPE;
        let mut observation = empty_observation();
        assert_eq!(
            decode_dword_result(
                ERROR_SUCCESS,
                1,
                4,
                "SystemComponent",
                "fixture",
                &mut observation
            ),
            Some(1)
        );
        assert_eq!(
            decode_dword_result(
                ERROR_FILE_NOT_FOUND,
                0,
                0,
                "SystemComponent",
                "fixture",
                &mut observation
            ),
            None
        );
        assert_eq!(
            observation.completeness,
            RegistrySourceCompleteness::Complete
        );
        for (status, bytes) in [
            (ERROR_SUCCESS, 2),
            (ERROR_UNSUPPORTED_TYPE, 4),
            (ERROR_ACCESS_DENIED, 4),
        ] {
            assert_eq!(
                decode_dword_result(
                    status,
                    1,
                    bytes,
                    "SystemComponent",
                    "fixture",
                    &mut observation
                ),
                None
            );
            if status == ERROR_SUCCESS {
                assert!(matches!(
                    observation.issues.last(),
                    Some(RegistrySourceIssue::InvalidFieldValue { .. })
                ));
            } else {
                assert!(
                    matches!(observation.issues.last(), Some(RegistrySourceIssue::FieldReadError { status: actual, .. }) if *actual == status)
                );
            }
        }
        assert_eq!(
            observation.completeness,
            RegistrySourceCompleteness::Partial
        );
    }

    #[test]
    fn field_cancellation_discards_result_and_prevents_later_queries() {
        let cancelled = AtomicBool::new(false);
        assert_eq!(read_if_not_cancelled(&cancelled, || 1), Some(1));
        assert_eq!(
            read_if_not_cancelled(&cancelled, || {
                cancelled.store(true, Ordering::Relaxed);
                2
            }),
            None
        );
        assert_eq!(
            read_if_not_cancelled(&cancelled, || {
                panic!("a query must not start after cancellation")
            }),
            None::<()>
        );
    }

    #[test]
    fn uninstall_presence_query_distinguishes_missing_from_failure() {
        let mut observation = RegistryViewObservation {
            hive: RegistryHive::CurrentUser,
            view: RegistryBitnessView::View64,
            records: vec![],
            issues: vec![],
            completeness: RegistrySourceCompleteness::Complete,
        };
        assert!(value_exists_from_status(
            ERROR_SUCCESS,
            "UninstallString",
            "fixture",
            &mut observation
        ));
        assert!(!value_exists_from_status(
            ERROR_FILE_NOT_FOUND,
            "UninstallString",
            "fixture",
            &mut observation
        ));
        assert_eq!(
            observation.completeness,
            RegistrySourceCompleteness::Complete
        );
        assert!(!value_exists_from_status(
            ERROR_ACCESS_DENIED,
            "UninstallString",
            "fixture",
            &mut observation
        ));
        assert_eq!(
            observation.completeness,
            RegistrySourceCompleteness::Partial
        );
        assert_eq!(observation.issues.len(), 1);
    }

    #[test]
    fn field_decoder_rejects_truncation_invalid_utf16_and_embedded_nul() {
        assert_eq!(decode_field(&[65, 0], 4), Some("A".into()));
        assert_eq!(decode_field(&[65], 2), None);
        assert_eq!(decode_field(&[65, 0], 3), None);
        assert_eq!(decode_field(&[65, 0, 66, 0], 8), None);
        assert_eq!(decode_field(&[0xd800, 0], 4), None);
        assert_eq!(decode_field(&[10, 0], 4), None);
    }

    #[test]
    fn diagnostic_storage_is_bounded_without_changing_partial_state() {
        let mut observation = RegistryViewObservation {
            hive: RegistryHive::CurrentUser,
            view: RegistryBitnessView::View64,
            records: vec![],
            issues: vec![],
            completeness: RegistrySourceCompleteness::Complete,
        };
        for _ in 0..100 {
            issue(&mut observation, RegistrySourceIssue::Cancelled);
        }
        assert_eq!(observation.issues.len(), MAX_REGISTRY_ISSUES_PER_VIEW);
        assert_eq!(
            observation.completeness,
            RegistrySourceCompleteness::Partial
        );
    }
}
