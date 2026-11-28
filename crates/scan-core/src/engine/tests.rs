use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use crossbeam_channel::bounded;

use fs_model::NodeType;

use super::*;
use crate::{
    ReadOnlyScanSource, ScanEvent, ScanRequest, ScanTerminalStatus, Scanner, SourceOutcome,
};

const TEST_TIMEOUT: Duration = Duration::from_secs(2);

fn collect_scan<S: ReadOnlyScanSource>(
    engine: &ScanEngine<S>,
    cancellation: &CancellationToken,
) -> (ScanTerminalSummary, Vec<ScanEvent>) {
    let mut events = Vec::new();
    let summary = engine.scan(
        &ScanRequest::safe_default("root"),
        cancellation,
        &mut |event| events.push(event),
    );
    (summary, events)
}

fn assert_terminal_contract(events: &[ScanEvent], summary: &ScanTerminalSummary) {
    let terminals = events
        .iter()
        .filter_map(|event| match event {
            ScanEvent::Terminal(terminal) => Some(terminal),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(terminals, vec![summary]);
    assert!(matches!(events.last(), Some(ScanEvent::Terminal(last)) if last == summary));
}

#[derive(Debug, Default)]
struct BlockingPoint {
    started: AtomicUsize,
    released: Mutex<bool>,
    changed: Condvar,
}

impl BlockingPoint {
    fn block(&self) {
        self.started.fetch_add(1, Ordering::AcqRel);
        let mut released = lock_recover(&self.released);
        while !*released {
            released = self
                .changed
                .wait(released)
                .unwrap_or_else(std::sync::PoisonError::into_inner);
        }
    }

    fn wait_until_started(&self) {
        let deadline = Instant::now() + TEST_TIMEOUT;
        while self.started.load(Ordering::Acquire) == 0 {
            assert!(
                Instant::now() < deadline,
                "blocking source call did not start before the test deadline"
            );
            thread::park_timeout(Duration::from_millis(1));
        }
    }

    fn release(&self) {
        *lock_recover(&self.released) = true;
        self.changed.notify_all();
    }
}

fn wait_until_no_lingering<S: ReadOnlyScanSource>(engine: &ScanEngine<S>) {
    let deadline = Instant::now() + TEST_TIMEOUT;
    while engine.reap_lingering_workers() != 0 {
        assert!(
            Instant::now() < deadline,
            "lingering source worker did not finish before the test deadline"
        );
        thread::park_timeout(Duration::from_millis(1));
    }
}

#[derive(Debug)]
struct GeneratedTreeSource {
    directory_count: usize,
    files_per_directory: usize,
}

impl ReadOnlyScanSource for GeneratedTreeSource {
    fn observe_root(&self, _root: &Path) -> Result<ObservedEntry, ScanIssue> {
        Ok(ObservedEntry::directory("root"))
    }

    fn read_directory<'a>(
        &'a self,
        directory: &'a Path,
    ) -> Result<Box<dyn Iterator<Item = SourceOutcome> + Send + 'a>, ScanIssue> {
        if directory == Path::new("root") {
            let children = (0..self.directory_count)
                .map(|index| SourceOutcome::Entry(ObservedEntry::directory(format!("d{index:04}"))))
                .collect::<Vec<_>>();
            return Ok(Box::new(children.into_iter()));
        }

        let children = (0..self.files_per_directory)
            .map(|index| {
                SourceOutcome::Entry(ObservedEntry::file(format!("f{index:04}.bin"), 1, Some(1)))
            })
            .collect::<Vec<_>>();
        Ok(Box::new(children.into_iter()))
    }
}

#[test]
fn limits_publish_the_actual_scheduler_bounds() {
    assert!(ScanLimits::new(0, 1, 1, 1).is_none());
    assert!(ScanLimits::new(1, 0, 1, 1).is_none());
    assert!(ScanLimits::new(1, 1, 0, 1).is_none());
    assert!(ScanLimits::new(1, 1, 1, 0).is_none());

    let limits = ScanLimits::new(3, 5, 7, 11)
        .unwrap()
        .with_entry_chunk_size(13)
        .unwrap();
    assert_eq!(limits.worker_count(), 3);
    assert_eq!(limits.work_queue_capacity(), 5);
    assert_eq!(limits.result_queue_capacity(), 7);
    assert_eq!(limits.event_queue_capacity(), 11);
    assert_eq!(limits.entry_chunk_size(), 13);
    assert_eq!(limits.max_outstanding_directory_jobs(), 8);
    assert_eq!(limits.max_buffered_worker_chunks(), 3);
    assert_eq!(limits.max_buffered_worker_outcomes(), 39);
    assert!(limits.with_entry_chunk_size(0).is_none());
}

