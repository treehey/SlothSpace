//! Windows-specific data contracts and narrowly scoped platform adapters.
//!
//! M1 adds read-only local-volume and filesystem metadata adapters. M3 adds trusted protected
//! locations, local SQLite and one confirmed-operation-only Recycle Bin adapter. Registry access,
//! generic Shell mutation, uninstaller invocation and privilege elevation remain absent.

#![deny(unsafe_code)]

pub mod capability;
pub mod catalog;
pub mod command;
pub mod filesystem;
pub mod process_memory;
pub mod protection;
#[cfg(feature = "cleanup-adapter")]
pub mod recycle;
pub mod reveal;
pub mod sqlite;
pub mod volume;

// M4B WP2–WP4 新增
pub mod application_catalog;

#[cfg(windows)]
#[allow(unsafe_code)]
mod raw;

pub use capability::{M0Capabilities, M1Capabilities};
pub use catalog::{
    ApplicationCatalogSource, CatalogError, InstalledApplicationRecord, RegistryView,
};
pub use command::{TrustedCommandSource, TrustedUninstallCommand};
#[cfg(feature = "cleanup-adapter")]
pub use filesystem::inspect_cleanup_candidate;
pub use filesystem::{inspect_path, WindowsPathMetadata, WindowsReadOnlyScanSource};
pub use process_memory::{current_process_memory, ProcessMemorySample};
pub use protection::{discover_protected_locations, WindowsProtectedLocations};
#[cfg(feature = "cleanup-adapter")]
pub use recycle::{
    recycle_validated, RecycleBinError, RecycleBinOutcome, RecycleBinPort, WindowsRecycleBin,
};
pub use reveal::{reveal_reviewed_path, RevealError};
pub use sqlite::LocalSqliteDatabase;
pub use volume::{list_local_volumes, volume_available_bytes, LocalVolume, VolumeCatalogError};
