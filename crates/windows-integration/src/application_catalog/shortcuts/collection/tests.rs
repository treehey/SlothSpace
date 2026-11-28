use super::*;
use crate::application_catalog::shortcuts::{
    read_cached_target,
    tests::{link, put},
    ShortcutAppId, HEADER_SIZE, MAX_LINK_INFO_BYTES,
};
use fs_model::{FileIdentity, NodeId};
use scan_core::{ScanPhase, ScanProgress, ScanRuntimeMetrics, ScanTerminalSummary};
use std::io::Cursor;
use std::sync::Arc;

fn node(id: u64) -> FileSystemNode {
    FileSystemNode {
        id: NodeId(id),
        parent_id: None,
        path: format!(r"C:\fixture\link-{id}.lnk").into(),
        name: format!("link-{id}.lnk").into(),
        node_type: NodeType::File,
        logical_size: 200,
        allocated_size: None,
        storage_flags: None,
        file_count: 1,
        directory_count: 0,
        modified_at: None,
        created_at: None,
        file_id: Some(FileIdentity {
            volume_serial: 1,
            file_index: id.into(),
        }),
        hard_link_count: None,
        reparse_tag: None,
        extension: Some("lnk".into()),
        category: None,
        scan_state: ScanState::Complete,
    }
}

fn terminal(status: ScanTerminalStatus, entries: u64) -> ScanTerminalSummary {
    ScanTerminalSummary {
        status,
        root_id: Some(NodeId(1)),
        entries_seen: entries,
        files_seen: entries,
        directories_seen: 0,
        logical_bytes_seen: 0,
        allocated_size: None,
        nodes_emitted: entries,
        issue_count: 0,
        lingering_workers: 0,
        runtime: ScanRuntimeMetrics::default(),
    }
}

struct ScriptedScanner {
    nodes: Vec<FileSystemNode>,
    entries: u64,
}

impl Scanner for ScriptedScanner {
    fn scan(
        &self,
        _: &ScanRequest,
        cancellation: &CancellationToken,
        emit: &mut (dyn FnMut(ScanEvent) + Send),
    ) -> ScanTerminalSummary {
        emit(ScanEvent::Progress(ScanProgress {
            phase: ScanPhase::Enumerating,
            entries_seen: self.entries,
            directories_seen: 0,
            logical_bytes_seen: 0,
            estimated_total_entries: None,
        }));
        for node in &self.nodes {
            if cancellation.is_cancelled() {
                break;
            }
            emit(ScanEvent::Node(node.clone()));
        }
        terminal(
            if cancellation.is_cancelled() {
                ScanTerminalStatus::Cancelled
            } else {
                ScanTerminalStatus::Completed
            },
            self.entries,
        )
    }
}

fn collect_scripted(
    scanner: &dyn Scanner,
    cancelled: &AtomicBool,
    limits: CollectionLimits,
    mut read: impl FnMut(
        &FileSystemNode,
        &ReadControl<'_>,
        &mut ShortcutCollectionMetrics,
    ) -> io::Result<String>,
) -> StartMenuObservation {
    collect_root(
        StartMenuScope::User,
        r"C:\fixture".into(),
        scanner,
        cancelled,
        limits,
        |node, control, metrics| {
            Ok(ShortcutContents {
                target: read(node, control, metrics),
                app_id: Ok(None),
                context: Ok(Default::default()),
            })
        },
    )
}

#[test]
fn identity_is_kept_rust_only_and_cancelled_collection_discards_it() {
    fn read_identity(
        _: &FileSystemNode,
        _: &ReadControl<'_>,
        _: &mut ShortcutCollectionMetrics,
    ) -> io::Result<ShortcutContents> {
        Ok(ShortcutContents {
            target: Ok(r"c:\fixture\tool.exe".into()),
            app_id: Ok(Some(ShortcutAppId::fixture())),
            context: Ok(super::super::ShortcutPathContext {
                working_directory_key: Some(r"c:\fixture\working".into()),
                icon_location_key: None,
                has_arguments: true,
                target_key: None,
            }),
        })
    }
    fn cancel_identity(
        _: &FileSystemNode,
        control: &ReadControl<'_>,
        _: &mut ShortcutCollectionMetrics,
    ) -> io::Result<ShortcutContents> {
        control.cancelled.store(true, Ordering::Relaxed);
        Ok(ShortcutContents {
            target: Ok(r"c:\fixture\tool.exe".into()),
            app_id: Ok(Some(ShortcutAppId::fixture())),
            context: Ok(super::super::ShortcutPathContext {
                working_directory_key: Some(r"c:\fixture\working".into()),
                icon_location_key: None,
                has_arguments: true,
                target_key: None,
            }),
        })
    }
    let scanner = ScriptedScanner {
        nodes: vec![node(1)],
        entries: 1,
    };
    type TestReader = fn(
        &FileSystemNode,
        &ReadControl<'_>,
        &mut ShortcutCollectionMetrics,
    ) -> io::Result<ShortcutContents>;
    for (reader, expected) in [
        (
            read_identity as TestReader,
            RegistrySourceCompleteness::Partial,
        ),
        (
            cancel_identity as TestReader,
            RegistrySourceCompleteness::Cancelled,
        ),
    ] {
        let cancelled = AtomicBool::new(false);
        let result = collect_root(
            StartMenuScope::User,
            r"C:\fixture".into(),
            &scanner,
            &cancelled,
            CollectionLimits::default(),
            reader,
        );
        assert_eq!(result.completeness, expected);
        if expected == RegistrySourceCompleteness::Cancelled {
            assert!(result.app_ids.is_empty());
            assert!(result.targets.is_empty());
            assert!(result.contexts.is_empty());
        } else {
            assert_eq!(result.app_ids.len(), 1);
            assert_eq!(result.app_ids[0].app_id.as_str(), "Fixture.Product!Main");
            assert_eq!(result.contexts.len(), 1);
            assert_eq!(
                result.contexts[0].target_key.as_deref(),
                Some(r"c:\fixture\tool.exe")
            );
        }
    }
}

