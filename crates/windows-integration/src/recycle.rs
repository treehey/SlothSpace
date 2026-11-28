//! Windows Recycle Bin adapter with mandatory execution-time object verification.
//!
//! This module deliberately exposes one capability only: a reviewed
//! `ValidatedRecycleOperation` may be moved to the Windows Recycle Bin. There is no permanent
//! delete fallback, command construction, elevation, uninstall, or cache-cleanup capability.

use cleanup_engine::{RecycleBinCapability, ValidatedRecycleOperation};
use fs_model::NodeType;

/// Result reported only after the Shell completed one requested Recycle Bin operation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RecycleBinOutcome {
    /// The Shell completed the operation and did not report an abort.
    Recycled,
    /// The Shell reported that the user or system aborted the operation.
    Aborted,
}

/// Safe, user-facing category for a recycle operation that did not complete.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RecycleBinError {
    /// The target could no longer be opened as a supported local filesystem object.
    TargetUnavailable,
    /// The opened volume is outside the reviewed NTFS/exFAT Recycle Bin support matrix.
    UnsupportedFilesystem,
    /// The current object identity differs from the one reviewed in the plan.
    IdentityChanged,
    /// A reparse point was present at execution time.
    ReparsePointDetected,
    /// The opened object kind differs from the reviewed file or directory kind.
    ObjectKindChanged,
    /// The no-follow handle resolved to a different canonical location than the reviewed one.
    FinalPathChanged,
    /// The single-threaded Shell operation returned a platform failure.
    PlatformFailure {
        /// Raw HRESULT or Win32 code retained for local diagnostic logs, never treated as success.
        code: Option<i32>,
    },
    /// The adapter cannot run on the current platform.
    UnsupportedPlatform,
}

/// Narrow port used by the cleanup application service and replaceable by isolated test doubles.
pub trait RecycleBinPort: Send + Sync {
    /// Revalidate and then move exactly one reviewed operation into the Windows Recycle Bin.
    fn recycle(
        &self,
        operation: &ValidatedRecycleOperation,
    ) -> Result<RecycleBinOutcome, RecycleBinError>;
}

/// Production adapter backed by `IFileOperation` on one dedicated STA thread per operation.
#[derive(Clone, Copy, Debug, Default)]
pub struct WindowsRecycleBin;

impl RecycleBinPort for WindowsRecycleBin {
    fn recycle(
        &self,
        operation: &ValidatedRecycleOperation,
    ) -> Result<RecycleBinOutcome, RecycleBinError> {
        recycle_validated(operation)
    }
}

/// Revalidate an operation and use the Windows Recycle Bin. It never falls back to deletion.
#[cfg(windows)]
pub fn recycle_validated(
    operation: &ValidatedRecycleOperation,
) -> Result<RecycleBinOutcome, RecycleBinError> {
    let inspection = crate::filesystem::inspect_recycle_target(operation.raw_path())
        .map_err(|_| RecycleBinError::TargetUnavailable)?;
    let metadata = &inspection.metadata;
    if inspection.capability != RecycleBinCapability::Supported {
        return Err(RecycleBinError::UnsupportedFilesystem);
    }
    if metadata.file_identity != Some(operation.expected_identity()) {
        return Err(RecycleBinError::IdentityChanged);
    }
    if metadata.reparse_tag.is_some() {
        return Err(RecycleBinError::ReparsePointDetected);
    }
    let is_directory = metadata.attributes & 0x10 != 0;
    if !matches!(
        (operation.expected_node_type(), is_directory),
        (NodeType::Directory, true) | (NodeType::File, false)
    ) {
        return Err(RecycleBinError::ObjectKindChanged);
    }
    if !crate::raw::paths_equal(&metadata.final_path, operation.expected_final_path()) {
        return Err(RecycleBinError::FinalPathChanged);
    }
    crate::raw::recycle_via_shell(operation.raw_path()).map_err(|error| {
        RecycleBinError::PlatformFailure {
            code: error.raw_os_error(),
        }
    })
}

/// Return an unsupported-platform error outside Windows.
#[cfg(not(windows))]
pub fn recycle_validated(
    _operation: &ValidatedRecycleOperation,
) -> Result<RecycleBinOutcome, RecycleBinError> {
    Err(RecycleBinError::UnsupportedPlatform)
}

