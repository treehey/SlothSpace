//! Read-only, generation-bound, explicitly requested file signature queries.

use super::*;
use fs_model::{FileSystemNode, NodeType, ScanState};
use windows_integration::application_catalog::registry::local_path_comparison_key;
use windows_integration::application_catalog::signature_probe::{
    EmbeddedSignatureStatus, ScannedSignatureTarget, SignatureProbeError,
    SignatureProbeObservation, SignatureProbeSession,
};

#[derive(Default)]
pub(super) struct SignatureState {
    cancelled_requests: std::collections::VecDeque<(String, u64, String)>,
    active: Option<ActiveSignature>,
    scope: Option<(String, u64)>,
    session: Option<SignatureProbeSession>,
}
struct ActiveSignature {
    task: String,
    generation: u64,
    request: String,
    cancelled: Arc<AtomicBool>,
}
impl SignatureState {
    pub(super) fn cancel_all(&mut self) {
        self.cancel_task(None);
    }
    pub(super) fn cancel_task(&mut self, task: Option<&str>) {
        if self
            .scope
            .as_ref()
            .is_some_and(|(id, _)| task.is_none_or(|t| t == id))
        {
            self.session = None;
            self.scope = None;
        }
        if let Some(active) = &self.active {
            if task.is_none_or(|t| t == active.task) {
                active.cancelled.store(true, Ordering::Relaxed);
            }
        }
    }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SignatureFileDto {
    node_id: String,
    file_name: String,
    logical_bytes: String,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SignatureFilesDto {
    scan_task_id: String,
    catalog_generation: CatalogGenerationDto,
    subject_id: String,
    files: Vec<SignatureFileDto>,
    has_more: bool,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SignatureResultDto {
    publisher_organization: Option<String>,
    scan_task_id: String,
    catalog_generation: CatalogGenerationDto,
    subject_id: String,
    node_id: String,
    request_id: String,
    status: &'static str,
}

fn scope_catalog(
    registry: &AppMapRegistry,
    task: &str,
    generation: &CatalogGenerationDto,
    subject: &str,
) -> Result<Arc<ScanBoundCatalog>, AppMapCommandErrorV1> {
    if !valid_task_id(task)
        || subject.len() > 128
        || generation
            .to_u64()
            .is_none_or(|v| v.to_string() != generation.generation)
    {
        return Err(scan_error());
    }
    let state = registry.inner.lock().map_err(|_| unavailable_error())?;
    let catalog = state
        .latest
        .as_ref()
        .filter(|c| {
            c.summary.scan_task_id == task
                && c.summary.catalog_generation == *generation
                && c.details.contains_key(subject)
        })
        .ok_or_else(unavailable_error)?;
    Ok(Arc::clone(catalog))
}

fn candidates<'a>(
    catalog: &ScanBoundCatalog,
    subject: &str,
    nodes: &'a [FileSystemNode],
) -> Vec<&'a FileSystemNode> {
    let Some(detail) = catalog.details.get(subject) else {
        return vec![];
    };
    let index: std::collections::BTreeMap<_, _> = nodes.iter().map(|n| (n.id.0, n)).collect();
    let roots: Vec<_> = detail
        .assignments
        .iter()
        .filter(|a| {
            !a.has_conflict
                && !a.is_shared
                && a.attribution_state == crate::app_map_dto::AttributionStateDto::Attributed
        })
        .filter_map(|a| a.node_id.as_ref()?.parse::<u64>().ok())
        .filter_map(|id| index.get(&id).copied())
        .filter(|n| {
            n.node_type == NodeType::Directory
                && n.scan_state == ScanState::Complete
                && n.reparse_tag.is_none()
        })
        .take(20)
        .filter_map(|n| {
            Some((
                n,
                format!("{}\\", n.path.to_str().and_then(local_path_comparison_key)?),
            ))
        })
        .collect();
    nodes
        .iter()
        .filter(|node| ScannedSignatureTarget::from_scan_node(node).is_ok())
        .filter(|node| {
            roots.iter().any(|(root, prefix)| {
                if !node
                    .path
                    .to_str()
                    .and_then(local_path_comparison_key)
                    .is_some_and(|key| key.starts_with(prefix))
                {
                    return false;
                }
                let mut parent = node.parent_id;
                for _ in 0..256 {
                    let Some(p) = parent.and_then(|id| index.get(&id.0).copied()) else {
                        return false;
                    };
                    if p.reparse_tag.is_some() || p.node_type != NodeType::Directory {
                        return false;
                    }
                    if p.id == root.id {
                        return true;
                    }
                    parent = p.parent_id;
                }
                false
            })
        })
        .take(21)
        .collect()
}

/// Enumerate metadata only. This never invokes WinVerifyTrust or accepts a path.
#[tauri::command]
pub(crate) fn list_experimental_app_signatures_v1(
    registry: State<'_, AppMapRegistry>,
    scans: State<'_, ScanRegistry>,
    scan_task_id: String,
    generation: CatalogGenerationDto,
    subject_id: String,
) -> Result<SignatureFilesDto, AppMapCommandErrorV1> {
    let catalog = scope_catalog(&registry, &scan_task_id, &generation, &subject_id)?;
    let nodes = scans.app_map_nodes(&scan_task_id).ok_or_else(scan_error)?;
    let candidates = candidates(&catalog, &subject_id, &nodes);
    let files = candidates
        .iter()
        .take(20)
        .map(|node| SignatureFileDto {
            node_id: node.id.0.to_string(),
            file_name: node
                .name
                .to_str()
                .filter(|s| {
                    !s.is_empty()
                        && s.len() <= 256
                        && !s.chars().any(|c| c.is_control() || matches!(c, '\\' | '/'))
                })
                .unwrap_or("可执行文件")
                .into(),
            logical_bytes: node.logical_size.to_string(),
        })
        .collect();
    scans
        .with_current_app_map_task(&scan_task_id, || {
            scope_catalog(&registry, &scan_task_id, &generation, &subject_id)?;
            Ok(SignatureFilesDto {
                scan_task_id: scan_task_id.clone(),
                catalog_generation: generation,
                subject_id,
                files,
                has_more: candidates.len() > 20,
            })
        })
        .ok_or_else(scan_error)?
}

fn valid_request(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

impl AppMapRegistry {
    fn finish_signature_observation(
        &self,
        request: &str,
        session: SignatureProbeSession,
        observation: Result<SignatureProbeObservation, SignatureProbeError>,
    ) -> (
        Result<EmbeddedSignatureStatus, SignatureProbeError>,
        Option<String>,
    ) {
        let outcome = observation
            .as_ref()
            .map(|value| value.status)
            .map_err(|error| *error);
        let outcome = self.finish_signature(request, session, outcome);
        let publisher = if outcome == Ok(EmbeddedSignatureStatus::AcceptedLocalPolicy) {
            observation
                .ok()
                .and_then(|value| value.publisher_organization)
                .map(|value| value.as_str().to_owned())
        } else {
            None
        };
        (outcome, publisher)
    }
    fn prepare_signature(
        &self,
        task: &str,
        generation: u64,
        request: &str,
    ) -> Result<(SignatureProbeSession, Arc<AtomicBool>), AppMapCommandErrorV1> {
        let mut state = self.inner.lock().map_err(|_| unavailable_error())?;
        // A query can become stale after its earlier scan/catalog lookup. Reject it
        // before pruning cancellation records or changing any current-generation state.
        if state.latest.as_ref().is_none_or(|c| {
            c.summary.scan_task_id != task
                || c.summary.catalog_generation.to_u64() != Some(generation)
        }) {
            return Err(scan_error());
        }
        state
            .signatures
            .cancelled_requests
            .retain(|(id, gen, _)| id == task && *gen == generation);
        if state
            .signatures
            .cancelled_requests
            .iter()
            .any(|(id, gen, req)| id == task && *gen == generation && req == request)
        {
            return Err(AppMapCommandErrorV1::new(
                "app-signature-cancelled",
                "The signature request was cancelled before starting.",
                false,
            ));
        }
        if state.signatures.active.is_some() {
            return Err(AppMapCommandErrorV1::new(
                "app-signature-busy",
                "A signature query is still running or stopping.",
                true,
            ));
        }
        let scope = (task.to_owned(), generation);
        if state.signatures.scope.as_ref() != Some(&scope) {
            state.signatures.session = None;
        }
        state.signatures.scope = Some(scope);
        let session = state.signatures.session.take().unwrap_or_default();
        let cancelled = Arc::new(AtomicBool::new(false));
        state.signatures.active = Some(ActiveSignature {
            task: task.into(),
            generation,
            request: request.into(),
            cancelled: Arc::clone(&cancelled),
        });
        Ok((session, cancelled))
    }

    fn finish_signature(
        &self,
        request: &str,
        session: SignatureProbeSession,
        outcome: Result<EmbeddedSignatureStatus, SignatureProbeError>,
    ) -> Result<EmbeddedSignatureStatus, SignatureProbeError> {
        let mut state = self
            .inner
            .lock()
            .map_err(|_| SignatureProbeError::Unavailable)?;
        if state
            .signatures
            .active
            .as_ref()
            .is_none_or(|active| active.request != request)
        {
            return Err(SignatureProbeError::Cancelled);
        }
        let active = state
            .signatures
            .active
            .take()
            .ok_or(SignatureProbeError::Cancelled)?;
        if active.cancelled.load(Ordering::Relaxed)
            || state.latest.as_ref().is_none_or(|c| {
                c.summary.scan_task_id != active.task
                    || c.summary.catalog_generation.to_u64() != Some(active.generation)
            })
        {
            state.signatures.session = None;
            return Err(SignatureProbeError::Cancelled);
        }
        state.signatures.session = Some(session);
        outcome
    }
}

fn status(outcome: Result<EmbeddedSignatureStatus, SignatureProbeError>) -> &'static str {
    match outcome {
        Ok(EmbeddedSignatureStatus::AcceptedLocalPolicy) => "acceptedLocalPolicy",
        Ok(EmbeddedSignatureStatus::NoEmbeddedSignature) => "noEmbeddedSignature",
        Ok(EmbeddedSignatureStatus::DigestMismatch) => "digestMismatch",
        Ok(EmbeddedSignatureStatus::Expired) => "expired",
        Ok(EmbeddedSignatureStatus::UntrustedChain) => "untrustedChain",
        Ok(EmbeddedSignatureStatus::Rejected) => "rejected",
        Ok(EmbeddedSignatureStatus::Indeterminate) => "indeterminate",
        Err(SignatureProbeError::Cancelled) => "cancelled",
        Err(SignatureProbeError::Budget) => "budget",
        Err(SignatureProbeError::Changed) => "changed",
        Err(SignatureProbeError::Unavailable) => "unavailable",
        Err(SignatureProbeError::Ineligible) => "ineligible",
    }
}

#[tauri::command]
pub(crate) async fn get_experimental_app_signature_v1(
    registry: State<'_, AppMapRegistry>,
    scans: State<'_, ScanRegistry>,
    scan_task_id: String,
    generation: CatalogGenerationDto,
    subject_id: String,
    node_id: String,
    request_id: String,
) -> Result<SignatureResultDto, AppMapCommandErrorV1> {
    if !valid_request(&request_id)
        || node_id
            .parse::<u64>()
            .ok()
            .is_none_or(|v| v.to_string() != node_id)
    {
        return Err(scan_error());
    }
    let catalog = scope_catalog(&registry, &scan_task_id, &generation, &subject_id)?;
    let (nodes, root_anchor) = scans
        .app_map_nodes_and_root(&scan_task_id)
        .ok_or_else(scan_error)?;
    let eligible = candidates(&catalog, &subject_id, &nodes);
    let node = eligible
        .into_iter()
        .take(20)
        .find(|node| node.id.0.to_string() == node_id)
        .ok_or_else(scan_error)?;
    let target = ScannedSignatureTarget::from_scan_node_with_root_anchor(node, &root_anchor)
        .map_err(|_| scan_error())?;
    let (mut session, cancelled) = registry.prepare_signature(
        &scan_task_id,
        generation.to_u64().ok_or_else(scan_error)?,
        &request_id,
    )?;
    let worker_registry = registry.inner().clone();
    let worker_request = request_id.clone();
    let (outcome, publisher_organization) = tauri::async_runtime::spawn_blocking(move || {
        let observation = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            session.probe_details(&target, &cancelled)
        }))
        .unwrap_or(Err(SignatureProbeError::Unavailable));
        // Worker itself releases the slot, even if its awaiting IPC future was dropped.
        worker_registry.finish_signature_observation(&worker_request, session, observation)
    })
    .await
    .map_err(|_| unavailable_error())?;
    scans
        .with_current_app_map_task(&scan_task_id, || {
            scope_catalog(&registry, &scan_task_id, &generation, &subject_id)?;
            Ok(SignatureResultDto {
                publisher_organization,
                scan_task_id: scan_task_id.clone(),
                catalog_generation: generation,
                subject_id,
                node_id,
                request_id,
                status: status(outcome),
            })
        })
        .ok_or_else(scan_error)?
}