#[test]
fn malformed_context_does_not_discard_independent_target_or_identity() {
    let scanner = ScriptedScanner {
        nodes: vec![node(1)],
        entries: 1,
    };
    let result = collect_root(
        StartMenuScope::User,
        r"C:\fixture".into(),
        &scanner,
        &AtomicBool::new(false),
        CollectionLimits::default(),
        |_, _, _| {
            Ok(ShortcutContents {
                target: Ok(r"c:\fixture\tool.exe".into()),
                app_id: Ok(Some(ShortcutAppId::fixture())),
                context: Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "invalid context",
                )),
            })
        },
    );
    assert_eq!(result.targets.len(), 1);
    assert_eq!(result.app_ids.len(), 1);
    assert!(result.contexts.is_empty());
    assert_eq!(result.issues.malformed, 1);
    assert_eq!(result.completeness, RegistrySourceCompleteness::Partial);
}

#[test]
fn argument_only_header_is_retained_without_reading_or_inventing_paths() {
    let scanner = ScriptedScanner {
        nodes: vec![node(1)],
        entries: 1,
    };
    let result = collect_root(
        StartMenuScope::User,
        r"C:\fixture".into(),
        &scanner,
        &AtomicBool::new(false),
        CollectionLimits::default(),
        |_, _, _| {
            Ok(ShortcutContents {
                target: Ok(r"c:\fixture\tool.exe".into()),
                app_id: Ok(None),
                context: Ok(super::super::ShortcutPathContext {
                    has_arguments: true,
                    ..Default::default()
                }),
            })
        },
    );
    assert_eq!(result.contexts.len(), 1);
    assert!(result.contexts[0].has_arguments);
    assert!(result.contexts[0].working_directory_key.is_none());
    assert!(result.contexts[0].icon_location_key.is_none());
    assert_eq!(
        result.contexts[0].target_key.as_deref(),
        Some(r"c:\fixture\tool.exe")
    );
}

#[test]
fn content_reads_stop_between_chunks_without_retrying_cancelled_read_exact() {
    struct CancelAfterRead<'a> {
        inner: Cursor<Vec<u8>>,
        cancelled: &'a AtomicBool,
        calls: usize,
    }
    impl Read for CancelAfterRead<'_> {
        fn read(&mut self, output: &mut [u8]) -> io::Result<usize> {
            self.calls += 1;
            let read = self.inner.read(output)?;
            self.cancelled.store(true, Ordering::Relaxed);
            Ok(read)
        }
    }
    impl Seek for CancelAfterRead<'_> {
        fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
            self.inner.seek(pos)
        }
    }
    let cancelled = AtomicBool::new(false);
    let control = ReadControl::new(&cancelled, CollectionLimits::default());
    let mut metrics = ShortcutCollectionMetrics::default();
    let mut source = CancelAfterRead {
        inner: Cursor::new(vec![0; 20_000]),
        cancelled: &cancelled,
        calls: 0,
    };
    let mut output = [0; 10_000];
    assert!(ControlledReader::new(&mut source, &control, &mut metrics)
        .read_exact(&mut output)
        .is_err());
    assert_eq!(source.calls, 1);
    assert_eq!(metrics.content_bytes, 4096);
    assert_eq!(metrics.largest_read_request, 4096);
}

