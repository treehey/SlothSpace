//! Stable identities used inside a scan and, when available, across snapshots.

/// Scan-local identifier for a filesystem node.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct NodeId(
    /// Numeric identity allocated by the scan domain.
    pub u64,
);

/// Windows file identity used to recognize multiple hard links to one physical file.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct FileIdentity {
    /// Volume serial number that scopes the file index.
    pub volume_serial: u64,
    /// Stable file index reported by the filesystem.
    pub file_index: u128,
}
