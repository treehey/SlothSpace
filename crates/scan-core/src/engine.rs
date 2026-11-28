//! Parallel, bounded orchestration for a read-only scan source.

use std::collections::{HashMap, HashSet};
use std::ffi::{OsStr, OsString};
use std::num::NonZeroUsize;
use std::panic::{self, AssertUnwindSafe};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crossbeam_channel::{bounded, Receiver, RecvTimeoutError, Sender, TrySendError};

use fs_model::{
    aggregate_directories_cancellable, AggregationStatus, FileSystemNode, NodeId, NodeType,
    ScanState,
};

use crate::{
    CancellationToken, ObservedEntry, ReadOnlyScanSource, ScanEvent, ScanIssue, ScanIssueKind,
    ScanPhase, ScanProgress, ScanRequest, ScanRuntimeMetrics, ScanTerminalStatus,
    ScanTerminalSummary, Scanner, SourceOutcome,
};

/// O5: 从 std::sync::mpsc 的 2ms 轮询缩短到 200μs；crossbeam 的唤醒精度远高于 std。
const CHANNEL_POLL_INTERVAL: Duration = Duration::from_micros(200);
const WORKER_SHUTDOWN_GRACE: Duration = Duration::from_millis(20);
/// O6: chunk 从 256 增至 1024，减少大目录的 send+ack round-trip 次数。
const DEFAULT_ENTRY_CHUNK_SIZE: usize = 1024;

/// Hard limits for scan concurrency and in-memory channels.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ScanLimits {
    worker_count: NonZeroUsize,
    work_queue_capacity: NonZeroUsize,
    result_queue_capacity: NonZeroUsize,
    event_queue_capacity: NonZeroUsize,
    entry_chunk_size: NonZeroUsize,
}

impl ScanLimits {
    /// Create limits, returning `None` when any bound is zero.
    ///
    /// Directory observations use a default chunk size of 256. Use
    /// [`Self::with_entry_chunk_size`] to choose a different measured bound.
    pub fn new(
        worker_count: usize,
        work_queue_capacity: usize,
        result_queue_capacity: usize,
        event_queue_capacity: usize,
    ) -> Option<Self> {
        Some(Self {
            worker_count: NonZeroUsize::new(worker_count)?,
            work_queue_capacity: NonZeroUsize::new(work_queue_capacity)?,
            result_queue_capacity: NonZeroUsize::new(result_queue_capacity)?,
            event_queue_capacity: NonZeroUsize::new(event_queue_capacity)?,
            entry_chunk_size: NonZeroUsize::new(DEFAULT_ENTRY_CHUNK_SIZE)
                .expect("default entry chunk size is non-zero"),
        })
    }

    /// Replace the per-worker directory chunk bound, returning `None` for zero.
    pub fn with_entry_chunk_size(mut self, entry_chunk_size: usize) -> Option<Self> {
        self.entry_chunk_size = NonZeroUsize::new(entry_chunk_size)?;
        Some(self)
    }

    /// Maximum number of metadata/enumeration workers.
    pub fn worker_count(self) -> usize {
        self.worker_count.get()
    }

    /// Maximum queued, not-yet-received directory jobs.
    pub fn work_queue_capacity(self) -> usize {
        self.work_queue_capacity.get()
    }

    /// Maximum worker messages waiting in the result channel.
    pub fn result_queue_capacity(self) -> usize {
        self.result_queue_capacity.get()
    }

    /// Maximum public events buffered ahead of the consumer.
    pub fn event_queue_capacity(self) -> usize {
        self.event_queue_capacity.get()
    }

    /// Maximum observations retained by one worker chunk.
    pub fn entry_chunk_size(self) -> usize {
        self.entry_chunk_size.get()
    }

    /// Maximum directory jobs either running or waiting to be received.
    pub fn max_outstanding_directory_jobs(self) -> usize {
        self.worker_count()
            .saturating_add(self.work_queue_capacity())
    }

    /// Maximum worker chunks waiting in the result channel or deterministic reorder buffer.
    ///
    /// Every worker must receive an acknowledgement before it can enumerate the next chunk, so
    /// the configured result channel cannot create more than one outstanding chunk per worker.
    pub fn max_buffered_worker_chunks(self) -> usize {
        self.worker_count()
    }

    /// Maximum prepared entry outcomes retained by outstanding worker chunks.
    pub fn max_buffered_worker_outcomes(self) -> usize {
        self.max_buffered_worker_chunks()
            .saturating_mul(self.entry_chunk_size())
    }
}

impl Default for ScanLimits {
    fn default() -> Self {
        // O1: 根据 CPU 核心数动态调整 worker 数
        // NVMe SSD 支持高并发随机读，HDD 也不会因为更多 worker 变更差
        let parallelism = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4);
        let workers = parallelism.clamp(4, 16);
        // 管道容量与 worker 数成比例，避免 work queue 满时 coordinator 空转
        let queue = workers.saturating_mul(2);
        let event_q = workers.saturating_mul(16);
        Self::new(workers, queue, queue, event_q).expect("dynamic scan limits are non-zero")
    }
}

#[derive(Debug, Default)]
struct Watermark {
    current: AtomicUsize,
    peak: AtomicUsize,
}

impl Watermark {
    fn update_current(&self, op: impl Fn(usize) -> usize) -> usize {
        let mut current = self.current.load(Ordering::Acquire);
        loop {
            let next = op(current);
            match self.current.compare_exchange_weak(
                current,
                next,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(previous) => return previous,
                Err(observed) => current = observed,
            }
        }
    }

