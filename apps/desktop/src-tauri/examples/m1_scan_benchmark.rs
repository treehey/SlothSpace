//! Repeatable, non-destructive M1 Windows scanner benchmark.
//!
//! The benchmark never accepts a filesystem path. It creates one unique process-owned directory
//! directly under `std::env::temp_dir()`, writes an ownership marker before any fixture content,
//! revalidates that marker and canonical parent before cleanup, and scans only that root.
//!
//! Safe default (~100 entries):
//! `cargo run -p slothspace-desktop --example m1_scan_benchmark --release`
//!
//! Explicit ~10K and ~100K runs:
//! `cargo run -p slothspace-desktop --example m1_scan_benchmark --release -- --profile medium`
//! `cargo run -p slothspace-desktop --example m1_scan_benchmark --release -- --profile large`
//!
//! Pathological is a bounded ~10K real-filesystem fixture with deep/wide directories, long and
//! Unicode names, zero-length files, and hard links when the temporary filesystem supports them:
//! `cargo run -p slothspace-desktop --example m1_scan_benchmark --release -- --profile pathological`

#[cfg(windows)]
fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    windows_benchmark::run()
}

#[cfg(not(windows))]
fn main() {
    eprintln!("m1_scan_benchmark is available only on Windows");
    std::process::exit(2);
}

#[cfg(windows)]
mod windows_benchmark {
    use std::collections::BTreeMap;
    use std::env;
    use std::ffi::OsStr;
    use std::fs::{self, File, OpenOptions};
    use std::io::{self, Read, Write};
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use std::thread::{self, JoinHandle};
    use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

    use scan_core::{
        CancellationToken, ScanEngine, ScanEvent, ScanIssueKind, ScanLimits, ScanRequest,
        ScanRuntimeMetrics, ScanTerminalStatus, ScanTerminalSummary, Scanner,
    };
    use serde_json::{json, Value};
    use windows_integration::{
        current_process_memory, list_local_volumes, ProcessMemorySample, WindowsReadOnlyScanSource,
    };

    type BoxError = Box<dyn std::error::Error + Send + Sync>;

    const FIXTURE_SEED: &str = "slothspace-m1-real-fs-v1";
    const ROOT_PREFIX: &str = "slothspace-m1-benchmark";
    const MARKER_NAME: &str = ".slothspace-benchmark-owned-v1";
    const MEMORY_SAMPLE_INTERVAL: Duration = Duration::from_millis(1);
    const MAX_SAMPLES: usize = 20;
    const MAX_WARMUPS: usize = 10;
    const HELP: &str = r#"SlothSpace M1 real-filesystem benchmark

USAGE:
  cargo run -p slothspace-desktop --example m1_scan_benchmark --release -- [OPTIONS]

OPTIONS:
  --profile small|medium|large|pathological   Fixture profile (default: small)
  --samples 1..20                            Measured scans (default: 3)
  --warmups 0..10                            Warm-up scans (default: 1)
  -h, --help                                 Show this help

PROFILES:
  small          exactly 100 scan entries; safe default
  medium         exactly 10,000 scan entries
  large          exactly 100,000 scan entries; explicit opt-in only
  pathological   exactly 10,000 entries with bounded deep/wide/long-name/Unicode/hard-link shape

OUTPUT:
  One JSON object per line. Byte counts, durations, counters, and queue peaks are decimal strings.
  OS cache state is uncontrolled: fixture creation warms metadata, so results are labelled rather
  than claimed to be a true cold-cache measurement. One separate cancellation sample is always run.

SAFETY:
  No path argument exists. Only a process-created temp root with a matching ownership marker is
  scanned and removed. A failed ownership check leaves the directory in place instead of deleting.
"#;

    #[derive(Clone, Copy, Debug, Eq, PartialEq)]
    enum FixtureProfile {
        Small,
        Medium,
        Large,
        Pathological,
    }

    impl FixtureProfile {
        fn parse(value: &str) -> io::Result<Self> {
            match value {
                "small" => Ok(Self::Small),
                "medium" => Ok(Self::Medium),
                "large" => Ok(Self::Large),
                "pathological" => Ok(Self::Pathological),
                _ => Err(invalid_input(
                    "profile must be small, medium, large, or pathological",
                )),
            }
        }

        fn name(self) -> &'static str {
            match self {
                Self::Small => "small",
                Self::Medium => "medium",
                Self::Large => "large",
                Self::Pathological => "pathological",
            }
        }

