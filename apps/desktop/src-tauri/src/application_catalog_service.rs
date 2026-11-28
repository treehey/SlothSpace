//! Scan-bound, read-only App Map queries. Production never builds synthetic catalog data.
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use ownership_engine::CatalogGeneration;
use serde::Serialize;
use tauri::State;

use crate::app_map_dto::{AppMapSubjectDetailsV1, AppMapSummaryV1, CatalogGenerationDto};
use crate::application_catalog_runtime::{collect_scan_catalog, ScanBoundCatalog};
use crate::scan_service::ScanRegistry;

pub(crate) mod signatures;

#[derive(Clone, Default)]
pub(crate) struct AppMapRegistry {
    inner: Arc<Mutex<RegistryState>>,
}

#[derive(Default)]
struct RegistryState {
    signatures: signatures::SignatureState,
    next_generation: u64,
    active: Option<ActiveCollection>,
    latest: Option<Arc<ScanBoundCatalog>>,
}

struct ActiveCollection {
    task_id: String,
    generation: u64,
    cancelled: Arc<AtomicBool>,
}

// Lives inside the blocking worker and then its returned value. If the IPC
// future disappears or the worker panics, only this generation is released
// after the worker has actually stopped touching its sources.
struct CollectionSlotGuard {
    registry: AppMapRegistry,
    generation: u64,
}

impl Drop for CollectionSlotGuard {
    fn drop(&mut self) {
        if let Ok(mut state) = self.registry.inner.lock() {
            if state
                .active
                .as_ref()
                .is_some_and(|active| active.generation == self.generation)
            {
                state.active = None;
            }
        }
    }
}

enum Preparation {
    Cached(Arc<ScanBoundCatalog>),
    Collect(u64, Arc<AtomicBool>),
}

impl AppMapRegistry {
    fn prepare(&self, task_id: &str) -> Result<Preparation, AppMapCommandErrorV1> {
        let mut state = self.inner.lock().map_err(|_| unavailable_error())?;
        if let Some(latest) = &state.latest {
            if latest.summary.scan_task_id == task_id {
                return Ok(Preparation::Cached(Arc::clone(latest)));
            }
        }
        if let Some(active) = &state.active {
            if active.task_id != task_id {
                active.cancelled.store(true, Ordering::Relaxed);
            }
            return Err(AppMapCommandErrorV1::new(
                "app-map-busy",
                "Application observation is still running.",
                true,
            ));
        }
        state.next_generation = state
            .next_generation
            .checked_add(1)
            .ok_or_else(unavailable_error)?;
        let generation = state.next_generation;
        let cancelled = Arc::new(AtomicBool::new(false));
        state.signatures.cancel_all();
        state.latest = None;
        state.active = Some(ActiveCollection {
            task_id: task_id.into(),
            generation,
            cancelled: Arc::clone(&cancelled),
        });
        Ok(Preparation::Collect(generation, cancelled))
    }

    pub(crate) fn cancel(&self, task_id: Option<&str>) -> bool {
        let Ok(mut state) = self.inner.lock() else {
            return false;
        };
        state.signatures.cancel_task(task_id);
        if state
            .latest
            .as_ref()
            .is_some_and(|latest| task_id.is_none_or(|id| latest.summary.scan_task_id == id))
        {
            state.latest = None;
        }
        if let Some(active) = &state.active {
            if task_id.is_none_or(|id| id == active.task_id) {
                active.cancelled.store(true, Ordering::Relaxed);
                return true;
            }
        }
        false
    }

