use super::super::tests::{catalog, mapped, node};
use super::*;
use windows_integration::application_catalog::msix::MsixIssueCounts;

#[test]
fn package_mapping_keeps_case_collisions_unknown_and_uses_scan_parentage() {
    let root = node(1, r"C:\fixture\package");
    let sibling = node(2, r"C:\fixture\Package");
    for nodes in [
        vec![root.clone(), sibling.clone()],
        vec![sibling.clone(), root.clone()],
    ] {
        let mut result = mapped(&[], &nodes);
        map_packages(
            &mut result,
            &observed(vec![package("Fixture.App", r"C:\fixture\package")]),
            &nodes,
            &AtomicBool::new(false),
            |_| true,
            |_, _| panic!("ambiguous package root must not be verified"),
        )
        .unwrap();
        assert!(result.summary.subjects.is_empty());
        assert_eq!(result.summary.unknown_path_count, 2);
    }

    let mut child = node(3, r"C:\fixture\package\child");
    child.parent_id = Some(root.id);
    child.name = "child".into();
    let mut unrelated = node(4, r"C:\fixture\Package\other");
    unrelated.name = "other".into();
    let nodes = vec![root, child, unrelated];
    let mut result = mapped(&[], &nodes);
    map_packages(
        &mut result,
        &observed(vec![package("Fixture.App", r"C:\fixture\package")]),
        &nodes,
        &AtomicBool::new(false),
        |_| true,
        |_, _| true,
    )
    .unwrap();
    assert_eq!(result.summary.subjects.len(), 1);
    assert_eq!(result.summary.unknown_path_count, 1);
}

fn package(name: &str, path: &str) -> MsixPackageRecord {
    MsixPackageRecord {
        family_name: format!("{name}_abcdefghjkmnp"),
        full_name: format!("{name}_1.2.3.4_x64__abcdefghjkmnp"),
        display_name: "Fixture package".into(),
        installed_path: Some(path.into()),
        mutable_path: Some(r"C:\fixture\mods".into()),
        user_data_root_candidate: Some(
            r"C:\private-data-sentinel\Packages\Fixture.App_abcdefghjkmnp".into(),
        ),
        is_framework: false,
        is_resource: false,
        is_bundle: false,
        is_system: false,
        is_development: false,
    }
}
fn observed(records: Vec<MsixPackageRecord>) -> MsixObservation {
    MsixObservation {
        visited: records.len() as u32,
        records,
        issues: MsixIssueCounts::default(),
        completeness: RegistrySourceCompleteness::Complete,
    }
}

#[test]
fn packages_bind_only_exact_scanned_install_roots_and_export_no_raw_identity_or_path() {
    let mut root = node(1, r"C:\fixture\package");
    root.name = "Fixture.App_1.2.3.4_x64__abcdefghjkmnp".into();
    let nodes = vec![
        root,
        node(2, r"C:\fixture\mods"),
        node(
            3,
            r"C:\private-data-sentinel\Packages\Fixture.App_abcdefghjkmnp",
        ),
    ];
    let mut result = mapped(&[], &nodes);
    let record = package("Fixture.App", r"C:\fixture\package");
    map_packages(
        &mut result,
        &observed(vec![record.clone(), record]),
        &nodes,
        &AtomicBool::new(false),
        |_| true,
        |path, _| {
            assert!(!path.contains("private-data-sentinel"));
            true
        },
    )
    .unwrap();
    assert_eq!(result.summary.subjects.len(), 1);
    assert_eq!(result.summary.total_path_assignment_count, 1);
    assert_eq!(result.summary.unknown_path_count, 2);
    let detail = result.details.values().next().unwrap();
    assert_eq!(detail.assignments.len(), 1);
    let assignment = &detail.assignments[0];
    assert_eq!(
        assignment.logical_bytes.as_deref(),
        Some("9007199254740993")
    );
    assert_eq!(assignment.allocated_bytes, None);
    assert_eq!(assignment.evidence_strength, "moderate");
    assert!(matches!(assignment.content_class, ContentClassDto::Unknown));
    let json = format!(
        "{}{}",
        serde_json::to_string(&result.summary).unwrap(),
        serde_json::to_string(&result.details).unwrap()
    );
    for private in [
        "abcdefghjkmnp",
        "Fixture.App",
        r"C:\\fixture",
        "mutablePath",
        "fullName",
        "familyName",
        "private-data-sentinel",
        "userDataRootCandidate",
    ] {
        assert!(!json.contains(private));
    }
    assert!(
        result.summary.informational_only && result.summary.redacted && result.summary.experimental
    );
    assert!(result
        .summary
        .source_states
        .iter()
        .any(|source| source.source == "msix" && source.state == "partial"));
    assert!(result
        .summary
        .source_states
        .iter()
        .any(|source| source.source == "msix-current-user" && source.state == "ready"));
}