#[test]
fn oversized_link_info_and_multiple_failures_share_one_strict_byte_budget() {
    let mut bytes = link(r"C:\fixture\tool.exe", "", true);
    bytes.resize(HEADER_SIZE + MAX_LINK_INFO_BYTES, 0);
    put(&mut bytes, HEADER_SIZE, MAX_LINK_INFO_BYTES);
    let limits = CollectionLimits {
        max_content_bytes: 500,
        ..Default::default()
    };
    let scanner = ScriptedScanner {
        nodes: vec![node(1), node(2)],
        entries: 2,
    };
    let result = collect_scripted(
        &scanner,
        &AtomicBool::new(false),
        limits,
        |_, control, metrics| {
            read_cached_target(&mut ControlledReader::new(
                Cursor::new(&bytes),
                control,
                metrics,
            ))
        },
    );
    assert_eq!(result.metrics.content_bytes, 500);
    assert_eq!(result.metrics.attempted_links, 1);
    assert!(result.targets.is_empty());
    assert_eq!(result.issues.budget, 1);
    assert_eq!(result.completeness, RegistrySourceCompleteness::Partial);
    assert_eq!(result.issue_count(), result.issues.total());
}

#[test]
fn completed_target_at_exact_byte_budget_is_kept_but_another_read_is_not_scheduled() {
    let bytes = link(r"C:\fixture\tool.exe", "", true);
    let limits = CollectionLimits {
        max_content_bytes: bytes.len() as u64,
        ..Default::default()
    };
    let scanner = ScriptedScanner {
        nodes: vec![node(1), node(2)],
        entries: 2,
    };
    let result = collect_scripted(
        &scanner,
        &AtomicBool::new(false),
        limits,
        |_, control, metrics| {
            read_cached_target(&mut ControlledReader::new(
                Cursor::new(&bytes),
                control,
                metrics,
            ))
        },
    );
    assert_eq!(result.targets.len(), 1);
    assert_eq!(result.metrics.attempted_links, 1);
    assert_eq!(result.metrics.content_bytes, bytes.len() as u64);
    assert_eq!(result.issues.budget, 1);
}

#[test]
fn cancelled_collection_discards_already_parsed_targets_and_stops_new_reads() {
    let scanner = ScriptedScanner {
        nodes: vec![node(1), node(2), node(3)],
        entries: 3,
    };
    let cancelled = AtomicBool::new(false);
    let mut calls = 0;
    let result = collect_scripted(
        &scanner,
        &cancelled,
        CollectionLimits::default(),
        |_, _, _| {
            calls += 1;
            if calls == 2 {
                cancelled.store(true, Ordering::Relaxed);
            }
            Ok(r"c:\fixture\tool.exe".into())
        },
    );
    assert_eq!(calls, 2);
    assert!(result.targets.is_empty());
    assert_eq!(result.completeness, RegistrySourceCompleteness::Cancelled);
    assert_eq!(result.issues.cancelled, 1);
}

#[test]
fn link_and_entry_budgets_stop_scheduling_and_invalid_nodes_never_reach_reader() {
    let scanner = ScriptedScanner {
        nodes: (1..=6).map(node).collect(),
        entries: 6,
    };
    let result = collect_scripted(
        &scanner,
        &AtomicBool::new(false),
        CollectionLimits {
            max_links: 3,
            ..Default::default()
        },
        |_, _, _| Ok(r"c:\fixture\tool.exe".into()),
    );
    assert_eq!(result.metrics.retained_links, 3);
    assert_eq!(result.metrics.attempted_links, 3);
    assert_eq!(result.issues.budget, 1);
    let result = collect_scripted(
        &scanner,
        &AtomicBool::new(false),
        CollectionLimits {
            max_entries: 6,
            ..Default::default()
        },
        |_, _, _| panic!("entry limit must stop before content reads"),
    );
    assert_eq!(result.metrics.attempted_links, 0);
    assert_eq!(result.issues.budget, 1);
    let mut invalid = vec![node(1), node(2), node(3), node(4)];
    invalid[0].file_id = None;
    invalid[1].reparse_tag = Some(1);
    invalid[2].scan_state = ScanState::ChangedDuringScan;
    invalid[3].node_type = NodeType::Directory;
    let result = collect_scripted(
        &ScriptedScanner {
            nodes: invalid,
            entries: 4,
        },
        &AtomicBool::new(false),
        CollectionLimits::default(),
        |_, _, _| panic!("ineligible node must not be opened"),
    );
    assert_eq!(result.metrics.retained_links, 0);
    assert_eq!(result.issues.read_failed, 3);
}

#[test]
fn failed_enumeration_does_not_schedule_previously_emitted_content() {
    struct FailedAfterNode;
    impl Scanner for FailedAfterNode {
        fn scan(
            &self,
            _: &ScanRequest,
            _: &CancellationToken,
            emit: &mut (dyn FnMut(ScanEvent) + Send),
        ) -> ScanTerminalSummary {
            emit(ScanEvent::Node(node(1)));
            terminal(ScanTerminalStatus::Failed, 1)
        }
    }
    let result = collect_scripted(
        &FailedAfterNode,
        &AtomicBool::new(false),
        CollectionLimits::default(),
        |_, _, _| panic!("failed enumeration cannot schedule content reads"),
    );
    assert_eq!(result.metrics.retained_links, 1);
    assert_eq!(result.metrics.attempted_links, 0);
    assert!(result.targets.is_empty());
    assert_eq!(result.completeness, RegistrySourceCompleteness::Unavailable);
}