        fn plan(self) -> FixturePlan {
            match self {
                Self::Small => FixturePlan {
                    profile: self,
                    wide_directories: 10,
                    deep_directories: 0,
                    data_files: 88,
                    hard_link_every: None,
                    long_names: false,
                },
                Self::Medium => FixturePlan {
                    profile: self,
                    wide_directories: 100,
                    deep_directories: 0,
                    data_files: 9_898,
                    hard_link_every: None,
                    long_names: false,
                },
                Self::Large => FixturePlan {
                    profile: self,
                    wide_directories: 1_000,
                    deep_directories: 0,
                    data_files: 98_998,
                    hard_link_every: None,
                    long_names: false,
                },
                Self::Pathological => FixturePlan {
                    profile: self,
                    wide_directories: 448,
                    deep_directories: 64,
                    data_files: 9_486,
                    hard_link_every: Some(257),
                    long_names: true,
                },
            }
        }
    }

    #[derive(Clone, Copy, Debug)]
    struct FixturePlan {
        profile: FixtureProfile,
        wide_directories: usize,
        deep_directories: usize,
        data_files: usize,
        hard_link_every: Option<usize>,
        long_names: bool,
    }

    impl FixturePlan {
        fn expected_entries(self) -> usize {
            1 + self.wide_directories + self.deep_directories + self.data_files + 1
        }
    }

    #[derive(Clone, Copy, Debug)]
    struct Args {
        profile: FixtureProfile,
        samples: usize,
        warmups: usize,
    }

    impl Args {
        fn parse() -> io::Result<Option<Self>> {
            let mut profile = FixtureProfile::Small;
            let mut samples = 3;
            let mut warmups = 1;
            let mut arguments = env::args().skip(1);
            while let Some(argument) = arguments.next() {
                match argument.as_str() {
                    "-h" | "--help" => return Ok(None),
                    "--profile" => {
                        profile = FixtureProfile::parse(
                            &arguments
                                .next()
                                .ok_or_else(|| invalid_input("--profile requires a value"))?,
                        )?;
                    }
                    "--samples" => {
                        samples = parse_bounded_count(
                            "--samples",
                            arguments
                                .next()
                                .ok_or_else(|| invalid_input("--samples requires a value"))?,
                            1,
                            MAX_SAMPLES,
                        )?;
                    }
                    "--warmups" => {
                        warmups = parse_bounded_count(
                            "--warmups",
                            arguments
                                .next()
                                .ok_or_else(|| invalid_input("--warmups requires a value"))?,
                            0,
                            MAX_WARMUPS,
                        )?;
                    }
                    _ => {
                        return Err(invalid_input(
                            "unknown argument; use --help for the closed option set",
                        ));
                    }
                }
            }
            Ok(Some(Self {
                profile,
                samples,
                warmups,
            }))
        }
    }

    fn parse_bounded_count(
        label: &str,
        value: String,
        minimum: usize,
        maximum: usize,
    ) -> io::Result<usize> {
        let parsed = value
            .parse::<usize>()
            .map_err(|_| invalid_input("sample counts must be unsigned integers"))?;
        if (minimum..=maximum).contains(&parsed) {
            Ok(parsed)
        } else {
            Err(invalid_input(&format!(
                "{label} must be between {minimum} and {maximum}"
            )))
        }
    }

    fn invalid_input(message: &str) -> io::Error {
        io::Error::new(io::ErrorKind::InvalidInput, message)
    }

    #[derive(Debug)]
    struct OwnedFixtureRoot {
        path: PathBuf,
        temp_parent: PathBuf,
        marker: PathBuf,
        marker_token: Vec<u8>,
        cleaned: bool,
    }

    impl OwnedFixtureRoot {
        fn create() -> io::Result<Self> {
            let temp_parent = env::temp_dir();
            let process_id = std::process::id();
            let nonce = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_err(|_| io::Error::other("system clock predates Unix epoch"))?
                .as_nanos();
            let mut selected = None;
            for attempt in 0_u32..100 {
                let candidate = temp_parent.join(format!(
                    "{ROOT_PREFIX}-{process_id}-{nonce:032x}-{attempt:02}"
                ));
                match fs::create_dir(&candidate) {
                    Ok(()) => {
                        selected = Some(candidate);
                        break;
                    }
                    Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                    Err(error) => return Err(error),
                }
            }
            let path = selected.ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    "unable to allocate a unique benchmark root",
                )
            })?;
            let marker = path.join(MARKER_NAME);
            let marker_token =
                format!("slothspace-m1-benchmark-v1:{process_id:010}:{nonce:032x}").into_bytes();
            write_new_file(&marker, &marker_token)?;
            Ok(Self {
                path,
                temp_parent,
                marker,
                marker_token,
                cleaned: false,
            })
        }

        fn path(&self) -> &Path {
            &self.path
        }

        fn marker_len(&self) -> usize {
            self.marker_token.len()
        }

        fn verify_ownership(&self) -> io::Result<()> {
            if self.path.parent() != Some(self.temp_parent.as_path()) {
                return Err(io::Error::other(
                    "benchmark root is no longer directly under the temp directory",
                ));
            }
            let name = self.path.file_name().and_then(OsStr::to_str).unwrap_or("");
            let expected_prefix = format!("{ROOT_PREFIX}-{}-", std::process::id());
            if !name.starts_with(&expected_prefix) {
                return Err(io::Error::other(
                    "benchmark root name no longer matches this process",
                ));
            }
            let root_metadata = fs::symlink_metadata(&self.path)?;
            if !root_metadata.is_dir() || root_metadata.file_type().is_symlink() {
                return Err(io::Error::other(
                    "benchmark root is no longer an ordinary directory",
                ));
            }
            let marker_metadata = fs::symlink_metadata(&self.marker)?;
            if !marker_metadata.is_file() || marker_metadata.file_type().is_symlink() {
                return Err(io::Error::other(
                    "benchmark ownership marker is not an ordinary file",
                ));
            }
            let canonical_parent = fs::canonicalize(&self.temp_parent)?;
            let canonical_root = fs::canonicalize(&self.path)?;
            if canonical_root.parent() != Some(canonical_parent.as_path()) {
                return Err(io::Error::other(
                    "canonical benchmark root escaped the temp directory",
                ));
            }
            let canonical_marker = fs::canonicalize(&self.marker)?;
            if canonical_marker.parent() != Some(canonical_root.as_path()) {
                return Err(io::Error::other(
                    "canonical ownership marker escaped the benchmark root",
                ));
            }
            let mut actual = Vec::new();
            File::open(&self.marker)?.read_to_end(&mut actual)?;
            if actual != self.marker_token {
                return Err(io::Error::other(
                    "benchmark ownership marker content changed",
                ));
            }
            Ok(())
        }

        fn cleanup(&mut self) -> io::Result<()> {
            if self.cleaned {
                return Ok(());
            }
            self.verify_ownership()?;
            fs::remove_dir_all(&self.path)?;
            self.cleaned = true;
            Ok(())
        }
    }

    impl Drop for OwnedFixtureRoot {
        fn drop(&mut self) {
            if !self.cleaned {
                if let Err(error) = self.cleanup() {
                    eprintln!(
                        "benchmark cleanup stopped because ownership could not be proven: {error}"
                    );
                }
            }
        }
    }

    #[derive(Clone, Debug, Default)]
    struct FixtureStats {
        directories: u64,
        files: u64,
        logical_bytes: u64,
        bytes_physically_written: u64,
        hard_links_created: u64,
        hard_link_fallbacks: u64,
    }

    fn write_new_file(path: &Path, bytes: &[u8]) -> io::Result<()> {
        let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
        file.write_all(bytes)?;
        Ok(())
    }

    fn fixture_file_name(index: usize, long_names: bool) -> String {
        if long_names && index.is_multiple_of(101) {
            format!(
                "{}-组合-e\u{301}-空间-🦥-{index:06}.bin",
                "long-component-".repeat(9)
            )
        } else if index.is_multiple_of(97) {
            format!("组合-e\u{301}-空间-🦥-{index:06}.bin")
        } else {
            format!("file-{index:06}.bin")
        }
    }

    fn fixture_bytes(index: usize) -> Vec<u8> {
        if index.is_multiple_of(17) {
            return Vec::new();
        }
        let length = index % 64 + 1;
        (0..length)
            .map(|offset| ((index.wrapping_mul(31) + offset) % 251) as u8)
            .collect()
    }

    fn populate_fixture(root: &OwnedFixtureRoot, plan: FixturePlan) -> io::Result<FixtureStats> {
        let mut stats = FixtureStats {
            files: 1,
            logical_bytes: root.marker_len() as u64,
            bytes_physically_written: root.marker_len() as u64,
            ..FixtureStats::default()
        };
        let mut buckets = Vec::with_capacity(plan.wide_directories);
        for index in 0..plan.wide_directories {
            let directory = root.path().join(format!("bucket-{index:04}"));
            fs::create_dir(&directory)?;
            buckets.push(directory);
            stats.directories += 1;
        }
        let mut deep = root.path().to_path_buf();
        for index in 0..plan.deep_directories {
            deep.push(format!("depth-{index:03}"));
            fs::create_dir(&deep)?;
            stats.directories += 1;
        }

        let mut hard_link_target: Option<(PathBuf, usize)> = None;
        for index in 0..plan.data_files {
            let directory = &buckets[index % buckets.len()];
            let path = directory.join(fixture_file_name(index, plan.long_names));
            let should_link = plan
                .hard_link_every
                .is_some_and(|interval| index > 0 && index % interval == 0);
            if should_link {
                if let Some((target, target_len)) = &hard_link_target {
                    match fs::hard_link(target, &path) {
                        Ok(()) => {
                            stats.hard_links_created += 1;
                            stats.files += 1;
                            stats.logical_bytes += *target_len as u64;
                            continue;
                        }
                        Err(_) => stats.hard_link_fallbacks += 1,
                    }
                }
            }

            let bytes = fixture_bytes(index);
            write_new_file(&path, &bytes)?;
            if hard_link_target.is_none() && !bytes.is_empty() {
                hard_link_target = Some((path, bytes.len()));
            }
            stats.files += 1;
            stats.logical_bytes += bytes.len() as u64;
            stats.bytes_physically_written += bytes.len() as u64;
        }
        Ok(stats)
    }

    #[derive(Clone, Debug)]
    struct MemoryObservation {
        before: ProcessMemorySample,
        after: ProcessMemorySample,
        sampled_peak_working_set_bytes: u64,
        sampler_samples: u64,
        sampler_errors: u64,
    }

    #[derive(Debug)]
    struct MemorySamplerResult {
        sampled_peak_working_set_bytes: u64,
        sampler_samples: u64,
        sampler_errors: u64,
    }

    struct MemorySampler {
        stop: Arc<AtomicBool>,
        handle: JoinHandle<MemorySamplerResult>,
    }

    impl MemorySampler {
        fn start(initial: ProcessMemorySample) -> Self {
            let stop = Arc::new(AtomicBool::new(false));
            let sampler_stop = Arc::clone(&stop);
            let handle = thread::spawn(move || {
                let mut peak = initial.working_set_bytes;
                let mut samples = 1_u64;
                let mut errors = 0_u64;
                while !sampler_stop.load(Ordering::Acquire) {
                    match current_process_memory() {
                        Ok(sample) => {
                            peak = peak.max(sample.working_set_bytes);
                            samples = samples.saturating_add(1);
                        }
                        Err(_) => errors = errors.saturating_add(1),
                    }
                    thread::sleep(MEMORY_SAMPLE_INTERVAL);
                }
                if let Ok(sample) = current_process_memory() {
                    peak = peak.max(sample.working_set_bytes);
                    samples = samples.saturating_add(1);
                } else {
                    errors = errors.saturating_add(1);
                }
                MemorySamplerResult {
                    sampled_peak_working_set_bytes: peak,
                    sampler_samples: samples,
                    sampler_errors: errors,
                }
            });
            Self { stop, handle }
        }

        fn finish(self, before: ProcessMemorySample) -> io::Result<MemoryObservation> {
            self.stop.store(true, Ordering::Release);
            let sampled = self
                .handle
                .join()
                .map_err(|_| io::Error::other("memory sampler thread panicked"))?;
            let after = current_process_memory()?;
            Ok(MemoryObservation {
                before,
                after,
                sampled_peak_working_set_bytes: sampled
                    .sampled_peak_working_set_bytes
                    .max(after.working_set_bytes),
                sampler_samples: sampled.sampler_samples,
                sampler_errors: sampled.sampler_errors,
            })
        }
    }

    #[derive(Clone, Debug, Default)]
    struct EventObservation {
        first_node_ns: Option<u128>,
        terminal_ns: Option<u128>,
        node_events: u64,
        terminal_events: u64,
        events_after_terminal: u64,
        terminal_seen: bool,
        issue_kinds: BTreeMap<&'static str, u64>,
        issue_samples: Vec<(&'static str, Option<u32>)>,
    }

    impl EventObservation {
        fn accept(&mut self, event: &ScanEvent, elapsed_ns: u128) -> bool {
            if self.terminal_seen {
                self.events_after_terminal = self.events_after_terminal.saturating_add(1);
            }
            let mut is_node = false;
            match event {
                ScanEvent::Node(_) => {
                    is_node = true;
                    self.node_events = self.node_events.saturating_add(1);
                    self.first_node_ns.get_or_insert(elapsed_ns);
                }
                ScanEvent::Issue(issue) => {
                    let name = issue_kind_name(issue.kind);
                    let count = self.issue_kinds.entry(name).or_default();
                    *count = count.saturating_add(1);
                    if self.issue_samples.len() < 16 {
                        self.issue_samples.push((name, issue.platform_code));
                    }
                }
                ScanEvent::Terminal(_) => {
                    self.terminal_events = self.terminal_events.saturating_add(1);
                    self.terminal_seen = true;
                    self.terminal_ns = Some(elapsed_ns);
                }
                ScanEvent::Progress(_) => {}
            }
            is_node
        }
    }

    #[derive(Clone, Debug)]
    struct ScanMeasurement {
        summary: ScanTerminalSummary,
        total_ns: u128,
        cancellation_requested_ns: Option<u128>,
        cancellation_response_ns: Option<u128>,
        terminal_after_cancellation_ns: Option<u128>,
        cancellation_trigger_nodes: Option<u64>,
        events: EventObservation,
        memory: MemoryObservation,
    }

    fn benchmark_limits() -> ScanLimits {
        ScanLimits::new(4, 8, 8, 64)
            .expect("benchmark limits are non-zero")
            .with_entry_chunk_size(256)
            .expect("benchmark chunk size is non-zero")
    }

    fn run_scan(
        root: &Path,
        limits: ScanLimits,
        cancellation_trigger_nodes: Option<u64>,
    ) -> io::Result<ScanMeasurement> {
        let before = current_process_memory()?;
        let sampler = MemorySampler::start(before);
        let engine = ScanEngine::new(WindowsReadOnlyScanSource::default(), limits);
        let cancellation = CancellationToken::default();
        let callback_cancellation = cancellation.clone();
        let started = Instant::now();
        let mut events = EventObservation::default();
        let mut cancellation_requested_ns = None;
        let summary = engine.scan(
            &ScanRequest::safe_default(root),
            &cancellation,
            &mut |event| {
                let elapsed_ns = started.elapsed().as_nanos();
                let is_node = events.accept(&event, elapsed_ns);
                if is_node
                    && cancellation_requested_ns.is_none()
                    && cancellation_trigger_nodes
                        .is_some_and(|trigger| events.node_events >= trigger)
                {
                    cancellation_requested_ns = Some(elapsed_ns);
                    callback_cancellation.cancel();
                }
            },
        );
        let total_ns = started.elapsed().as_nanos();
        let memory = sampler.finish(before)?;
        let cancellation_response_ns =
            cancellation_requested_ns.map(|requested| total_ns.saturating_sub(requested));
        let terminal_after_cancellation_ns = cancellation_requested_ns.and_then(|requested| {
            events
                .terminal_ns
                .map(|terminal| terminal.saturating_sub(requested))
        });
        Ok(ScanMeasurement {
            summary,
            total_ns,
            cancellation_requested_ns,
            cancellation_response_ns,
            terminal_after_cancellation_ns,
            cancellation_trigger_nodes,
            events,
            memory,
        })
    }

    fn issue_kind_name(kind: ScanIssueKind) -> &'static str {
        match kind {
            ScanIssueKind::AccessDenied => "access-denied",
            ScanIssueKind::NotFound => "not-found",
            ScanIssueKind::ChangedDuringScan => "changed-during-scan",
            ScanIssueKind::ReparsePointNotFollowed => "reparse-point-not-followed",
            ScanIssueKind::InvalidMetadata => "invalid-metadata",
            ScanIssueKind::InvalidChildName => "invalid-child-name",
            ScanIssueKind::DirectoryReadFailed => "directory-read-failed",
            ScanIssueKind::Platform => "platform",
            ScanIssueKind::Internal => "internal",
        }
    }

    fn terminal_status_name(status: ScanTerminalStatus) -> &'static str {
        match status {
            ScanTerminalStatus::Completed => "completed",
            ScanTerminalStatus::Partial => "partial",
            ScanTerminalStatus::Cancelled => "cancelled",
            ScanTerminalStatus::Failed => "failed",
        }
    }

    fn optional_decimal(value: Option<u64>) -> Value {
        value.map_or(Value::Null, |value| Value::String(value.to_string()))
    }

    fn optional_decimal_u128(value: Option<u128>) -> Value {
        value.map_or(Value::Null, |value| Value::String(value.to_string()))
    }

    fn runtime_json(runtime: ScanRuntimeMetrics) -> Value {
        json!({
            "peakQueuedDirectoryJobs": runtime.peak_queued_directory_jobs.to_string(),
            "peakOutstandingDirectoryJobs": runtime.peak_outstanding_directory_jobs.to_string(),
            "peakBufferedWorkerChunks": runtime.peak_buffered_worker_chunks.to_string(),
            "peakBufferedWorkerOutcomes": runtime.peak_buffered_worker_outcomes.to_string(),
            "peakEventQueueDepth": runtime.peak_event_queue_depth.to_string(),
        })
    }

    fn summary_json(summary: &ScanTerminalSummary) -> Value {
        json!({
            "status": terminal_status_name(summary.status),
            "rootId": summary.root_id.map_or(Value::Null, |id| Value::String(id.0.to_string())),
            "entriesSeen": summary.entries_seen.to_string(),
            "filesSeen": summary.files_seen.to_string(),
            "directoriesSeen": summary.directories_seen.to_string(),
            "logicalBytesSeen": summary.logical_bytes_seen.to_string(),
            "allocatedSize": optional_decimal(summary.allocated_size),
            "nodesEmitted": summary.nodes_emitted.to_string(),
            "issueCount": summary.issue_count.to_string(),
            "lingeringWorkers": summary.lingering_workers.to_string(),
            "runtime": runtime_json(summary.runtime),
        })
    }

    fn memory_json(memory: &MemoryObservation) -> Value {
        let delta = i128::from(memory.after.working_set_bytes)
            - i128::from(memory.before.working_set_bytes);
        json!({
            "workingSetBeforeBytes": memory.before.working_set_bytes.to_string(),
            "workingSetAfterBytes": memory.after.working_set_bytes.to_string(),
            "workingSetDeltaBytes": delta.to_string(),
            "sampledPeakWorkingSetBytes": memory.sampled_peak_working_set_bytes.to_string(),
            "processLifetimePeakBeforeBytes": memory.before.peak_working_set_bytes.to_string(),
            "processLifetimePeakAfterBytes": memory.after.peak_working_set_bytes.to_string(),
            "samplingIntervalNs": MEMORY_SAMPLE_INTERVAL.as_nanos().to_string(),
            "samplerSamples": memory.sampler_samples.to_string(),
            "samplerErrors": memory.sampler_errors.to_string(),
        })
    }

    fn issue_json(events: &EventObservation) -> Value {
        let kinds = events
            .issue_kinds
            .iter()
            .map(|(kind, count)| (kind.to_string(), Value::String(count.to_string())))
            .collect::<serde_json::Map<_, _>>();
        let samples = events
            .issue_samples
            .iter()
            .map(|(kind, code)| {
                json!({
                    "kind": kind,
                    "platformCode": code.map_or(Value::Null, |value| Value::String(value.to_string())),
                })
            })
            .collect::<Vec<_>>();
        json!({
            "kinds": Value::Object(kinds),
            "samplesWithoutPaths": samples,
        })
    }

    fn measurement_json(
        profile: FixtureProfile,
        phase: &str,
        iteration: usize,
        cache_condition: &str,
        measurement: &ScanMeasurement,
    ) -> Value {
        json!({
            "recordType": "scan-sample",
            "schemaVersion": 1,
            "profile": profile.name(),
            "phase": phase,
            "iteration": iteration,
            "cacheCondition": cache_condition,
            "totalNs": measurement.total_ns.to_string(),
            "firstNodeNs": optional_decimal_u128(measurement.events.first_node_ns),
            "cancellationTriggerNodes": optional_decimal(measurement.cancellation_trigger_nodes),
            "cancellationRequestedNs": optional_decimal_u128(measurement.cancellation_requested_ns),
            "cancellationResponseNs": optional_decimal_u128(measurement.cancellation_response_ns),
            "terminalAfterCancellationNs": optional_decimal_u128(measurement.terminal_after_cancellation_ns),
            "nodeEvents": measurement.events.node_events.to_string(),
            "terminalEvents": measurement.events.terminal_events.to_string(),
            "eventsAfterTerminal": measurement.events.events_after_terminal.to_string(),
            "terminal": summary_json(&measurement.summary),
            "issues": issue_json(&measurement.events),
            "memory": memory_json(&measurement.memory),
        })
    }

    fn validate_normal_sample(
        measurement: &ScanMeasurement,
        expected_entries: u64,
    ) -> io::Result<()> {
        validate_event_contract(measurement)?;
        if measurement.summary.status != ScanTerminalStatus::Completed {
            return Err(io::Error::other(
                "ordinary benchmark scan did not complete successfully",
            ));
        }
        if measurement.summary.entries_seen != expected_entries {
            return Err(io::Error::other(format!(
                "scanner observed {} entries but deterministic fixture expected {expected_entries}",
                measurement.summary.entries_seen
            )));
        }
        if measurement.summary.issue_count != 0 || measurement.summary.lingering_workers != 0 {
            return Err(io::Error::other(
                "ordinary benchmark scan reported issues or lingering workers",
            ));
        }
        if measurement.events.first_node_ns.is_none() {
            return Err(io::Error::other(
                "ordinary benchmark scan emitted no first Node event",
            ));
        }
        Ok(())
    }

    fn validate_cancellation_sample(measurement: &ScanMeasurement) -> io::Result<()> {
        validate_event_contract(measurement)?;
        if measurement.summary.status != ScanTerminalStatus::Cancelled {
            return Err(io::Error::other(
                "cancellation sample did not end in Cancelled",
            ));
        }
        if measurement.cancellation_requested_ns.is_none()
            || measurement.cancellation_response_ns.is_none()
            || measurement.terminal_after_cancellation_ns.is_none()
        {
            return Err(io::Error::other(
                "cancellation sample did not observe the configured Node trigger",
            ));
        }
        if measurement.summary.issue_count != 0 || measurement.summary.lingering_workers != 0 {
            return Err(io::Error::other(
                "cancellation sample reported issues or lingering workers",
            ));
        }
        Ok(())
    }

    fn validate_event_contract(measurement: &ScanMeasurement) -> io::Result<()> {
        if measurement.events.terminal_events != 1 || measurement.events.events_after_terminal != 0
        {
            return Err(io::Error::other(
                "scan event stream did not contain exactly one final Terminal",
            ));
        }
        if measurement.summary.nodes_emitted != measurement.events.node_events {
            return Err(io::Error::other(
                "terminal node counter did not match observed Node events",
            ));
        }
        let observed_issues = measurement
            .events
            .issue_kinds
            .values()
            .copied()
            .fold(0_u64, u64::saturating_add);
        if measurement.summary.issue_count != observed_issues {
            return Err(io::Error::other(
                "terminal issue counter did not match observed Issue events",
            ));
        }
        Ok(())
    }

    fn emit_json(value: &Value) -> io::Result<()> {
        let stdout = io::stdout();
        let mut output = stdout.lock();
        serde_json::to_writer(&mut output, value)?;
        output.write_all(b"\n")?;
        output.flush()
    }

    fn distribution_json(mut values: Vec<u128>) -> Value {
        values.sort_unstable();
        let nearest_rank = |percent: usize| {
            let rank = (percent * values.len()).div_ceil(100).max(1);
            values[rank - 1]
        };
        json!({
            "minimum": values[0].to_string(),
            "p50": nearest_rank(50).to_string(),
            "p95": nearest_rank(95).to_string(),
            "maximum": values[values.len() - 1].to_string(),
        })
    }

    fn runtime_maximum(measurements: &[ScanMeasurement]) -> ScanRuntimeMetrics {
        measurements
            .iter()
            .fold(ScanRuntimeMetrics::default(), |mut maximum, measurement| {
                let runtime = measurement.summary.runtime;
                maximum.peak_queued_directory_jobs = maximum
                    .peak_queued_directory_jobs
                    .max(runtime.peak_queued_directory_jobs);
                maximum.peak_outstanding_directory_jobs = maximum
                    .peak_outstanding_directory_jobs
                    .max(runtime.peak_outstanding_directory_jobs);
                maximum.peak_buffered_worker_chunks = maximum
                    .peak_buffered_worker_chunks
                    .max(runtime.peak_buffered_worker_chunks);
                maximum.peak_buffered_worker_outcomes = maximum
                    .peak_buffered_worker_outcomes
                    .max(runtime.peak_buffered_worker_outcomes);
                maximum.peak_event_queue_depth = maximum
                    .peak_event_queue_depth
                    .max(runtime.peak_event_queue_depth);
                maximum
            })
    }

    fn environment_json(root: &Path, args: Args, limits: ScanLimits) -> Value {
        let (filesystem, supports_hard_links, volume_catalog_error) = match list_local_volumes() {
            Ok(volumes) => {
                let matching = volumes
                    .iter()
                    .filter(|volume| root.starts_with(&volume.root))
                    .max_by_key(|volume| volume.root.components().count());
                (
                    matching.and_then(|volume| volume.filesystem.clone()),
                    matching.map(|volume| volume.supports_hard_links),
                    None,
                )
            }
            Err(error) => (None, None, Some(error.to_string())),
        };
        let recorded_at = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |duration| duration.as_millis());
        json!({
            "recordType": "environment",
            "schemaVersion": 1,
            "recordedAtUnixMs": recorded_at.to_string(),
            "productVersion": env!("CARGO_PKG_VERSION"),
            "rustCompiler": env!("SLOTHSPACE_BUILD_RUSTC_VERSION"),
            "declaredRustVersion": env!("CARGO_PKG_RUST_VERSION"),
            "benchmarkSeed": FIXTURE_SEED,
            "profile": args.profile.name(),
            "warmups": args.warmups,
            "samples": args.samples,
            "os": env::consts::OS,
            "architecture": env::consts::ARCH,
            "windowsFamily": env::var("OS").ok(),
            "osVersion": Value::Null,
            "osVersionLimitation": "no external command or extra system probe is invoked",
            "logicalProcessors": thread::available_parallelism().map_or(Value::Null, |value| Value::String(value.get().to_string())),
            "processorIdentifier": env::var("PROCESSOR_IDENTIFIER").ok(),
            "machineIdentityCollected": false,
            "buildProfile": if cfg!(debug_assertions) { "debug" } else { "release" },
            "temporaryFilesystem": filesystem,
            "temporaryFilesystemSupportsHardLinks": supports_hard_links,
            "volumeCatalogError": volume_catalog_error,
            "cacheControl": "none; fixture creation warms metadata and each sample is labelled honestly",
            "fixtureRoot": "redacted-process-owned-temp-root",
            "scanLimits": {
                "workers": limits.worker_count(),
                "workQueueCapacity": limits.work_queue_capacity(),
                "resultQueueCapacity": limits.result_queue_capacity(),
                "eventQueueCapacity": limits.event_queue_capacity(),
                "entryChunkSize": limits.entry_chunk_size(),
            },
        })
    }

    fn fixture_json(plan: FixturePlan, stats: &FixtureStats, generation_ns: u128) -> Value {
        json!({
            "recordType": "fixture",
            "schemaVersion": 1,
            "profile": plan.profile.name(),
            "seed": FIXTURE_SEED,
            "generationNs": generation_ns.to_string(),
            "expectedScanEntries": plan.expected_entries().to_string(),
            "directoriesExcludingRoot": stats.directories.to_string(),
            "filesIncludingMarker": stats.files.to_string(),
            "logicalBytesAcrossVisiblePaths": stats.logical_bytes.to_string(),
            "bytesPhysicallyWrittenByGenerator": stats.bytes_physically_written.to_string(),
            "hardLinksCreated": stats.hard_links_created.to_string(),
            "hardLinkFallbacks": stats.hard_link_fallbacks.to_string(),
            "wideDirectories": plan.wide_directories.to_string(),
            "deepDirectories": plan.deep_directories.to_string(),
            "dataFiles": plan.data_files.to_string(),
            "longNameMode": plan.long_names,
            "ownershipMarker": MARKER_NAME,
            "rootPolicy": "unique direct child of temp_dir; no user path input; marker and canonical parent revalidated before scan and cleanup",
        })
    }

    pub(super) fn run() -> Result<(), BoxError> {
        let Some(args) = Args::parse()? else {
            print!("{HELP}");
            return Ok(());
        };
        let plan = args.profile.plan();
        let limits = benchmark_limits();
        let generation_started = Instant::now();
        let mut fixture = OwnedFixtureRoot::create()?;
        let stats = populate_fixture(&fixture, plan)?;
        let generation_ns = generation_started.elapsed().as_nanos();
        fixture.verify_ownership()?;

        let actual_entries = 1_u64
            .saturating_add(stats.directories)
            .saturating_add(stats.files);
        if actual_entries != plan.expected_entries() as u64 {
            return Err(io::Error::other(
                "fixture generator did not create its declared deterministic entry count",
            )
            .into());
        }

        emit_json(&environment_json(fixture.path(), args, limits))?;
        emit_json(&fixture_json(plan, &stats, generation_ns))?;

        let mut run_ordinal = 0_usize;
        for warmup in 0..args.warmups {
            fixture.verify_ownership()?;
            let cache_condition = if run_ordinal == 0 {
                "uncontrolled-first-scan-after-fixture-creation"
            } else {
                "uncontrolled-repeat"
            };
            let measurement = run_scan(fixture.path(), limits, None)?;
            emit_json(&measurement_json(
                args.profile,
                "warmup",
                warmup + 1,
                cache_condition,
                &measurement,
            ))?;
            validate_normal_sample(&measurement, actual_entries)?;
            run_ordinal += 1;
        }

        let mut measurements = Vec::with_capacity(args.samples);
        for sample in 0..args.samples {
            fixture.verify_ownership()?;
            let cache_condition = if run_ordinal == 0 {
                "uncontrolled-first-scan-after-fixture-creation"
            } else {
                "uncontrolled-repeat-after-warmup"
            };
            let measurement = run_scan(fixture.path(), limits, None)?;
            emit_json(&measurement_json(
                args.profile,
                "measured",
                sample + 1,
                cache_condition,
                &measurement,
            ))?;
            validate_normal_sample(&measurement, actual_entries)?;
            measurements.push(measurement);
            run_ordinal += 1;
        }

        fixture.verify_ownership()?;
        let cancellation_trigger_nodes = (actual_entries / 100).clamp(10, 1_000);
        let cancellation = run_scan(fixture.path(), limits, Some(cancellation_trigger_nodes))?;
        emit_json(&measurement_json(
            args.profile,
            "cancellation",
            1,
            "uncontrolled-repeat-cancellation-sample",
            &cancellation,
        ))?;
        validate_cancellation_sample(&cancellation)?;

        let total_values = measurements
            .iter()
            .map(|measurement| measurement.total_ns)
            .collect::<Vec<_>>();
        let first_node_values = measurements
            .iter()
            .filter_map(|measurement| measurement.events.first_node_ns)
            .collect::<Vec<_>>();
        let sampled_memory_values = measurements
            .iter()
            .map(|measurement| u128::from(measurement.memory.sampled_peak_working_set_bytes))
            .collect::<Vec<_>>();
        emit_json(&json!({
            "recordType": "summary",
            "schemaVersion": 1,
            "profile": args.profile.name(),
            "warmups": args.warmups,
            "samples": args.samples,
            "totalNs": distribution_json(total_values),
            "firstNodeNs": distribution_json(first_node_values),
            "sampledPeakWorkingSetBytes": distribution_json(sampled_memory_values),
            "maximumRuntimeQueuePeaks": runtime_json(runtime_maximum(&measurements)),
            "cancellationResponseNs": optional_decimal_u128(cancellation.cancellation_response_ns),
            "cancellationTerminalNs": optional_decimal_u128(cancellation.terminal_after_cancellation_ns),
            "cacheLimitation": "Windows cache was not flushed; first-after-create and repeat labels are observational, not guaranteed cold/hot states",
        }))?;

        fixture.verify_ownership()?;
        fixture.cleanup()?;
        emit_json(&json!({
            "recordType": "cleanup",
            "schemaVersion": 1,
            "ownershipMarkerVerified": true,
            "fixtureRemoved": true,
        }))?;
        Ok(())
    }
}