#[tauri::command]
pub(crate) fn cancel_experimental_app_signature_v1(
    registry: State<'_, AppMapRegistry>,
    scan_task_id: String,
    generation: CatalogGenerationDto,
    request_id: String,
) -> bool {
    if !valid_task_id(&scan_task_id) || !valid_request(&request_id) {
        return false;
    }
    let Some(requested_generation) = generation
        .to_u64()
        .filter(|g| g.to_string() == generation.generation)
    else {
        return false;
    };
    let Ok(mut state) = registry.inner.lock() else {
        return false;
    };
    if state.latest.as_ref().is_none_or(|c| {
        c.summary.scan_task_id != scan_task_id
            || c.summary.catalog_generation.to_u64() != Some(requested_generation)
    }) {
        return false;
    }
    state.signatures.cancelled_requests.push_back((
        scan_task_id.clone(),
        requested_generation,
        request_id.clone(),
    ));
    while state.signatures.cancelled_requests.len() > 64 {
        state.signatures.cancelled_requests.pop_front();
    }
    if let Some(active) = &state.signatures.active {
        if active.task == scan_task_id
            && Some(active.generation) == generation.to_u64()
            && active.request == request_id
        {
            active.cancelled.store(true, Ordering::Relaxed);
            return true;
        }
    }
    true
}

#[cfg(test)]
mod tests;
