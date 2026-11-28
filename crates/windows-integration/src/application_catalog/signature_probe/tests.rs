use super::*;
use std::cell::Cell;
use std::rc::Rc;
use std::time::UNIX_EPOCH;

#[test]
fn final_signature_path_preserves_component_case_and_rejects_nonlocal_paths() {
    use std::path::Path;
    let expected = Path::new(r"C:\Program Files\Example\app.exe");
    assert!(same_signature_path(
        Path::new(r"\\?\c:\Program Files\Example\app.exe"),
        expected
    ));
    assert!(!same_signature_path(
        Path::new(r"\\?\C:\Program Files\example\app.exe"),
        expected
    ));
    assert!(!same_signature_path(
        Path::new(r"\\?\C:\Program Files\Example\APP.exe"),
        expected
    ));
    assert!(!same_signature_path(
        Path::new(r"\\host\share\app.exe"),
        Path::new(r"\\host\share\app.exe")
    ));
}

fn target() -> ScannedSignatureTarget {
    ScannedSignatureTarget {
        path: r"C:\Program Files\Example\app.exe".into(),
        expected_final_path: r"C:\Program Files\Example\app.exe".into(),
        path_key: r"c:\program files\example\app.exe".into(),
        identity: FileIdentity {
            volume_serial: 1,
            file_index: 2,
        },
        size: 1024,
        modified: UNIX_EPOCH + Duration::from_secs(1000),
    }
}
fn version(target: &ScannedSignatureTarget) -> SignatureFileVersion {
    SignatureFileVersion {
        identity: target.identity,
        size: target.size,
        modified: target.modified,
        change_ticks: 30,
    }
}
struct Fake<'a> {
    organization: Option<SignerOrganization>,
    version: SignatureFileVersion,
    status: EmbeddedSignatureStatus,
    calls: Rc<Cell<usize>>,
    unchanged: bool,
    cancel: Option<&'a AtomicBool>,
}
impl OpenedProbe for Fake<'_> {
    fn version(&self) -> &SignatureFileVersion {
        &self.version
    }
    fn verify(&mut self) -> EmbeddedSignatureStatus {
        self.calls.set(self.calls.get() + 1);
        if let Some(cancel) = self.cancel {
            cancel.store(true, Ordering::Relaxed);
        }
        self.status
    }
    fn unchanged(&self) -> bool {
        self.unchanged
    }
    fn organization(&self) -> Option<SignerOrganization> {
        self.organization.clone()
    }
}
fn fake(target: &ScannedSignatureTarget, calls: &Rc<Cell<usize>>) -> Fake<'static> {
    Fake {
        organization: SignerOrganization::parse("Example Software Ltd."),
        version: version(target),
        status: EmbeddedSignatureStatus::AcceptedLocalPolicy,
        calls: Rc::clone(calls),
        unchanged: true,
        cancel: None,
    }
}

#[test]
fn organization_display_rejects_private_and_ambiguous_text_without_truncating() {
    for name in ["Example Software Ltd.", "示例科技有限公司", "3M Company"] {
        assert_eq!(SignerOrganization::parse(name).unwrap().as_str(), name);
    }
    for name in [
        "",
        " ",
        " Example",
        "Example ",
        "C:\\private",
        "folder/name",
        "person@example.org",
        "https:example",
        "name\nvalue",
        "name\0value",
        "name\u{202e}exe",
        "name\u{200b}",
        "<script>",
    ] {
        assert!(SignerOrganization::parse(name).is_none());
    }
    assert!(SignerOrganization::parse(&"界".repeat(129)).is_none());
    assert!(SignerOrganization::parse(&"界".repeat(128)).is_some());
}

