use super::*;
use std::cell::Cell;

fn record(pid: u32) -> ProcessImageRecord {
    ProcessImageRecord {
        pid,
        creation_ticks: 100,
        session_id: 7,
        image_path: r"C:\fixture\tool.exe".into(),
    }
}

struct Source {
    ids: Vec<u32>,
    calls: Cell<u32>,
    truncated: bool,
}
impl Source {
    fn new(ids: Vec<u32>) -> Self {
        Self {
            ids,
            calls: Cell::new(0),
            truncated: false,
        }
    }
}
impl ProcessImageSource for Source {
    fn current_session(&self) -> Result<u32, ProcessReadError> {
        Ok(7)
    }
    fn process_ids(&self) -> Result<ProcessIdBatch, ProcessReadError> {
        Ok(ProcessIdBatch {
            ids: self.ids.clone(),
            possibly_truncated: self.truncated,
        })
    }
    fn image(
        &self,
        pid: u32,
        _: u32,
        _: &CaptureControl<'_>,
    ) -> Result<ProcessImageOutcome, ProcessReadError> {
        self.calls.set(self.calls.get() + 1);
        match pid {
            2 => Ok(ProcessImageOutcome::OutsideSession),
            3 => Err(ProcessReadError::AccessDenied),
            4 => Err(ProcessReadError::Exited),
            5 => Err(ProcessReadError::QueryFailed),
            6 => {
                let mut value = record(pid);
                value.pid = 99;
                Ok(ProcessImageOutcome::Image(value))
            }
            7 => {
                let mut value = record(pid);
                value.session_id = 8;
                Ok(ProcessImageOutcome::Image(value))
            }
            8 => {
                let mut value = record(pid);
                value.creation_ticks = 0;
                Ok(ProcessImageOutcome::Image(value))
            }
            9 => {
                let mut value = record(pid);
                value.image_path = r"\\host\share\tool.exe".into();
                Ok(ProcessImageOutcome::Image(value))
            }
            _ => Ok(ProcessImageOutcome::Image(record(pid))),
        }
    }
}

#[test]
fn paths_are_bounded_literal_local_executables_without_command_parsing() {
    assert_eq!(
        process_image_path_key(r"C:\应用\tool.exe"),
        Some(r"c:\应用\tool.exe".into())
    );
    for path in [
        r#""C:\tool.exe""#,
        r"C:\tool.exe --args",
        r"%TEMP%\tool.exe",
        r"\\?\C:\tool.exe",
        r"\\host\share\tool.exe",
        r"C:\folder\..\tool.exe",
        r"C:\tool.exe:stream",
        r"C:\tool.cmd",
        "C:\\tool\n.exe",
    ] {
        assert!(process_image_path_key(path).is_none());
    }
    assert!(
        process_image_path_key(&format!("C:\\{}.exe", "x".repeat(MAX_PROCESS_PATH_UNITS)))
            .is_none()
    );
}

#[test]
fn fixed_issues_and_instance_validation_do_not_discard_valid_siblings() {
    let source = Source::new((0..=10).collect());
    let result = capture_with(&source, &AtomicBool::new(false), CaptureLimits::default());
    assert_eq!(result.records.len(), 2);
    assert_eq!(result.examined, 10);
    assert_eq!(result.outside_session, 1);
    assert_eq!(
        (
            result.issues.access_denied,
            result.issues.exited,
            result.issues.query_failed,
            result.issues.invalid_metadata
        ),
        (1, 1, 1, 4)
    );
    assert_eq!(result.completeness, RegistrySourceCompleteness::Partial);
    assert!(!format!("{:?}", result.issues).contains("fixture"));
}

#[test]
fn count_limits_duplicates_and_full_native_buffers_remain_partial() {
    let mut source = Source::new(vec![1, 1, 10, 11, 12]);
    source.truncated = true;
    let result = capture_with(
        &source,
        &AtomicBool::new(false),
        CaptureLimits {
            max_ids: 4,
            max_images: 2,
            ..Default::default()
        },
    );
    assert_eq!(result.records.len(), 2);
    assert_eq!(result.duplicate_pids, 1);
    assert_eq!(source.calls.get(), 2);
    assert_eq!(result.enumerated, 4);
    assert_eq!(result.issues.budget, 1);
    assert_eq!(result.completeness, RegistrySourceCompleteness::Partial);
}

#[test]
fn zero_budget_and_pre_cancelled_snapshots_make_no_source_calls() {
    struct Never;
    impl ProcessImageSource for Never {
        fn current_session(&self) -> Result<u32, ProcessReadError> {
            panic!("no setup after stop")
        }
        fn process_ids(&self) -> Result<ProcessIdBatch, ProcessReadError> {
            panic!("no enumeration after stop")
        }
        fn image(
            &self,
            _: u32,
            _: u32,
            _: &CaptureControl<'_>,
        ) -> Result<ProcessImageOutcome, ProcessReadError> {
            panic!("no image queries")
        }
    }
    let cancelled = capture_with(&Never, &AtomicBool::new(true), CaptureLimits::default());
    assert_eq!(
        cancelled.completeness,
        RegistrySourceCompleteness::Cancelled
    );
    let budget = capture_with(
        &Never,
        &AtomicBool::new(false),
        CaptureLimits {
            budget: Duration::ZERO,
            ..Default::default()
        },
    );
    assert_eq!(budget.completeness, RegistrySourceCompleteness::Partial);
    assert_eq!(budget.issues.budget, 1);
}