#[test]
fn system_shared_resource_bundle_development_and_unobserved_locations_never_map() {
    let nodes = vec![node(1, r"C:\fixture\package")];
    for flag in 0..8 {
        let mut record = package("Fixture.App", r"C:\fixture\package");
        match flag {
            0 => record.is_system = true,
            1 => record.is_framework = true,
            2 => record.is_resource = true,
            3 => record.is_bundle = true,
            4 => record.is_development = true,
            5 => record.installed_path = Some(r"C:\outside\package".into()),
            6 => record.family_name = "mismatched_abcdefghjkmnp".into(),
            _ => record.installed_path = None,
        }
        let mut result = mapped(&[], &nodes);
        map_packages(
            &mut result,
            &observed(vec![record]),
            &nodes,
            &AtomicBool::new(false),
            |_| true,
            |_, _| panic!("excluded or unobserved package must not be probed"),
        )
        .unwrap();
        assert!(result.summary.subjects.is_empty());
    }
    for condition in 0..4 {
        let mut invalid = nodes.clone();
        match condition {
            0 => invalid[0].reparse_tag = Some(1),
            1 => invalid[0].scan_state = ScanState::ChangedDuringScan,
            2 => invalid[0].file_id = None,
            _ => invalid[0].node_type = NodeType::File,
        }
        let mut result = mapped(&[], &invalid);
        map_packages(
            &mut result,
            &observed(vec![package("Fixture.App", r"C:\fixture\package")]),
            &invalid,
            &AtomicBool::new(false),
            |_| true,
            |_, _| panic!("ineligible node must not be probed"),
        )
        .unwrap();
        assert!(result.summary.subjects.is_empty());
    }
}

#[test]
fn identity_changes_policy_rejection_and_failed_verification_never_pick_a_winner() {
    let nodes = vec![node(1, r"C:\fixture\package")];
    let one = package("Fixture.App", r"C:\fixture\package");
    let mut other_version = one.clone();
    other_version.full_name = "Fixture.App_2.0.0.0_x64__abcdefghjkmnp".into();
    let mut result = mapped(&[], &nodes);
    map_packages(
        &mut result,
        &observed(vec![one.clone(), other_version]),
        &nodes,
        &AtomicBool::new(false),
        |_| true,
        |_, _| panic!("ambiguous active versions cannot be probed"),
    )
    .unwrap();
    assert!(result.summary.subjects.is_empty());
    assert!(result
        .summary
        .diagnostics
        .iter()
        .any(|diagnostic| diagnostic.kind == "packageIdentityAmbiguous"));
    for accepts in [true, false] {
        let mut result = mapped(&[], &nodes);
        map_packages(
            &mut result,
            &observed(vec![one.clone()]),
            &nodes,
            &AtomicBool::new(false),
            |_| accepts,
            |_, _| false,
        )
        .unwrap();
        assert!(result.summary.subjects.is_empty());
    }
}

#[test]
fn package_and_registry_overlap_is_weak_conflict_without_name_merging_or_extra_size() {
    let nodes = vec![
        node(1, r"C:\fixture\package"),
        node(2, r"C:\fixture\package\child"),
    ];
    for path in [r"C:\fixture\package", r"C:\fixture\package\child"] {
        let mut result = mapped(&[r"C:\fixture\package"], &nodes);
        map_packages(
            &mut result,
            &observed(vec![package("Fixture.App", path)]),
            &nodes,
            &AtomicBool::new(false),
            |_| true,
            |_, _| true,
        )
        .unwrap();
        assert_eq!(result.summary.subjects.len(), 2);
        assert!(result
            .details
            .values()
            .all(|detail| detail.assignments.iter().all(
                |assignment| assignment.has_conflict && assignment.evidence_strength == "weak"
            )));
        assert!(result.summary.conflicting_path_count > 0);
    }
    // Merely reading an empty source does not reclassify unrelated registry records.
    let mut result = mapped(
        &[r"C:\fixture\package", r"C:\fixture\package\child"],
        &nodes,
    );
    let before = serde_json::to_string(&result.details).unwrap();
    map_packages(
        &mut result,
        &observed(vec![]),
        &nodes,
        &AtomicBool::new(false),
        |_| true,
        |_, _| true,
    )
    .unwrap();
    assert_eq!(serde_json::to_string(&result.details).unwrap(), before);
}

