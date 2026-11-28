//! Raw, bounded App Paths observations for scan-bound correlation.
//!
//! Unlike the legacy display-only fixture projection, these paths remain in Rust memory.
//! They are never identities, installation roots, commands, or renderer DTOs.

use std::sync::atomic::{AtomicBool, Ordering};

use super::registry::{
    local_path_comparison_key, RegistryBitnessView, RegistryHive, RegistrySourceCompleteness,
    RegistrySourceIssue, ALL_VIEWS,
};

/// Fixed source; no caller-provided registry path is accepted.
pub const APP_PATHS_KEY_PATH: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths";
/// Maximum records read in each view.
pub const MAX_APP_PATHS_PER_VIEW: u32 = 4_096;
/// Maximum retained issues in each view.
pub const MAX_APP_PATHS_ISSUES_PER_VIEW: usize = 64;

/// Untrusted executable registration. No serialization or debug output is provided.
#[derive(Clone, Eq, PartialEq)]
pub struct RawAppPathRecord {
    /// Registry key name; a hint only, never application identity.
    pub executable_name: String,
    /// Default value, without environment expansion or command parsing.
    pub target_path: String,
}

/// A single independently observed registry view.
#[derive(Clone)]
pub struct AppPathsRegistryView {
    /// Registry hive.
    pub hive: RegistryHive,
    /// Alternate registry view.
    pub view: RegistryBitnessView,
    /// Raw records, private to Rust-side analysis.
    pub records: Vec<RawAppPathRecord>,
    /// Bounded source issues; never forward raw key names over IPC.
    pub issues: Vec<RegistrySourceIssue>,
    /// Source reading state, not a guarantee of target existence.
    pub completeness: RegistrySourceCompleteness,
}

impl AppPathsRegistryView {
    /// Redaction-safe source provenance.
    pub fn provenance_label(&self) -> String {
        format!(
            "app-paths-{}-{}",
            self.hive.label().to_lowercase(),
            self.view.label()
        )
    }
}

/// Raw-source port, separate from the legacy display-only AppPathsReader.
pub trait AppPathsRegistryReader: Send + Sync {
    /// Read one fixed view without resolving or executing targets.
    fn read_view(
        &self,
        hive: RegistryHive,
        view: RegistryBitnessView,
        cancelled: &AtomicBool,
    ) -> AppPathsRegistryView;
}

/// Production read-only Win32 adapter.
pub struct WindowsAppPathsReader;

impl AppPathsRegistryReader for WindowsAppPathsReader {
    fn read_view(
        &self,
        hive: RegistryHive,
        view: RegistryBitnessView,
        cancelled: &AtomicBool,
    ) -> AppPathsRegistryView {
        #[cfg(windows)]
        {
            let mut observation = crate::raw::read_app_paths_view(hive, view, cancelled);
            if cancelled.load(Ordering::Relaxed) {
                discard_cancelled_view(&mut observation);
            }
            observation
        }
        #[cfg(not(windows))]
        {
            AppPathsRegistryView {
                hive,
                view,
                records: vec![],
                issues: vec![RegistrySourceIssue::ViewUnsupported { hive, view }],
                completeness: if cancelled.load(Ordering::Relaxed) {
                    RegistrySourceCompleteness::Cancelled
                } else {
                    RegistrySourceCompleteness::Unavailable
                },
            }
        }
    }
}

fn discard_cancelled_view(view: &mut AppPathsRegistryView) {
    view.records.clear();
    view.issues.clear();
    view.completeness = RegistrySourceCompleteness::Cancelled;
}

/// Collect all four views, stopping before another read once cancelled.
/// At the collection's cancellation checkpoints, discard observations from every view.
pub fn collect_app_paths(
    reader: &dyn AppPathsRegistryReader,
    cancelled: &AtomicBool,
) -> Vec<AppPathsRegistryView> {
    let mut views = Vec::with_capacity(4);
    for (hive, view) in ALL_VIEWS {
        if cancelled.load(Ordering::Relaxed) {
            break;
        }
        let observation = reader.read_view(hive, view, cancelled);
        let stopped = cancelled.load(Ordering::Relaxed)
            || observation.completeness == RegistrySourceCompleteness::Cancelled;
        views.push(observation);
        if stopped {
            break;
        }
    }
    if cancelled.load(Ordering::Relaxed)
        || views
            .iter()
            .any(|view| view.completeness == RegistrySourceCompleteness::Cancelled)
    {
        for view in &mut views {
            discard_cancelled_view(view);
        }
    }
    views
}