#[cfg(all(test, windows))]
mod tests {
    use std::fs::OpenOptions;
    use std::os::windows::fs::OpenOptionsExt;
    use std::path::{Path, PathBuf};
    use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

    use cleanup_engine::{
        CleanupCandidate, CleanupPlanId, CleanupPlanner, PlanRevision, ProtectionPolicy,
        RecycleBinCapability, ValidatedRecycleOperation,
    };
    use fs_model::{FileCategory, NodeType, ScanState};
    use rule_engine::RiskLevel;

    use super::{recycle_validated, RecycleBinError, RecycleBinOutcome};

    fn temporary_fixture_root() -> PathBuf {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock")
            .as_nanos();
        std::env::temp_dir().join(format!(
            "slothspace-m3-recycle-{stamp}-{}",
            std::process::id()
        ))
    }

    struct ProcessOwnedFixture {
        root: PathBuf,
        marker: String,
    }

    impl ProcessOwnedFixture {
        fn create() -> Self {
            let root = temporary_fixture_root();
            std::fs::create_dir(&root).expect("create process-owned fixture root");
            let marker = format!("slothspace-m3-recycle-owned:{}", std::process::id());
            std::fs::write(root.join(".slothspace-test-owned"), &marker)
                .expect("write process-owned marker");
            Self { root, marker }
        }
    }