#[test]
fn cancellation_after_a_query_clears_earlier_records_and_prevents_the_next_query() {
    struct Cancel<'a> {
        cancelled: &'a AtomicBool,
        calls: Cell<u32>,
    }
    impl ProcessImageSource for Cancel<'_> {
        fn current_session(&self) -> Result<u32, ProcessReadError> {
            Ok(7)
        }
        fn process_ids(&self) -> Result<ProcessIdBatch, ProcessReadError> {
            Ok(ProcessIdBatch {
                ids: vec![1, 10, 11],
                possibly_truncated: false,
            })
        }
        fn image(
            &self,
            pid: u32,
            _: u32,
            _: &CaptureControl<'_>,
        ) -> Result<ProcessImageOutcome, ProcessReadError> {
            self.calls.set(self.calls.get() + 1);
            if self.calls.get() == 2 {
                self.cancelled.store(true, Ordering::Relaxed);
            }
            Ok(ProcessImageOutcome::Image(record(pid)))
        }
    }
    let cancelled = AtomicBool::new(false);
    let source = Cancel {
        cancelled: &cancelled,
        calls: Cell::new(0),
    };
    let result = capture_with(&source, &cancelled, CaptureLimits::default());
    assert!(result.records.is_empty());
    assert_eq!(source.calls.get(), 2);
    assert_eq!(result.completeness, RegistrySourceCompleteness::Cancelled);
}

#[test]
fn enumeration_failure_never_reaches_an_image_query() {
    struct Failed;
    impl ProcessImageSource for Failed {
        fn current_session(&self) -> Result<u32, ProcessReadError> {
            Ok(7)
        }
        fn process_ids(&self) -> Result<ProcessIdBatch, ProcessReadError> {
            Err(ProcessReadError::Unavailable)
        }
        fn image(
            &self,
            _: u32,
            _: u32,
            _: &CaptureControl<'_>,
        ) -> Result<ProcessImageOutcome, ProcessReadError> {
            panic!("failed enumeration cannot query processes")
        }
    }
    let result = capture_with(&Failed, &AtomicBool::new(false), CaptureLimits::default());
    assert!(result.records.is_empty());
    assert_eq!(result.completeness, RegistrySourceCompleteness::Unavailable);
}

#[test]
fn large_snapshots_stop_at_the_fixed_retained_image_limit() {
    let source = Source::new((10..10_010).collect());
    let result = capture_with(&source, &AtomicBool::new(false), CaptureLimits::default());
    assert_eq!(result.enumerated, MAX_PROCESS_IDS as u32);
    assert_eq!(result.records.len(), MAX_PROCESS_IMAGES);
    assert_eq!(source.calls.get(), MAX_PROCESS_IMAGES as u32);
    assert_eq!(result.issues.budget, 1);
}

#[test]
fn a_slow_query_is_discarded_after_return_without_claiming_hard_preemption() {
    struct Slow {
        calls: Cell<u32>,
    }
    impl ProcessImageSource for Slow {
        fn current_session(&self) -> Result<u32, ProcessReadError> {
            Ok(7)
        }
        fn process_ids(&self) -> Result<ProcessIdBatch, ProcessReadError> {
            Ok(ProcessIdBatch {
                ids: vec![1, 10],
                possibly_truncated: false,
            })
        }
        fn image(
            &self,
            pid: u32,
            _: u32,
            _: &CaptureControl<'_>,
        ) -> Result<ProcessImageOutcome, ProcessReadError> {
            self.calls.set(self.calls.get() + 1);
            std::thread::sleep(Duration::from_millis(20));
            Ok(ProcessImageOutcome::Image(record(pid)))
        }
    }
    let source = Slow {
        calls: Cell::new(0),
    };
    let result = capture_with(
        &source,
        &AtomicBool::new(false),
        CaptureLimits {
            budget: Duration::from_millis(5),
            ..Default::default()
        },
    );
    assert!(result.records.is_empty());
    assert_eq!(source.calls.get(), 1);
    assert_eq!(result.issues.budget, 1);
    assert_eq!(result.completeness, RegistrySourceCompleteness::Partial);
}

#[test]
fn cancellation_during_failed_setup_takes_precedence_and_stops_enumeration() {
    struct CancelSetup<'a>(&'a AtomicBool);
    impl ProcessImageSource for CancelSetup<'_> {
        fn current_session(&self) -> Result<u32, ProcessReadError> {
            self.0.store(true, Ordering::Relaxed);
            Err(ProcessReadError::AccessDenied)
        }
        fn process_ids(&self) -> Result<ProcessIdBatch, ProcessReadError> {
            panic!("cancelled setup cannot enumerate PIDs")
        }
        fn image(
            &self,
            _: u32,
            _: u32,
            _: &CaptureControl<'_>,
        ) -> Result<ProcessImageOutcome, ProcessReadError> {
            panic!("cancelled setup cannot query images")
        }
    }
    let cancelled = AtomicBool::new(false);
    let result = capture_with(
        &CancelSetup(&cancelled),
        &cancelled,
        CaptureLimits::default(),
    );
    assert!(result.records.is_empty());
    assert_eq!(result.completeness, RegistrySourceCompleteness::Cancelled);
}

#[cfg(windows)]
#[test]
#[ignore = "explicit current-session read-only process metadata sample; aggregate output only"]
fn native_current_session_process_snapshot_smoke() {
    let started = Instant::now();
    let result = capture_current_session_processes(&AtomicBool::new(false));
    assert_ne!(result.completeness, RegistrySourceCompleteness::Unavailable);
    assert!(result
        .records
        .iter()
        .any(|record| record.pid == std::process::id()));
    assert!(
        result.records.len() <= MAX_PROCESS_IMAGES && result.enumerated as usize <= MAX_PROCESS_IDS
    );
    println!("native process snapshot: enumerated={}, examined={}, outside_session={}, records={}, issues={:?}, elapsed_ms={}", result.enumerated, result.examined, result.outside_session, result.records.len(), result.issues, started.elapsed().as_millis());
}
