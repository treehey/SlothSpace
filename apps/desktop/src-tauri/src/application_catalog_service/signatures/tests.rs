use super::*;
use crate::app_map_dto::*;
use fs_model::{FileIdentity, NodeId};
use std::collections::BTreeMap;

#[test]
fn stale_preparation_cannot_erase_current_generation_cancellation() {
    let (catalog, _) = fixture();
    let registry = AppMapRegistry::default();
    registry.inner.lock().unwrap().latest = Some(Arc::new(catalog));
    registry
        .inner
        .lock()
        .unwrap()
        .signatures
        .cancelled_requests
        .push_back(("scan-1".into(), 7, "already-cancelled".into()));
    assert!(registry
        .prepare_signature("scan-1", 6, "late-stale-request")
        .is_err());
    assert!(registry
        .prepare_signature("scan-1", 7, "already-cancelled")
        .is_err());
    assert!(registry.inner.lock().unwrap().signatures.active.is_none());
}

#[test]
#[ignore = "explicit read-only installed Chrome registry/scan/catalog/signature service chain; aggregate output only"]
fn native_installed_application_signature_service_chain() {
    use scan_core::{
        CancellationToken, ScanEngine, ScanEvent, ScanLimits, ScanRequest, ScanTerminalStatus,
        Scanner,
    };
    use windows_integration::application_catalog::registry::{
        collect_registry_catalog, InstallationMappingPolicy, WindowsRegistryUninstallReader,
    };
    let cancellation = AtomicBool::new(false);
    let observation = collect_registry_catalog(
        &WindowsRegistryUninstallReader,
        ownership_engine::CatalogGeneration(1),
        &cancellation,
    );
    let protected = windows_integration::discover_protected_locations().unwrap();
    let program_root = local_path_comparison_key(&protected.program_files).unwrap();
    let policy = InstallationMappingPolicy::discover().unwrap();
    let root = observation
        .views
        .iter()
        .flat_map(|view| &view.records)
        .filter(|record| {
            record.display_name.as_deref() == Some("Google Chrome")
                && !record.is_system_component()
                && !record.is_update_or_hotfix()
        })
        .filter_map(|record| record.install_location.as_ref())
        .find(|path| {
            policy.accepts(path)
                && local_path_comparison_key(path)
                    .is_some_and(|key| key.starts_with(&format!("{program_root}\\")))
        })
        .expect("a narrow Chrome installation under the discovered Program Files root is required");
    let scan_cancel = CancellationToken::default();
    let started = std::time::Instant::now();
    let mut nodes = Vec::new();
    let engine = ScanEngine::new(
        windows_integration::WindowsReadOnlyScanSource::default(),
        ScanLimits::default(),
    );
    let terminal = engine.scan(
        &ScanRequest::safe_default(root),
        &scan_cancel,
        &mut |event| {
            if let ScanEvent::Node(node) = event {
                nodes.push(node);
            }
            if nodes.len() > 100_000 || started.elapsed().as_secs() > 15 {
                scan_cancel.cancel();
            }
        },
    );
    assert_eq!(terminal.status, ScanTerminalStatus::Completed);
    let anchor = engine
        .source()
        .capture_root_anchor()
        .expect("scan root anchor");
    let catalog = crate::application_catalog_runtime::collect_scan_catalog(
        "scan-00000001",
        ownership_engine::CatalogGeneration(7),
        &nodes,
        &anchor,
        &cancellation,
    )
    .unwrap();
    let subject = catalog
        .summary
        .subjects
        .iter()
        .find(|subject| {
            candidates(&catalog, &subject.subject_id, &nodes)
                .iter()
                .take(20)
                .any(|node| {
                    node.name
                        .to_str()
                        .is_some_and(|name| name.eq_ignore_ascii_case("chrome.exe"))
                })
        })
        .expect("real installed application must expose an eligible scan-bound chrome.exe")
        .subject_id
        .clone();
    let registry = AppMapRegistry::default();
    registry.inner.lock().unwrap().latest = Some(Arc::new(catalog));
    let bound = scope_catalog(
        &registry,
        "scan-00000001",
        &CatalogGenerationDto::from_u64(7),
        &subject,
    )
    .unwrap();
    let files = candidates(&bound, &subject, &nodes);
    let node = files
        .iter()
        .take(20)
        .find(|node| {
            node.name
                .to_str()
                .is_some_and(|name| name.eq_ignore_ascii_case("chrome.exe"))
        })
        .unwrap();
    let target = ScannedSignatureTarget::from_scan_node_with_root_anchor(node, &anchor).unwrap();
    let (mut session, cancel) = registry
        .prepare_signature("scan-00000001", 7, "native-positive")
        .unwrap();
    let observation = session.probe_details(&target, &cancel).unwrap();
    assert_eq!(
        observation.status,
        EmbeddedSignatureStatus::AcceptedLocalPolicy
    );
    assert!(observation.publisher_organization.is_some());
    let retained = observation.clone();
    let (outcome, publisher_organization) =
        registry.finish_signature_observation("native-positive", session, Ok(observation));
    let outcome = outcome.unwrap();
    assert!(publisher_organization.is_some());
    let dto = SignatureResultDto {
        publisher_organization,
        scan_task_id: "scan-00000001".into(),
        catalog_generation: CatalogGenerationDto::from_u64(7),
        subject_id: subject.clone(),
        node_id: node.id.0.to_string(),
        request_id: "native-positive".into(),
        status: status(Ok(outcome)),
    };
    let encoded = serde_json::to_string(&dto).unwrap();
    assert!(!encoded.contains(&root.replace('\\', "\\\\")));
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&encoded).unwrap()["status"],
        "acceptedLocalPolicy"
    );
    let (mut session, cancel) = registry
        .prepare_signature("scan-00000001", 7, "native-cancelled")
        .unwrap();
    cancel.store(true, Ordering::Relaxed);
    let cancelled = session.probe(&target, &cancel);
    assert_eq!(cancelled, Err(SignatureProbeError::Cancelled));
    assert_eq!(
        registry.finish_signature("native-cancelled", session, cancelled),
        Err(SignatureProbeError::Cancelled)
    );
    let (session, cancel) = registry
        .prepare_signature("scan-00000001", 7, "native-late-publisher")
        .unwrap();
    cancel.store(true, Ordering::Relaxed);
    let (late, publisher) =
        registry.finish_signature_observation("native-late-publisher", session, Ok(retained));
    assert_eq!(late, Err(SignatureProbeError::Cancelled));
    assert!(publisher.is_none());
    assert!(scope_catalog(
        &registry,
        "scan-00000001",
        &CatalogGenerationDto::from_u64(8),
        &subject
    )
    .is_err());
    println!("native signature service chain: nodes={}, subjects={}, listed_candidates={}, accepted=1, cancelled_before_probe=1, stale_generation_rejected=1, elapsed_ms={}", nodes.len(), bound.summary.subjects.len(), files.len().min(20), started.elapsed().as_millis());
}

