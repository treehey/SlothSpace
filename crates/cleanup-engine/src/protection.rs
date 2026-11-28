//! Centralized, lexical Windows path protection.
//!
//! A later executor must re-open and verify handles to address races. Lexical checks here are an
//! early plan-time deny layer and deliberately fail closed for ambiguous paths.

/// Whether a candidate path is blocked by Space Guard.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProtectionStatus {
    /// The path is outside configured protected roots.
    Allowed,
    /// The path is protected or cannot be safely interpreted.
    Blocked,
}

/// Explainable Space Guard result.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProtectionDecision {
    /// Allow or block status.
    pub status: ProtectionStatus,
    /// Stable human-readable reason suitable for logs and preview UI.
    pub reason: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct ProtectedTree {
    path: String,
    reason: String,
}

/// Testable system protection policy. Construction takes explicit Windows locations rather than
/// reading environment variables or the registry.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProtectionPolicy {
    fail_closed_reason: Option<String>,
    exact_paths: Vec<ProtectedTree>,
    protected_trees: Vec<ProtectedTree>,
}

impl ProtectionPolicy {
    /// Block every target when the trusted system-location adapter is unavailable.
    ///
    /// A cleanup session may show a failed preview in this state, but it must never fall back to
    /// guessed drive-letter paths or environment variables.
    pub fn deny_all(reason: impl Into<String>) -> Self {
        Self {
            fail_closed_reason: Some(reason.into()),
            exact_paths: Vec::new(),
            protected_trees: Vec::new(),
        }
    }

    /// Build conservative defaults from locations supplied by a trusted future adapter.
    pub fn windows_defaults(
        windows: &str,
        program_files: &str,
        program_files_x86: &str,
        program_data: &str,
    ) -> Self {
        let windows = normalize_trusted_root(windows);
        let program_files = normalize_trusted_root(program_files);
        let program_files_x86 = normalize_trusted_root(program_files_x86);
        let program_data = normalize_trusted_root(program_data);
        let drive_root = windows.get(..3).unwrap_or(&windows).to_owned();

        Self {
            fail_closed_reason: None,
            exact_paths: vec![ProtectedTree {
                path: drive_root.clone(),
                reason: "volume roots cannot be cleanup targets".into(),
            }],
            protected_trees: vec![
                ProtectedTree {
                    path: windows,
                    reason: "Windows system directory".into(),
                },
                ProtectedTree {
                    path: program_files,
                    reason: "installed application location requires official uninstall".into(),
                },
                ProtectedTree {
                    path: program_files_x86,
                    reason: "installed 32-bit application location requires official uninstall"
                        .into(),
                },
                ProtectedTree {
                    path: program_data,
                    reason: "application and shared program data is outside M3 scope".into(),
                },
                ProtectedTree {
                    path: format!(
                        r"{}\system volume information",
                        drive_root.trim_end_matches('\\')
                    ),
                    reason: "system volume metadata".into(),
                },
                ProtectedTree {
                    path: format!(r"{}\$recycle.bin", drive_root.trim_end_matches('\\')),
                    reason: "Recycle Bin internals".into(),
                },
            ],
        }
    }

    /// Classify a candidate without touching the filesystem.
    pub fn classify(&self, candidate: &str) -> ProtectionDecision {
        if let Some(reason) = &self.fail_closed_reason {
            return ProtectionDecision {
                status: ProtectionStatus::Blocked,
                reason: reason.clone(),
            };
        }
        let Some(candidate) = normalize_candidate(candidate) else {
            return ProtectionDecision {
                status: ProtectionStatus::Blocked,
                reason: "path is relative, device-scoped, or contains parent traversal".into(),
            };
        };

        if candidate.len() == 3 && candidate.ends_with(r":\") {
            return ProtectionDecision {
                status: ProtectionStatus::Blocked,
                reason: "volume roots cannot be cleanup targets".into(),
            };
        }

        if let Some(item) = self.exact_paths.iter().find(|item| item.path == candidate) {
            return ProtectionDecision {
                status: ProtectionStatus::Blocked,
                reason: item.reason.clone(),
            };
        }
        if let Some(item) = self
            .protected_trees
            .iter()
            .find(|item| is_same_or_descendant(&candidate, &item.path))
        {
            return ProtectionDecision {
                status: ProtectionStatus::Blocked,
                reason: item.reason.clone(),
            };
        }

        ProtectionDecision {
            status: ProtectionStatus::Allowed,
            reason: "path is outside configured protected roots".into(),
        }
    }
}

pub(crate) fn normalized_for_comparison(path: &str) -> Option<String> {
    normalize_candidate(path)
}

pub(crate) fn is_same_or_descendant(candidate: &str, parent: &str) -> bool {
    candidate == parent
        || candidate
            .strip_prefix(parent)
            .is_some_and(|remainder| remainder.starts_with('\\'))
}

