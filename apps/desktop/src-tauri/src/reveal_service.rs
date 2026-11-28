//! Read-only Explorer location requests bound to a completed scan, with no path IPC.

use serde::{Deserialize, Serialize};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use tauri::State;

use crate::scan_service::ScanRegistry;

#[derive(Default)]
pub(crate) struct RevealRegistry(Arc<AtomicBool>);

struct RevealPermit(Arc<AtomicBool>);

impl Drop for RevealPermit {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct RevealScanRequest {
    task_id: String,
    node_id: String,
}

impl RevealScanRequest {
    fn node_id(&self) -> Option<u64> {
        if self.task_id.is_empty()
            || self.task_id.len() > 128
            || !self
                .task_id
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b':'))
            || self.node_id.len() > 20
        {
            return None;
        }
        let id = self.node_id.parse::<u64>().ok()?;
        (id > 0 && id.to_string() == self.node_id).then_some(id)
    }
}

#[derive(Debug, Serialize)]
pub(crate) struct RevealScanError {
    code: &'static str,
    message: &'static str,
}

impl RevealScanError {
    fn unavailable() -> Self {
        Self {
            code: "scan-location-unavailable",
            message: "此项目不属于当前完整扫描，或无法核实位置。请重新扫描后再定位。",
        }
    }
}

#[tauri::command]
pub(crate) async fn open_scanned_item_location(
    registry: State<'_, ScanRegistry>,
    reveals: State<'_, RevealRegistry>,
    request: RevealScanRequest,
) -> Result<(), RevealScanError> {
    let id = request.node_id().ok_or_else(RevealScanError::unavailable)?;
    let (path, identity, final_path) = registry
        .reveal_target(&request.task_id, id)
        .ok_or_else(RevealScanError::unavailable)?;
    reveals
        .inner()
        .0
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .map_err(|_| RevealScanError {
            code: "location-busy",
            message: "上一次定位请求仍在进行。请稍后重试。",
        })?;
    let permit = RevealPermit(Arc::clone(&reveals.inner().0));
    // Authorize against the current scan at request acceptance. The worker owns only this
    // reviewed observation; a later scan cannot change it into an arbitrary renderer path.
    tauri::async_runtime::spawn_blocking(move || {
        let _permit = permit;
        windows_integration::reveal_reviewed_path(&path, identity, &final_path)
            .map_err(|_| RevealScanError::unavailable())
    })
    .await
    .map_err(|_| RevealScanError::unavailable())?
}

#[cfg(test)]
mod tests {
    use super::RevealScanRequest;

    #[test]
    fn request_accepts_only_canonical_opaque_ids_and_no_paths() {
        for id in [
            "0",
            "01",
            "-1",
            "+1",
            "1.0",
            "18446744073709551616",
            "C:\\file",
        ] {
            let request = RevealScanRequest {
                task_id: "scan-1".into(),
                node_id: id.into(),
            };
            assert!(request.node_id().is_none(), "{id}");
        }
        assert_eq!(
            RevealScanRequest {
                task_id: "scan-1".into(),
                node_id: "1".into()
            }
            .node_id(),
            Some(1)
        );
        assert!(serde_json::from_str::<RevealScanRequest>(
            r#"{"taskId":"scan-1","nodeId":"1","path":"C:\\untrusted"}"#
        )
        .is_err());
    }
}