#[test]
fn failure_categories_are_bounded_path_free_counts_and_valid_siblings_survive() {
    let scanner = ScriptedScanner {
        nodes: (1..=4).map(node).collect(),
        entries: 4,
    };
    let mut calls = 0;
    let result = collect_scripted(
        &scanner,
        &AtomicBool::new(false),
        CollectionLimits::default(),
        |_, _, _| {
            calls += 1;
            match calls {
                1 => Err(io::Error::new(io::ErrorKind::Unsupported, "private target")),
                2 => Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "private malformed name",
                )),
                3 => Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    "private path",
                )),
                _ => Ok(r"c:\fixture\tool.exe".into()),
            }
        },
    );
    assert_eq!(result.targets.len(), 1);
    assert_eq!(result.issue_count(), 3);
    assert_eq!(
        (
            result.issues.unsupported,
            result.issues.malformed,
            result.issues.read_failed
        ),
        (1, 1, 1)
    );
    assert!(!format!("{:?}{:?}", result.issues, result.metrics).contains("private"));
}

#[test]
fn a_slow_content_read_checks_deadline_after_it_returns_and_publishes_no_target() {
    struct SlowRead(Cursor<Vec<u8>>);
    impl Read for SlowRead {
        fn read(&mut self, output: &mut [u8]) -> io::Result<usize> {
            std::thread::sleep(Duration::from_millis(20));
            self.0.read(output)
        }
    }
    impl Seek for SlowRead {
        fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
            self.0.seek(pos)
        }
    }
    let cancelled = AtomicBool::new(false);
    let control = ReadControl::new(
        &cancelled,
        CollectionLimits {
            budget: Duration::from_millis(5),
            ..Default::default()
        },
    );
    let mut metrics = ShortcutCollectionMetrics::default();
    let mut reader = ControlledReader::new(
        SlowRead(Cursor::new(link(r"C:\fixture\tool.exe", "", true))),
        &control,
        &mut metrics,
    );
    assert!(read_cached_target(&mut reader).is_err());
    assert!(metrics.content_bytes <= HEADER_SIZE as u64);
}

struct BlockedRoot {
    release: Arc<AtomicBool>,
    calls: Arc<std::sync::atomic::AtomicUsize>,
}
impl scan_core::ReadOnlyScanSource for BlockedRoot {
    fn observe_root(
        &self,
        _: &std::path::Path,
    ) -> Result<scan_core::ObservedEntry, scan_core::ScanIssue> {
        self.calls.fetch_add(1, Ordering::Relaxed);
        let safety_deadline = Instant::now() + Duration::from_secs(5);
        while !self.release.load(Ordering::Relaxed) && Instant::now() < safety_deadline {
            std::thread::sleep(Duration::from_millis(1));
        }
        Ok(scan_core::ObservedEntry::directory("owned-test-root"))
    }
    fn read_directory<'a>(
        &'a self,
        _: &'a std::path::Path,
    ) -> Result<Box<dyn Iterator<Item = scan_core::SourceOutcome> + Send + 'a>, scan_core::ScanIssue>
    {
        Ok(Box::new(std::iter::empty()))
    }
}

#[test]
fn no_event_timeout_retains_one_worker_and_repeated_collection_cannot_spawn_more() {
    let release = Arc::new(AtomicBool::new(false));
    struct ReleaseOnDrop(Arc<AtomicBool>);
    impl Drop for ReleaseOnDrop {
        fn drop(&mut self) {
            self.0.store(true, Ordering::Relaxed);
        }
    }
    let _release_guard = ReleaseOnDrop(Arc::clone(&release));
    let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let engine = scan_core::ScanEngine::new(
        BlockedRoot {
            release: Arc::clone(&release),
            calls: Arc::clone(&calls),
        },
        scan_core::ScanLimits::new(1, 2, 2, 16).unwrap(),
    );
    let started = Instant::now();
    let result = collect_scripted(
        &engine,
        &AtomicBool::new(false),
        CollectionLimits {
            budget: Duration::from_millis(60),
            ..Default::default()
        },
        |_, _, _| panic!("no nodes emitted"),
    );
    assert!(started.elapsed() < Duration::from_secs(2));
    assert_eq!(result.metrics.lingering_workers, 1);
    assert_eq!(result.issues.budget, 1);
    for _ in 0..5 {
        let rejected = collect_scripted(
            &engine,
            &AtomicBool::new(false),
            CollectionLimits::default(),
            |_, _, _| panic!("lingering worker must block another read"),
        );
        assert_eq!(
            rejected.completeness,
            RegistrySourceCompleteness::Unavailable
        );
        assert_eq!(rejected.metrics.lingering_workers, 1);
        assert_eq!(calls.load(Ordering::Relaxed), 1);
    }
    release.store(true, Ordering::Relaxed);
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        let next = collect_scripted(
            &engine,
            &AtomicBool::new(false),
            CollectionLimits::default(),
            |_, _, _| panic!("empty root"),
        );
        if next.metrics.lingering_workers == 0 {
            assert_eq!(next.completeness, RegistrySourceCompleteness::Partial);
            break;
        }
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(calls.load(Ordering::Relaxed), 2);
}