    fn finish(
        &self,
        generation: u64,
        result: Option<ScanBoundCatalog>,
    ) -> Result<Arc<ScanBoundCatalog>, AppMapCommandErrorV1> {
        let mut state = self.inner.lock().map_err(|_| unavailable_error())?;
        if state
            .active
            .as_ref()
            .is_none_or(|active| active.generation != generation)
        {
            return Err(unavailable_error());
        }
        let Some(active) = state.active.take() else {
            return Err(unavailable_error());
        };
        if active.generation != generation || active.cancelled.load(Ordering::Relaxed) {
            return Err(unavailable_error());
        }
        let result = Arc::new(result.ok_or_else(unavailable_error)?);
        if result.summary.scan_task_id != active.task_id
            || result.summary.catalog_generation != CatalogGenerationDto::from_u64(generation)
        {
            return Err(unavailable_error());
        }
        state.latest = Some(Arc::clone(&result));
        Ok(result)
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AppMapCommandErrorV1 {
    code: &'static str,
    message: &'static str,
    retryable: bool,
}

impl AppMapCommandErrorV1 {
    const fn new(code: &'static str, message: &'static str, retryable: bool) -> Self {
        Self {
            code,
            message,
            retryable,
        }
    }
}

const fn unavailable_error() -> AppMapCommandErrorV1 {
    AppMapCommandErrorV1::new(
        "app-map-unavailable",
        "Application observation is unavailable or exceeded its bounded limits.",
        true,
    )
}

const fn scan_error() -> AppMapCommandErrorV1 {
    AppMapCommandErrorV1::new(
        "app-map-scan-unavailable",
        "Select a range and complete a new scan before viewing application associations.",
        false,
    )
}

fn valid_task_id(value: &str) -> bool {
    value.len() <= 64
        && value
            .strip_prefix("scan-")
            .is_some_and(|number| !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()))
}

/// Collect fixed Windows sources off the command thread, then bind to the exact completed scan.
#[tauri::command]
pub(crate) async fn get_experimental_app_map_summary_v1(
    registry: State<'_, AppMapRegistry>,
    scans: State<'_, ScanRegistry>,
    scan_task_id: String,
) -> Result<AppMapSummaryV1, AppMapCommandErrorV1> {
    if !valid_task_id(&scan_task_id) || !scans.app_map_task_is_current(&scan_task_id) {
        return Err(scan_error());
    }
    match registry.prepare(&scan_task_id)? {
        Preparation::Cached(result) => scans
            .with_current_app_map_task(&scan_task_id, || {
                let state = registry.inner.lock().map_err(|_| unavailable_error())?;
                if state
                    .latest
                    .as_ref()
                    .is_none_or(|latest| !Arc::ptr_eq(latest, &result))
                {
                    return Err(unavailable_error());
                }
                Ok(result.summary.clone())
            })
            .ok_or_else(scan_error)?,
        Preparation::Collect(generation, cancelled) => {
            let Some((nodes, root_anchor)) = scans.app_map_nodes_and_root(&scan_task_id) else {
                let _ = registry.finish(generation, None);
                return Err(if scans.app_map_task_is_current(&scan_task_id) {
                    unavailable_error()
                } else {
                    scan_error()
                });
            };
            let worker_task_id = scan_task_id.clone();
            let slot = CollectionSlotGuard {
                registry: registry.inner().clone(),
                generation,
            };
            let worker_result = tauri::async_runtime::spawn_blocking(move || {
                let outcome = collect_scan_catalog(
                    &worker_task_id,
                    CatalogGeneration(generation),
                    &nodes,
                    &root_anchor,
                    &cancelled,
                );
                (outcome, slot)
            })
            .await
            .map_err(|_| unavailable_error())?;
            let (outcome, _slot) = worker_result;
            scans
                .with_current_app_map_task(&scan_task_id, || {
                    registry
                        .finish(generation, outcome)
                        .map(|result| result.summary.clone())
                })
                .ok_or_else(scan_error)?
        }
    }
}

/// Details never trigger collection, accept a path, or access cleanup state.
#[tauri::command]
pub(crate) fn get_experimental_app_map_subject_details_v1(
    registry: State<'_, AppMapRegistry>,
    scans: State<'_, ScanRegistry>,
    scan_task_id: String,
    subject_id: String,
    generation: CatalogGenerationDto,
    offset: Option<u32>,
    limit: Option<u32>,
) -> Result<AppMapSubjectDetailsV1, AppMapCommandErrorV1> {
    if !valid_task_id(&scan_task_id) || !scans.app_map_task_is_current(&scan_task_id) {
        return Err(scan_error());
    }
    let requested = generation
        .to_u64()
        .filter(|value| value.to_string() == generation.generation)
        .ok_or_else(|| {
            AppMapCommandErrorV1::new(
                "app-map-invalid-generation",
                "Catalog generation is invalid.",
                false,
            )
        })?;
    scans
        .with_current_app_map_task(&scan_task_id, || {
            let state = registry.inner.lock().map_err(|_| unavailable_error())?;
            let result = state.latest.as_ref().ok_or_else(unavailable_error)?;
            if result.summary.scan_task_id != scan_task_id
                || result.summary.catalog_generation.to_u64() != Some(requested)
            {
                return Err(AppMapCommandErrorV1::new(
                    "app-map-generation-mismatch",
                    "The scan or catalog has changed; reload the App Map.",
                    false,
                ));
            }
            let mut detail = result.details.get(&subject_id).cloned().ok_or_else(|| {
                AppMapCommandErrorV1::new(
                    "app-map-subject-not-found",
                    "The subject is absent from this scan and catalog.",
                    false,
                )
            })?;
            drop(state);
            let offset = offset.unwrap_or(0);
            let limit = limit.unwrap_or(50).clamp(1, 200);
            detail.assignments = detail
                .assignments
                .into_iter()
                .skip(offset as usize)
                .take(limit as usize)
                .collect();
            detail.offset = offset;
            detail.limit = limit;
            detail.has_more = offset.saturating_add(limit) < detail.total_count;
            Ok(detail)
        })
        .ok_or_else(scan_error)?
}

/// Cancel only the exact read task; no filesystem, process, registry, or database mutation.
#[tauri::command]
pub(crate) fn cancel_experimental_app_map_v1(
    registry: State<'_, AppMapRegistry>,
    scan_task_id: String,
) -> bool {
    registry.cancel(Some(&scan_task_id))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finish_rejects_catalog_from_another_generation_even_for_same_scan() {
        use windows_integration::application_catalog::registry::{
            collect_registry_catalog, FixtureRegistryReader,
        };
        let registry = AppMapRegistry::default();
        let Preparation::Collect(generation, _) = registry.prepare("scan-00000001").unwrap() else {
            panic!("expected collector")
        };
        let catalog = collect_registry_catalog(
            &FixtureRegistryReader::empty(),
            CatalogGeneration(generation + 1),
            &AtomicBool::new(false),
        );
        let result = crate::application_catalog_runtime::map_registry_scan(
            &catalog,
            "scan-00000001",
            &[],
            &AtomicBool::new(false),
            |_| true,
            |_, _| true,
        )
        .unwrap();
        assert!(registry.finish(generation, Some(result)).is_err());
        assert!(registry.inner.lock().unwrap().latest.is_none());

        let Preparation::Collect(next, _) = registry.prepare("scan-00000001").unwrap() else {
            panic!("expected collector")
        };
        let catalog = collect_registry_catalog(
            &FixtureRegistryReader::empty(),
            CatalogGeneration(next),
            &AtomicBool::new(false),
        );
        let result = crate::application_catalog_runtime::map_registry_scan(
            &catalog,
            "scan-00000001",
            &[],
            &AtomicBool::new(false),
            |_| true,
            |_, _| true,
        )
        .unwrap();
        let mut noncanonical = result;
        noncanonical.summary.catalog_generation.generation = format!("0{next}");
        assert!(registry.finish(next, Some(noncanonical)).is_err());
        let Preparation::Collect(current, _) = registry.prepare("scan-00000001").unwrap() else {
            panic!("expected collector")
        };
        let catalog = collect_registry_catalog(
            &FixtureRegistryReader::empty(),
            CatalogGeneration(current),
            &AtomicBool::new(false),
        );
        let result = crate::application_catalog_runtime::map_registry_scan(
            &catalog,
            "scan-00000001",
            &[],
            &AtomicBool::new(false),
            |_| true,
            |_, _| true,
        )
        .unwrap();
        assert!(registry.finish(current, Some(result)).is_ok());
    }

    #[test]
    fn cancelled_blocked_registry_reader_cannot_release_slot_or_publish_old_result() {
        use std::sync::mpsc;
        use std::time::Duration;
        use windows_integration::application_catalog::registry::{
            collect_registry_catalog, FixtureRegistryReader, RawRegistryRecord,
            RegistryBitnessView, RegistryHive, RegistrySourceCompleteness, RegistryUninstallReader,
            RegistryViewObservation,
        };

        struct BlockingReader {
            entered: mpsc::SyncSender<()>,
            resume: Mutex<mpsc::Receiver<()>>,
        }
        impl RegistryUninstallReader for BlockingReader {
            fn read_view(
                &self,
                hive: RegistryHive,
                view: RegistryBitnessView,
                _: &AtomicBool,
            ) -> RegistryViewObservation {
                if hive == RegistryHive::LocalMachine && view == RegistryBitnessView::View32 {
                    self.entered.send(()).unwrap();
                    self.resume
                        .lock()
                        .unwrap()
                        .recv_timeout(Duration::from_secs(5))
                        .unwrap();
                }
                RegistryViewObservation {
                    hive,
                    view,
                    records: vec![RawRegistryRecord {
                        key_name: "fixture".into(),
                        display_name: Some("Fixture".into()),
                        ..Default::default()
                    }],
                    issues: vec![],
                    completeness: RegistrySourceCompleteness::Complete,
                }
            }
        }

        let registry = AppMapRegistry::default();
        let Preparation::Collect(generation, cancelled) =
            registry.prepare("scan-00000001").unwrap()
        else {
            panic!("expected collector")
        };
        let (entered_tx, entered_rx) = mpsc::sync_channel(0);
        let (resume_tx, resume_rx) = mpsc::channel();
        let worker_cancelled = Arc::clone(&cancelled);
        let slot = CollectionSlotGuard {
            registry: registry.clone(),
            generation,
        };
        let worker = std::thread::spawn(move || {
            let reader = BlockingReader {
                entered: entered_tx,
                resume: Mutex::new(resume_rx),
            };
            let catalog =
                collect_registry_catalog(&reader, CatalogGeneration(generation), &worker_cancelled);
            (catalog, slot)
        });
        entered_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(registry.cancel(Some("scan-00000001")));
        assert!(cancelled.load(Ordering::Relaxed));
        assert!(registry.prepare("scan-00000002").is_err());
        resume_tx.send(()).unwrap();
        let (catalog, slot) = worker.join().unwrap();
        assert_eq!(catalog.total_records(), 0);
        assert!(catalog
            .views
            .iter()
            .all(|view| view.completeness == RegistrySourceCompleteness::Cancelled));
        let ready = collect_registry_catalog(
            &FixtureRegistryReader::empty(),
            CatalogGeneration(generation),
            &AtomicBool::new(false),
        );
        let stale = crate::application_catalog_runtime::map_registry_scan(
            &ready,
            "scan-00000001",
            &[],
            &AtomicBool::new(false),
            |_| true,
            |_, _| true,
        )
        .unwrap();
        assert!(registry.finish(generation, Some(stale)).is_err());
        assert!(registry.inner.lock().unwrap().latest.is_none());
        drop(slot);
        assert!(matches!(
            registry.prepare("scan-00000002"),
            Ok(Preparation::Collect(_, _))
        ));
    }

    #[test]
    fn invalidation_cancels_active_analysis_without_releasing_running_slot() {
        let registry = AppMapRegistry::default();
        let Preparation::Collect(generation, cancelled) =
            registry.prepare("scan-00000001").unwrap()
        else {
            panic!("expected collector")
        };
        assert!(registry.cancel(None));
        assert!(cancelled.load(Ordering::Relaxed));
        assert!(registry.prepare("scan-00000002").is_err());
        assert!(registry.finish(generation, None).is_err());
        assert!(matches!(
            registry.prepare("scan-00000002"),
            Ok(Preparation::Collect(_, _))
        ));
    }

    #[test]
    fn collection_is_bounded_to_one_worker_and_generations_never_repeat() {
        let registry = AppMapRegistry::default();
        let Preparation::Collect(first, cancelled) = registry.prepare("scan-00000001").unwrap()
        else {
            panic!("expected collector")
        };
        assert!(registry.prepare("scan-00000001").is_err());
        assert!(registry.prepare("scan-00000002").is_err());
        assert!(cancelled.load(Ordering::Relaxed));
        assert!(registry.finish(first, None).is_err());
        let Preparation::Collect(second, _) = registry.prepare("scan-00000002").unwrap() else {
            panic!("expected collector")
        };
        assert!(second > first);
    }

    #[test]
    fn dropped_receiver_and_panicking_worker_release_only_after_worker_exits() {
        use std::sync::mpsc;
        let registry = AppMapRegistry::default();
        let Preparation::Collect(first, _) = registry.prepare("scan-00000001").unwrap() else {
            panic!("expected collector")
        };
        let guard = CollectionSlotGuard {
            registry: registry.clone(),
            generation: first,
        };
        let (resume_tx, resume_rx) = mpsc::channel::<()>();
        let (result_tx, result_rx) = mpsc::channel();
        let worker = std::thread::spawn(move || {
            resume_rx.recv().unwrap();
            let _ = result_tx.send(guard);
        });
        drop(result_rx);
        assert!(registry.prepare("scan-00000001").is_err());
        resume_tx.send(()).unwrap();
        worker.join().unwrap();
        let Preparation::Collect(second, _) = registry.prepare("scan-00000001").unwrap() else {
            panic!("slot must be released after worker exits")
        };
        drop(CollectionSlotGuard {
            registry: registry.clone(),
            generation: first,
        });
        assert!(
            registry.prepare("scan-00000001").is_err(),
            "old guard cannot clear new worker"
        );
        let guard = CollectionSlotGuard {
            registry: registry.clone(),
            generation: second,
        };
        let worker = std::thread::spawn(move || {
            let _guard = guard;
            panic!("fixture panic")
        });
        assert!(worker.join().is_err());
        assert!(matches!(
            registry.prepare("scan-00000001"),
            Ok(Preparation::Collect(_, _))
        ));
    }

    #[test]
    fn dropped_tauri_join_handle_discards_returned_guard() {
        let registry = AppMapRegistry::default();
        let Preparation::Collect(generation, _) = registry.prepare("scan-00000001").unwrap() else {
            panic!("expected collector")
        };
        let guard = CollectionSlotGuard {
            registry: registry.clone(),
            generation,
        };
        let (resume_tx, resume_rx) = std::sync::mpsc::channel::<()>();
        let handle = tauri::async_runtime::spawn_blocking(move || {
            resume_rx.recv().unwrap();
            guard
        });
        drop(handle);
        assert!(registry.prepare("scan-00000001").is_err());
        resume_tx.send(()).unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        loop {
            if registry.inner.lock().unwrap().active.is_none() {
                break;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "detached worker retained its slot"
            );
            std::thread::yield_now();
        }
    }

    #[test]
    fn renderer_paths_are_not_scan_identifiers() {
        assert!(valid_task_id("scan-00000001"));
        for input in ["", "scan-", "C:\\private", "scan-../x", "scan-1/2"] {
            assert!(!valid_task_id(input));
        }
    }

    #[test]
    fn error_payload_never_contains_native_details() {
        let value = serde_json::to_value(unavailable_error()).unwrap();
        assert_eq!(value.as_object().unwrap().len(), 3);
        assert_eq!(value["code"], "app-map-unavailable");
    }
}