#[test]
fn high_fanout_scan_is_complete_and_has_one_terminal() {
    const DIRECTORIES: usize = 128;
    const FILES_PER_DIRECTORY: usize = 17;
    let limits = ScanLimits::new(4, 2, 1, 2)
        .unwrap()
        .with_entry_chunk_size(3)
        .unwrap();
    let engine = ScanEngine::new(
        GeneratedTreeSource {
            directory_count: DIRECTORIES,
            files_per_directory: FILES_PER_DIRECTORY,
        },
        limits,
    );

    let (first, first_events) = collect_scan(&engine, &CancellationToken::default());
    let (second, second_events) = collect_scan(&engine, &CancellationToken::default());
    let expected_files = DIRECTORIES * FILES_PER_DIRECTORY;
    let expected_entries = 1 + DIRECTORIES + expected_files;

    for (summary, events) in [(&first, &first_events), (&second, &second_events)] {
        assert_eq!(summary.status, ScanTerminalStatus::Completed);
        assert_eq!(summary.entries_seen, expected_entries as u64);
        assert_eq!(summary.files_seen, expected_files as u64);
        assert_eq!(summary.directories_seen, (DIRECTORIES + 1) as u64);
        assert_eq!(summary.logical_bytes_seen, expected_files as u64);
        assert_eq!(summary.allocated_size, Some(expected_files as u64));
        assert_eq!(summary.nodes_emitted, expected_entries as u64);
        assert_eq!(summary.issue_count, 0);
        assert_eq!(summary.lingering_workers, 0);
        // O3: peak_queued_directory_jobs 用 observe 模式，只保证不超出 capacity
        assert!(summary.runtime.peak_queued_directory_jobs <= limits.work_queue_capacity() as u64);
        assert!(
            summary.runtime.peak_outstanding_directory_jobs
                <= limits.max_outstanding_directory_jobs() as u64
        );
        assert!(
            summary.runtime.peak_buffered_worker_chunks
                <= limits.max_buffered_worker_chunks() as u64
        );
        assert!(
            summary.runtime.peak_buffered_worker_outcomes
                <= limits.max_buffered_worker_outcomes() as u64
        );
        assert!(summary.runtime.peak_event_queue_depth <= limits.event_queue_capacity() as u64);
        assert_terminal_contract(events, summary);

        let progress = events
            .iter()
            .filter_map(|event| match event {
                ScanEvent::Progress(progress) => Some(progress),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert!(progress.windows(2).all(|pair| {
            pair[0].entries_seen <= pair[1].entries_seen
                && pair[0].directories_seen <= pair[1].directories_seen
                && pair[0].logical_bytes_seen <= pair[1].logical_bytes_seen
        }));
    }

    // O3: 节点顺序和 ID 分配不再确定（worker 调度顺序不同导致 ID 不同）
    // 只检查集合的名称和类型组合完全相同
    let names_of = |events: &[ScanEvent]| -> std::collections::BTreeSet<String> {
        events
            .iter()
            .filter_map(|event| match event {
                ScanEvent::Node(node) => Some(format!(
                    "{:?}:{}",
                    node.node_type,
                    node.path.to_string_lossy()
                )),
                _ => None,
            })
            .collect()
    };
    assert_eq!(
        names_of(&first_events),
        names_of(&second_events),
        "two scans should emit the same set of nodes"
    );
}

#[test]
fn cancellation_from_first_node_wins_over_worker_acknowledgement_shutdown() {
    for iteration in 0..128 {
        let limits = ScanLimits::new(4, 2, 1, 2)
            .unwrap()
            .with_entry_chunk_size(2)
            .unwrap();
        let engine = ScanEngine::new(
            GeneratedTreeSource {
                directory_count: 8,
                files_per_directory: 8,
            },
            limits,
        );
        let cancellation = CancellationToken::default();
        let callback_cancellation = cancellation.clone();
        let mut requested = false;
        let mut events = Vec::new();
        let summary = engine.scan(
            &ScanRequest::safe_default("root"),
            &cancellation,
            &mut |event| {
                if !requested && matches!(event, ScanEvent::Node(_)) {
                    requested = true;
                    callback_cancellation.cancel();
                }
                events.push(event);
            },
        );

        assert!(
            requested,
            "iteration {iteration} emitted no cancellable node"
        );
        assert_eq!(
            summary.status,
            ScanTerminalStatus::Cancelled,
            "iteration {iteration} misclassified user cancellation"
        );
        assert!(!events.iter().any(|event| matches!(
            event,
            ScanEvent::Issue(issue) if issue.kind == ScanIssueKind::Internal
        )));
        assert_terminal_contract(&events, &summary);
    }
}

#[derive(Debug)]
struct CountingIterator {
    next_calls: Arc<AtomicUsize>,
    yielded: usize,
    total: usize,
}

impl Iterator for CountingIterator {
    type Item = SourceOutcome;

    fn next(&mut self) -> Option<Self::Item> {
        self.next_calls.fetch_add(1, Ordering::AcqRel);
        if self.yielded == self.total {
            return None;
        }
        let index = self.yielded;
        self.yielded += 1;
        Some(SourceOutcome::Entry(ObservedEntry::file(
            format!("item-{index}"),
            1,
            Some(1),
        )))
    }
}

#[derive(Debug)]
struct CountingChunkSource {
    next_calls: Arc<AtomicUsize>,
    total: usize,
}

impl ReadOnlyScanSource for CountingChunkSource {
    fn observe_root(&self, _root: &Path) -> Result<ObservedEntry, ScanIssue> {
        Ok(ObservedEntry::directory("root"))
    }

    fn read_directory<'a>(
        &'a self,
        _directory: &'a Path,
    ) -> Result<Box<dyn Iterator<Item = SourceOutcome> + Send + 'a>, ScanIssue> {
        Ok(Box::new(CountingIterator {
            next_calls: Arc::clone(&self.next_calls),
            yielded: 0,
            total: self.total,
        }))
    }
}