#[cfg(windows)]
struct OwnedLinks {
    root: PathBuf,
    identity: FileIdentity,
    payloads: Vec<Vec<u8>>,
}

#[cfg(windows)]
fn canonical_temp_dir() -> PathBuf {
    let canonical = std::env::temp_dir().canonicalize().unwrap();
    match canonical.to_str().and_then(|s| s.strip_prefix(r"\\?\")) {
        Some(stripped) => PathBuf::from(stripped),
        None => canonical,
    }
}

#[cfg(windows)]
impl OwnedLinks {
    fn create(count: usize) -> Self {
        let root = canonical_temp_dir().join(format!(
            "slothspace-owned-shortcut-bench-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&root).unwrap();
        std::fs::write(root.join(".slothspace-owned"), b"shortcut-benchmark-v1").unwrap();
        let identity = crate::inspect_path(&root).unwrap().file_identity.unwrap();
        let mut payloads = Vec::with_capacity(count);
        for index in 0..count {
            let mut bytes = link(
                if index % 2 == 0 {
                    r"C:\fixture\程序\tool.exe"
                } else {
                    r"C:\fixture\tool.exe"
                },
                "",
                index % 2 == 0,
            );
            // Complete ExtraData framing for the identity reader.
            bytes.extend([0; 4]);
            if index % 10 == 8 {
                put(&mut bytes, 20, 0x102);
            }
            if index % 10 == 9 {
                bytes.truncate(12);
            }
            std::fs::write(root.join(format!("隔离链接-{index:05}.lnk")), &bytes).unwrap();
            payloads.push(bytes);
        }
        Self {
            root,
            identity,
            payloads,
        }
    }

    fn verify_and_remove(self) {
        for (index, before) in self.payloads.iter().enumerate() {
            assert_eq!(
                &std::fs::read(self.root.join(format!("隔离链接-{index:05}.lnk"))).unwrap(),
                before
            );
        }
        assert_eq!(
            std::fs::read(self.root.join(".slothspace-owned")).unwrap(),
            b"shortcut-benchmark-v1"
        );
        let metadata = crate::inspect_path(&self.root).unwrap();
        assert_eq!(metadata.file_identity.as_ref(), Some(&self.identity));
        assert!(metadata.reparse_tag.is_none());
        let resolved = self.root.canonicalize().unwrap();
        assert_eq!(
            resolved.parent(),
            Some(std::env::temp_dir().canonicalize().unwrap().as_path())
        );
        assert!(resolved
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("slothspace-owned-shortcut-bench-"));
        std::fs::remove_dir_all(resolved).unwrap();
    }
}

#[cfg(windows)]
#[test]
#[ignore = "explicit native 100/5000 owned-link benchmark; writes only marked temporary fixtures, aggregate output only"]
fn native_owned_shortcut_collection_benchmark() {
    for count in [100, 5_000] {
        let fixture = OwnedLinks::create(count);
        let engine = scan_core::ScanEngine::new(
            crate::WindowsReadOnlyScanSource::default(),
            scan_core::ScanLimits::new(1, 2, 2, 16).unwrap(),
        );
        let mut elapsed_us = Vec::new();
        let memory_before = crate::current_process_memory().unwrap();
        for iteration in 0..5 {
            let started = Instant::now();
            let result = collect_root(
                StartMenuScope::User,
                fixture.root.clone(),
                &engine,
                &AtomicBool::new(false),
                CollectionLimits::default(),
                crate::raw::read_shortcut_contents,
            );
            let micros = started.elapsed().as_micros();
            elapsed_us.push(micros);
            assert!(result.metrics.retained_links <= 5_000);
            assert!(result.metrics.content_bytes <= 8 * 1024 * 1024);
            assert!(result.metrics.largest_read_request <= 4096);
            assert_eq!(result.metrics.lingering_workers, 0);
            assert_eq!(result.completeness, RegistrySourceCompleteness::Partial);
            // A full run must preserve every eligible sibling and each failure category.
            if result.issues.budget == 0 {
                assert_eq!(result.metrics.attempted_links, count as u64);
                assert_eq!(result.targets.len(), count * 8 / 10);
                assert_eq!(result.issues.unsupported, count as u32 / 10);
                // One truncated link fails each independent target, AppID, and context read.
                assert_eq!(result.issues.malformed, count as u32 * 3 / 10);
                assert_eq!(result.issues.read_failed, 0);
            }
            println!("shortcut fixture sample: count={count}, iteration={iteration}, elapsed_us={micros}, targets={}, entries={}, retained={}, attempted={}, content_bytes={}, max_read={}, issues={:?}", result.targets.len(), result.metrics.entries_seen, result.metrics.retained_links, result.metrics.attempted_links, result.metrics.content_bytes, result.metrics.largest_read_request, result.issues);
        }
        let first_us = elapsed_us[0];
        elapsed_us.sort_unstable();
        let memory_after = crate::current_process_memory().unwrap();
        println!("shortcut fixture distribution: count={count}, samples=5, first_us={first_us}, median_us={}, p95_us={}, max_us={}, working_set_before={}, working_set_after={}, process_peak_after={}", elapsed_us[2], elapsed_us[(elapsed_us.len() * 95).div_ceil(100) - 1], elapsed_us[4], memory_before.working_set_bytes, memory_after.working_set_bytes, memory_after.peak_working_set_bytes);
        let cancelled = AtomicBool::new(false);
        let mut requested_at = None;
        let mut read_count = 0;
        let started = Instant::now();
        let result = collect_root(
            StartMenuScope::User,
            fixture.root.clone(),
            &engine,
            &cancelled,
            CollectionLimits::default(),
            |node, control, metrics| {
                read_count += 1;
                if read_count == count / 2 {
                    requested_at = Some(Instant::now());
                    cancelled.store(true, Ordering::Relaxed);
                }
                crate::raw::read_shortcut_contents(node, control, metrics)
            },
        );
        let cancel_us = requested_at
            .expect("fixture must reach its cancellation checkpoint")
            .elapsed()
            .as_micros();
        assert_eq!(result.completeness, RegistrySourceCompleteness::Cancelled);
        assert!(result.targets.is_empty());
        assert_eq!(read_count, count / 2);
        assert_eq!(result.issues.cancelled, 1);
        println!("shortcut fixture cancellation: count={count}, after_attempts={read_count}, request_to_return_us={cancel_us}, total_us={}, content_bytes={}", started.elapsed().as_micros(), result.metrics.content_bytes);
        fixture.verify_and_remove();
    }
}

#[cfg(windows)]
#[test]
fn native_owned_app_id_collection_keeps_same_handle_target_and_file_unchanged() {
    let mut fixture = OwnedLinks::create(1);
    let property = super::super::app_id::tests::store("Fixture.Product!Main");
    let bytes = &mut fixture.payloads[0];
    // Replace the existing terminal ExtraData block with the test property store.
    bytes.truncate(bytes.len() - 4);
    bytes.extend_from_slice(&((property.len() + 8) as u32).to_le_bytes());
    bytes.extend_from_slice(&0xa0000009_u32.to_le_bytes());
    bytes.extend(property);
    bytes.extend([0; 4]);
    std::fs::write(fixture.root.join("隔离链接-00000.lnk"), bytes).unwrap();
    let engine = scan_core::ScanEngine::new(
        crate::WindowsReadOnlyScanSource::default(),
        scan_core::ScanLimits::new(1, 2, 2, 16).unwrap(),
    );
    let result = collect_root(
        StartMenuScope::User,
        fixture.root.clone(),
        &engine,
        &AtomicBool::new(false),
        CollectionLimits::default(),
        crate::raw::read_shortcut_contents,
    );
    assert_eq!(result.app_ids.len(), 1);
    assert_eq!(result.app_ids[0].app_id.as_str(), "Fixture.Product!Main");
    assert_eq!(
        result.app_ids[0].target_key.as_deref(),
        Some(r"c:\fixture\程序\tool.exe")
    );
    assert!(result.metrics.content_bytes <= 8 * 1024 * 1024);
    assert!(result.metrics.largest_read_request <= 4096);
    fixture.verify_and_remove();
}

#[cfg(windows)]
#[test]
fn native_owned_shell_resolve_does_not_change_valid_or_missing_fixture_link() {
    let mut fixture = OwnedLinks::create(1);
    let root_meta = crate::inspect_path(&fixture.root).unwrap();
    assert_eq!(root_meta.file_identity.as_ref(), Some(&fixture.identity));
    assert!(root_meta.reparse_tag.is_none());
    crate::raw::create_owned_app_id_link(&fixture.root).expect("create Shell fixture");
    let path = fixture.root.join("隔离链接-00000.lnk");
    fixture.payloads[0] = std::fs::read(&path).unwrap();
    let valid_start = Instant::now();
    let valid = crate::raw::resolve_owned_shell_fixture(&fixture.root);
    let valid_us = valid_start.elapsed().as_micros();
    assert!(valid.is_ok(), "owned valid link should resolve");
    assert_eq!(std::fs::read(&path).unwrap(), fixture.payloads[0]);
    let dummy = fixture.root.join("fixture.exe");
    assert_eq!(std::fs::read(&dummy).unwrap(), b"fixture; never execute");
    std::fs::remove_file(&dummy).unwrap();
    assert!(!dummy.exists());
    let missing_start = Instant::now();
    let missing = crate::raw::resolve_owned_shell_fixture(&fixture.root);
    let missing_us = missing_start.elapsed().as_micros();
    assert_eq!(std::fs::read(&path).unwrap(), fixture.payloads[0]);
    println!(
        "owned Shell Resolve fixture: valid_ok={}, missing_ok={}, valid_us={}, missing_us={}",
        valid.is_ok(),
        missing.is_ok(),
        valid_us,
        missing_us
    );
    fixture.verify_and_remove();
}

#[cfg(windows)]
#[test]
#[ignore = "explicit owned Shell Resolve fixture with child-process deadline and window sampling"]
fn native_owned_resolve_window_and_deadline_sample() {
    use std::process::{Command, Stdio};

    const ROOT_ENV: &str = "SLOTHSPACE_TEST_RESOLVE_OWNED_ROOT";
    const MODE_ENV: &str = "SLOTHSPACE_TEST_RESOLVE_MODE";
    const TEST_NAME: &str = "application_catalog::shortcuts::collection::tests::native_owned_resolve_window_and_deadline_sample";
    if let Some(root) = std::env::var_os(ROOT_ENV) {
        let mode = std::env::var(MODE_ENV).expect("owned test mode");
        if mode == "window" {
            crate::raw::create_owned_test_window().expect("create zero-sized test window");
            std::thread::sleep(Duration::from_secs(60));
            return;
        }
        if mode == "hang" {
            let root = std::path::Path::new(&root).canonicalize().unwrap();
            assert_eq!(
                root.parent(),
                Some(std::env::temp_dir().canonicalize().unwrap().as_path())
            );
            assert!(root
                .file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("slothspace-owned-shortcut-bench-"));
            assert_eq!(
                std::fs::read(root.join(".slothspace-owned")).unwrap(),
                b"shortcut-benchmark-v1"
            );
            std::fs::write(root.join(".hang-ready"), b"owned test child").unwrap();
            std::thread::sleep(Duration::from_secs(60));
            return;
        }
        let result = crate::raw::resolve_owned_shell_fixture(std::path::Path::new(&root));
        if mode == "present" {
            assert!(result.is_ok(), "owned existing target must resolve");
        }
        return;
    }

    let mut fixture = OwnedLinks::create(1);
    crate::raw::create_owned_app_id_link(&fixture.root).expect("create owned Shell fixture");
    let link = fixture.root.join("隔离链接-00000.lnk");
    fixture.payloads[0] = std::fs::read(&link).unwrap();
    let dummy = fixture.root.join("fixture.exe");
    let mut results = Vec::new();
    for mode in ["present", "missing", "hang", "window"] {
        if mode == "missing" {
            assert_eq!(std::fs::read(&dummy).unwrap(), b"fixture; never execute");
            std::fs::remove_file(&dummy).unwrap();
        }
        let mut command = Command::new(std::env::current_exe().unwrap());
        command
            .args(["--ignored", "--exact", TEST_NAME, "--test-threads=1"])
            .env(ROOT_ENV, &fixture.root)
            .env(MODE_ENV, mode)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let mut child = command.spawn().expect("start own test executable");
        let started = Instant::now();
        let mut samples = 0_u64;
        let mut visible = false;
        let mut monitor_failed = false;
        let mut timed_out = false;
        let status = loop {
            samples += 1;
            match crate::raw::owned_test_process_has_visible_window(child.id()) {
                Ok(found) => visible |= found,
                Err(_) => monitor_failed = true,
            }
            let deadline = if mode == "hang" {
                Duration::from_secs(2)
            } else {
                Duration::from_secs(5)
            };
            if visible || monitor_failed || started.elapsed() >= deadline {
                timed_out = !visible && !monitor_failed;
                let _ = child.kill();
                break child.wait().expect("reap own test child");
            }
            if let Some(status) = child.try_wait().expect("poll own test child") {
                break status;
            }
            std::thread::sleep(Duration::from_millis(2));
        };
        results.push((
            mode,
            status.success(),
            started.elapsed().as_micros(),
            samples,
            visible,
            monitor_failed,
            timed_out,
        ));
        assert_eq!(std::fs::read(&link).unwrap(), fixture.payloads[0]);
    }
    let hang_ready = std::fs::read(fixture.root.join(".hang-ready")).ok();
    fixture.verify_and_remove();
    assert_eq!(hang_ready.as_deref(), Some(b"owned test child".as_slice()));
    for (mode, success, elapsed_us, samples, visible, monitor_failed, timed_out) in results {
        println!("owned Resolve child: mode={mode}, success={success}, elapsed_us={elapsed_us}, samples={samples}, visible={visible}, monitor_failed={monitor_failed}, timed_out={timed_out}");
        assert!(!monitor_failed);
        if mode == "window" {
            assert!(visible && !timed_out && !success);
        } else if mode == "hang" {
            assert!(!visible);
            assert!(timed_out && !success);
        } else {
            assert!(!visible);
            assert!(success && !timed_out);
        }
    }
}

#[cfg(windows)]
#[test]
fn native_windows_shell_generated_app_id_link_is_read_without_mutation() {
    let mut fixture = OwnedLinks::create(1);
    let before_root = crate::inspect_path(&fixture.root).unwrap();
    assert_eq!(before_root.file_identity.as_ref(), Some(&fixture.identity));
    assert!(before_root.reparse_tag.is_none());
    crate::raw::create_owned_app_id_link(&fixture.root).expect("create Shell fixture");
    let link_path = fixture.root.join("隔离链接-00000.lnk");
    fixture.payloads[0] = std::fs::read(&link_path).unwrap();
    let engine = scan_core::ScanEngine::new(
        crate::WindowsReadOnlyScanSource::default(),
        scan_core::ScanLimits::new(1, 2, 2, 16).unwrap(),
    );
    let result = collect_root(
        StartMenuScope::User,
        fixture.root.clone(),
        &engine,
        &AtomicBool::new(false),
        CollectionLimits::default(),
        crate::raw::read_shortcut_contents,
    );
    assert_eq!(result.app_ids.len(), 1);
    assert_eq!(result.app_ids[0].app_id.as_str(), "SlothSpace.Fixture!App");
    assert!(result.app_ids[0].target_key.is_some());
    assert_eq!(result.contexts.len(), 1);
    assert!(result.contexts[0].has_arguments);
    assert_eq!(
        result.contexts[0].working_directory_key,
        fixture
            .root
            .to_str()
            .and_then(crate::application_catalog::registry::local_path_comparison_key)
    );
    assert_eq!(
        result.contexts[0].icon_location_key,
        fixture
            .root
            .join("fixture.exe")
            .to_str()
            .and_then(crate::application_catalog::registry::local_path_comparison_key)
    );
    assert!(result.contexts[0].target_key.is_some());
    assert_eq!(std::fs::read(&link_path).unwrap(), fixture.payloads[0]);
    let dummy = fixture.root.join("fixture.exe");
    assert_eq!(std::fs::read(&dummy).unwrap(), b"fixture; never execute");
    std::fs::remove_file(dummy).unwrap();
    fixture.verify_and_remove();
}

#[cfg(windows)]
#[test]
fn native_target_and_app_id_fail_independently_on_the_same_handle() {
    let mut fixture = OwnedLinks::create(2);
    for (index, bytes) in fixture.payloads.iter_mut().enumerate() {
        let mut property = super::super::app_id::tests::store("Fixture.Product!Main");
        if index == 0 {
            property[24 + 9] = 30;
        } else {
            put(bytes, 20, 0x102);
        }
        bytes.truncate(bytes.len() - 4);
        bytes.extend_from_slice(&((property.len() + 8) as u32).to_le_bytes());
        bytes.extend_from_slice(&0xa0000009_u32.to_le_bytes());
        bytes.extend(property);
        bytes.extend([0; 4]);
        std::fs::write(fixture.root.join(format!("隔离链接-{index:05}.lnk")), bytes).unwrap();
    }
    let engine = scan_core::ScanEngine::new(
        crate::WindowsReadOnlyScanSource::default(),
        scan_core::ScanLimits::new(1, 2, 2, 16).unwrap(),
    );
    let result = collect_root(
        StartMenuScope::User,
        fixture.root.clone(),
        &engine,
        &AtomicBool::new(false),
        CollectionLimits::default(),
        crate::raw::read_shortcut_contents,
    );
    assert_eq!(result.targets.len(), 1);
    assert_eq!(result.app_ids.len(), 1);
    assert!(result.app_ids[0].target_key.is_none());
    assert_eq!(result.issues.unsupported, 1);
    assert_eq!(result.issues.malformed, 1);
    fixture.verify_and_remove();
}

#[cfg(windows)]
#[test]
fn native_sharing_denial_is_counted_without_reading_locked_content() {
    use std::os::windows::fs::OpenOptionsExt;
    let fixture = OwnedLinks::create(10);
    let locked = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(fixture.root.join("隔离链接-00000.lnk"))
        .unwrap();
    let engine = scan_core::ScanEngine::new(
        crate::WindowsReadOnlyScanSource::default(),
        scan_core::ScanLimits::new(1, 2, 2, 16).unwrap(),
    );
    let result = collect_root(
        StartMenuScope::User,
        fixture.root.clone(),
        &engine,
        &AtomicBool::new(false),
        CollectionLimits::default(),
        |node, control, metrics| {
            Ok(ShortcutContents {
                target: crate::raw::read_shortcut_cached_target(node, control, metrics),
                app_id: Ok(None),
                context: Ok(Default::default()),
            })
        },
    );
    assert_eq!(result.metrics.attempted_links, 10);
    assert_eq!(result.issues.read_failed, 1);
    assert_eq!(result.targets.len(), 7);
    assert_eq!(result.issues.unsupported, 1);
    assert_eq!(result.issues.malformed, 1);
    assert_eq!(result.completeness, RegistrySourceCompleteness::Partial);
    drop(locked);
    fixture.verify_and_remove();
}