    fn add(&self, amount: usize) {
        let previous = self.update_current(|value| value.saturating_add(amount));
        self.peak
            .fetch_max(previous.saturating_add(amount), Ordering::AcqRel);
    }

    fn remove(&self, amount: usize) {
        let previous = self.update_current(|value| value.saturating_sub(amount));
        debug_assert!(previous >= amount);
    }

    fn observe(&self, value: usize) {
        self.peak.fetch_max(value, Ordering::AcqRel);
    }

    fn peak_u64(&self) -> u64 {
        u64::try_from(self.peak.load(Ordering::Relaxed)).unwrap_or(u64::MAX)
    }
}

#[derive(Debug, Default)]
struct RuntimeMetricState {
    queued_directory_jobs: Watermark,
    outstanding_directory_jobs: Watermark,
    buffered_worker_chunks: Watermark,
    buffered_worker_outcomes: Watermark,
    event_queue_depth: Watermark,
}

impl RuntimeMetricState {
    fn snapshot(&self) -> ScanRuntimeMetrics {
        ScanRuntimeMetrics {
            peak_queued_directory_jobs: self.queued_directory_jobs.peak_u64(),
            peak_outstanding_directory_jobs: self.outstanding_directory_jobs.peak_u64(),
            peak_buffered_worker_chunks: self.buffered_worker_chunks.peak_u64(),
            peak_buffered_worker_outcomes: self.buffered_worker_outcomes.peak_u64(),
            peak_event_queue_depth: self.event_queue_depth.peak_u64(),
        }
    }
}

#[derive(Clone, Debug)]
struct EventSender {
    /// O5: crossbeam bounded channel，无需额外 Mutex+Condvar 包装。
    inner: Sender<ScanEvent>,
    runtime: Arc<RuntimeMetricState>,
}

#[derive(Clone, Debug)]
struct WorkerSender {
    inner: Sender<WorkerMessage>,
    runtime: Arc<RuntimeMetricState>,
}

/// Bounded, parallel scan engine over one platform adapter.
///
/// Only one scan runs per engine. A source call that ignores cancellation can outlive a cancelled
/// scan, but the engine retains at most one scan's finite worker set and refuses another scan until
/// those workers finish. This prevents repeated cancellation from creating an unbounded thread set.
pub struct ScanEngine<S> {
    source: Arc<S>,
    limits: ScanLimits,
    scan_gate: Mutex<()>,
    lingering_workers: Mutex<Vec<JoinHandle<()>>>,
}

impl<S> ScanEngine<S> {
    /// Build an engine with explicit resource limits.
    pub fn new(source: S, limits: ScanLimits) -> Self {
        Self {
            source: Arc::new(source),
            limits,
            scan_gate: Mutex::new(()),
            lingering_workers: Mutex::new(Vec::new()),
        }
    }

    /// Borrow the platform adapter.
    pub fn source(&self) -> &S {
        self.source.as_ref()
    }

    /// Return the configured hard bounds.
    pub fn limits(&self) -> ScanLimits {
        self.limits
    }
}

#[derive(Debug)]
struct DirectoryJob {
    node_id: NodeId,
    path: PathBuf,
}

#[derive(Debug)]
enum PreparedOutcome {
    Entry {
        path: PathBuf,
        observation: ObservedEntry,
    },
    Issue(ScanIssue),
}

#[derive(Debug)]
struct DirectoryChunk {
    worker_id: usize,
    node_id: NodeId,
    outcomes: Vec<PreparedOutcome>,
    final_chunk: bool,
}

#[derive(Debug)]
enum WorkerMessage {
    Chunk(DirectoryChunk),
    Panicked { worker_id: usize, issue: ScanIssue },
}

#[derive(Clone, Copy, Debug, Default)]
struct Counters {
    entries: u64,
    files: u64,
    directories: u64,
    logical_bytes: u64,
    nodes_emitted: u64,
    issues: u64,
}

impl Counters {
    fn progress(self, phase: ScanPhase) -> ScanProgress {
        ScanProgress {
            phase,
            entries_seen: self.entries,
            directories_seen: self.directories,
            logical_bytes_seen: self.logical_bytes,
            estimated_total_entries: None,
        }
    }

    fn summary(
        self,
        status: ScanTerminalStatus,
        root_id: Option<NodeId>,
        allocated_size: Option<u64>,
        lingering_workers: usize,
        runtime: ScanRuntimeMetrics,
    ) -> ScanTerminalSummary {
        ScanTerminalSummary {
            status,
            root_id,
            entries_seen: self.entries,
            files_seen: self.files,
            directories_seen: self.directories,
            logical_bytes_seen: self.logical_bytes,
            allocated_size,
            nodes_emitted: self.nodes_emitted,
            issue_count: self.issues,
            lingering_workers: u64::try_from(lingering_workers).unwrap_or(u64::MAX),
            runtime,
        }
    }
}

#[derive(Debug)]
enum RootObservation {
    Observed(ObservedEntry),
    Issue(ScanIssue),
    Cancelled,
}

#[derive(Debug)]
enum EnumerationStatus {
    Complete,
    Cancelled,
    Failed(ScanIssue),
}