#[test]
fn a_worker_cannot_prefetch_past_one_fixed_chunk_without_acknowledgement() {
    let next_calls = Arc::new(AtomicUsize::new(0));
    let source = CountingChunkSource {
        next_calls: Arc::clone(&next_calls),
        total: 5,
    };
    let (result_inner, result_receiver) = bounded(1);
    let runtime = Arc::new(RuntimeMetricState::default());
    let result_sender = WorkerSender {
        inner: result_inner,
        runtime: Arc::clone(&runtime),
    };
    let (ack_sender, ack_receiver) = bounded::<()>(1);
    let worker = thread::spawn(move || {
        process_directory_job(
            0,
            &source,
            &CancellationToken::default(),
            &CancellationToken::default(),
            DirectoryJob {
                node_id: NodeId(1),
                path: PathBuf::from("root"),
            },
            &result_sender,
            &ack_receiver,
            3,
        )
    });

    let first = result_receiver.recv_timeout(TEST_TIMEOUT).unwrap();
    let WorkerMessage::Chunk(first) = first else {
        panic!("the worker unexpectedly reported a panic");
    };
    runtime.buffered_worker_chunks.remove(1);
    runtime
        .buffered_worker_outcomes
        .remove(first.outcomes.len());
    assert_eq!(first.outcomes.len(), 3);
    assert!(!first.final_chunk);
    thread::park_timeout(Duration::from_millis(20));
    assert_eq!(next_calls.load(Ordering::Acquire), 3);

    ack_sender.send(()).unwrap();
    let second = result_receiver.recv_timeout(TEST_TIMEOUT).unwrap();
    let WorkerMessage::Chunk(second) = second else {
        panic!("the worker unexpectedly reported a panic");
    };
    runtime.buffered_worker_chunks.remove(1);
    runtime
        .buffered_worker_outcomes
        .remove(second.outcomes.len());
    assert_eq!(second.outcomes.len(), 2);
    assert!(second.final_chunk);
    assert_eq!(next_calls.load(Ordering::Acquire), 6);
    ack_sender.send(()).unwrap();
    assert!(worker.join().unwrap());
    let measured = runtime.snapshot();
    assert_eq!(measured.peak_buffered_worker_chunks, 1);
    assert_eq!(measured.peak_buffered_worker_outcomes, 3);
}

#[derive(Debug)]
struct SlowFirstIterator {
    point: Arc<BlockingPoint>,
    finished: bool,
}

impl Iterator for SlowFirstIterator {
    type Item = SourceOutcome;

    fn next(&mut self) -> Option<Self::Item> {
        if self.finished {
            return None;
        }
        self.finished = true;
        self.point.block();
        None
    }
}

