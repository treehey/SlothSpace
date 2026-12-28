//! Tauri host for local scanning, reviewed Cleanup Basket plans, and deterministic fixtures.
//!
//! The default `0.2.0-preview` distribution enables the reviewed `cleanup-basket` feature
//! (preview, explicit confirmation, Windows Recycle Bin, and Draft-only external proposal import).
//! Building with `--no-default-features` yields the strictly read-only analysis host.
//! Experimental application/semantic observations remain separately opt-in and excluded from defaults.

use serde::{Deserialize, Serialize};
use tauri::Manager;

#[cfg(any(test, feature = "experimental-app-map"))]
mod app_map_dto;
#[cfg(feature = "experimental-app-map")]
mod application_catalog_runtime;
#[cfg(feature = "experimental-app-map")]
mod application_catalog_service;
#[cfg(feature = "cleanup-basket")]
mod cleanup_service;
mod reveal_service;
mod scan_protocol;
mod scan_service;
mod scan_tree;
#[cfg(feature = "experimental-semantic-debug")]
mod semantic_debug;
mod semantic_dto;
mod semantic_sidecar;
#[cfg(feature = "experimental-storage-explanation")]
mod storage_explanation;

#[cfg(feature = "experimental-app-map")]
use application_catalog_service::signatures::{
    cancel_experimental_app_signature_v1, get_experimental_app_signature_v1,
    list_experimental_app_signatures_v1,
};
#[cfg(feature = "experimental-app-map")]
use application_catalog_service::{
    cancel_experimental_app_map_v1, get_experimental_app_map_subject_details_v1,
    get_experimental_app_map_summary_v1, AppMapRegistry,
};
#[cfg(feature = "cleanup-basket")]
use cleanup_service::{
    cancel_cleanup_execution, confirm_cleanup_plan, create_cleanup_draft,
    dismiss_cleanup_draft_proposal, execute_cleanup_plan, import_cleanup_draft_proposal,
    list_cleanup_draft_inbox, open_cleanup_item_location, preview_cleanup_plan,
    revise_cleanup_draft, CleanupRegistry,
};
use reveal_service::{open_scanned_item_location, RevealRegistry};
use scan_service::{
    cancel_scan, get_scan_scope, get_scan_status, list_scan_roots, pick_and_start_scan,
    rescan_current_root, search_scan_nodes, start_volume_scan, ScanRegistry,
};
#[cfg(feature = "experimental-semantic-debug")]
use semantic_debug::debug_get_experimental_semantic_v1;
#[cfg(feature = "experimental-storage-explanation")]
use storage_explanation::{
    get_experimental_storage_explanation_subject_details_v1,
    get_experimental_storage_explanation_summary_v1,
};

/// Static product metadata shown by the frontend shell.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    product_name: &'static str,
    version: &'static str,
    data_source: &'static str,
    safety_mode: &'static str,
    cleanup_available: bool,
    experimental_storage_explanation_available: bool,
    experimental_app_map_available: bool,
}

/// Supported deterministic datasets for the scan simulation.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SimulationScenario {
    /// Compact interaction fixture.
    Small,
    /// Default development fixture.
    Medium,
    /// Large logical hierarchy used for aggregation checks.
    Large,
    /// Deep and wide stress fixture with synthetic edge cases.
    Pathological,
    /// Earlier member of the deterministic snapshot pair.
    SnapshotBefore,
    /// Later member of the deterministic snapshot pair.
    SnapshotAfter,
}

/// Request accepted by the in-memory scan simulation.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SimulationRequest {
    scenario: SimulationScenario,
}

/// Progress summary returned to the frontend prototype.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SimulationResponse {
    scenario: &'static str,
    progress_percent: u8,
    scanned_nodes: u64,
    used_real_filesystem: bool,
}

#[tauri::command]
fn get_app_info() -> AppInfo {
    AppInfo {
        product_name: "SlothSpace",
        version: env!("CARGO_PKG_VERSION"),
        data_source: "synthetic-and-real-read-only",
        safety_mode: if cfg!(feature = "cleanup-basket") {
            "preview-confirm-recycle-bin"
        } else {
            "read-only-analysis"
        },
        cleanup_available: cfg!(feature = "cleanup-basket"),
        experimental_storage_explanation_available: cfg!(
            feature = "experimental-storage-explanation"
        ),
        experimental_app_map_available: cfg!(feature = "experimental-app-map"),
    }
}

