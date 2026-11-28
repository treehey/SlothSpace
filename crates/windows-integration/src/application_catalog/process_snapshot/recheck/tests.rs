use super::*;
use crate::application_catalog::process_snapshot::ProcessIdBatch;
use std::cell::Cell;

fn record() -> ProcessImageRecord {
    ProcessImageRecord {
        pid: 42,
        creation_ticks: 123,
        session_id: 7,
        image_path: r"C:\fixture\Tool.exe".into(),
    }
}

#[derive(Clone, Copy)]
enum Outcome {
    Same,
    PidChanged,
    CreationChanged,
    SessionChanged,
    PathChanged,
    InvalidPath,
    OutsideSession,
    Exited,
    Denied,
    Cancel,
    Slow,
}
struct Source<'a> {
    outcome: Outcome,
    session: u32,
    cancelled: &'a AtomicBool,
    calls: Cell<u32>,
}
impl ProcessImageSource for Source<'_> {
    fn current_session(&self) -> Result<u32, ProcessReadError> {
        Ok(self.session)
    }
    fn process_ids(&self) -> Result<ProcessIdBatch, ProcessReadError> {
        panic!("a single instance recheck must not enumerate processes")
    }
    fn image(
        &self,
        _: u32,
        _: u32,
        _: &CaptureControl<'_>,
    ) -> Result<ProcessImageOutcome, ProcessReadError> {
        self.calls.set(self.calls.get() + 1);
        let mut current = record();
        match self.outcome {
            Outcome::Same => current.image_path = r"c:\FIXTURE\tool.exe".into(),
            Outcome::PidChanged => current.pid += 1,
            Outcome::CreationChanged => current.creation_ticks += 1,
            Outcome::SessionChanged => current.session_id += 1,
            Outcome::PathChanged => current.image_path = r"C:\fixture\other.exe".into(),
            Outcome::InvalidPath => current.image_path = r"\\server\share\tool.exe".into(),
            Outcome::OutsideSession => return Ok(ProcessImageOutcome::OutsideSession),
            Outcome::Exited => return Err(ProcessReadError::Exited),
            Outcome::Denied => return Err(ProcessReadError::AccessDenied),
            Outcome::Cancel => self.cancelled.store(true, Ordering::Relaxed),
            Outcome::Slow => std::thread::sleep(Duration::from_millis(20)),
        }
        Ok(ProcessImageOutcome::Image(current))
    }
}

#[test]
fn checks_exact_process_instance_and_never_interprets_query_failure_as_absence() {
    for (outcome, expected) in [
        (Outcome::Same, ProcessRecheckState::Observed),
        (Outcome::PidChanged, ProcessRecheckState::Changed),
        (Outcome::CreationChanged, ProcessRecheckState::Changed),
        (Outcome::SessionChanged, ProcessRecheckState::Changed),
        (Outcome::PathChanged, ProcessRecheckState::Changed),
        (Outcome::OutsideSession, ProcessRecheckState::Changed),
        (Outcome::InvalidPath, ProcessRecheckState::Unavailable),
        (Outcome::Exited, ProcessRecheckState::NotObserved),
        (Outcome::Denied, ProcessRecheckState::Unavailable),
    ] {
        let cancelled = AtomicBool::new(false);
        let source = Source {
            outcome,
            session: 7,
            cancelled: &cancelled,
            calls: Cell::new(0),
        };
        assert_eq!(
            recheck_with(&source, &record(), &cancelled, Duration::from_secs(1)),
            expected
        );
        assert_eq!(source.calls.get(), 1);
    }
    let cancelled = AtomicBool::new(false);
    let source = Source {
        outcome: Outcome::Same,
        session: 8,
        cancelled: &cancelled,
        calls: Cell::new(0),
    };
    assert_eq!(
        recheck_with(&source, &record(), &cancelled, Duration::from_secs(1)),
        ProcessRecheckState::Changed
    );
    assert_eq!(source.calls.get(), 0);
}

