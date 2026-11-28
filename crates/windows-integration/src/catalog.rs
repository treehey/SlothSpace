//! Installed application catalog contracts.

use std::path::PathBuf;

use crate::TrustedUninstallCommand;

/// Registry bitness view, retained as provenance.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RegistryView {
    /// 32-bit registry view.
    Registry32,
    /// 64-bit registry view.
    Registry64,
}

/// Raw, locally collected installed-application record.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct InstalledApplicationRecord {
    /// Adapter-stable application identifier.
    pub app_id: String,
    /// Display name from trusted metadata.
    pub display_name: String,
    /// Optional display version.
    pub display_version: Option<String>,
    /// Optional publisher.
    pub publisher: Option<String>,
    /// Optional install location.
    pub install_location: Option<PathBuf>,
    /// Optional icon path.
    pub display_icon: Option<PathBuf>,
    /// Optional parsed trusted command. It is data only in M0.
    pub uninstall_command: Option<TrustedUninstallCommand>,
    /// Estimated installed kibibytes reported by Windows.
    pub estimated_size_kib: Option<u64>,
}

/// Structured application catalog discovery failure.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum CatalogError {
    /// Source was inaccessible without elevation.
    AccessDenied,
    /// A record was malformed and could not be represented safely.
    InvalidRecord(String),
    /// Platform adapter failure with a local-only detail.
    Platform(String),
}

/// Future read-only adapter port. M0 deliberately provides no implementation.
pub trait ApplicationCatalogSource {
    /// Read installed application metadata without executing any supplied command.
    fn collect(&self) -> Result<Vec<InstalledApplicationRecord>, CatalogError>;
}