#[derive(Debug)]
struct CountedFileIterator {
    next_calls: Arc<AtomicUsize>,
    yielded: usize,
    total: usize,
}

impl Iterator for CountedFileIterator {
    type Item = SourceOutcome;

    fn next(&mut self) -> Option<Self::Item> {
        self.next_calls.fetch_add(1, Ordering::AcqRel);
        if self.yielded == self.total {
            return None;
        }
        let index = self.yielded;
        self.yielded += 1;
        Some(SourceOutcome::Entry(ObservedEntry::file(
            format!("file-{index}"),
            1,
            Some(1),
        )))
    }
}

#[derive(Debug)]
struct SlowLowSequenceSource {
    point: Arc<BlockingPoint>,
    fast_next_calls: Arc<AtomicUsize>,
    fast_directory_count: usize,
    files_per_directory: usize,
}

impl ReadOnlyScanSource for SlowLowSequenceSource {
    fn observe_root(&self, _root: &Path) -> Result<ObservedEntry, ScanIssue> {
        Ok(ObservedEntry::directory("root"))
    }

    fn read_directory<'a>(
        &'a self,
        directory: &'a Path,
    ) -> Result<Box<dyn Iterator<Item = SourceOutcome> + Send + 'a>, ScanIssue> {
        if directory == Path::new("root") {
            let mut children = vec![SourceOutcome::Entry(ObservedEntry::directory("slow"))];
            children.extend((0..self.fast_directory_count).map(|index| {
                SourceOutcome::Entry(ObservedEntry::directory(format!("fast-{index:03}")))
            }));
            return Ok(Box::new(children.into_iter()));
        }
        if directory.file_name() == Some(std::ffi::OsStr::new("slow")) {
            return Ok(Box::new(SlowFirstIterator {
                point: Arc::clone(&self.point),
                finished: false,
            }));
        }
        Ok(Box::new(CountedFileIterator {
            next_calls: Arc::clone(&self.fast_next_calls),
            yielded: 0,
            total: self.files_per_directory,
        }))
    }

    fn cancel_pending_io(&self) {
        self.point.release();
    }
}

#[test]
fn slow_directory_does_not_block_other_workers_after_o3() {
    // O3 后，slow worker 不再阻塞 fast workers 处理结果（移除了排序约束）。
    let point = Arc::new(BlockingPoint::default());
    let fast_next_calls = Arc::new(AtomicUsize::new(0));
    const FAST_DIR_COUNT: usize = 24;
    const FILES_PER_DIR: usize = 8;
    let limits = ScanLimits::new(4, 32, 32, 4)
        .unwrap()
        .with_entry_chunk_size(2)
        .unwrap();
    let engine = Arc::new(ScanEngine::new(
        SlowLowSequenceSource {
            point: Arc::clone(&point),
            fast_next_calls: Arc::clone(&fast_next_calls),
            fast_directory_count: FAST_DIR_COUNT,
            files_per_directory: FILES_PER_DIR,
        },
        limits,
    ));
    let task_engine = Arc::clone(&engine);
    let (done_sender, done_receiver) = mpsc::sync_channel(1);
    let task = thread::spawn(move || {
        let result = collect_scan(&task_engine, &CancellationToken::default());
        done_sender.send(result).unwrap();
    });

    point.wait_until_started();
    let observation_deadline = Instant::now() + TEST_TIMEOUT;
    while fast_next_calls.load(Ordering::Acquire) == 0 && Instant::now() < observation_deadline {
        thread::park_timeout(Duration::from_millis(1));
    }
    // O3：fast workers 不再被 slow 阻塞，可以继续处理更多 directories
    let calls_before_release = fast_next_calls.load(Ordering::Acquire);
    point.release();
    let (summary, events) = done_receiver.recv_timeout(TEST_TIMEOUT).unwrap();
    task.join().unwrap();

    // fast workers 在 slow 阻塞时有所进展（O3 的核心价值）
    assert!(calls_before_release > 0);
    assert_eq!(summary.status, ScanTerminalStatus::Completed);
    // 确保所有节点（根 + 25 目录 + 24*8 文件）都被正确扫描
    let expected_entries = 1 + (FAST_DIR_COUNT + 1) + FAST_DIR_COUNT * FILES_PER_DIR;
    assert_eq!(summary.entries_seen, expected_entries as u64);
    assert_eq!(summary.lingering_workers, 0);
    assert_terminal_contract(&events, &summary);
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum BlockingMode {
    Root,
    ReadDirectory,
    IteratorNext,
}

#[derive(Debug)]
struct BlockingNextIterator {
    point: Arc<BlockingPoint>,
    finished: bool,
}

impl Iterator for BlockingNextIterator {
    type Item = SourceOutcome;

    fn next(&mut self) -> Option<Self::Item> {
        if self.finished {
            return None;
        }
        self.finished = true;
        self.point.block();
        None
    }
}

#[derive(Debug)]
struct BlockingIoSource {
    mode: BlockingMode,
    point: Arc<BlockingPoint>,
    observe_calls: Arc<AtomicUsize>,
    read_calls: Arc<AtomicUsize>,
    cancel_calls: Arc<AtomicUsize>,
}

impl ReadOnlyScanSource for BlockingIoSource {
    fn observe_root(&self, _root: &Path) -> Result<ObservedEntry, ScanIssue> {
        self.observe_calls.fetch_add(1, Ordering::AcqRel);
        if self.mode == BlockingMode::Root {
            self.point.block();
        }
        Ok(ObservedEntry::directory("root"))
    }

    fn read_directory<'a>(
        &'a self,
        _directory: &'a Path,
    ) -> Result<Box<dyn Iterator<Item = SourceOutcome> + Send + 'a>, ScanIssue> {
        self.read_calls.fetch_add(1, Ordering::AcqRel);
        match self.mode {
            BlockingMode::ReadDirectory => {
                self.point.block();
                Ok(Box::new(std::iter::empty()))
            }
            BlockingMode::IteratorNext => Ok(Box::new(BlockingNextIterator {
                point: Arc::clone(&self.point),
                finished: false,
            })),
            BlockingMode::Root => Ok(Box::new(std::iter::empty())),
        }
    }

    fn cancel_pending_io(&self) {
        self.cancel_calls.fetch_add(1, Ordering::AcqRel);
    }
}