    impl Drop for ProcessOwnedFixture {
        fn drop(&mut self) {
            let root_name_is_owned = self
                .root
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with("slothspace-m3-recycle-"));
            let marker_matches = std::fs::read_to_string(self.root.join(".slothspace-test-owned"))
                .is_ok_and(|value| value == self.marker);
            if self.root.starts_with(std::env::temp_dir()) && root_name_is_owned && marker_matches {
                // Recursive cleanup is permitted only after the exact process-owned marker and
                // temporary-root boundary have both been verified. No existing user content is
                // ever enumerated or altered.
                let _ = std::fs::remove_dir_all(&self.root);
            }
        }
    }

    fn confirmed_operation(target: &Path) -> ValidatedRecycleOperation {
        let metadata = crate::inspect_path(target).expect("inspect process-owned fixture");
        let identity = metadata.file_identity.expect("fixture identity");
        let locations = crate::discover_protected_locations().expect("trusted system locations");
        let planner = CleanupPlanner::new(ProtectionPolicy::windows_defaults(
            &locations.windows,
            &locations.program_files,
            &locations.program_files_x86,
            &locations.program_data,
        ));
        let mut plan = planner
            .create_draft(
                CleanupPlanId::new("recycle-fixture-plan").expect("opaque plan ID"),
                "scan-fixture",
                1,
                vec![CleanupCandidate {
                    node_id: "1".into(),
                    raw_path: target.to_path_buf(),
                    display_path: target.to_string_lossy().into_owned(),
                    guard_path: Some(metadata.final_path.to_string_lossy().into_owned()),
                    expected_identity: Some(identity),
                    expected_final_path: Some(metadata.final_path),
                    node_type: NodeType::File,
                    logical_bytes: std::fs::metadata(target).expect("fixture metadata").len(),
                    allocated_bytes: metadata.allocated_size,
                    hard_link_count: metadata.hard_link_count,
                    observed_hard_link_count: 1,
                    category: FileCategory::Ordinary,
                    risk: RiskLevel::Low,
                    scan_state: ScanState::Complete,
                    recycle_bin_capability: RecycleBinCapability::Supported,
                    is_scan_root: false,
                    has_reparse_descendant: false,
                    has_incomplete_descendant: false,
                }],
            )
            .expect("plan");
        let preview = planner
            .preview(&mut plan, PlanRevision(1), "recycle-fixture-challenge")
            .expect("preview");
        assert!(preview.is_confirmable);
        planner
            .confirm(&mut plan, PlanRevision(1), "recycle-fixture-challenge")
            .expect("confirm")
            .pop()
            .expect("one confirmed operation")
    }

    /// Resolve a disposable-volume fixture only when the caller supplied both an exact root and
    /// an exact ownership marker. These opt-in tests leave their fixture root in place: the
    /// privileged harness tears down the whole disposable VHDX after collecting the result, and
    /// this test must never recursively clean a caller-provided path.
    fn externally_owned_fixture_root(
        root_variable: &str,
        marker_variable: &str,
        required_root_prefix: &str,
    ) -> PathBuf {
        let root = PathBuf::from(std::env::var(root_variable).expect("external fixture root"));
        let expected_marker = std::env::var(marker_variable).expect("external fixture marker");
        let root_name_is_owned = root
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.starts_with(required_root_prefix));
        assert!(
            root_name_is_owned,
            "external fixture root name is not owned"
        );
        assert_eq!(
            std::fs::read_to_string(root.join(".slothspace-test-owned"))
                .expect("read external fixture marker"),
            expected_marker,
            "external fixture marker must exactly match this run"
        );
        root
    }

    fn acl_coordination_token() -> String {
        let token =
            std::env::var("SLOTHSPACE_M3_ACL_TOKEN").expect("explicit ACL coordination token");
        assert!(
            token.len() == 32 && token.bytes().all(|byte| byte.is_ascii_hexdigit()),
            "ACL coordination token must be a 32-character hexadecimal nonce"
        );
        token
    }

    fn wait_for_acl_coordinator(armed_path: &Path, token: &str) {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            match std::fs::read_to_string(armed_path) {
                Ok(value) if value == token => return,
                Ok(_) => panic!("ACL coordinator marker did not match this run"),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                    if Instant::now() >= deadline {
                        panic!("ACL coordinator did not arm the reviewed fixture in time");
                    }
                    std::thread::sleep(Duration::from_millis(25));
                }
                Err(error) => panic!("read ACL coordinator marker: {error}"),
            }
        }
    }

    #[test]
    fn replacement_after_confirmation_is_rejected_before_the_shell_call() {
        let fixture = ProcessOwnedFixture::create();
        let target = fixture.root.join("reviewed.txt");
        let reviewed_object = fixture.root.join("reviewed-before-swap.txt");
        std::fs::write(&target, b"reviewed object").expect("write reviewed fixture");
        let operation = confirmed_operation(&target);

        std::fs::rename(&target, &reviewed_object).expect("retain reviewed object by another name");
        std::fs::write(&target, b"replacement object").expect("write replacement fixture");

        assert_eq!(
            recycle_validated(&operation),
            Err(RecycleBinError::IdentityChanged)
        );
        assert!(
            target.exists(),
            "replacement must not be passed to the Shell"
        );
    }

    #[test]
    fn exclusively_occupied_target_is_rejected_before_the_shell_call() {
        let fixture = ProcessOwnedFixture::create();
        let target = fixture.root.join("occupied.txt");
        std::fs::write(&target, b"occupied object").expect("write occupied fixture");
        let operation = confirmed_operation(&target);
        let _exclusive_handle = OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&target)
            .expect("hold fixture without sharing");

        assert_eq!(
            recycle_validated(&operation),
            Err(RecycleBinError::TargetUnavailable)
        );
        assert!(
            target.exists(),
            "occupied target must remain at its source path"
        );
    }

    /// This test is intentionally opt-in because it uses the real Windows Recycle Bin. It creates
    /// and owns its sole target beneath a unique process temporary directory; it never enumerates
    /// or changes user files, applications, registry values, or existing Recycle Bin contents.
    #[test]
    #[ignore = "requires an explicit Windows Recycle Bin integration run"]
    fn reviewed_process_owned_file_moves_to_the_windows_recycle_bin() {
        let fixture = ProcessOwnedFixture::create();
        let target = fixture.root.join("reviewed.txt");
        std::fs::write(&target, b"SlothSpace M3 isolated recycle fixture")
            .expect("write process-owned fixture");
        let operation = confirmed_operation(&target);
        assert_eq!(
            recycle_validated(&operation),
            Ok(RecycleBinOutcome::Recycled)
        );
        assert!(
            !target.exists(),
            "fixture must no longer exist at its source path"
        );
        drop(fixture);
    }

    /// Opt-in real Shell coverage for one marked process-owned path whose UTF-16 length exceeds
    /// the legacy MAX_PATH boundary and whose final component requires Unicode preservation.
    #[test]
    #[ignore = "requires an explicit Windows Recycle Bin integration run"]
    fn reviewed_process_owned_long_unicode_file_moves_to_the_windows_recycle_bin() {
        use std::os::windows::ffi::OsStrExt;

        let fixture = ProcessOwnedFixture::create();
        let mut parent = fixture.root.clone();
        for index in 0..10 {
            parent.push(format!("深层路径-{index:02}-abcdefghijklmnop"));
        }
        std::fs::create_dir_all(&parent).expect("create long process-owned fixture path");
        let target = parent.join("空间-树懒-😀.txt");
        assert!(
            target.as_os_str().encode_wide().count() > 260,
            "fixture must exceed the legacy path boundary"
        );
        std::fs::write(&target, b"SlothSpace M3 long Unicode recycle fixture")
            .expect("write long Unicode fixture");
        let operation = confirmed_operation(&target);

        assert_eq!(
            recycle_validated(&operation),
            Ok(RecycleBinOutcome::Recycled)
        );
        assert!(
            !target.exists(),
            "long Unicode fixture must leave its source path"
        );
    }

    /// Opt-in exFAT coverage. The caller must first mount a disposable VHDX and create the exact
    /// marker accepted by `externally_owned_fixture_root`; this test creates and moves only its
    /// own single file beneath that marker-guarded root.
    #[test]
    #[ignore = "requires a disposable mounted exFAT VHDX and explicit user authorization"]
    fn reviewed_process_owned_exfat_file_moves_to_the_windows_recycle_bin() {
        let root = externally_owned_fixture_root(
            "SLOTHSPACE_M3_EXFAT_ROOT",
            "SLOTHSPACE_M3_EXFAT_MARKER",
            "slothspace-m3-vhd-",
        );
        let target = root.join(format!(
            "slothspace-m3-exfat-target-{}.txt",
            std::process::id()
        ));
        std::fs::write(&target, b"SlothSpace M3 isolated exFAT recycle fixture")
            .expect("write exFAT process-owned fixture");
        let inspection = crate::filesystem::inspect_recycle_target(&target)
            .expect("inspect exFAT process-owned fixture");
        assert_eq!(
            inspection.capability,
            RecycleBinCapability::Supported,
            "the opened target handle must report the reviewed exFAT capability"
        );
        let operation = confirmed_operation(&target);

        assert_eq!(
            recycle_validated(&operation),
            Ok(RecycleBinOutcome::Recycled)
        );
        assert!(
            !target.exists(),
            "the exFAT fixture must no longer exist at its source path"
        );
    }

    /// Opt-in ACL coverage. The marked NTFS harness creates this exact target; its isolated
    /// coordinator denies DELETE only after this test captures the reviewed identity.
    /// `recycle_validated` must then fail before reaching the Shell and leave the source object
    /// in place.
    #[test]
    #[ignore = "requires a marked disposable NTFS ACL fixture and explicit user authorization"]
    fn reviewed_process_owned_acl_denied_target_fails_closed_before_the_shell_call() {
        let root = externally_owned_fixture_root(
            "SLOTHSPACE_M3_ACL_ROOT",
            "SLOTHSPACE_M3_ACL_MARKER",
            "slothspace-m3-acl-",
        );
        let target = root.join("slothspace-m3-acl-denied-target.txt");
        assert!(
            target.is_file(),
            "ACL harness must create the exact owned target"
        );
        let operation = confirmed_operation(&target);
        let token = acl_coordination_token();
        let ready_path = root.join(format!(".slothspace-m3-acl-ready-{token}"));
        let armed_path = root.join(format!(".slothspace-m3-acl-armed-{token}"));
        assert!(
            !ready_path.exists() && !armed_path.exists(),
            "ACL coordination paths must be unused for this run"
        );
        std::fs::write(&ready_path, &token).expect("signal ACL coordinator after confirmation");
        wait_for_acl_coordinator(&armed_path, &token);

        assert_eq!(
            recycle_validated(&operation),
            Err(RecycleBinError::TargetUnavailable)
        );
        assert!(
            target.exists(),
            "the ACL-denied target must remain at its source path"
        );
        std::fs::remove_file(&ready_path).expect("remove process-owned coordination marker");
    }
}