#[tauri::command]
fn simulate_scan(request: SimulationRequest) -> SimulationResponse {
    let (scenario, scanned_nodes) = match request.scenario {
        SimulationScenario::Small => ("small", 128),
        SimulationScenario::Medium => ("medium", 4_096),
        SimulationScenario::Large => ("large", 65_536),
        SimulationScenario::Pathological => ("pathological", 100_000),
        SimulationScenario::SnapshotBefore => ("snapshot-before", 8_192),
        SimulationScenario::SnapshotAfter => ("snapshot-after", 8_448),
    };

    SimulationResponse {
        scenario,
        progress_percent: 100,
        scanned_nodes,
        used_real_filesystem: false,
    }
}

/// Starts the read-only desktop host; reviewed cleanup commands require an explicit feature.
pub fn run() {
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(ScanRegistry::default())
        .manage(RevealRegistry::default())
        .setup(|app| {
            #[cfg(feature = "cleanup-basket")]
            {
                let data_dir = app.path().app_local_data_dir()?;
                let database = data_dir.join("slothspace.sqlite3");
                let draft_inbox = data_dir.join("draft-inbox");
                app.manage(CleanupRegistry::open_persistent(&database, &draft_inbox)?);
            }
            #[cfg(feature = "experimental-app-map")]
            app.manage(AppMapRegistry::default());
            let _ = app;
            Ok(())
        });

    let builder = builder.invoke_handler(tauri::generate_handler![
        get_app_info,
        simulate_scan,
        list_scan_roots,
        pick_and_start_scan,
        start_volume_scan,
        cancel_scan,
        get_scan_status,
        get_scan_scope,
        search_scan_nodes,
        rescan_current_root,
        open_scanned_item_location,
        #[cfg(feature = "cleanup-basket")]
        create_cleanup_draft,
        #[cfg(feature = "cleanup-basket")]
        revise_cleanup_draft,
        #[cfg(feature = "cleanup-basket")]
        preview_cleanup_plan,
        #[cfg(feature = "cleanup-basket")]
        confirm_cleanup_plan,
        #[cfg(feature = "cleanup-basket")]
        execute_cleanup_plan,
        #[cfg(feature = "cleanup-basket")]
        cancel_cleanup_execution,
        #[cfg(feature = "cleanup-basket")]
        open_cleanup_item_location,
        #[cfg(feature = "cleanup-basket")]
        list_cleanup_draft_inbox,
        #[cfg(feature = "cleanup-basket")]
        import_cleanup_draft_proposal,
        #[cfg(feature = "cleanup-basket")]
        dismiss_cleanup_draft_proposal,
        #[cfg(feature = "experimental-semantic-debug")]
        debug_get_experimental_semantic_v1,
        #[cfg(feature = "experimental-storage-explanation")]
        get_experimental_storage_explanation_summary_v1,
        #[cfg(feature = "experimental-storage-explanation")]
        get_experimental_storage_explanation_subject_details_v1,
        #[cfg(feature = "experimental-app-map")]
        get_experimental_app_map_summary_v1,
        #[cfg(feature = "experimental-app-map")]
        get_experimental_app_map_subject_details_v1,
        #[cfg(feature = "experimental-app-map")]
        list_experimental_app_signatures_v1,
        #[cfg(feature = "experimental-app-map")]
        get_experimental_app_signature_v1,
        #[cfg(feature = "experimental-app-map")]
        cancel_experimental_app_signature_v1,
        #[cfg(feature = "experimental-app-map")]
        cancel_experimental_app_map_v1,
    ]);
    builder
        .on_window_event(|window, event| {
            if matches!(
                event,
                tauri::WindowEvent::CloseRequested { .. } | tauri::WindowEvent::Destroyed
            ) {
                window.state::<ScanRegistry>().cancel_active();
                #[cfg(feature = "cleanup-basket")]
                window.state::<CleanupRegistry>().cancel_active();
                #[cfg(feature = "experimental-app-map")]
                window.state::<AppMapRegistry>().cancel(None);
            }
        })
        .run(tauri::generate_context!())
        .expect("failed to run SlothSpace desktop host");
}

#[cfg(test)]
mod tests {
    use super::{get_app_info, simulate_scan, SimulationRequest, SimulationScenario};

    #[test]
    fn product_capability_matches_compiled_cleanup_feature() {
        let info = get_app_info();
        assert_eq!(info.cleanup_available, cfg!(feature = "cleanup-basket"));
        assert_eq!(
            info.safety_mode == "read-only-analysis",
            !cfg!(feature = "cleanup-basket")
        );
    }

    #[test]
    fn simulation_never_uses_the_real_filesystem() {
        let response = simulate_scan(SimulationRequest {
            scenario: SimulationScenario::Pathological,
        });

        assert!(!response.used_real_filesystem);
        assert_eq!(response.progress_percent, 100);
        assert_eq!(response.scanned_nodes, 100_000);
    }
}