impl<S> Scanner for ScanEngine<S>
where
    S: ReadOnlyScanSource,
{
    fn scan(
        &self,
        request: &ScanRequest,
        cancellation: &CancellationToken,
        emit: &mut (dyn FnMut(ScanEvent) + Send),
    ) -> ScanTerminalSummary {
        let _scan_guard = lock_recover(&self.scan_gate);
        let runtime = Arc::new(RuntimeMetricState::default());
        // O5: crossbeam bounded channel，无需 EventQueueGate 额外包装
        let (event_sender_inner, event_receiver) =
            bounded::<ScanEvent>(self.limits.event_queue_capacity());
        let event_sender = EventSender {
            inner: event_sender_inner,
            runtime: Arc::clone(&runtime),
        };

        thread::scope(|scope| {
            let emitter = scope.spawn(move || loop {
                // O5: crossbeam recv_timeout 直接阻塞等待，无 Mutex+Condvar 开销
                match event_receiver.recv_timeout(CHANNEL_POLL_INTERVAL) {
                    Ok(event) => {
                        emit(event);
                    }
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => break,
                }
            });

            let mut counters = Counters::default();
            let mut partial = false;
            let mut failed = false;
            let mut cancelled = false;
            let mut root_id = None;
            let mut nodes = Vec::<FileSystemNode>::new();

            let _ = enqueue_event(
                &event_sender,
                ScanEvent::Progress(counters.progress(ScanPhase::Preparing)),
                cancellation,
                false,
            );

            let lingering_at_start = self.reap_lingering_workers();
            if lingering_at_start != 0 {
                let issue = internal_issue(
                    &request.root,
                    "a previous cancelled source call is still stopping",
                );
                let _ = record_issue(&event_sender, cancellation, &mut counters, issue);
                failed = true;
            } else if cancellation.is_cancelled() {
                cancelled = true;
            } else {
                match self.observe_root(request, cancellation) {
                    RootObservation::Observed(mut root_observation) => {
                        if root_observation.node_type == NodeType::ReparsePoint {
                            root_observation.scan_state = ScanState::LinkNotFollowed;
                        }
                        let id = NodeId(1);
                        root_id = Some(id);
                        let root = root_observation.into_node(id, None, request.root.clone());
                        if update_observation_counters(&mut counters, &root).is_err() {
                            let issue = internal_issue(&request.root, "scan counter overflow");
                            let _ = record_issue(&event_sender, cancellation, &mut counters, issue);
                            failed = true;
                        } else {
                            partial |= observation_is_partial(&root);
                            nodes.push(root);
                        }
                    }
                    RootObservation::Issue(issue) => {
                        let _ = record_issue(&event_sender, cancellation, &mut counters, issue);
                        failed = true;
                    }
                    RootObservation::Cancelled => cancelled = true,
                }
            }

            if !failed && !cancelled && !nodes.is_empty() {
                let _ = enqueue_event(
                    &event_sender,
                    ScanEvent::Progress(counters.progress(ScanPhase::Enumerating)),
                    cancellation,
                    false,
                );

                if nodes[0].node_type == NodeType::ReparsePoint {
                    if emit_node(&event_sender, cancellation, &mut counters, nodes[0].clone()) {
                        let issue = reparse_issue(&nodes[0].path);
                        let _ = record_issue(&event_sender, cancellation, &mut counters, issue);
                    } else if cancellation.is_cancelled() {
                        cancelled = true;
                    }
                } else if nodes[0].node_type == NodeType::File {
                    if !emit_node(&event_sender, cancellation, &mut counters, nodes[0].clone())
                        && cancellation.is_cancelled()
                    {
                        cancelled = true;
                    }
                } else if matches!(nodes[0].scan_state, ScanState::Complete) {
                    match self.enumerate_tree(
                        cancellation,
                        &event_sender,
                        &mut nodes,
                        &mut counters,
                        &mut partial,
                    ) {
                        EnumerationStatus::Complete => {}
                        EnumerationStatus::Cancelled => cancelled = true,
                        EnumerationStatus::Failed(issue) => {
                            let _ = record_issue(&event_sender, cancellation, &mut counters, issue);
                            failed = true;
                        }
                    }
                }
            }

            let mut allocated_size = None;
            if !failed && !cancelled && !nodes.is_empty() {
                let _ = enqueue_event(
                    &event_sender,
                    ScanEvent::Progress(counters.progress(ScanPhase::Aggregating)),
                    cancellation,
                    false,
                );
                match aggregate_directories_cancellable(&mut nodes, || cancellation.is_cancelled())
                {
                    Ok(AggregationStatus::Complete) => {
                        partial |= nodes.iter().any(observation_is_partial);
                        allocated_size = nodes[0].allocated_size;
                        for node in nodes
                            .drain(..)
                            .filter(|node| node.node_type == NodeType::Directory)
                        {
                            if !emit_node(&event_sender, cancellation, &mut counters, node) {
                                if cancellation.is_cancelled() {
                                    cancelled = true;
                                }
                                break;
                            }
                        }
                    }
                    Ok(AggregationStatus::Cancelled) => cancelled = true,
                    Err(error) => {
                        let issue = ScanIssue {
                            path: request.root.clone(),
                            kind: ScanIssueKind::Internal,
                            platform_code: None,
                            detail: format!("directory aggregation failed: {error}"),
                        };
                        let _ = record_issue(&event_sender, cancellation, &mut counters, issue);
                        failed = true;
                    }
                }
            }

            let status = if failed {
                ScanTerminalStatus::Failed
            } else if cancelled || cancellation.is_cancelled() {
                allocated_size = None;
                ScanTerminalStatus::Cancelled
            } else if partial {
                ScanTerminalStatus::Partial
            } else {
                ScanTerminalStatus::Completed
            };
            let phase = match status {
                ScanTerminalStatus::Completed | ScanTerminalStatus::Partial => ScanPhase::Complete,
                ScanTerminalStatus::Cancelled => ScanPhase::Cancelled,
                ScanTerminalStatus::Failed => ScanPhase::Failed,
            };
            let lingering_workers = self.reap_lingering_workers();
            let _ = enqueue_event(
                &event_sender,
                ScanEvent::Progress(counters.progress(phase)),
                cancellation,
                false,
            );
            let summary = counters.summary(
                status,
                root_id,
                allocated_size,
                lingering_workers,
                runtime.snapshot(),
            );
            let _ = enqueue_event(
                &event_sender,
                ScanEvent::Terminal(summary.clone()),
                cancellation,
                false,
            );
            drop(event_sender);
            let _ = emitter.join();
            summary
        })
    }
}