fn blocking_io_cancellation_case(mode: BlockingMode) {
    const CANCEL_DEADLINE: Duration = Duration::from_millis(500);
    let point = Arc::new(BlockingPoint::default());
    let observe_calls = Arc::new(AtomicUsize::new(0));
    let read_calls = Arc::new(AtomicUsize::new(0));
    let cancel_calls = Arc::new(AtomicUsize::new(0));
    let limits = ScanLimits::new(4, 2, 2, 4)
        .unwrap()
        .with_entry_chunk_size(2)
        .unwrap();
    let engine = Arc::new(ScanEngine::new(
        BlockingIoSource {
            mode,
            point: Arc::clone(&point),
            observe_calls: Arc::clone(&observe_calls),
            read_calls: Arc::clone(&read_calls),
            cancel_calls: Arc::clone(&cancel_calls),
        },
        limits,
    ));
    let cancellation = CancellationToken::default();
    let task_cancellation = cancellation.clone();
    let task_engine = Arc::clone(&engine);
    let (done_sender, done_receiver) = mpsc::sync_channel(1);
    let task = thread::spawn(move || {
        done_sender
            .send(collect_scan(&task_engine, &task_cancellation))
            .unwrap();
    });

    point.wait_until_started();
    let cancel_started = Instant::now();
    cancellation.cancel();
    let first_result = done_receiver.recv_timeout(CANCEL_DEADLINE);
    let cancel_elapsed = cancel_started.elapsed();
    let (first, first_events) = match first_result {
        Ok(result) => result,
        Err(error) => {
            point.release();
            panic!("blocked {mode:?} did not cancel before the deadline: {error}");
        }
    };
    task.join().unwrap();

    let calls_before_rejected_rescan = (
        observe_calls.load(Ordering::Acquire),
        read_calls.load(Ordering::Acquire),
    );
    let (rejected, rejected_events) = collect_scan(&engine, &CancellationToken::default());
    let calls_after_rejected_rescan = (
        observe_calls.load(Ordering::Acquire),
        read_calls.load(Ordering::Acquire),
    );

    point.release();
    wait_until_no_lingering(&engine);
    let (after_release, after_release_events) =
        collect_scan(&engine, &CancellationToken::default());

    assert!(cancel_elapsed < CANCEL_DEADLINE);
    assert_eq!(first.status, ScanTerminalStatus::Cancelled);
    assert!(first.lingering_workers >= 1);
    let maximum_lingering = if mode == BlockingMode::Root {
        1
    } else {
        limits.worker_count() as u64
    };
    assert!(first.lingering_workers <= maximum_lingering);
    assert_eq!(cancel_calls.load(Ordering::Acquire), 1);
    assert!(first.runtime.peak_event_queue_depth > 0);
    assert!(first.runtime.peak_event_queue_depth <= limits.event_queue_capacity() as u64);
    if mode == BlockingMode::Root {
        assert_eq!(first.runtime.peak_queued_directory_jobs, 0);
        assert_eq!(first.runtime.peak_outstanding_directory_jobs, 0);
        assert_eq!(first.runtime.peak_buffered_worker_chunks, 0);
        assert_eq!(first.runtime.peak_buffered_worker_outcomes, 0);
        assert!(first.runtime.peak_event_queue_depth < limits.event_queue_capacity() as u64);
    }
    assert_terminal_contract(&first_events, &first);

    assert_eq!(rejected.status, ScanTerminalStatus::Failed);
    assert!(rejected.lingering_workers >= 1);
    assert_eq!(calls_after_rejected_rescan, calls_before_rejected_rescan);
    assert!(rejected_events.iter().any(|event| matches!(
        event,
        ScanEvent::Issue(issue)
            if issue.kind == ScanIssueKind::Internal
                && issue.detail.contains("previous cancelled source call")
    )));
    assert_terminal_contract(&rejected_events, &rejected);

    assert_eq!(after_release.status, ScanTerminalStatus::Completed);
    assert_eq!(after_release.lingering_workers, 0);
    assert_terminal_contract(&after_release_events, &after_release);
}

