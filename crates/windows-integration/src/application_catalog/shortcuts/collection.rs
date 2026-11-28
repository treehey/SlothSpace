//! Collection orchestration and cooperative content-read budgets. No OS calls here.

use std::io::{self, Read, Seek, SeekFrom};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use fs_model::{FileSystemNode, NodeType, ScanState};
use scan_core::{CancellationToken, ScanEvent, ScanRequest, ScanTerminalStatus, Scanner};

use super::{
    CachedShortcutTarget, RegistrySourceCompleteness, ShortcutCollectionMetrics, ShortcutContents,
    ShortcutIdentityObservation, ShortcutIssueCounts, StartMenuObservation, StartMenuScope,
};

#[derive(Clone, Copy)]
pub(super) struct CollectionLimits {
    pub(super) max_entries: u64,
    pub(super) max_links: usize,
    pub(super) max_content_bytes: u64,
    pub(super) budget: Duration,
}

impl Default for CollectionLimits {
    fn default() -> Self {
        Self {
            max_entries: 10_000,
            max_links: 5_000,
            max_content_bytes: 8 * 1024 * 1024,
            budget: Duration::from_secs(3),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum StopReason {
    Cancelled,
    TimeBudget,
    ContentBudget,
}

impl std::fmt::Display for StopReason {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Cancelled => "shortcut collection cancelled",
            Self::TimeBudget => "shortcut time budget reached",
            Self::ContentBudget => "shortcut content budget reached",
        })
    }
}
impl std::error::Error for StopReason {}

pub(crate) struct ReadControl<'a> {
    cancelled: &'a AtomicBool,
    deadline: Instant,
    max_content_bytes: u64,
}

impl<'a> ReadControl<'a> {
    pub(super) fn new(cancelled: &'a AtomicBool, limits: CollectionLimits) -> Self {
        Self {
            cancelled,
            deadline: Instant::now() + limits.budget,
            max_content_bytes: limits.max_content_bytes,
        }
    }

    fn stop_reason(&self, metrics: &ShortcutCollectionMetrics) -> Option<StopReason> {
        if self.cancelled.load(Ordering::Relaxed) {
            Some(StopReason::Cancelled)
        } else if Instant::now() >= self.deadline {
            Some(StopReason::TimeBudget)
        } else if metrics.content_bytes >= self.max_content_bytes {
            Some(StopReason::ContentBudget)
        } else {
            None
        }
    }

    pub(crate) fn check(&self, metrics: &ShortcutCollectionMetrics) -> io::Result<()> {
        self.stop_reason(metrics)
            .map_or(Ok(()), |reason| Err(io::Error::other(reason)))
    }
}

/// Checks before every <=4KiB read/seek and after reads. This cannot preempt an
/// underlying native read that is already blocked; caller cancellation drops the result.
pub(crate) struct ControlledReader<'a, 'c, R> {
    inner: R,
    control: &'a ReadControl<'c>,
    metrics: &'a mut ShortcutCollectionMetrics,
}

impl<'a, 'c, R> ControlledReader<'a, 'c, R> {
    pub(crate) fn new(
        inner: R,
        control: &'a ReadControl<'c>,
        metrics: &'a mut ShortcutCollectionMetrics,
    ) -> Self {
        Self {
            inner,
            control,
            metrics,
        }
    }
}

impl<R: Read> Read for ControlledReader<'_, '_, R> {
    fn read(&mut self, output: &mut [u8]) -> io::Result<usize> {
        self.control.check(self.metrics)?;
        let remaining = self
            .control
            .max_content_bytes
            .saturating_sub(self.metrics.content_bytes);
        let requested = output
            .len()
            .min(4096)
            .min(usize::try_from(remaining).unwrap_or(usize::MAX));
        self.metrics.largest_read_request = self.metrics.largest_read_request.max(requested);
        let read = self.inner.read(&mut output[..requested])?;
        self.metrics.content_bytes = self.metrics.content_bytes.saturating_add(read as u64);
        // Do not return Interrupted: read_exact retries it, which would spin on cancellation.
        if self.control.cancelled.load(Ordering::Relaxed) {
            return Err(io::Error::other(StopReason::Cancelled));
        }
        if Instant::now() >= self.control.deadline {
            return Err(io::Error::other(StopReason::TimeBudget));
        }
        Ok(read)
    }
}