impl<S> ScanEngine<S>
where
    S: ReadOnlyScanSource,
{
    fn observe_root(
        &self,
        request: &ScanRequest,
        cancellation: &CancellationToken,
    ) -> RootObservation {
        let (sender, receiver) = bounded(1);

        let source = Arc::clone(&self.source);
        let root = request.root.clone();
        let mut handle = Some(thread::spawn(move || {
            let result = panic::catch_unwind(AssertUnwindSafe(|| source.observe_root(&root)))
                .unwrap_or_else(|_| {
                    Err(internal_issue(
                        &root,
                        "scan source panicked while observing the root",
                    ))
                });
            let _ = sender.send(result);
        }));

        loop {
            if cancellation.is_cancelled() {
                self.request_source_cancellation();
                let unfinished =
                    finish_or_retain_workers(handle.take().into_iter().collect(), false);
                self.retain_lingering_workers(unfinished);
                return RootObservation::Cancelled;
            }
            match receiver.recv_timeout(CHANNEL_POLL_INTERVAL) {
                Ok(Ok(observation)) => {
                    if let Some(handle) = handle.take() {
                        let _ = handle.join();
                    }
                    return RootObservation::Observed(observation);
                }
                Ok(Err(issue)) => {
                    if let Some(handle) = handle.take() {
                        let _ = handle.join();
                    }
                    return RootObservation::Issue(issue);
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => {
                    if let Some(handle) = handle.take() {
                        let _ = handle.join();
                    }
                    return RootObservation::Issue(internal_issue(
                        &request.root,
                        "root observation worker stopped without a result",
                    ));
                }
            }
        }
    }

    fn enumerate_tree(
        &self,
        cancellation: &CancellationToken,
        event_sender: &EventSender,
        nodes: &mut Vec<FileSystemNode>,
        counters: &mut Counters,
        partial: &mut bool,
    ) -> EnumerationStatus {
        let internal_stop = CancellationToken::default();
        // O5: crossbeam bounded channel，job_receiver 可直接 clone 给每个 worker
        let (job_sender, job_receiver) = bounded::<DirectoryJob>(self.limits.work_queue_capacity());
        let (result_sender_inner, result_receiver) =
            bounded::<WorkerMessage>(self.limits.result_queue_capacity());
        let runtime = Arc::clone(&event_sender.runtime);
        let result_sender = WorkerSender {
            inner: result_sender_inner,
            runtime: Arc::clone(&runtime),
        };
        // O5: ack 也改为 crossbeam，无需 SyncSender/Mutex
        let mut ack_senders = Vec::<Sender<()>>::with_capacity(self.limits.worker_count());
        let mut workers = Vec::<JoinHandle<()>>::with_capacity(self.limits.worker_count());

        for worker_id in 0..self.limits.worker_count() {
            // O5: ack channel 容量 1，保持原来的 back-pressure 语义
            let (ack_sender, ack_receiver) = bounded::<()>(1);
            ack_senders.push(ack_sender);
            let source = Arc::clone(&self.source);
            // O5: crossbeam Receiver 直接 clone，无需 Arc<Mutex<Receiver>>
            let jobs = job_receiver.clone();
            let results = result_sender.clone();
            let user_cancellation = cancellation.clone();
            let worker_stop = internal_stop.clone();
            let chunk_size = self.limits.entry_chunk_size();
            let scan_root = nodes[0].path.clone();
            workers.push(thread::spawn(move || {
                let fallback_results = results.clone();
                let outcome = panic::catch_unwind(AssertUnwindSafe(|| {
                    worker_loop(WorkerContext {
                        worker_id,
                        source,
                        user_cancellation: &user_cancellation,
                        internal_stop: &worker_stop,
                        job_receiver: jobs,
                        result_sender: results,
                        ack_receiver,
                        chunk_size,
                    });
                }));
                if outcome.is_err() {
                    let _ = try_send_worker_message(
                        &fallback_results,
                        WorkerMessage::Panicked {
                            worker_id,
                            issue: internal_issue(
                                &scan_root,
                                "scan worker panicked outside a directory job",
                            ),
                        },
                        &user_cancellation,
                        &worker_stop,
                    );
                }
            }));
        }
        drop(result_sender);

        let mut next_schedule_index = 0_usize;
        let mut active_jobs = 0_usize;
        // 仅追踪活跃目录已见子项名称，目录 final_chunk 完成后立即释放，避免全局 HashSet<PathBuf> 占用数百 MB。
        let mut seen_children = HashMap::<NodeId, HashSet<OsString>>::new();
        let mut status = EnumerationStatus::Complete;

        'coordinator: loop {
            if cancellation.is_cancelled() {
                status = EnumerationStatus::Cancelled;
                break;
            }

            // 调度新目录 job：将待扫描目录发送给空闲 worker
            while next_schedule_index < nodes.len() {
                if cancellation.is_cancelled() {
                    status = EnumerationStatus::Cancelled;
                    break 'coordinator;
                }
                let node = &nodes[next_schedule_index];
                if node.node_type != NodeType::Directory
                    || !matches!(node.scan_state, ScanState::Complete)
                {
                    next_schedule_index += 1;
                    continue;
                }
                let job = DirectoryJob {
                    node_id: node.id,
                    path: node.path.clone(),
                };
                // O5: crossbeam try_send，无需 job_receiver.changed.notify_one()
                // 用 observe(channel.len()) 而非 add/remove 追踪 peak，避免 Full 回滚时 peak 虚高
                match job_sender.try_send(job) {
                    Ok(()) => {
                        runtime.queued_directory_jobs.observe(job_sender.len());
                        active_jobs += 1;
                        runtime.outstanding_directory_jobs.observe(active_jobs);
                        next_schedule_index += 1;
                    }
                    Err(TrySendError::Full(job)) => {
                        let _ = job;
                        break;
                    }
                    Err(TrySendError::Disconnected(job)) => {
                        let _ = job;
                        status = if cancellation.is_cancelled() {
                            EnumerationStatus::Cancelled
                        } else {
                            EnumerationStatus::Failed(internal_issue(
                                &nodes[0].path,
                                "scan worker queue disconnected",
                            ))
                        };
                        break 'coordinator;
                    }
                }
            }

            // 完成条件：所有节点已调度且无 active job
            if next_schedule_index >= nodes.len() && active_jobs == 0 {
                break;
            }

            // O3: chunk 到达即处理，不再等待特定 (job_seq, chunk_seq) 顺序
            match result_receiver.recv_timeout(CHANNEL_POLL_INTERVAL) {
                Ok(WorkerMessage::Chunk(chunk)) => {
                    if chunk.outcomes.len() > self.limits.entry_chunk_size() {
                        status = EnumerationStatus::Failed(internal_issue(
                            &nodes[0].path,
                            "scan worker exceeded the configured chunk bound",
                        ));
                        break;
                    }
                    runtime.buffered_worker_chunks.remove(1);
                    runtime
                        .buffered_worker_outcomes
                        .remove(chunk.outcomes.len());
                    if cancellation.is_cancelled() {
                        status = EnumerationStatus::Cancelled;
                        break 'coordinator;
                    }
                    let Some(parent_index) = node_index_for(nodes, chunk.node_id) else {
                        status = EnumerationStatus::Failed(internal_issue(
                            &nodes[0].path,
                            "directory chunk referenced an unknown node",
                        ));
                        break 'coordinator;
                    };
                    let mut parent_incomplete = false;
                    let parent_seen = seen_children.entry(chunk.node_id).or_default();

                    for outcome in chunk.outcomes {
                        if cancellation.is_cancelled() {
                            status = EnumerationStatus::Cancelled;
                            break 'coordinator;
                        }
                        match outcome {
                            PreparedOutcome::Issue(issue) => {
                                parent_incomplete |= issue.affects_completeness();
                                *partial |= issue.affects_completeness();
                                if record_issue(event_sender, cancellation, counters, issue)
                                    .is_err()
                                {
                                    status = EnumerationStatus::Failed(internal_issue(
                                        &nodes[0].path,
                                        "issue counter overflow",
                                    ));
                                    break 'coordinator;
                                }
                            }
                            PreparedOutcome::Entry {
                                path,
                                mut observation,
                            } => {
                                if !parent_seen.insert(observation.name.clone()) {
                                    let issue = ScanIssue {
                                        path,
                                        kind: ScanIssueKind::InvalidMetadata,
                                        platform_code: None,
                                        detail:
                                            "adapter yielded the same child path more than once"
                                                .into(),
                                    };
                                    parent_incomplete = true;
                                    *partial = true;
                                    if record_issue(event_sender, cancellation, counters, issue)
                                        .is_err()
                                    {
                                        status = EnumerationStatus::Failed(internal_issue(
                                            &nodes[0].path,
                                            "issue counter overflow",
                                        ));
                                        break 'coordinator;
                                    }
                                    continue;
                                }

                                let next_node_id = u64::try_from(nodes.len())
                                    .ok()
                                    .and_then(|count| count.checked_add(1));
                                let Some(next_node_id) = next_node_id else {
                                    status = EnumerationStatus::Failed(internal_issue(
                                        &nodes[0].path,
                                        "node identity space exhausted",
                                    ));
                                    break 'coordinator;
                                };
                                if observation.node_type == NodeType::ReparsePoint {
                                    observation.scan_state = ScanState::LinkNotFollowed;
                                }
                                let node = observation.into_node(
                                    NodeId(next_node_id),
                                    Some(chunk.node_id),
                                    path,
                                );
                                if update_observation_counters(counters, &node).is_err() {
                                    status = EnumerationStatus::Failed(internal_issue(
                                        &nodes[0].path,
                                        "scan counter overflow",
                                    ));
                                    break 'coordinator;
                                }
                                *partial |= observation_is_partial(&node);
                                let node_index = nodes.len();
                                nodes.push(node);

                                match nodes[node_index].node_type {
                                    NodeType::Directory => {}
                                    NodeType::File => {
                                        // 叶子文件发出后，后续聚合不再读取其 path/name/extension，直接移交所有权以降低峰值内存。
                                        let emitted = take_emitted_leaf(&mut nodes[node_index]);
                                        if !emit_node(event_sender, cancellation, counters, emitted)
                                            && cancellation.is_cancelled()
                                        {
                                            status = EnumerationStatus::Cancelled;
                                            break 'coordinator;
                                        }
                                    }
                                    NodeType::ReparsePoint => {
                                        let issue = reparse_issue(&nodes[node_index].path);
                                        let emitted = take_emitted_leaf(&mut nodes[node_index]);
                                        if !emit_node(event_sender, cancellation, counters, emitted)
                                            && cancellation.is_cancelled()
                                        {
                                            status = EnumerationStatus::Cancelled;
                                            break 'coordinator;
                                        }
                                        if record_issue(event_sender, cancellation, counters, issue)
                                            .is_err()
                                        {
                                            status = EnumerationStatus::Failed(internal_issue(
                                                &nodes[0].path,
                                                "issue counter overflow",
                                            ));
                                            break 'coordinator;
                                        }
                                    }
                                }
                            }
                        }
                    }

                    if chunk.final_chunk {
                        seen_children.remove(&chunk.node_id);
                    }

                    if parent_incomplete
                        && matches!(nodes[parent_index].scan_state, ScanState::Complete)
                    {
                        nodes[parent_index].scan_state = ScanState::DescendantIncomplete;
                    }
                    if cancellation.is_cancelled() {
                        status = EnumerationStatus::Cancelled;
                        break 'coordinator;
                    }
                    let _ = enqueue_event(
                        event_sender,
                        ScanEvent::Progress(counters.progress(ScanPhase::Enumerating)),
                        cancellation,
                        true,
                    );

                    // ack：通知 worker 可以继续发送下一个 chunk
                    // O3: 用 send_timeout 替代 try_send，避免 ack channel 满时误报 invariant 违反
                    // 使用三态区分：Ok=成功, Err(true)=已取消/连接断开, Err(false)=真正的 invariant 违反
                    let ack_result = if let Some(sender) = ack_senders.get(chunk.worker_id) {
                        loop {
                            if cancellation.is_cancelled() {
                                break Err(true);
                            }
                            match sender.send_timeout((), CHANNEL_POLL_INTERVAL) {
                                Ok(()) => break Ok(()),
                                Err(crossbeam_channel::SendTimeoutError::Timeout(_)) => {}
                                Err(crossbeam_channel::SendTimeoutError::Disconnected(_)) => {
                                    // worker 断开连接：只有取消或错误才会发生，视为 Cancelled
                                    break Err(true);
                                }
                            }
                        }
                    } else {
                        // ack_senders 中没有对应 worker，是真正的 invariant 违反
                        Err(false)
                    };
                    match ack_result {
                        Ok(()) => {}
                        Err(true) => {
                            status = EnumerationStatus::Cancelled;
                            break 'coordinator;
                        }
                        Err(false) => {
                            status = EnumerationStatus::Failed(internal_issue(
                                &nodes[0].path,
                                "scan worker acknowledgement invariant was violated",
                            ));
                            break 'coordinator;
                        }
                    }

                    if chunk.final_chunk {
                        let Some(remaining) = active_jobs.checked_sub(1) else {
                            status = EnumerationStatus::Failed(internal_issue(
                                &nodes[0].path,
                                "active directory counter underflow",
                            ));
                            break 'coordinator;
                        };
                        active_jobs = remaining;
                    }
                }
                Ok(WorkerMessage::Panicked { worker_id, issue }) => {
                    debug_assert!(issue.detail.contains("panicked"));
                    status = EnumerationStatus::Failed(ScanIssue {
                        detail: format!("worker {worker_id}: {}", issue.detail),
                        ..issue
                    });
                    break;
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => {
                    if active_jobs != 0 {
                        status = if cancellation.is_cancelled() {
                            EnumerationStatus::Cancelled
                        } else {
                            EnumerationStatus::Failed(internal_issue(
                                &nodes[0].path,
                                "all scan workers stopped before returning their jobs",
                            ))
                        };
                    }
                    break;
                }
            }
        }

        let complete = matches!(status, EnumerationStatus::Complete);
        if !complete {
            internal_stop.cancel();
            self.request_source_cancellation();
        }
        drop(job_sender);
        drop(result_receiver);
        drop(ack_senders);
        let unfinished = finish_or_retain_workers(workers, complete);
        self.retain_lingering_workers(unfinished);
        status
    }

    fn request_source_cancellation(&self) {
        let _ = panic::catch_unwind(AssertUnwindSafe(|| self.source.cancel_pending_io()));
    }

    fn reap_lingering_workers(&self) -> usize {
        let mut handles = lock_recover(&self.lingering_workers);
        let mut still_running = Vec::with_capacity(handles.len());
        for handle in handles.drain(..) {
            if handle.is_finished() {
                let _ = handle.join();
            } else {
                still_running.push(handle);
            }
        }
        *handles = still_running;
        handles.len()
    }

    fn retain_lingering_workers(&self, unfinished: Vec<JoinHandle<()>>) {
        if unfinished.is_empty() {
            return;
        }
        let mut handles = lock_recover(&self.lingering_workers);
        handles.extend(unfinished);
        debug_assert!(handles.len() <= self.limits.worker_count() + 1);
    }
}

struct WorkerContext<'a, S> {
    worker_id: usize,
    source: Arc<S>,
    user_cancellation: &'a CancellationToken,
    internal_stop: &'a CancellationToken,
    /// O5: crossbeam Receiver 可直接 clone，无需 Arc<Mutex<Receiver>>
    job_receiver: Receiver<DirectoryJob>,
    result_sender: WorkerSender,
    ack_receiver: Receiver<()>,
    chunk_size: usize,
}

