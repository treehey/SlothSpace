//! Trusted discovery of Windows paths that Space Guard must protect.
//!
//! The cleanup domain consumes only these values; it never reads the registry or environment
//! variables to infer system locations.

use std::io;

/// System-owned locations supplied by Windows APIs for the current machine.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WindowsProtectedLocations {
    /// Windows installation directory.
    pub windows: String,
    /// Native Program Files directory.
    pub program_files: String,
    /// 32-bit Program Files directory.
    pub program_files_x86: String,
    /// Machine-wide program data directory.
    pub program_data: String,
}

/// Read protected locations from Shell and Kernel APIs without touching the registry.
#[cfg(windows)]
pub fn discover_protected_locations() -> io::Result<WindowsProtectedLocations> {
    crate::raw::protected_locations()
}

/// Return an unsupported-platform error outside Windows.
#[cfg(not(windows))]
pub fn discover_protected_locations() -> io::Result<WindowsProtectedLocations> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "Windows protected locations are unavailable on this platform",
    ))
}
