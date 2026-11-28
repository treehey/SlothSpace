//! Non-mutating Explorer reveal adapter for one server-reviewed cleanup item.

use std::path::Path;

use fs_model::FileIdentity;

/// Stable failure category for revealing a reviewed plan item in Explorer.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RevealError {
    /// The object can no longer be opened at the reviewed location.
    TargetUnavailable,
    /// The current object identity differs from the source scan.
    IdentityChanged,
    /// A reparse point appeared after review.
    ReparsePointDetected,
    /// The canonical location differs from the reviewed target.
    FinalPathChanged,
    /// Explorer could not reveal the reviewed target.
    PlatformFailure,
    /// The adapter cannot run on this platform.
    UnsupportedPlatform,
}

/// Revalidate and reveal exactly one plan-owned target in Windows Explorer.
#[cfg(windows)]
pub fn reveal_reviewed_path(
    path: &Path,
    expected_identity: FileIdentity,
    expected_final_path: &Path,
) -> Result<(), RevealError> {
    let (metadata, _) = crate::filesystem::inspect_cleanup_candidate(path)
        .map_err(|_| RevealError::TargetUnavailable)?;
    if metadata.file_identity != Some(expected_identity) {
        return Err(RevealError::IdentityChanged);
    }
    if metadata.reparse_tag.is_some() {
        return Err(RevealError::ReparsePointDetected);
    }
    if !crate::raw::paths_equal(&metadata.final_path, expected_final_path) {
        return Err(RevealError::FinalPathChanged);
    }
    crate::raw::reveal_via_shell(path).map_err(|_| RevealError::PlatformFailure)
}

/// Return an unsupported-platform error outside Windows.
#[cfg(not(windows))]
pub fn reveal_reviewed_path(
    _path: &Path,
    _expected_identity: FileIdentity,
    _expected_final_path: &Path,
) -> Result<(), RevealError> {
    Err(RevealError::UnsupportedPlatform)
}

#[cfg(all(test, windows))]
mod tests {
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    use super::{reveal_reviewed_path, RevealError};

    struct ProcessOwnedFixture {
        root: PathBuf,
        marker: String,
    }

    impl ProcessOwnedFixture {
        fn create() -> Self {
            let stamp = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("system clock")
                .as_nanos();
            let root = std::env::temp_dir().join(format!(
                "slothspace-m3-reveal-{stamp}-{}",
                std::process::id()
            ));
            std::fs::create_dir(&root).expect("create reveal fixture root");
            let marker = format!("slothspace-m3-reveal-owned:{}", std::process::id());
            std::fs::write(root.join(".slothspace-test-owned"), &marker)
                .expect("write reveal fixture marker");
            Self { root, marker }
        }
    }

    impl Drop for ProcessOwnedFixture {
        fn drop(&mut self) {
            let owned_name = self
                .root
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with("slothspace-m3-reveal-"));
            let marker_matches = std::fs::read_to_string(self.root.join(".slothspace-test-owned"))
                .is_ok_and(|value| value == self.marker);
            if self.root.starts_with(std::env::temp_dir()) && owned_name && marker_matches {
                let _ = std::fs::remove_dir_all(&self.root);
            }
        }
    }

    #[test]
    fn replacement_is_rejected_before_explorer_can_open() {
        let fixture = ProcessOwnedFixture::create();
        let target = fixture.root.join("reviewed.txt");
        let original = fixture.root.join("original.txt");
        std::fs::write(&target, b"reviewed object").expect("write reviewed fixture");
        let metadata = crate::inspect_path(&target).expect("inspect reviewed fixture");
        let identity = metadata.file_identity.expect("fixture identity");

        std::fs::rename(&target, &original).expect("move original fixture");
        std::fs::write(&target, b"replacement object").expect("write replacement fixture");

        assert_eq!(
            reveal_reviewed_path(&target, identity, &metadata.final_path),
            Err(RevealError::IdentityChanged)
        );
        assert!(target.exists());
    }
}