fn worker_loop<S: ReadOnlyScanSource>(context: WorkerContext<'_, S>) {
    let WorkerContext {
        worker_id,
        source,
        user_cancellation,
        internal_stop,
        job_receiver,
        result_sender,
        ack_receiver,
        chunk_size,
    } = context;
    loop {
        if stopped(user_cancellation, internal_stop) {
            break;
        }
        let Some(job) = receive_directory_job(&job_receiver, user_cancellation, internal_stop)
        else {
            break;
        };

        let job_path = job.path.clone();
        let result = panic::catch_unwind(AssertUnwindSafe(|| {
            process_directory_job(
                worker_id,
                source.as_ref(),
                user_cancellation,
                internal_stop,
                job,
                &result_sender,
                &ack_receiver,
                chunk_size,
            )
        }));
        match result {
            Ok(true) => {}
            Ok(false) => break,
            Err(_) => {
                let issue = internal_issue(
                    &job_path,
                    "scan source panicked while enumerating a directory",
                );
                if !try_send_worker_message(
                    &result_sender,
                    WorkerMessage::Panicked { worker_id, issue },
                    user_cancellation,
                    internal_stop,
                ) {
                    break;
                }
                break;
            }
        }
    }
}

fn receive_directory_job(
    receiver: &Receiver<DirectoryJob>,
    user_cancellation: &CancellationToken,
    internal_stop: &CancellationToken,
) -> Option<DirectoryJob> {
    loop {
        if stopped(user_cancellation, internal_stop) {
            return None;
        }
        // O5: crossbeam recv_timeout 直接阻塞，无需 Mutex+Condvar 包装
        match receiver.recv_timeout(CHANNEL_POLL_INTERVAL) {
            Ok(job) => {
                return Some(job);
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return None,
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn process_directory_job<S: ReadOnlyScanSource>(
    worker_id: usize,
    source: &S,
    user_cancellation: &CancellationToken,
    internal_stop: &CancellationToken,
    job: DirectoryJob,
    result_sender: &WorkerSender,
    ack_receiver: &Receiver<()>,
    chunk_size: usize,
) -> bool {
    let node_id = job.node_id;
    let directory = job.path;
    let mut entries = match source.read_directory(&directory) {
        Ok(entries) => entries,
        Err(issue) => {
            let chunk = DirectoryChunk {
                worker_id,
                node_id,
                outcomes: vec![PreparedOutcome::Issue(issue)],
                final_chunk: true,
            };
            return send_chunk_and_wait(
                chunk,
                result_sender,
                ack_receiver,
                user_cancellation,
                internal_stop,
            );
        }
    };

    loop {
        if stopped(user_cancellation, internal_stop) {
            return false;
        }
        let mut outcomes = Vec::with_capacity(chunk_size);
        let mut final_chunk = false;
        while outcomes.len() < chunk_size {
            if stopped(user_cancellation, internal_stop) {
                return false;
            }
            let Some(outcome) = entries.next() else {
                final_chunk = true;
                break;
            };
            if stopped(user_cancellation, internal_stop) {
                return false;
            }
            outcomes.push(prepare_outcome(&directory, outcome));
        }

        let chunk = DirectoryChunk {
            worker_id,
            node_id,
            outcomes,
            final_chunk,
        };
        if !send_chunk_and_wait(
            chunk,
            result_sender,
            ack_receiver,
            user_cancellation,
            internal_stop,
        ) {
            return false;
        }
        if final_chunk {
            return true;
        }
    }
}

fn prepare_outcome(directory: &Path, outcome: SourceOutcome) -> PreparedOutcome {
    match outcome {
        SourceOutcome::Entry(observation) if valid_child_name(&observation.name) => {
            PreparedOutcome::Entry {
                path: directory.join(&observation.name),
                observation,
            }
        }
        SourceOutcome::Entry(_) => PreparedOutcome::Issue(ScanIssue {
            path: directory.to_path_buf(),
            kind: ScanIssueKind::InvalidChildName,
            platform_code: None,
            detail: "adapter returned a child name that is not one path component".into(),
        }),
        SourceOutcome::Issue(issue) => PreparedOutcome::Issue(issue),
    }
}

fn send_chunk_and_wait(
    chunk: DirectoryChunk,
    result_sender: &WorkerSender,
    ack_receiver: &Receiver<()>,
    user_cancellation: &CancellationToken,
    internal_stop: &CancellationToken,
) -> bool {
    if !try_send_worker_message(
        result_sender,
        WorkerMessage::Chunk(chunk),
        user_cancellation,
        internal_stop,
    ) {
        return false;
    }
    loop {
        if stopped(user_cancellation, internal_stop) {
            return false;
        }
        match ack_receiver.recv_timeout(CHANNEL_POLL_INTERVAL) {
            Ok(()) => return true,
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return false,
        }
    }
}

fn try_send_worker_message(
    sender: &WorkerSender,
    mut message: WorkerMessage,
    user_cancellation: &CancellationToken,
    internal_stop: &CancellationToken,
) -> bool {
    loop {
        if stopped(user_cancellation, internal_stop) {
            return false;
        }
        let buffered_outcomes = match &message {
            WorkerMessage::Chunk(chunk) => {
                sender.runtime.buffered_worker_chunks.add(1);
                sender
                    .runtime
                    .buffered_worker_outcomes
                    .add(chunk.outcomes.len());
                Some(chunk.outcomes.len())
            }
            WorkerMessage::Panicked { .. } => None,
        };
        match sender.inner.try_send(message) {
            Ok(()) => return true,
            Err(TrySendError::Full(returned)) => {
                if let Some(outcome_count) = buffered_outcomes {
                    sender.runtime.buffered_worker_chunks.remove(1);
                    sender
                        .runtime
                        .buffered_worker_outcomes
                        .remove(outcome_count);
                }
                message = returned;
                thread::park_timeout(CHANNEL_POLL_INTERVAL);
            }
            Err(TrySendError::Disconnected(_)) => {
                if let Some(outcome_count) = buffered_outcomes {
                    sender.runtime.buffered_worker_chunks.remove(1);
                    sender
                        .runtime
                        .buffered_worker_outcomes
                        .remove(outcome_count);
                }
                return false;
            }
        }
    }
}

fn finish_or_retain_workers(
    mut handles: Vec<JoinHandle<()>>,
    wait_for_all: bool,
) -> Vec<JoinHandle<()>> {
    if wait_for_all {
        for handle in handles {
            let _ = handle.join();
        }
        return Vec::new();
    }

    let deadline = Instant::now() + WORKER_SHUTDOWN_GRACE;
    while handles.iter().any(|handle| !handle.is_finished()) && Instant::now() < deadline {
        thread::park_timeout(CHANNEL_POLL_INTERVAL);
    }
    let mut unfinished = Vec::new();
    for handle in handles.drain(..) {
        if handle.is_finished() {
            let _ = handle.join();
        } else {
            unfinished.push(handle);
        }
    }
    unfinished
}

fn stopped(user_cancellation: &CancellationToken, internal_stop: &CancellationToken) -> bool {
    user_cancellation.is_cancelled() || internal_stop.is_cancelled()
}

fn valid_child_name(name: &OsStr) -> bool {
    let display = name.to_string_lossy();
    if name.is_empty() || display.contains('/') || display.contains('\\') {
        return false;
    }
    let mut components = Path::new(name).components();
    matches!(components.next(), Some(Component::Normal(component)) if component == name)
        && components.next().is_none()
}

fn update_observation_counters(counters: &mut Counters, node: &FileSystemNode) -> Result<(), ()> {
    counters.entries = counters.entries.checked_add(1).ok_or(())?;
    match node.node_type {
        NodeType::File => {
            counters.files = counters.files.checked_add(1).ok_or(())?;
            counters.logical_bytes = counters
                .logical_bytes
                .checked_add(node.logical_size)
                .ok_or(())?;
        }
        NodeType::Directory => {
            counters.directories = counters.directories.checked_add(1).ok_or(())?;
        }
        NodeType::ReparsePoint => {}
    }
    Ok(())
}

fn observation_is_partial(node: &FileSystemNode) -> bool {
    !matches!(
        node.scan_state,
        ScanState::Complete | ScanState::LinkNotFollowed
    )
}

fn emit_node(
    sender: &EventSender,
    cancellation: &CancellationToken,
    counters: &mut Counters,
    node: FileSystemNode,
) -> bool {
    if !enqueue_event(sender, ScanEvent::Node(node), cancellation, true) {
        return false;
    }
    let Some(count) = counters.nodes_emitted.checked_add(1) else {
        return false;
    };
    counters.nodes_emitted = count;
    true
}

fn record_issue(
    sender: &EventSender,
    cancellation: &CancellationToken,
    counters: &mut Counters,
    issue: ScanIssue,
) -> Result<(), ()> {
    if !enqueue_event(sender, ScanEvent::Issue(issue), cancellation, true) {
        return cancellation.is_cancelled().then_some(()).ok_or(());
    }
    counters.issues = counters.issues.checked_add(1).ok_or(())?;
    Ok(())
}

fn enqueue_event(
    sender: &EventSender,
    mut event: ScanEvent,
    cancellation: &CancellationToken,
    drop_when_cancelled: bool,
) -> bool {
    // O5: crossbeam send_timeout 在满时阻塞并返回所有权，无需 Mutex+Condvar 包装
    loop {
        if drop_when_cancelled && cancellation.is_cancelled() {
            return false;
        }
        match sender.inner.send_timeout(event, CHANNEL_POLL_INTERVAL) {
            Ok(()) => {
                // 用 channel 当前长度更新 peak（无竞态，len() 是原子的）
                sender.runtime.event_queue_depth.observe(sender.inner.len());
                return true;
            }
            Err(crossbeam_channel::SendTimeoutError::Timeout(returned)) => {
                // 超时：取回所有权，检查取消状态后重试
                event = returned;
            }
            Err(crossbeam_channel::SendTimeoutError::Disconnected(_)) => return false,
        }
    }
}

fn node_index_for(nodes: &[FileSystemNode], id: NodeId) -> Option<usize> {
    let index = usize::try_from(id.0.checked_sub(1)?).ok()?;
    nodes.get(index).filter(|node| node.id == id).map(|_| index)
}

fn take_emitted_leaf(node: &mut FileSystemNode) -> FileSystemNode {
    FileSystemNode {
        id: node.id,
        parent_id: node.parent_id,
        path: std::mem::take(&mut node.path),
        name: std::mem::take(&mut node.name),
        node_type: node.node_type,
        logical_size: node.logical_size,
        allocated_size: node.allocated_size,
        storage_flags: node.storage_flags,
        file_count: node.file_count,
        directory_count: node.directory_count,
        modified_at: node.modified_at,
        created_at: node.created_at,
        file_id: node.file_id,
        hard_link_count: node.hard_link_count,
        reparse_tag: node.reparse_tag,
        extension: node.extension.take(),
        category: node.category,
        scan_state: node.scan_state.clone(),
    }
}

fn reparse_issue(path: &Path) -> ScanIssue {
    ScanIssue {
        path: path.to_path_buf(),
        kind: ScanIssueKind::ReparsePointNotFollowed,
        platform_code: None,
        detail: "reparse point recorded without following its target".into(),
    }
}

fn internal_issue(root: &Path, detail: &str) -> ScanIssue {
    ScanIssue {
        path: root.to_path_buf(),
        kind: ScanIssueKind::Internal,
        platform_code: None,
        detail: detail.into(),
    }
}

fn lock_recover<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[cfg(test)]
mod tests;