#[test]
fn cancellation_arriving_before_preparation_prevents_native_work() {
    let (catalog, _) = fixture();
    let registry = AppMapRegistry::default();
    registry.inner.lock().unwrap().latest = Some(Arc::new(catalog));
    registry
        .inner
        .lock()
        .unwrap()
        .signatures
        .cancelled_requests
        .push_back(("scan-1".into(), 7, "early".into()));
    assert!(registry.prepare_signature("scan-1", 7, "early").is_err());
    assert!(registry.inner.lock().unwrap().signatures.active.is_none());
    assert!(registry.prepare_signature("scan-1", 7, "different").is_ok());
}

fn fixture() -> (ScanBoundCatalog, Vec<FileSystemNode>) {
    let root = FileSystemNode {
        id: NodeId(1),
        parent_id: None,
        path: r"C:\Apps\Example".into(),
        name: "Example".into(),
        node_type: NodeType::Directory,
        logical_size: 1,
        allocated_size: None,
        storage_flags: None,
        file_count: 1,
        directory_count: 0,
        modified_at: Some(std::time::UNIX_EPOCH),
        created_at: None,
        file_id: Some(FileIdentity {
            volume_serial: 1,
            file_index: 1,
        }),
        hard_link_count: None,
        reparse_tag: None,
        extension: None,
        category: None,
        scan_state: ScanState::Complete,
    };
    let mut file = root.clone();
    file.id = NodeId(2);
    file.parent_id = Some(root.id);
    file.path.push("app.exe");
    file.name = "app.exe".into();
    file.node_type = NodeType::File;
    file.file_id.as_mut().unwrap().file_index = 2;
    let generation = CatalogGenerationDto::from_u64(7);
    let summary = AppMapSummaryV1 {
        schema_version: 1,
        experimental: true,
        informational_only: true,
        redacted: true,
        scan_task_id: "scan-1".into(),
        catalog_generation: generation.clone(),
        catalog_status: CatalogStatusDto::Partial,
        subjects: vec![],
        source_states: vec![],
        total_path_assignment_count: 1,
        unknown_path_count: 0,
        conflicting_path_count: 0,
        diagnostics: vec![],
        unavailable_optional_sources: vec![],
    };
    let details = AppMapSubjectDetailsV1 {
        scan_task_id: "scan-1".into(),
        catalog_generation: generation,
        subject_id: "application:1".into(),
        display_name: "Example".into(),
        assignments: vec![AppMapPathAssignmentDtoV1 {
            node_id: Some("1".into()),
            logical_bytes: Some("1".into()),
            allocated_bytes: None,
            evidence_strength: "moderate".into(),
            evidence_codes: vec![],
            redacted_location: "Example".into(),
            content_class: ContentClassDto::Unknown,
            attribution_state: AttributionStateDto::Attributed,
            is_shared: false,
            has_conflict: false,
            is_incomplete: false,
        }],
        offset: 0,
        limit: 50,
        total_count: 1,
        has_more: false,
    };
    (
        ScanBoundCatalog {
            summary,
            details: BTreeMap::from([("application:1".into(), details)]),
            root_anchor: None,
        },
        vec![root, file],
    )
}