#[test]
fn blocked_root_observation_cancels_quickly_and_rejects_rescan_while_lingering() {
    blocking_io_cancellation_case(BlockingMode::Root);
}

#[test]
fn blocked_directory_open_cancels_quickly_and_rejects_rescan_while_lingering() {
    blocking_io_cancellation_case(BlockingMode::ReadDirectory);
}

#[test]
fn blocked_iterator_next_cancels_quickly_and_rejects_rescan_while_lingering() {
    blocking_io_cancellation_case(BlockingMode::IteratorNext);
}

#[derive(Clone, Copy, Debug)]
enum PanicMode {
    Root,
    ReadDirectory,
    IteratorNext,
}

#[derive(Debug)]
struct PanicIterator;

impl Iterator for PanicIterator {
    type Item = SourceOutcome;

    fn next(&mut self) -> Option<Self::Item> {
        panic!("synthetic iterator panic");
    }
}

#[derive(Debug)]
struct PanicSource {
    mode: PanicMode,
    cancel_calls: Arc<AtomicUsize>,
}

impl ReadOnlyScanSource for PanicSource {
    fn observe_root(&self, _root: &Path) -> Result<ObservedEntry, ScanIssue> {
        if matches!(self.mode, PanicMode::Root) {
            panic!("synthetic root panic");
        }
        Ok(ObservedEntry::directory("root"))
    }

    fn read_directory<'a>(
        &'a self,
        _directory: &'a Path,
    ) -> Result<Box<dyn Iterator<Item = SourceOutcome> + Send + 'a>, ScanIssue> {
        match self.mode {
            PanicMode::Root => Ok(Box::new(std::iter::empty())),
            PanicMode::ReadDirectory => panic!("synthetic read_directory panic"),
            PanicMode::IteratorNext => Ok(Box::new(PanicIterator)),
        }
    }

    fn cancel_pending_io(&self) {
        self.cancel_calls.fetch_add(1, Ordering::AcqRel);
    }
}

fn panic_case(mode: PanicMode) {
    let cancel_calls = Arc::new(AtomicUsize::new(0));
    let engine = ScanEngine::new(
        PanicSource {
            mode,
            cancel_calls: Arc::clone(&cancel_calls),
        },
        ScanLimits::new(2, 1, 1, 2)
            .unwrap()
            .with_entry_chunk_size(2)
            .unwrap(),
    );
    let (summary, events) = collect_scan(&engine, &CancellationToken::default());

    assert_eq!(summary.status, ScanTerminalStatus::Failed);
    assert_eq!(summary.issue_count, 1);
    assert!(events.iter().any(|event| matches!(
        event,
        ScanEvent::Issue(issue)
            if issue.kind == ScanIssueKind::Internal && issue.detail.contains("panicked")
    )));
    if matches!(mode, PanicMode::Root) {
        assert_eq!(cancel_calls.load(Ordering::Acquire), 0);
    } else {
        assert_eq!(cancel_calls.load(Ordering::Acquire), 1);
    }
    assert_terminal_contract(&events, &summary);
}