fn normalize_trusted_root(path: &str) -> String {
    path.replace('/', "\\")
        .trim_end_matches('\\')
        .to_lowercase()
}

fn normalize_candidate(path: &str) -> Option<String> {
    let replaced = path.replace('/', "\\");
    let path = replaced.strip_prefix(r"\\?\").unwrap_or(&replaced);
    if path.starts_with(r"\\.\") || path.starts_with(r"\\") {
        return None;
    }
    let bytes = path.as_bytes();
    if bytes.len() < 3 || !bytes[0].is_ascii_alphabetic() || bytes[1] != b':' || bytes[2] != b'\\' {
        return None;
    }

    let mut components = Vec::new();
    for component in path[3..].split('\\') {
        match component {
            "" | "." => {}
            ".." => return None,
            value if has_disallowed_component_syntax(value) => return None,
            value => components.push(value),
        }
    }
    let mut normalized = path[..3].to_lowercase();
    normalized.push_str(&components.join("\\").to_lowercase());
    if normalized.len() > 3 {
        normalized = normalized.trim_end_matches('\\').to_owned();
    }
    Some(normalized)
}

fn has_disallowed_component_syntax(component: &str) -> bool {
    let has_control_or_stream = component
        .chars()
        .any(|character| character <= '\u{1f}' || character == ':');
    let has_trimmed_suffix = component.ends_with(' ') || component.ends_with('.');
    let device_stem = component
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase();
    let is_reserved_device = matches!(
        device_stem.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "CLOCK$"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    );

    has_control_or_stream || has_trimmed_suffix || is_reserved_device
}

#[cfg(test)]
mod tests {
    use super::*;

    fn policy() -> ProtectionPolicy {
        ProtectionPolicy::windows_defaults(
            r"C:\Windows",
            r"C:\Program Files",
            r"C:\Program Files (x86)",
            r"C:\ProgramData",
        )
    }

    #[test]
    fn blocks_system_directories_case_insensitively() {
        let decision = policy().classify(r"c:/WINDOWS/System32/drivers");
        assert_eq!(decision.status, ProtectionStatus::Blocked);
        assert_eq!(decision.reason, "Windows system directory");
    }

    #[test]
    fn uses_component_boundaries_not_string_prefixes() {
        assert_eq!(
            policy().classify(r"C:\Windows.old\archive").status,
            ProtectionStatus::Allowed
        );
    }

    #[test]
    fn blocks_application_and_program_data_roots_until_m4_classifies_them() {
        assert_eq!(
            policy()
                .classify(r"C:\Program Files\Sample App\cache.bin")
                .status,
            ProtectionStatus::Blocked
        );
        assert_eq!(
            policy()
                .classify(r"C:\Program Files (x86)\Sample App\data.bin")
                .status,
            ProtectionStatus::Blocked
        );
        assert_eq!(
            policy()
                .classify(r"C:\ProgramData\Sample App\state.db")
                .status,
            ProtectionStatus::Blocked
        );
    }

    #[test]
    fn fails_closed_for_parent_traversal_and_device_paths() {
        assert_eq!(
            policy().classify(r"C:\Users\A\..\..\Windows").status,
            ProtectionStatus::Blocked
        );
        assert_eq!(
            policy().classify(r"\\.\PhysicalDrive0").status,
            ProtectionStatus::Blocked
        );
    }

    #[test]
    fn protects_drive_root_without_protecting_whole_drive() {
        assert_eq!(policy().classify(r"C:\").status, ProtectionStatus::Blocked);
        assert_eq!(policy().classify(r"D:\").status, ProtectionStatus::Blocked);
        assert_eq!(
            policy().classify(r"C:\Users\A\Downloads\old.zip").status,
            ProtectionStatus::Allowed
        );
    }

    #[test]
    fn fails_closed_for_alternate_data_stream_syntax() {
        assert_eq!(
            policy().classify(r"C:\Users\A\note.txt:secret").status,
            ProtectionStatus::Blocked
        );
    }

    #[test]
    fn fails_closed_for_win32_ambiguous_components() {
        assert_eq!(
            policy().classify(r"C:\Windows \System32").status,
            ProtectionStatus::Blocked
        );
        assert_eq!(
            policy().classify(r"C:\Users\A\CON.txt").status,
            ProtectionStatus::Blocked
        );
    }

    #[test]
    fn deny_all_never_falls_back_to_a_guessed_system_drive() {
        let policy = ProtectionPolicy::deny_all("trusted system locations unavailable");
        let decision = policy.classify(r"D:\Fixture\old.zip");
        assert_eq!(decision.status, ProtectionStatus::Blocked);
        assert_eq!(decision.reason, "trusted system locations unavailable");
    }
}