/// Parse a literal local executable path, never a command line or search-path hint.
/// Only one optional surrounding quote pair is accepted; arguments and variables fail closed.
pub fn app_path_target_key(target: &str) -> Option<String> {
    let literal = if target.starts_with('"') && target.ends_with('"') && target.len() >= 2 {
        &target[1..target.len() - 1]
    } else {
        target
    };
    if literal.starts_with(r"\\") {
        return None;
    }
    let key = local_path_comparison_key(literal)?;
    key.ends_with(".exe").then_some(key)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    #[test]
    fn only_literal_executable_paths_are_eligible() {
        assert_eq!(
            app_path_target_key(r#""C:\Program Files\Fixture\tool.exe""#),
            Some(r"c:\program files\fixture\tool.exe".into())
        );
        for target in [
            r#""C:\Fixture\tool.exe" --delete"#,
            r"C:\Fixture\tool.exe --flag",
            r"%ProgramFiles%\Fixture\tool.exe",
            r"\\server\share\tool.exe",
            r"\\?\C:\Fixture\tool.exe",
            r"C:\Fixture\..\tool.exe",
            r"C:\Fixture\tool.exe:stream",
            r"C:\Fixture\tool.cmd",
            "C:\\Fixture\\tool.exe\n",
            r#"C:\Fi"xture\tool.exe"#,
        ] {
            assert!(app_path_target_key(target).is_none());
        }
    }

    struct Reader {
        calls: AtomicUsize,
        stop: bool,
    }

    impl AppPathsRegistryReader for Reader {
        fn read_view(
            &self,
            hive: RegistryHive,
            view: RegistryBitnessView,
            _: &AtomicBool,
        ) -> AppPathsRegistryView {
            self.calls.fetch_add(1, Ordering::Relaxed);
            AppPathsRegistryView {
                hive,
                view,
                records: vec![],
                issues: vec![],
                completeness: if self.stop {
                    RegistrySourceCompleteness::Cancelled
                } else {
                    RegistrySourceCompleteness::Complete
                },
            }
        }
    }

    #[test]
    fn collection_preserves_four_view_provenance_and_stops_on_cancel() {
        let reader = Reader {
            calls: AtomicUsize::new(0),
            stop: false,
        };
        let views = collect_app_paths(&reader, &AtomicBool::new(false));
        assert_eq!(views.len(), 4);
        assert_eq!(views[0].provenance_label(), "app-paths-hklm-64");
        assert_eq!(views[3].provenance_label(), "app-paths-hkcu-32");
        assert!(collect_app_paths(&reader, &AtomicBool::new(true)).is_empty());
        assert_eq!(reader.calls.load(Ordering::Relaxed), 4);
        let reader = Reader {
            calls: AtomicUsize::new(0),
            stop: true,
        };
        assert_eq!(collect_app_paths(&reader, &AtomicBool::new(false)).len(), 1);
        assert_eq!(reader.calls.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn cancellation_during_a_view_discards_all_previously_collected_records() {
        struct CancelDuringRead {
            calls: AtomicUsize,
            cancel_at: usize,
            signal_token: bool,
        }
        impl AppPathsRegistryReader for CancelDuringRead {
            fn read_view(
                &self,
                hive: RegistryHive,
                view: RegistryBitnessView,
                cancelled: &AtomicBool,
            ) -> AppPathsRegistryView {
                let call = self.calls.fetch_add(1, Ordering::Relaxed) + 1;
                let stop = call == self.cancel_at;
                if stop && self.signal_token {
                    cancelled.store(true, Ordering::Relaxed);
                }
                AppPathsRegistryView {
                    hive,
                    view,
                    records: vec![RawAppPathRecord {
                        executable_name: "fixture.exe".into(),
                        target_path: r"C:\fixture\fixture.exe".into(),
                    }],
                    issues: vec![RegistrySourceIssue::KeyReadError {
                        hive,
                        view,
                        key_name: "private-fixture-sentinel".into(),
                    }],
                    // Simulate both a reader that notices cancellation and one that
                    // returned normally as the token changed during its native call.
                    completeness: if stop && !self.signal_token {
                        RegistrySourceCompleteness::Cancelled
                    } else {
                        RegistrySourceCompleteness::Complete
                    },
                }
            }
        }
        for cancel_at in [1, 2, 4] {
            for signal_token in [true, false] {
                let reader = CancelDuringRead {
                    calls: AtomicUsize::new(0),
                    cancel_at,
                    signal_token,
                };
                let views = collect_app_paths(&reader, &AtomicBool::new(false));
                assert_eq!(reader.calls.load(Ordering::Relaxed), cancel_at);
                assert_eq!(views.len(), cancel_at);
                assert!(views.iter().all(|view| view.records.is_empty()));
                assert!(views.iter().all(|view| view.issues.is_empty()));
                assert!(views
                    .iter()
                    .all(|view| { view.completeness == RegistrySourceCompleteness::Cancelled }));
            }
        }
        let reader = CancelDuringRead {
            calls: AtomicUsize::new(0),
            cancel_at: 5,
            signal_token: false,
        };
        let views = collect_app_paths(&reader, &AtomicBool::new(false));
        assert_eq!(views.len(), 4);
        assert!(views.iter().all(|view| view.records.len() == 1));
        assert!(views.iter().all(|view| view.issues.len() == 1));
        assert!(views
            .iter()
            .all(|view| view.completeness == RegistrySourceCompleteness::Complete));
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "explicit native read-only App Paths smoke; aggregate output only"]
    fn native_app_paths_smoke_is_read_only_and_bounded() {
        let start = std::time::Instant::now();
        let views = collect_app_paths(&WindowsAppPathsReader, &AtomicBool::new(false));
        assert_eq!(views.len(), 4);
        assert!(views
            .iter()
            .all(|view| view.records.len() <= MAX_APP_PATHS_PER_VIEW as usize
                && view.issues.len() <= MAX_APP_PATHS_ISSUES_PER_VIEW));
        assert!(views
            .iter()
            .any(|view| view.completeness != RegistrySourceCompleteness::Unavailable));
        println!(
            "native App Paths: views={}, records={}, issues={}, complete_views={}, elapsed_ms={}",
            views.len(),
            views.iter().map(|v| v.records.len()).sum::<usize>(),
            views.iter().map(|v| v.issues.len()).sum::<usize>(),
            views
                .iter()
                .filter(|v| v.completeness == RegistrySourceCompleteness::Complete)
                .count(),
            start.elapsed().as_millis()
        );
    }
}