impl<R: Seek> Seek for ControlledReader<'_, '_, R> {
    fn seek(&mut self, position: SeekFrom) -> io::Result<u64> {
        self.control.check(self.metrics)?;
        self.inner.seek(position)
    }
}

fn empty(scope: StartMenuScope) -> StartMenuObservation {
    StartMenuObservation {
        scope,
        targets: vec![],
        app_ids: vec![],
        contexts: vec![],
        issues: ShortcutIssueCounts::default(),
        metrics: ShortcutCollectionMetrics::default(),
        completeness: RegistrySourceCompleteness::Partial,
    }
}

#[cfg(windows)]
pub(super) fn collect_scope(scope: StartMenuScope, cancelled: &AtomicBool) -> StartMenuObservation {
    use scan_core::{ScanEngine, ScanLimits};
    static ENGINE: std::sync::OnceLock<ScanEngine<crate::WindowsReadOnlyScanSource>> =
        std::sync::OnceLock::new();
    let Ok(root) = crate::raw::start_menu_root(scope) else {
        let mut result = empty(scope);
        result.completeness = RegistrySourceCompleteness::Unavailable;
        result.issues.unavailable = 1;
        return result;
    };
    let engine = ENGINE.get_or_init(|| {
        ScanEngine::new(
            crate::WindowsReadOnlyScanSource::default(),
            ScanLimits::new(1, 2, 2, 16).expect("fixed non-zero limits"),
        )
    });
    collect_root(
        scope,
        root,
        engine,
        cancelled,
        CollectionLimits::default(),
        crate::raw::read_shortcut_contents,
    )
}