#[test]
fn organization_is_atomic_with_accepted_version_and_cache_and_never_survives_failure() {
    let t = target();
    let cancel = AtomicBool::new(false);
    let calls = Rc::new(Cell::new(0));
    let mut session = SignatureProbeSession::default();
    let first = session
        .probe_observation_with(&t, &cancel, || Ok(fake(&t, &calls)))
        .unwrap();
    assert_eq!(
        first.publisher_organization.as_ref().unwrap().as_str(),
        "Example Software Ltd."
    );
    let cached = session
        .probe_observation_with(&t, &cancel, || {
            let mut f = fake(&t, &calls);
            f.organization = SignerOrganization::parse("Other Organization");
            Ok(f)
        })
        .unwrap();
    assert_eq!(
        cached.publisher_organization.as_ref().unwrap().as_str(),
        "Example Software Ltd."
    );
    assert_eq!(calls.get(), 1);
    let mut session = SignatureProbeSession::default();
    let rejected = session
        .probe_observation_with(&t, &cancel, || {
            let mut f = fake(&t, &calls);
            f.status = EmbeddedSignatureStatus::DigestMismatch;
            Ok(f)
        })
        .unwrap();
    assert!(rejected.publisher_organization.is_none());
    let missing = session
        .probe_observation_with(&t, &cancel, || {
            let mut f = fake(&t, &calls);
            f.organization = None;
            Ok(f)
        })
        .unwrap();
    assert_eq!(missing.status, EmbeddedSignatureStatus::AcceptedLocalPolicy);
    assert!(missing.publisher_organization.is_none());
    let mut session = SignatureProbeSession::default();
    assert!(matches!(
        session.probe_observation_with(&t, &cancel, || {
            let mut f = fake(&t, &calls);
            f.cancel = Some(&cancel);
            Ok(f)
        }),
        Err(SignatureProbeError::Cancelled)
    ));
    assert!(session.cache.is_empty());
}

#[test]
fn only_complete_local_executable_nodes_with_identity_time_and_bounded_size_are_eligible() {
    let t = target();
    let mut node = FileSystemNode {
        id: fs_model::NodeId(1),
        parent_id: None,
        path: t.path,
        name: "app.exe".into(),
        node_type: NodeType::File,
        logical_size: t.size,
        allocated_size: None,
        storage_flags: None,
        file_count: 1,
        directory_count: 0,
        modified_at: Some(t.modified),
        created_at: None,
        file_id: Some(t.identity),
        hard_link_count: None,
        reparse_tag: None,
        extension: Some("exe".into()),
        category: None,
        scan_state: ScanState::Complete,
    };
    assert!(ScannedSignatureTarget::from_scan_node(&node).is_ok());
    for path in [
        r"\\server\share\app.exe",
        r"C:\app.exe --arg",
        r"C:\app.exe:ads",
        r"C:\app.dll",
        r"C:\..\app.exe",
    ] {
        node.path = path.into();
        assert!(ScannedSignatureTarget::from_scan_node(&node).is_err());
    }
    node.path = r"C:\app.exe".into();
    node.logical_size = MAX_SIGNATURE_FILE_BYTES + 1;
    assert!(ScannedSignatureTarget::from_scan_node(&node).is_err());
    node.logical_size = 1;
    node.file_id = None;
    assert!(ScannedSignatureTarget::from_scan_node(&node).is_err());
    node.file_id = Some(t.identity);
    node.modified_at = None;
    assert!(ScannedSignatureTarget::from_scan_node(&node).is_err());
    node.modified_at = Some(t.modified);
    node.reparse_tag = Some(1);
    assert!(ScannedSignatureTarget::from_scan_node(&node).is_err());
    node.reparse_tag = None;
    node.scan_state = ScanState::AccessDenied;
    assert!(ScannedSignatureTarget::from_scan_node(&node).is_err());
    node.scan_state = ScanState::Complete;
    node.node_type = NodeType::Directory;
    assert!(ScannedSignatureTarget::from_scan_node(&node).is_err());
}

#[test]
fn cache_reopens_and_invalidates_identity_size_time_change_and_policy() {
    let mut t = target();
    let cancel = AtomicBool::new(false);
    let calls = Rc::new(Cell::new(0));
    let opens = Cell::new(0);
    let mut session = SignatureProbeSession::default();
    for _ in 0..2 {
        session
            .probe_with(&t, &cancel, || {
                opens.set(opens.get() + 1);
                Ok(fake(&t, &calls))
            })
            .unwrap();
    }
    assert_eq!(opens.get(), 2);
    assert_eq!(calls.get(), 1);
    t.identity.file_index += 1;
    session
        .probe_with(&t, &cancel, || Ok(fake(&t, &calls)))
        .unwrap();
    t.size += 1;
    session
        .probe_with(&t, &cancel, || Ok(fake(&t, &calls)))
        .unwrap();
    t.modified += Duration::from_secs(1);
    session
        .probe_with(&t, &cancel, || Ok(fake(&t, &calls)))
        .unwrap();
    session
        .probe_with(&t, &cancel, || {
            let mut f = fake(&t, &calls);
            f.version.change_ticks += 1;
            Ok(f)
        })
        .unwrap();
    session.cache.front_mut().unwrap().policy = 0;
    session
        .probe_with(&t, &cancel, || Ok(fake(&t, &calls)))
        .unwrap();
    session.cache.front_mut().unwrap().observed = Instant::now() - CACHE_TTL;
    session
        .probe_with(&t, &cancel, || Ok(fake(&t, &calls)))
        .unwrap();
    assert_eq!(calls.get(), 7);
    assert_eq!(session.cache.len(), 1);
}