#[test]
fn missing_sources_cancellation_and_partial_metadata_remain_truthful() {
    let nodes = vec![node(1, r"C:\fixture\package")];
    let mut observation = observed(vec![package("Fixture.App", r"C:\fixture\package")]);
    let mut result = mapped(&[], &nodes);
    observation.completeness = RegistrySourceCompleteness::Unavailable;
    observation.issues.unavailable = 1;
    map_packages(
        &mut result,
        &observation,
        &nodes,
        &AtomicBool::new(false),
        |_| true,
        |_, _| panic!("unavailable source cannot map its records"),
    )
    .unwrap();
    assert!(result.summary.subjects.is_empty());
    assert!(result
        .summary
        .unavailable_optional_sources
        .iter()
        .any(|source| source == "msix"));
    observation.completeness = RegistrySourceCompleteness::Cancelled;
    assert!(map_packages(
        &mut result,
        &observation,
        &nodes,
        &AtomicBool::new(false),
        |_| true,
        |_, _| true
    )
    .is_none());
    observation.completeness = RegistrySourceCompleteness::Partial;
    observation.issues.unavailable = 0;
    observation.issues.metadata = 1;
    map_packages(
        &mut result,
        &observation,
        &nodes,
        &AtomicBool::new(false),
        |_| true,
        |_, _| true,
    )
    .unwrap();
    assert_eq!(
        result.details.values().next().unwrap().assignments[0].evidence_strength,
        "weak"
    );
    let cancelled = AtomicBool::new(false);
    let mut result = mapped(&[], &nodes);
    assert!(map_packages(
        &mut result,
        &observation,
        &nodes,
        &cancelled,
        |_| true,
        |_, _| {
            cancelled.store(true, Ordering::Relaxed);
            true
        }
    )
    .is_none());
}

#[cfg(windows)]
#[test]
#[ignore = "explicit read-only current-user installed package plus real scan; aggregate output only"]
fn native_msix_installation_to_completed_scan_vertical_slice() {
    use scan_core::{CancellationToken, ScanEngine, ScanEvent, ScanLimits, ScanRequest, Scanner};
    let cancelled = AtomicBool::new(false);
    let observation =
        windows_integration::application_catalog::msix::collect_current_user_packages(&cancelled);
    let policy = InstallationMappingPolicy::discover().unwrap();
    let mut eligible: Vec<_> = observation
        .records
        .iter()
        .filter(|record| record.eligible_for_install_mapping())
        .filter(|record| {
            record.installed_path.as_deref().is_some_and(|path| {
                policy.accepts(path)
                    && windows_integration::inspect_path(std::path::Path::new(path)).is_ok()
            })
        })
        .collect();
    eligible.sort_by_key(|record| {
        (
            !record
                .family_name
                .starts_with("Microsoft.WindowsCalculator_"),
            record
                .installed_path
                .as_ref()
                .map_or(usize::MAX, String::len),
        )
    });
    let path = eligible
        .first()
        .and_then(|record| record.installed_path.as_ref())
        .expect("no readable ordinary current-user package sample");
    let cancellation = CancellationToken::default();
    let started = std::time::Instant::now();
    let mut nodes = Vec::new();
    let engine = ScanEngine::new(
        windows_integration::WindowsReadOnlyScanSource::default(),
        ScanLimits::new(1, 2, 2, 16).unwrap(),
    );
    let terminal = engine.scan(
        &ScanRequest::safe_default(path),
        &cancellation,
        &mut |event| {
            if let ScanEvent::Node(node) = event {
                nodes.push(node);
            }
            if nodes.len() >= 100_000 || started.elapsed().as_secs() >= 15 {
                cancellation.cancel();
            }
        },
    );
    assert_eq!(terminal.status, scan_core::ScanTerminalStatus::Completed);
    let anchor = engine
        .source()
        .capture_root_anchor()
        .expect("scan root anchor");
    let mut result = super::super::map_registry_scan(
        &catalog(&[]),
        "scan-00000001",
        &nodes,
        &cancelled,
        |_| true,
        |_, _| false,
    )
    .unwrap();
    // This exercise intentionally starts without registry assignments: a package source
    // must create a real observed install association rather than only mark availability.
    map_packages(
        &mut result,
        &observation,
        &nodes,
        &cancelled,
        |path| policy.accepts(path),
        |path, node| super::super::verify_scanned_identity(path, node, &anchor),
    )
    .unwrap();
    assert_eq!(result.summary.subjects.len(), 1);
    assert_eq!(result.summary.total_path_assignment_count, 1);
    assert!(result
        .details
        .values()
        .all(
            |detail| detail.assignments.iter().all(|assignment| assignment
                .evidence_codes
                .iter()
                .any(|code| code == "msixInstalledPath"))
        ));
    let combined = super::super::collect_scan_catalog(
        "scan-00000001",
        ownership_engine::CatalogGeneration(8),
        &nodes,
        &anchor,
        &cancelled,
    )
    .unwrap();
    let combined_package_roots = combined
        .details
        .values()
        .flat_map(|detail| &detail.assignments)
        .filter(|assignment| {
            assignment
                .evidence_codes
                .iter()
                .any(|code| code == "msixInstalledPath")
        })
        .count();
    assert_eq!(
        combined_package_roots, 1,
        "The production multi-source collector must expose the scanned package root"
    );
    println!("native package scan mapping: nodes={}, package_records={}, subjects={}, unique_roots={}, pipeline_package_roots={}, elapsed_ms={}", nodes.len(), observation.records.len(), result.summary.subjects.len(), result.summary.total_path_assignment_count, combined_package_roots, started.elapsed().as_millis());
}