#[test]
fn candidates_require_real_tree_membership_and_nonconflicting_installation() {
    let (mut catalog, mut nodes) = fixture();
    assert_eq!(candidates(&catalog, "application:1", &nodes).len(), 1);
    nodes[1].parent_id = None;
    assert!(candidates(&catalog, "application:1", &nodes).is_empty());
    nodes[1].parent_id = Some(NodeId(1));
    nodes[1].path = r"C:\Apps\ExampleOther\app.exe".into();
    assert!(candidates(&catalog, "application:1", &nodes).is_empty());
    nodes[1].path = r"C:\Apps\Example\app.exe".into();
    for state in [ScanState::AccessDenied, ScanState::Disappeared] {
        nodes[1].scan_state = state;
        assert!(candidates(&catalog, "application:1", &nodes).is_empty());
    }
    nodes[1].scan_state = ScanState::Complete;
    catalog
        .details
        .get_mut("application:1")
        .unwrap()
        .assignments[0]
        .has_conflict = true;
    assert!(candidates(&catalog, "application:1", &nodes).is_empty());
    catalog
        .details
        .get_mut("application:1")
        .unwrap()
        .assignments[0]
        .has_conflict = false;
    catalog
        .details
        .get_mut("application:1")
        .unwrap()
        .assignments[0]
        .is_shared = true;
    assert!(candidates(&catalog, "application:1", &nodes).is_empty());
    assert!(candidates(&catalog, "application:absent", &nodes).is_empty());
}

#[test]
fn scope_is_exact_and_paths_cannot_be_request_identifiers() {
    let (catalog, _) = fixture();
    let registry = AppMapRegistry::default();
    registry.inner.lock().unwrap().latest = Some(Arc::new(catalog));
    assert!(scope_catalog(
        &registry,
        "scan-1",
        &CatalogGenerationDto::from_u64(7),
        "application:1"
    )
    .is_ok());
    for (task, gen, subject) in [
        ("scan-2", "7", "application:1"),
        ("scan-1", "8", "application:1"),
        ("scan-1", "07", "application:1"),
        ("scan-1", "7", "C:\\private"),
    ] {
        assert!(scope_catalog(
            &registry,
            task,
            &CatalogGenerationDto {
                generation: gen.into()
            },
            subject
        )
        .is_err());
    }
    for id in ["", "../path", "C:\\file", "id\n"] {
        assert!(!valid_request(id));
    }
}

#[test]
fn cancel_keeps_worker_slot_until_native_return_and_stale_finish_cannot_take_new_slot() {
    let (catalog, _) = fixture();
    let registry = AppMapRegistry::default();
    registry.inner.lock().unwrap().latest = Some(Arc::new(catalog));
    let (session, cancel) = registry.prepare_signature("scan-1", 7, "first").unwrap();
    registry.inner.lock().unwrap().signatures.cancel_all();
    assert!(cancel.load(Ordering::Relaxed));
    assert!(registry.prepare_signature("scan-1", 7, "second").is_err());
    assert_eq!(
        registry.finish_signature(
            "first",
            session,
            Ok(EmbeddedSignatureStatus::AcceptedLocalPolicy)
        ),
        Err(SignatureProbeError::Cancelled)
    );
    let (session, _) = registry.prepare_signature("scan-1", 7, "second").unwrap();
    assert_eq!(
        registry.finish_signature(
            "first",
            SignatureProbeSession::default(),
            Ok(EmbeddedSignatureStatus::AcceptedLocalPolicy)
        ),
        Err(SignatureProbeError::Cancelled)
    );
    assert!(registry.inner.lock().unwrap().signatures.active.is_some());
    assert_eq!(
        registry.finish_signature(
            "second",
            session,
            Ok(EmbeddedSignatureStatus::Indeterminate)
        ),
        Ok(EmbeddedSignatureStatus::Indeterminate)
    );
}

#[test]
fn catalog_invalidation_discards_late_result_and_raw_file_data_is_absent_from_dto() {
    let (catalog, _) = fixture();
    let registry = AppMapRegistry::default();
    registry.inner.lock().unwrap().latest = Some(Arc::new(catalog));
    let (session, _) = registry.prepare_signature("scan-1", 7, "request").unwrap();
    registry.cancel(Some("scan-1"));
    assert_eq!(
        registry.finish_signature(
            "request",
            session,
            Ok(EmbeddedSignatureStatus::AcceptedLocalPolicy)
        ),
        Err(SignatureProbeError::Cancelled)
    );
    let dto = SignatureResultDto {
        publisher_organization: None,
        scan_task_id: "scan-1".into(),
        catalog_generation: CatalogGenerationDto::from_u64(7),
        subject_id: "application:1".into(),
        node_id: "2".into(),
        request_id: "request".into(),
        status: "acceptedLocalPolicy",
    };
    let json = serde_json::to_string(&dto).unwrap();
    for forbidden in [
        "path",
        "certificate",
        "issuer",
        "subjectDn",
        "C:\\",
        "fileIdentity",
    ] {
        assert!(!json.contains(forbidden));
    }
    assert_eq!(
        serde_json::to_value(dto)
            .unwrap()
            .as_object()
            .unwrap()
            .len(),
        7
    );
}