#[test]
fn mismatched_or_changed_file_never_publishes_or_caches_a_result() {
    let t = target();
    let cancel = AtomicBool::new(false);
    let calls = Rc::new(Cell::new(0));
    let mut session = SignatureProbeSession::default();
    assert_eq!(
        session.probe_with(&t, &cancel, || {
            let mut f = fake(&t, &calls);
            f.version.identity.file_index += 1;
            Ok(f)
        }),
        Err(SignatureProbeError::Changed)
    );
    assert_eq!(calls.get(), 0);
    assert_eq!(
        session.probe_with(&t, &cancel, || {
            let mut f = fake(&t, &calls);
            f.unchanged = false;
            Ok(f)
        }),
        Err(SignatureProbeError::Changed)
    );
    assert_eq!(calls.get(), 1);
    assert!(session.cache.is_empty());
}

#[test]
fn cancellation_before_during_open_and_during_verify_discards_cache() {
    let t = target();
    let cancel = AtomicBool::new(true);
    let calls = Rc::new(Cell::new(0));
    let mut session = SignatureProbeSession::default();
    assert_eq!(
        session.probe_with::<Fake>(&t, &cancel, || panic!("cancelled cannot open")),
        Err(SignatureProbeError::Cancelled)
    );
    cancel.store(false, Ordering::Relaxed);
    assert_eq!(
        session.probe_with::<Fake>(&t, &cancel, || {
            cancel.store(true, Ordering::Relaxed);
            Err(SignatureProbeError::Unavailable)
        }),
        Err(SignatureProbeError::Cancelled)
    );
    cancel.store(false, Ordering::Relaxed);
    session
        .probe_with(&t, &cancel, || Ok(fake(&t, &calls)))
        .unwrap();
    let mut other = target();
    other.path_key.push('2');
    assert_eq!(
        session.probe_with(&other, &cancel, || {
            let mut f = fake(&other, &calls);
            f.cancel = Some(&cancel);
            Ok(f)
        }),
        Err(SignatureProbeError::Cancelled)
    );
    assert!(session.cache.is_empty());
}

#[test]
fn result_absence_and_failures_remain_distinct_and_are_not_cached() {
    let t = target();
    let cancel = AtomicBool::new(false);
    let calls = Rc::new(Cell::new(0));
    let mut session = SignatureProbeSession::default();
    for status in [
        EmbeddedSignatureStatus::NoEmbeddedSignature,
        EmbeddedSignatureStatus::DigestMismatch,
        EmbeddedSignatureStatus::Expired,
        EmbeddedSignatureStatus::UntrustedChain,
        EmbeddedSignatureStatus::Rejected,
        EmbeddedSignatureStatus::Indeterminate,
    ] {
        assert_eq!(
            session.probe_with(&t, &cancel, || {
                let mut f = fake(&t, &calls);
                f.status = status;
                Ok(f)
            }),
            Ok(status)
        );
        assert!(session.cache.is_empty());
    }
    assert_eq!(calls.get(), 6);
}