#[test]
fn cancellation_budget_and_invalid_inputs_fail_closed() {
    let cancelled = AtomicBool::new(false);
    let source = Source {
        outcome: Outcome::Cancel,
        session: 7,
        cancelled: &cancelled,
        calls: Cell::new(0),
    };
    assert_eq!(
        recheck_with(&source, &record(), &cancelled, Duration::from_secs(1)),
        ProcessRecheckState::Cancelled
    );
    assert_eq!(source.calls.get(), 1);
    cancelled.store(false, Ordering::Relaxed);
    let slow = Source {
        outcome: Outcome::Slow,
        session: 7,
        cancelled: &cancelled,
        calls: Cell::new(0),
    };
    assert_eq!(
        recheck_with(&slow, &record(), &cancelled, Duration::from_millis(5)),
        ProcessRecheckState::BudgetExceeded
    );
    assert_eq!(slow.calls.get(), 1);
    let mut invalid = record();
    invalid.creation_ticks = 0;
    let never = Source {
        outcome: Outcome::Same,
        session: 7,
        cancelled: &cancelled,
        calls: Cell::new(0),
    };
    assert_eq!(
        recheck_with(&never, &invalid, &cancelled, Duration::from_secs(1)),
        ProcessRecheckState::Unavailable
    );
    assert_eq!(never.calls.get(), 0);
    assert_eq!(
        recheck_with(&never, &record(), &cancelled, Duration::ZERO),
        ProcessRecheckState::BudgetExceeded
    );
    assert_eq!(never.calls.get(), 0);
}

#[test]
fn failed_session_setup_never_claims_target_exited_or_queries_it() {
    struct Failed;
    impl ProcessImageSource for Failed {
        fn current_session(&self) -> Result<u32, ProcessReadError> {
            Err(ProcessReadError::Exited)
        }
        fn process_ids(&self) -> Result<ProcessIdBatch, ProcessReadError> {
            panic!("no enumeration")
        }
        fn image(
            &self,
            _: u32,
            _: u32,
            _: &CaptureControl<'_>,
        ) -> Result<ProcessImageOutcome, ProcessReadError> {
            panic!("failed setup cannot query target")
        }
    }
    assert_eq!(
        recheck_with(
            &Failed,
            &record(),
            &AtomicBool::new(false),
            Duration::from_secs(1)
        ),
        ProcessRecheckState::Unavailable
    );
}

#[test]
fn one_slot_blocks_overlap_and_precancellation_takes_precedence() {
    let slot = Slot::acquire().expect("one test owns recheck slot");
    assert_eq!(
        recheck_process_instance(&record(), &AtomicBool::new(false)),
        ProcessRecheckState::Busy
    );
    assert_eq!(
        recheck_process_instance(&record(), &AtomicBool::new(true)),
        ProcessRecheckState::Cancelled
    );
    drop(slot);
    assert!(Slot::acquire().is_some());
}

#[cfg(windows)]
#[test]
#[ignore = "explicit read-only recheck of an owned child process; aggregate output only"]
fn native_recheck_owned_child_process() {
    use std::process::{Child, Command, Stdio};

    const CHILD_ENV: &str = "SLOTHSPACE_TEST_PROCESS_RECHECK_CHILD";
    const TEST_NAME: &str =
        "application_catalog::process_snapshot::recheck::tests::native_recheck_owned_child_process";
    if std::env::var_os(CHILD_ENV).is_some() {
        std::thread::sleep(Duration::from_secs(60));
        return;
    }
    struct OwnedChild(Child);
    impl Drop for OwnedChild {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    let mut child = OwnedChild(
        Command::new(std::env::current_exe().unwrap())
            .args(["--ignored", "--exact", TEST_NAME, "--test-threads=1"])
            .env(CHILD_ENV, "1")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("start own test child"),
    );
    let deadline = Instant::now() + Duration::from_secs(5);
    let prior = loop {
        let snapshot = super::super::capture_current_session_processes(&AtomicBool::new(false));
        if let Some(record) = snapshot
            .records
            .into_iter()
            .find(|record| record.pid == child.0.id())
        {
            break record;
        }
        assert!(
            child.0.try_wait().unwrap().is_none(),
            "owned child exited early"
        );
        assert!(Instant::now() < deadline, "owned child was not observable");
        std::thread::sleep(Duration::from_millis(20));
    };
    let running = recheck_process_instance(&prior, &AtomicBool::new(false));
    assert_eq!(running, ProcessRecheckState::Observed);
    child.0.kill().expect("stop own test child");
    child.0.wait().expect("reap own test child");
    let stopped = recheck_process_instance(&prior, &AtomicBool::new(false));
    assert_ne!(stopped, ProcessRecheckState::Observed);
    println!("owned process recheck: observed={running:?}, after_exit={stopped:?}");
}