#[test]
fn root_observation_panic_becomes_a_structured_failed_terminal() {
    panic_case(PanicMode::Root);
}

#[test]
fn directory_open_panic_becomes_a_structured_failed_terminal() {
    panic_case(PanicMode::ReadDirectory);
}

#[test]
fn iterator_panic_becomes_a_structured_failed_terminal() {
    panic_case(PanicMode::IteratorNext);
}

#[derive(Debug)]
struct PanicBehindSlowSource {
    slow_point: Arc<BlockingPoint>,
    cancel_calls: Arc<AtomicUsize>,
}

impl ReadOnlyScanSource for PanicBehindSlowSource {
    fn observe_root(&self, _root: &Path) -> Result<ObservedEntry, ScanIssue> {
        Ok(ObservedEntry::directory("root"))
    }

    fn read_directory<'a>(
        &'a self,
        directory: &'a Path,
    ) -> Result<Box<dyn Iterator<Item = SourceOutcome> + Send + 'a>, ScanIssue> {
        if directory == Path::new("root") {
            return Ok(Box::new(
                vec![
                    SourceOutcome::Entry(ObservedEntry::directory("slow")),
                    SourceOutcome::Entry(ObservedEntry::directory("panic")),
                ]
                .into_iter(),
            ));
        }
        if directory.file_name() == Some(std::ffi::OsStr::new("slow")) {
            return Ok(Box::new(SlowFirstIterator {
                point: Arc::clone(&self.slow_point),
                finished: false,
            }));
        }

        let deadline = Instant::now() + TEST_TIMEOUT;
        while self.slow_point.started.load(Ordering::Acquire) == 0 {
            assert!(Instant::now() < deadline, "slow job was never started");
            thread::park_timeout(Duration::from_millis(1));
        }
        panic!("synthetic later job panic");
    }

    fn cancel_pending_io(&self) {
        self.cancel_calls.fetch_add(1, Ordering::AcqRel);
    }
}

#[test]
fn a_later_job_panic_is_not_blocked_by_a_slow_low_sequence_job() {
    const FAILURE_DEADLINE: Duration = Duration::from_millis(500);
    let slow_point = Arc::new(BlockingPoint::default());
    let cancel_calls = Arc::new(AtomicUsize::new(0));
    let engine = Arc::new(ScanEngine::new(
        PanicBehindSlowSource {
            slow_point: Arc::clone(&slow_point),
            cancel_calls: Arc::clone(&cancel_calls),
        },
        ScanLimits::new(2, 2, 2, 2)
            .unwrap()
            .with_entry_chunk_size(2)
            .unwrap(),
    ));
    let task_engine = Arc::clone(&engine);
    let (done_sender, done_receiver) = mpsc::sync_channel(1);
    let task = thread::spawn(move || {
        done_sender
            .send(collect_scan(&task_engine, &CancellationToken::default()))
            .unwrap();
    });

    slow_point.wait_until_started();
    let started = Instant::now();
    let result = done_receiver.recv_timeout(FAILURE_DEADLINE);
    let elapsed = started.elapsed();
    let (summary, events) = match result {
        Ok(result) => result,
        Err(error) => {
            slow_point.release();
            panic!("later panic remained stuck behind the slow job: {error}");
        }
    };
    task.join().unwrap();
    slow_point.release();
    wait_until_no_lingering(&engine);

    assert!(elapsed < FAILURE_DEADLINE);
    assert_eq!(summary.status, ScanTerminalStatus::Failed);
    assert!(summary.lingering_workers >= 1);
    assert!(summary.lingering_workers <= 2);
    assert_eq!(cancel_calls.load(Ordering::Acquire), 1);
    assert!(events.iter().any(|event| matches!(
        event,
        ScanEvent::Issue(issue)
            if issue.kind == ScanIssueKind::Internal && issue.detail.contains("panicked")
    )));
    assert_terminal_contract(&events, &summary);
}

#[derive(Debug)]
struct ContractSource {
    read_calls: Arc<AtomicUsize>,
}

impl ReadOnlyScanSource for ContractSource {
    fn observe_root(&self, _root: &Path) -> Result<ObservedEntry, ScanIssue> {
        Ok(ObservedEntry::directory("root"))
    }

