//! Read-only local-volume catalog for explicit scan-root selection.

use std::fmt;
use std::path::PathBuf;

/// One local volume that may be explicitly selected for a scan.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LocalVolume {
    /// Opaque identifier accepted by the desktop service instead of a frontend path.
    pub id: String,
    /// Current local mount root retained inside Rust.
    pub root: PathBuf,
    /// User-facing volume label, falling back to the mount root.
    pub display_name: String,
    /// Filesystem reported by Windows, such as `NTFS` or `exFAT`.
    pub filesystem: Option<String>,
    /// Volume serial number when the filesystem is ready.
    pub serial_number: Option<u32>,
    /// Total bytes when Windows could read capacity.
    pub total_bytes: Option<u64>,
    /// Bytes available to the current user when Windows could read capacity.
    pub available_bytes: Option<u64>,
    /// Whether metadata required to start a scan was available.
    pub is_ready: bool,
    /// Whether the filesystem can represent hard links according to the M1 support matrix.
    pub supports_hard_links: bool,
    /// Native error code retained for an unavailable drive.
    pub platform_error: Option<u32>,
}

/// Failure to enumerate the local volume catalog.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VolumeCatalogError {
    /// Native Windows error code when one was available.
    pub platform_code: Option<u32>,
    /// Stable, non-sensitive diagnostic category.
    pub message: &'static str,
}

impl fmt::Display for VolumeCatalogError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.message)
    }
}

impl std::error::Error for VolumeCatalogError {}

/// Enumerate fixed and removable local volumes without opening user files.
#[cfg(windows)]
pub fn list_local_volumes() -> Result<Vec<LocalVolume>, VolumeCatalogError> {
    use windows_sys::Win32::System::WindowsProgramming::{DRIVE_FIXED, DRIVE_REMOVABLE};

    let raw = crate::raw::local_volumes().map_err(|error| VolumeCatalogError {
        platform_code: error
            .raw_os_error()
            .and_then(|code| u32::try_from(code).ok()),
        message: "unable to enumerate local volumes",
    })?;

    let mut volumes: Vec<_> = raw
        .into_iter()
        .filter(|volume| matches!(volume.drive_type, DRIVE_FIXED | DRIVE_REMOVABLE))
        .map(|volume| {
            let filesystem = volume.filesystem.map(|value| value.trim().to_string());
            let supports_hard_links = filesystem
                .as_deref()
                .is_some_and(|value| value.eq_ignore_ascii_case("NTFS"));
            let serial = volume.serial_number;
            let id = serial.map_or_else(
                || format!("local:{}", volume.root.to_ascii_uppercase()),
                |value| format!("local:{value:08X}:{}", volume.root.to_ascii_uppercase()),
            );
            let display_name = volume
                .label
                .filter(|value| !value.trim().is_empty())
                .unwrap_or_else(|| volume.root.clone());
            let is_ready = volume.platform_error.is_none()
                && volume.total_bytes.is_some()
                && filesystem.is_some();

            LocalVolume {
                id,
                root: PathBuf::from(volume.root),
                display_name,
                filesystem,
                serial_number: serial,
                total_bytes: volume.total_bytes,
                available_bytes: volume.available_bytes,
                is_ready,
                supports_hard_links,
                platform_error: volume.platform_error,
            }
        })
        .collect();
    volumes.sort_by(|left, right| left.root.cmp(&right.root));
    Ok(volumes)
}

/// Read bytes currently available to this user on the local volume containing `path`.
#[cfg(windows)]
pub fn volume_available_bytes(path: &std::path::Path) -> Result<u64, VolumeCatalogError> {
    crate::raw::volume_available_bytes(path).map_err(|error| VolumeCatalogError {
        platform_code: error
            .raw_os_error()
            .and_then(|code| u32::try_from(code).ok()),
        message: "unable to read available volume bytes",
    })
}

/// Return an unsupported-platform error outside Windows.
#[cfg(not(windows))]
pub fn volume_available_bytes(_path: &std::path::Path) -> Result<u64, VolumeCatalogError> {
    Err(VolumeCatalogError {
        platform_code: None,
        message: "volume space observation is available only on Windows",
    })
}

/// Return an unsupported-platform error outside Windows.
#[cfg(not(windows))]
pub fn list_local_volumes() -> Result<Vec<LocalVolume>, VolumeCatalogError> {
    Err(VolumeCatalogError {
        platform_code: None,
        message: "SlothSpace volume discovery is available only on Windows",
    })
}

#[cfg(all(test, windows))]
mod tests {
    use super::{list_local_volumes, volume_available_bytes};

    #[test]
    fn catalog_contains_only_absolute_local_roots() {
        let volumes = list_local_volumes().expect("enumerate Windows volumes");
        assert!(
            !volumes.is_empty(),
            "the Windows test host must expose a local volume"
        );
        assert!(volumes.iter().all(|volume| volume.root.is_absolute()));
        assert!(volumes
            .iter()
            .all(|volume| !volume.root.to_string_lossy().starts_with(r"\\")));
    }

    #[test]
    fn available_bytes_can_be_observed_without_enumerating_user_content() {
        assert!(
            volume_available_bytes(&std::env::temp_dir()).expect("read temporary volume space") > 0
        );
    }
}
