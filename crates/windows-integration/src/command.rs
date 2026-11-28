//! Trusted uninstall command representation.

use std::ffi::OsString;
use std::path::PathBuf;

use crate::RegistryView;

/// System source from which an uninstall command was obtained.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TrustedCommandSource {
    /// Machine-wide uninstall registry entry.
    Hklm(RegistryView),
    /// Current-user uninstall registry entry.
    Hkcu(RegistryView),
    /// Windows Installer product metadata.
    WindowsInstaller,
}

/// Parsed executable and argument vector; never a concatenated shell command.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TrustedUninstallCommand {
    /// Absolute executable path verified by a future adapter.
    pub executable: PathBuf,
    /// Individual arguments passed without a shell.
    pub arguments: Vec<OsString>,
    /// Trusted system source retained for audit.
    pub source: TrustedCommandSource,
}
