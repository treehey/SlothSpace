use super::super::tests::{file, mapped, node};
use super::*;
use windows_integration::application_catalog::process_snapshot::{
    ProcessImageRecord, ProcessSnapshotIssues,
};

fn snapshot(paths: &[&str]) -> ProcessImageSnapshot {
    ProcessImageSnapshot {
        records: paths
            .iter()
            .enumerate()
            .map(|(index, path)| ProcessImageRecord {
                pid: 424242 + index as u32,
                creation_ticks: 67676767,
                session_id: 7,
                image_path: (*path).into(),
            })
            .collect(),
        issues: ProcessSnapshotIssues::default(),
        completeness: RegistrySourceCompleteness::Complete,
        enumerated: paths.len() as u32,
        examined: paths.len() as u32,
        outside_session: 0,
        duplicate_pids: 0,
        started_at_unix_ms: Some(1234567890),
    }
}

#[test]
fn process_paths_add_only_deduplicated_snapshot_evidence_without_process_metadata_or_extra_bytes() {
    let nodes = vec![
        node(1, r"C:\fixture\App"),
        file(2, r"C:\fixture\App\PRIVATE_process.exe"),
    ];
    let mut result = mapped(&[r"C:\fixture\App"], &nodes);
    let before_bytes = result.summary.subjects[0].logical_bytes.clone();
    let calls = std::cell::Cell::new(0);
    corroborate(
        &mut result,
        &snapshot(&[
            r"C:\fixture\App\PRIVATE_process.exe",
            r"C:\fixture\App\PRIVATE_process.exe",
        ]),
        &nodes,
        &AtomicBool::new(false),
        |_| {
            calls.set(calls.get() + 1);
            true
        },
    )
    .unwrap();
    assert_eq!(calls.get(), 1);
    assert_eq!(result.summary.subjects.len(), 1);
    assert_eq!(result.summary.subjects[0].logical_bytes, before_bytes);
    assert_eq!(result.summary.subjects[0].source_count, 2);
    let assignment = &result.details.values().next().unwrap().assignments[0];
    assert_eq!(assignment.evidence_strength, "moderate");
    assert!(matches!(assignment.content_class, ContentClassDto::Unknown));
    assert_eq!(
        assignment
            .evidence_codes
            .iter()
            .filter(|code| *code == "processSnapshotPathScannedIdentityVerified")
            .count(),
        1
    );
    let json = format!(
        "{}{}",
        serde_json::to_string(&result.summary).unwrap(),
        serde_json::to_string(&result.details).unwrap()
    );
    for private in [
        "424242",
        "67676767",
        "1234567890",
        "PRIVATE_process",
        "creationTicks",
        "sessionId",
        "startedAt",
        r"C:\\fixture",
    ] {
        assert!(!json.contains(private));
    }
    assert!(result.summary.informational_only && result.summary.redacted);
}

#[test]
fn snapshots_cannot_create_subjects_or_resolve_duplicate_nested_and_external_targets() {
    let nodes = vec![
        node(1, r"C:\fixture\App"),
        node(2, r"C:\fixture\App\bin"),
        file(3, r"C:\fixture\App\bin\tool.exe"),
    ];
    for roots in [
        vec![],
        vec![r"C:\fixture\Other"],
        vec![r"C:\fixture\App", r"C:\fixture\App"],
        vec![r"C:\fixture\App", r"C:\fixture\App\bin"],
    ] {
        let mut result = mapped(&roots, &nodes);
        let before = serde_json::to_string(&result.details).unwrap();
        corroborate(
            &mut result,
            &snapshot(&[r"C:\fixture\App\bin\tool.exe", r"C:\outside\tool.exe"]),
            &nodes,
            &AtomicBool::new(false),
            |_| panic!("ambiguous/unobserved process path must not be probed"),
        )
        .unwrap();
        assert_eq!(serde_json::to_string(&result.details).unwrap(), before);
    }
    let mut result = mapped(&[r"C:\fixture\App"], &nodes);
    corroborate(
        &mut result,
        &snapshot(&[r"C:\fixture\App\bin\tool.exe"]),
        &nodes,
        &AtomicBool::new(false),
        |_| false,
    )
    .unwrap();
    assert_eq!(result.summary.subjects[0].source_count, 1);
}

#[test]
fn unavailable_cancelled_or_partial_sources_never_manufacture_live_state_or_higher_confidence() {
    let nodes = vec![
        node(1, r"C:\fixture\App"),
        file(2, r"C:\fixture\App\tool.exe"),
    ];
    let mut source = snapshot(&[r"C:\fixture\App\tool.exe"]);
    source.completeness = RegistrySourceCompleteness::Unavailable;
    source.issues.unavailable = 1;
    let mut result = mapped(&[r"C:\fixture\App"], &nodes);
    corroborate(
        &mut result,
        &source,
        &nodes,
        &AtomicBool::new(false),
        |_| panic!("unavailable source must not be read"),
    )
    .unwrap();
    assert_eq!(result.summary.subjects[0].source_count, 1);
    assert!(result
        .summary
        .unavailable_optional_sources
        .iter()
        .any(|source| source == "processes"));
    source.completeness = RegistrySourceCompleteness::Cancelled;
    assert!(corroborate(
        &mut result,
        &source,
        &nodes,
        &AtomicBool::new(false),
        |_| true
    )
    .is_none());
    source.completeness = RegistrySourceCompleteness::Partial;
    source.issues.unavailable = 0;
    source.issues.access_denied = 1;
    result.details.values_mut().next().unwrap().assignments[0].evidence_strength = "weak".into();
    corroborate(
        &mut result,
        &source,
        &nodes,
        &AtomicBool::new(false),
        |_| true,
    )
    .unwrap();
    assert_eq!(
        result.details.values().next().unwrap().assignments[0].evidence_strength,
        "weak"
    );
    assert!(result
        .summary
        .source_states
        .iter()
        .any(|source| source.source == "processes" && source.state == "partial"));
    let cancelled = AtomicBool::new(false);
    assert!(corroborate(&mut result, &source, &nodes, &cancelled, |_| {
        cancelled.store(true, Ordering::Relaxed);
        true
    })
    .is_none());
}