// Private source seam: production only passes a fixed Known Folder; tests pass an owned
// root or a scripted scanner. No arbitrary-root command/adapter is exported.
pub(super) fn collect_root(
    scope: StartMenuScope,
    root: PathBuf,
    scanner: &dyn Scanner,
    cancelled: &AtomicBool,
    limits: CollectionLimits,
    mut read: impl FnMut(
        &FileSystemNode,
        &ReadControl<'_>,
        &mut ShortcutCollectionMetrics,
    ) -> io::Result<ShortcutContents>,
) -> StartMenuObservation {
    let mut result = empty(scope);
    let control = ReadControl::new(cancelled, limits);
    let cancellation = CancellationToken::default();
    let finished = AtomicBool::new(false);
    let mut links = Vec::new();
    let mut limit_hit = false;
    if cancelled.load(Ordering::Relaxed) {
        result.completeness = RegistrySourceCompleteness::Cancelled;
        result.issues.cancelled = 1;
        return result;
    }
    let terminal = std::thread::scope(|threads| {
        threads.spawn(|| {
            while !finished.load(Ordering::Relaxed) {
                if cancelled.load(Ordering::Relaxed) || Instant::now() >= control.deadline {
                    cancellation.cancel();
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        });
        let terminal = scanner.scan(
            &ScanRequest::safe_default(root),
            &cancellation,
            &mut |event| {
                if cancelled.load(Ordering::Relaxed) || Instant::now() >= control.deadline {
                    cancellation.cancel();
                    return;
                }
                match event {
                    ScanEvent::Progress(progress) => {
                        result.metrics.entries_seen =
                            result.metrics.entries_seen.max(progress.entries_seen);
                        if progress.entries_seen >= limits.max_entries {
                            limit_hit = true;
                            cancellation.cancel();
                        }
                    }
                    ScanEvent::Node(node)
                        if node.node_type == NodeType::File
                            && node.scan_state == ScanState::Complete
                            && node.reparse_tag.is_none()
                            && node.file_id.is_some()
                            && node
                                .path
                                .extension()
                                .is_some_and(|ext| ext.eq_ignore_ascii_case("lnk")) =>
                    {
                        if links.len() < limits.max_links {
                            links.push(node);
                        } else {
                            limit_hit = true;
                            cancellation.cancel();
                        }
                    }
                    ScanEvent::Issue(_) => {
                        result.issues.enumeration = result.issues.enumeration.saturating_add(1)
                    }
                    ScanEvent::Node(node)
                        if node.node_type == NodeType::File
                            && node
                                .path
                                .extension()
                                .is_some_and(|ext| ext.eq_ignore_ascii_case("lnk")) =>
                    {
                        // A shortcut with missing identity/incomplete metadata is a visible
                        // source limitation, even though content access is never attempted.
                        result.issues.read_failed = result.issues.read_failed.saturating_add(1);
                    }
                    _ => {}
                }
            },
        );
        finished.store(true, Ordering::Relaxed);
        terminal
    });
    result.metrics.entries_seen = result.metrics.entries_seen.max(terminal.entries_seen);
    result.metrics.lingering_workers = terminal.lingering_workers;
    result.metrics.retained_links = links.len();
    if terminal.status != ScanTerminalStatus::Completed {
        result.issues.enumeration = result.issues.enumeration.saturating_add(1);
    }
    if limit_hit {
        result.issues.budget = 1;
    }
    if terminal.status == ScanTerminalStatus::Failed || terminal.lingering_workers != 0 {
        // A failed prerequisite or an unfinished source call cannot schedule content reads.
        links.clear();
    }
    for node in links {
        if control.check(&result.metrics).is_err() {
            break;
        }
        result.metrics.attempted_links += 1;
        let contents = match read(&node, &control, &mut result.metrics) {
            Ok(contents) => contents,
            Err(error)
                if error
                    .get_ref()
                    .is_some_and(|inner| inner.is::<StopReason>()) =>
            {
                break
            }
            Err(error) => {
                count_read_error(&mut result.issues, error);
                continue;
            }
        };
        let identity_target = contents
            .target
            .as_ref()
            .ok()
            .and_then(|target| super::super::app_paths_registry::app_path_target_key(target));
        match contents.target {
            Ok(target_path) => {
                if matches!(
                    control.stop_reason(&result.metrics),
                    Some(StopReason::Cancelled | StopReason::TimeBudget)
                ) {
                    break;
                }
                result.targets.push(CachedShortcutTarget { target_path });
            }
            Err(error)
                if error
                    .get_ref()
                    .is_some_and(|inner| inner.is::<StopReason>()) =>
            {
                break
            }
            Err(error) => count_read_error(&mut result.issues, error),
        }
        match contents.app_id {
            Ok(Some(app_id)) => {
                if matches!(
                    control.stop_reason(&result.metrics),
                    Some(StopReason::Cancelled | StopReason::TimeBudget)
                ) {
                    break;
                }
                result.app_ids.push(ShortcutIdentityObservation {
                    app_id,
                    target_key: identity_target.clone(),
                });
            }
            Ok(None) => (),
            Err(error)
                if error
                    .get_ref()
                    .is_some_and(|inner| inner.is::<StopReason>()) =>
            {
                break
            }
            Err(error) => count_read_error(&mut result.issues, error),
        }
        match contents.context {
            Ok(mut context) => {
                if matches!(
                    control.stop_reason(&result.metrics),
                    Some(StopReason::Cancelled | StopReason::TimeBudget)
                ) {
                    break;
                }
                if context.working_directory_key.is_some()
                    || context.icon_location_key.is_some()
                    || context.has_arguments
                {
                    context.target_key = identity_target;
                    result.contexts.push(context);
                }
            }
            Err(error)
                if error
                    .get_ref()
                    .is_some_and(|inner| inner.is::<StopReason>()) =>
            {
                break
            }
            Err(error) => count_read_error(&mut result.issues, error),
        }
    }
    match control.stop_reason(&result.metrics) {
        Some(StopReason::Cancelled) => {
            result.targets.clear();
            result.app_ids.clear();
            result.contexts.clear();
            result.issues.cancelled = 1;
            result.completeness = RegistrySourceCompleteness::Cancelled;
        }
        Some(_) => result.issues.budget = result.issues.budget.saturating_add(1),
        None => {}
    }
    if terminal.status == ScanTerminalStatus::Failed
        && result.completeness != RegistrySourceCompleteness::Cancelled
    {
        result.targets.clear();
        result.app_ids.clear();
        result.contexts.clear();
        result.completeness = RegistrySourceCompleteness::Unavailable;
    }
    result
}

fn count_read_error(issues: &mut ShortcutIssueCounts, error: io::Error) {
    match error.kind() {
        io::ErrorKind::Unsupported => issues.unsupported = issues.unsupported.saturating_add(1),
        io::ErrorKind::InvalidData | io::ErrorKind::UnexpectedEof => {
            issues.malformed = issues.malformed.saturating_add(1)
        }
        _ => issues.read_failed = issues.read_failed.saturating_add(1),
    }
}

#[cfg(test)]
mod tests;
