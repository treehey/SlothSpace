//! Compile-time documentation of milestone platform capabilities.

/// M0 intentionally disabled Windows operations.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct M0Capabilities;

impl M0Capabilities {
    /// Real filesystem enumeration is not present.
    pub const REAL_SCAN: bool = false;
    /// Registry access is not present.
    pub const REGISTRY_READ: bool = false;
    /// Recycle Bin mutation is not present.
    pub const RECYCLE_BIN_WRITE: bool = false;
    /// Uninstaller invocation is not present.
    pub const UNINSTALL: bool = false;
    /// Elevation is not present.
    pub const ELEVATION: bool = false;
}

/// M1 read-only platform capabilities.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct M1Capabilities;

impl M1Capabilities {
    /// Explicitly authorized local roots can be enumerated read-only.
    pub const REAL_SCAN: bool = true;
    /// Local volume metadata can be listed read-only.
    pub const VOLUME_CATALOG: bool = true;
    /// Registry access remains unavailable until M4.
    pub const REGISTRY_READ: bool = false;
    /// Recycle Bin mutation remains unavailable until M3.
    pub const RECYCLE_BIN_WRITE: bool = false;
    /// Uninstaller invocation remains unavailable until M4.
    pub const UNINSTALL: bool = false;
    /// SlothSpace does not elevate during M1.
    pub const ELEVATION: bool = false;
}

/// M3 adds only the reviewed ordinary-file Recycle Bin route.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct M3Capabilities;

impl M3Capabilities {
    /// Explicitly authorized local roots can still be enumerated read-only.
    pub const REAL_SCAN: bool = true;
    /// Local volume metadata can still be listed read-only.
    pub const VOLUME_CATALOG: bool = true;
    /// A confirmed, revalidated cleanup operation may enter the Windows Recycle Bin.
    pub const RECYCLE_BIN_WRITE: bool = true;
    /// Registry access remains unavailable until M4.
    pub const REGISTRY_READ: bool = false;
    /// Official uninstaller invocation remains unavailable until M4.
    pub const UNINSTALL: bool = false;
    /// SlothSpace does not elevate during M3.
    pub const ELEVATION: bool = false;
}

#[cfg(test)]
mod tests {
    use super::{M1Capabilities, M3Capabilities};

    #[test]
    fn m1_exposes_only_read_only_platform_capabilities() {
        let observed = [
            M1Capabilities::REAL_SCAN,
            M1Capabilities::VOLUME_CATALOG,
            M1Capabilities::REGISTRY_READ,
            M1Capabilities::RECYCLE_BIN_WRITE,
            M1Capabilities::UNINSTALL,
            M1Capabilities::ELEVATION,
        ];

        assert_eq!(observed, [true, true, false, false, false, false]);
    }

    #[test]
    fn m3_exposes_only_the_reviewed_recycle_bin_write_capability() {
        let observed = [
            M3Capabilities::REAL_SCAN,
            M3Capabilities::VOLUME_CATALOG,
            M3Capabilities::RECYCLE_BIN_WRITE,
            M3Capabilities::REGISTRY_READ,
            M3Capabilities::UNINSTALL,
            M3Capabilities::ELEVATION,
        ];

        assert_eq!(observed, [true, true, true, false, false, false]);
    }
}
