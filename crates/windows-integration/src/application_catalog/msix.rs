//! Current-user package identity observations. Raw identities/paths never cross IPC.
//! Separate from the legacy display-only package fixture projection.

use std::sync::atomic::{AtomicBool, Ordering};

use super::registry::{local_path_comparison_key, RegistrySourceCompleteness};

/// On-demand, current-user application entries belonging to one observed package.
pub mod app_entries;
/// On-demand static package dependency observations.
pub mod dependencies;

/// Maximum current-user package observations retained/visited in a refresh.
pub const MAX_MSIX_PACKAGES: usize = 4_096;

/// Bounded, path-free source diagnostics.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct MsixIssueCounts {
    /// Activation or current-user enumeration unavailable.
    pub unavailable: u32,
    /// Enumerator failed after it was opened.
    pub enumeration: u32,
    /// Required metadata missing, malformed, or outside bounds.
    pub metadata: u32,
    /// Local package-data candidate could not be derived; no directory was probed.
    pub user_data: u32,
    /// Package count or cooperative time budget reached.
    pub budget: u32,
    /// Explicit caller cancellation.
    pub cancelled: u32,
}

impl MsixIssueCounts {
    /// Saturating event count, not a unique-package count.
    pub fn total(self) -> u32 {
        [
            self.unavailable,
            self.enumeration,
            self.metadata,
            self.user_data,
            self.budget,
            self.cancelled,
        ]
        .into_iter()
        .fold(0, u32::saturating_add)
    }
}

/// PackageManager metadata, deliberately without Debug/Serialize.
#[derive(Clone)]
pub struct MsixPackageRecord {
    /// OS-reported opaque family identity; Rust-only correlation.
    pub family_name: String,
    /// OS-reported installation identity, checked against the family.
    pub full_name: String,
    /// Bounded display name; never used as identity.
    pub display_name: String,
    /// Original install path from Package.InstalledPath; never inferred from a name.
    pub installed_path: Option<String>,
    /// Separate API-reported mutable path; this slice does not map or classify it.
    pub mutable_path: Option<String>,
    /// Unverified current-user data-root candidate; Rust-only, never an action target.
    pub user_data_root_candidate: Option<String>,
    /// Framework/shared package.
    pub is_framework: bool,
    /// Resource-only package.
    pub is_resource: bool,
    /// Bundle container.
    pub is_bundle: bool,
    /// OS signature category; not inferred from publisher/display name.
    pub is_system: bool,
    /// Development layout; excluded from this install-only slice.
    pub is_development: bool,
}

impl MsixPackageRecord {
    /// Only a conservative ordinary-package subset is eligible for install mapping.
    pub fn eligible_for_install_mapping(&self) -> bool {
        !self.is_framework
            && !self.is_resource
            && !self.is_bundle
            && !self.is_system
            && !self.is_development
            // A tilde resource ID denotes a bundle, even if metadata is contradictory.
            && self.full_name.split('_').nth(3) != Some("~")
            && validated_family_key(&self.family_name, &self.full_name).is_some()
    }
}

/// Single current-user read, not an all-users/staged/provisioned package catalog.
#[derive(Clone)]
pub struct MsixObservation {
    /// Raw Rust-only package metadata.
    pub records: Vec<MsixPackageRecord>,
    /// No raw error message or package identity is retained in diagnostics.
    pub issues: MsixIssueCounts,
    /// Completeness of this bounded metadata read, not complete app ownership.
    pub completeness: RegistrySourceCompleteness,
    /// Iterator records visited, including failed metadata observations.
    pub visited: u32,
}

/// Read current-user packages with a fixed API call; no SID/path input is accepted.
pub fn collect_current_user_packages(cancelled: &AtomicBool) -> MsixObservation {
    let empty = || MsixObservation {
        records: vec![],
        issues: MsixIssueCounts::default(),
        completeness: RegistrySourceCompleteness::Complete,
        visited: 0,
    };
    if cancelled.load(Ordering::Relaxed) {
        let mut result = empty();
        result.issues.cancelled = 1;
        result.completeness = RegistrySourceCompleteness::Cancelled;
        return result;
    }
    #[cfg(windows)]
    {
        crate::raw::read_current_user_packages(cancelled)
    }
    #[cfg(not(windows))]
    {
        let mut result = empty();
        result.issues.unavailable = 1;
        result.completeness = RegistrySourceCompleteness::Unavailable;
        result
    }
}

/// Conservative validation/correlation of API-provided opaque identities. No identity is
/// created from a display name, publisher guess, path suffix, or sanitized string.
pub fn validated_family_key(family: &str, full: &str) -> Option<String> {
    if !(17..=64).contains(&family.len()) || !(30..=127).contains(&full.len()) {
        return None;
    }
    let (name, publisher) = family.rsplit_once('_')?;
    if !(3..=50).contains(&name.len())
        || !valid_package_string(name)
        || publisher.len() != 13
        || !publisher
            .to_ascii_lowercase()
            .bytes()
            .all(|b| b.is_ascii_digit() || b"abcdefghjkmnpqrstvwxyz".contains(&b))
    {
        return None;
    }
    let parts: Vec<_> = full.split('_').collect();
    if parts.len() != 5
        || !parts[0].eq_ignore_ascii_case(name)
        || !parts[4].eq_ignore_ascii_case(publisher)
        || !matches!(
            parts[2].to_ascii_lowercase().as_str(),
            "neutral" | "x86" | "x64" | "arm" | "arm64" | "x86a64"
        )
        || parts[3].len() > 30
        || !(valid_package_string(parts[3]) || parts[3] == "~")
    {
        return None;
    }
    let version: Vec<_> = parts[1].split('.').collect();
    if version.len() != 4
        || version.iter().any(|part| {
            part.is_empty()
                || !part.bytes().all(|b| b.is_ascii_digit())
                || part.parse::<u16>().is_err()
        })
    {
        return None;
    }
    Some(family.to_ascii_lowercase())
}

/// Windows package-string rules; empty resource IDs are allowed by the caller's constraints.
fn valid_package_string(value: &str) -> bool {
    if !value
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
    {
        return false;
    }
    let lower = value.to_ascii_lowercase();
    if lower.ends_with('.') || lower.starts_with("xn--") || lower.contains(".xn--") {
        return false;
    }
    let first = lower.split('.').next().unwrap_or_default();
    if matches!(first, "con" | "prn" | "aux" | "nul") {
        return false;
    }
    for prefix in ["com", "lpt"] {
        if first.strip_prefix(prefix).is_some_and(|suffix| {
            matches!(suffix, "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9")
        }) {
            return false;
        }
    }
    true
}

/// Literal local API path; UNC/device/environment/commands never become mapping keys.
pub fn package_path_key(path: &str) -> Option<String> {
    if path.starts_with(r"\\") || path.encode_utf16().count() > 1024 {
        return None;
    }
    local_path_comparison_key(path)
}

// Construct only a lexical candidate from the system-provided current-user Known Folder
// and a validated API identity pair. This performs no filesystem access and does not
// establish existence, exclusive ownership, or safety of any contents.
#[cfg(any(windows, test))]
pub(crate) fn user_data_root_candidate(
    local_app_data: &str,
    family: &str,
    full: &str,
) -> Option<String> {
    package_path_key(local_app_data)?;
    validated_family_key(family, full)?;
    let candidate = format!(
        "{}\\Packages\\{}",
        local_app_data.trim_end_matches(['\\', '/']),
        family
    );
    package_path_key(&candidate)?;
    Some(candidate)
}

#[cfg(test)]
mod tests;