#[test]
fn request_call_byte_and_time_limits_stop_work_without_spawning() {
    let mut t = target();
    let cancel = AtomicBool::new(false);
    let calls = Rc::new(Cell::new(0));
    let mut session = SignatureProbeSession {
        requests: MAX_REQUESTS,
        ..Default::default()
    };
    assert_eq!(
        session.probe_with::<Fake>(&t, &cancel, || panic!("request cap")),
        Err(SignatureProbeError::Budget)
    );
    let mut session = SignatureProbeSession {
        native_calls: MAX_NATIVE_CALLS,
        ..Default::default()
    };
    assert_eq!(
        session.probe_with(&t, &cancel, || Ok(fake(&t, &calls))),
        Err(SignatureProbeError::Budget)
    );
    let mut session = SignatureProbeSession {
        hash_bytes: MAX_HASH_BYTES,
        ..Default::default()
    };
    assert_eq!(
        session.probe_with(&t, &cancel, || Ok(fake(&t, &calls))),
        Err(SignatureProbeError::Budget)
    );
    let mut session = SignatureProbeSession {
        spent: ACTIVE_BUDGET,
        ..Default::default()
    };
    assert_eq!(
        session.probe_with::<Fake>(&t, &cancel, || panic!("time cap")),
        Err(SignatureProbeError::Budget)
    );
    let mut session = SignatureProbeSession::default();
    assert_eq!(
        session.probe_with(&t, &cancel, || {
            session_time_delay();
            Ok(fake(&t, &calls))
        }),
        Err(SignatureProbeError::Budget)
    );
    assert_eq!(calls.get(), 0);
    fn session_time_delay() {
        std::thread::sleep(ACTIVE_BUDGET);
    }
    // The bounded lifetime can retain no more accepted entries than native calls.
    t.size = 1;
    let mut session = SignatureProbeSession::default();
    for i in 0..MAX_NATIVE_CALLS {
        t.path_key = format!("path-{i}");
        session
            .probe_with(&t, &cancel, || Ok(fake(&t, &calls)))
            .unwrap();
    }
    assert_eq!(session.cache.len(), CACHE_ENTRIES);
    assert_eq!(session.cache.front().unwrap().path_key, "path-7");
    assert_eq!(session.cache.back().unwrap().path_key, "path-4");
    t.path_key = "path-4".into();
    session
        .probe_with(&t, &cancel, || Ok(fake(&t, &calls)))
        .unwrap();
    assert_eq!(session.native_calls, MAX_NATIVE_CALLS);
    assert_eq!(session.cache.front().unwrap().path_key, "path-4");
    t.path_key = "extra".into();
    assert_eq!(
        session.probe_with(&t, &cancel, || Ok(fake(&t, &calls))),
        Err(SignatureProbeError::Budget)
    );
}

#[cfg(windows)]
fn scan_file(path: &std::path::Path) -> FileSystemNode {
    use scan_core::{
        CancellationToken, ScanEngine, ScanEvent, ScanLimits, ScanRequest, ScanTerminalStatus,
        Scanner,
    };
    let mut nodes = vec![];
    let cancel = CancellationToken::default();
    let started = Instant::now();
    let result = ScanEngine::new(
        crate::WindowsReadOnlyScanSource::default(),
        ScanLimits::default(),
    )
    .scan(
        &ScanRequest::safe_default(path.parent().expect("file parent").to_path_buf()),
        &cancel,
        &mut |event| {
            if let ScanEvent::Node(node) = event {
                nodes.push(node);
            }
            if nodes.len() > 10_000 || started.elapsed() > Duration::from_secs(15) {
                cancel.cancel();
            }
        },
    );
    assert_eq!(result.status, ScanTerminalStatus::Completed);
    nodes
        .into_iter()
        .find(|node| {
            node.node_type == NodeType::File
                && node.path.to_str().and_then(signature_path_key)
                    == path.to_str().and_then(signature_path_key)
        })
        .expect("scan produced executable file")
}