    fn read_directory<'a>(
        &'a self,
        directory: &'a Path,
    ) -> Result<Box<dyn Iterator<Item = SourceOutcome> + Send + 'a>, ScanIssue> {
        self.read_calls.fetch_add(1, Ordering::AcqRel);
        assert_eq!(directory, Path::new("root"), "a link target was traversed");
        Ok(Box::new(
            vec![
                SourceOutcome::Entry(ObservedEntry::file("ordinary.bin", 8, Some(8))),
                SourceOutcome::Entry(ObservedEntry::file("../escape.bin", 9, Some(9))),
                SourceOutcome::Entry(ObservedEntry::reparse_point("link", 0xA000_000C)),
                SourceOutcome::Issue(ScanIssue {
                    path: PathBuf::from("root/denied"),
                    kind: ScanIssueKind::AccessDenied,
                    platform_code: Some(5),
                    detail: "synthetic access denial".into(),
                }),
            ]
            .into_iter(),
        ))
    }
}

#[test]
fn invalid_child_names_and_partial_issues_stay_scoped_and_reparse_targets_are_not_followed() {
    let read_calls = Arc::new(AtomicUsize::new(0));
    let engine = ScanEngine::new(
        ContractSource {
            read_calls: Arc::clone(&read_calls),
        },
        ScanLimits::new(2, 1, 1, 4)
            .unwrap()
            .with_entry_chunk_size(2)
            .unwrap(),
    );
    let (summary, events) = collect_scan(&engine, &CancellationToken::default());
    let nodes = events
        .iter()
        .filter_map(|event| match event {
            ScanEvent::Node(node) => Some(node),
            _ => None,
        })
        .collect::<Vec<_>>();

    assert_eq!(summary.status, ScanTerminalStatus::Partial);
    assert_eq!(summary.entries_seen, 3);
    assert_eq!(summary.files_seen, 1);
    assert_eq!(summary.issue_count, 3);
    assert_eq!(summary.allocated_size, None);
    assert_eq!(read_calls.load(Ordering::Acquire), 1);
    assert!(nodes.iter().any(|node| node.name == "ordinary.bin"));
    assert!(nodes.iter().any(|node| {
        node.name == "link"
            && node.node_type == NodeType::ReparsePoint
            && node.scan_state == ScanState::LinkNotFollowed
    }));
    assert!(!nodes.iter().any(|node| node.name == "../escape.bin"));
    assert!(events.iter().any(|event| matches!(
        event,
        ScanEvent::Issue(issue) if issue.kind == ScanIssueKind::InvalidChildName
    )));
    assert!(events.iter().any(|event| matches!(
        event,
        ScanEvent::Issue(issue) if issue.kind == ScanIssueKind::ReparsePointNotFollowed
    )));
    assert_terminal_contract(&events, &summary);
}

#[test]
fn duplicate_child_across_chunks_is_reported_and_marks_partial() {
    #[derive(Debug)]
    struct DuplicateChildSource;

    impl ReadOnlyScanSource for DuplicateChildSource {
        fn observe_root(&self, _root: &Path) -> Result<ObservedEntry, ScanIssue> {
            Ok(ObservedEntry::directory("root"))
        }

        fn read_directory<'a>(
            &'a self,
            _directory: &'a Path,
        ) -> Result<Box<dyn Iterator<Item = SourceOutcome> + Send + 'a>, ScanIssue> {
            Ok(Box::new(
                vec![
                    SourceOutcome::Entry(ObservedEntry::file("a.bin", 4, Some(4))),
                    SourceOutcome::Entry(ObservedEntry::file("b.bin", 8, Some(8))),
                    SourceOutcome::Entry(ObservedEntry::file("a.bin", 16, Some(16))),
                ]
                .into_iter(),
            ))
        }
    }

    let engine = ScanEngine::new(
        DuplicateChildSource,
        ScanLimits::new(2, 1, 1, 4)
            .unwrap()
            .with_entry_chunk_size(2)
            .unwrap(),
    );
    let (summary, events) = collect_scan(&engine, &CancellationToken::default());
    assert_eq!(summary.status, ScanTerminalStatus::Partial);
    assert_eq!(summary.files_seen, 2);
    assert_eq!(summary.logical_bytes_seen, 12);
    assert!(events.iter().any(|event| matches!(
        event,
        ScanEvent::Issue(issue)
            if issue.kind == ScanIssueKind::InvalidMetadata
                && issue.detail.contains("same child path more than once")
    )));
    assert_terminal_contract(&events, &summary);
}