#[cfg(windows)]
#[test]
#[ignore = "explicit read-only Windows embedded-signature sample and process-owned replacement fixture"]
fn native_signature_probe_scan_binding_local_policy_and_replacement() {
    use std::fs;
    let started = Instant::now();
    let cancel = AtomicBool::new(false);
    let program_files = std::env::var_os("ProgramFiles(x86)").expect("Program Files x86");
    let signed =
        std::path::PathBuf::from(program_files).join(r"Microsoft\Edge\Application\msedge.exe");
    let signed_node = scan_file(&signed);
    let signed_target = ScannedSignatureTarget::from_scan_node(&signed_node).unwrap();
    let mut session = SignatureProbeSession::default();
    let cold_started = Instant::now();
    let signed_observation = session.probe_details(&signed_target, &cancel).unwrap();
    assert_eq!(
        signed_observation.status,
        EmbeddedSignatureStatus::AcceptedLocalPolicy
    );
    assert!(
        signed_observation.publisher_organization.is_some(),
        "native signed sample must expose a restricted organization attribute"
    );
    let cold_us = cold_started.elapsed().as_micros();
    let hot_started = Instant::now();
    assert_eq!(
        session.probe(&signed_target, &cancel),
        Ok(EmbeddedSignatureStatus::AcceptedLocalPolicy)
    );
    let hot_us = hot_started.elapsed().as_micros();
    assert_eq!(session.native_calls, 1);
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root = std::env::temp_dir().join(format!(
        "slothspace-signature-{}-{nonce}",
        std::process::id()
    ));
    fs::create_dir(&root).unwrap();
    let root = root.canonicalize().unwrap();
    let marker = root.join(".owned-signature-test");
    let fixture = root.join("fixture.exe");
    let retired = root.join("retired.exe");
    fs::write(&marker, b"process-owned-signature-probe").unwrap();
    struct OwnedFixture(std::path::PathBuf);
    impl Drop for OwnedFixture {
        fn drop(&mut self) {
            assert!(self
                .0
                .starts_with(std::env::temp_dir().canonicalize().unwrap()));
            assert_eq!(self.0.canonicalize().unwrap(), self.0);
            assert_eq!(
                fs::read(self.0.join(".owned-signature-test")).unwrap(),
                b"process-owned-signature-probe"
            );
            for name in ["fixture.exe", "retired.exe", ".owned-signature-test"] {
                let path = self.0.join(name);
                assert_eq!(path.parent(), Some(self.0.as_path()));
                if path.exists() {
                    fs::remove_file(path).unwrap();
                }
            }
            fs::remove_dir(&self.0).unwrap();
        }
    }
    let owned = OwnedFixture(root.clone());
    fs::write(&fixture, b"MZ synthetic unsigned executable fixture").unwrap();
    let malformed = ScannedSignatureTarget::from_scan_node(&scan_file(&fixture)).unwrap();
    assert_eq!(
        SignatureProbeSession::default().probe(&malformed, &cancel),
        Ok(EmbeddedSignatureStatus::Indeterminate)
    );
    // Mutate only a copied signed PE inside our marker-owned temporary root.
    fs::copy(&signed, &fixture).unwrap();
    let mut tampered_bytes = fs::read(&fixture).unwrap();
    tampered_bytes[0x40] ^= 1; // DOS stub byte, outside PE parsing/signature directory fields.
    fs::write(&fixture, &tampered_bytes).unwrap();
    let tampered = ScannedSignatureTarget::from_scan_node(&scan_file(&fixture)).unwrap();
    assert_eq!(
        SignatureProbeSession::default().probe(&tampered, &cancel),
        Ok(EmbeddedSignatureStatus::DigestMismatch)
    );
    // The test runner is our own unsigned PE, unlike a malformed MZ text file.
    fs::copy(std::env::current_exe().unwrap(), &fixture).unwrap();
    let before = fs::read(&fixture).unwrap();
    let target = ScannedSignatureTarget::from_scan_node(&scan_file(&fixture)).unwrap();
    let mut fixture_session = SignatureProbeSession::default();
    assert_eq!(
        fixture_session.probe(&target, &cancel),
        Ok(EmbeddedSignatureStatus::NoEmbeddedSignature)
    );
    assert_eq!(fs::read(&fixture).unwrap(), before);
    let pinned = crate::raw::OpenedSignatureFile::open(&target).unwrap();
    assert!(fs::OpenOptions::new().write(true).open(&fixture).is_err());
    assert!(fs::rename(&fixture, &retired).is_err());
    assert!(pinned.unchanged());
    drop(pinned);
    fs::rename(&fixture, &retired).unwrap();
    fs::write(&fixture, &before).unwrap();
    assert_eq!(
        fixture_session.probe(&target, &cancel),
        Err(SignatureProbeError::Changed)
    );
    drop(owned);
    assert!(!root.exists());
    println!("native signature probe: signed_accepted=1, cache_hit=1, no_embedded_signature=1, malformed_indeterminate=1, tampered_digest=1, pinned_write_rename_rejected=1, replaced_rejected=1, signed_bytes={}, cold_us={cold_us}, hot_us={hot_us}, elapsed_ms={}", signed_target.size, started.elapsed().as_millis());
}
