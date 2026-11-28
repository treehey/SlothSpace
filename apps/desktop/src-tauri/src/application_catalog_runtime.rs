//! Registry-to-completed-scan vertical slice. No mutation port or cleanup dependency.

mod msix;
mod process_snapshot;

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};

use fs_model::{FileSystemNode, NodeType, ScanState};
use windows_integration::application_catalog::app_paths_registry::{
    app_path_target_key, AppPathsRegistryView,
};
use windows_integration::application_catalog::registry::{
    local_path_comparison_key, InstallationMappingPolicy, RegistryCatalogObservation,
    RegistrySourceCompleteness, ALL_VIEWS,
};
use windows_integration::application_catalog::registry::{
    RegistryLocationBatch, RegistryLocationProbe,
};

use crate::app_map_dto::{
    AppMapDiagnosticDtoV1, AppMapPathAssignmentDtoV1, AppMapSourceStateV1, AppMapSubjectDetailsV1,
    AppMapSubjectDtoV1, AppMapSummaryV1, AttributionStateDto, CatalogGenerationDto,
    CatalogStatusDto, ContentClassDto,
};

pub(crate) struct ScanBoundCatalog {
    pub(crate) summary: AppMapSummaryV1,
    pub(crate) details: BTreeMap<String, AppMapSubjectDetailsV1>,
    // Rust-only observation retained with this generation; never serialized or an action grant.
    pub(crate) root_anchor: Option<windows_integration::filesystem::ScanRootAnchor>,
}

const UNAVAILABLE_SOURCES: [&str; 6] = [
    "appPaths",
    "shortcuts",
    "msix",
    "processes",
    "signatures",
    "winget",
];

/// Mapping is deliberately limited to an exact, identity-verified observed installation root.
/// Unregistered caches, portable apps, missing roots, and names alone stay unknown.
pub(crate) fn map_registry_scan(
    catalog: &RegistryCatalogObservation,
    task_id: &str,
    nodes: &[FileSystemNode],
    cancelled: &AtomicBool,
    accepts: impl Fn(&str) -> bool,
    verify: impl Fn(&str, &FileSystemNode) -> bool,
) -> Option<ScanBoundCatalog> {
    if cancelled.load(Ordering::Relaxed)
        || catalog
            .views
            .iter()
            .any(|view| view.completeness == RegistrySourceCompleteness::Cancelled)
    {
        return None;
    }
    let index = unique_directory_index(nodes, cancelled)?;
    let registry_incomplete = !catalog.is_fully_complete();
    let mut summary = AppMapSummaryV1 {
        schema_version: 1,
        experimental: true,
        informational_only: true,
        redacted: true,
        scan_task_id: task_id.into(),
        source_states: vec![],
        catalog_generation: CatalogGenerationDto::from_u64(catalog.generation.0),
        catalog_status: CatalogStatusDto::Partial,
        subjects: vec![],
        total_path_assignment_count: 0,
        unknown_path_count: 0,
        conflicting_path_count: 0,
        diagnostics: vec![],
        unavailable_optional_sources: UNAVAILABLE_SOURCES.iter().map(|s| (*s).into()).collect(),
    };
    let mut details = BTreeMap::new();
    let mut root_subjects: BTreeMap<u64, Vec<String>> = BTreeMap::new();
    for view in &catalog.views {
        let state = match view.completeness {
            RegistrySourceCompleteness::Complete => "ready",
            RegistrySourceCompleteness::Partial => "partial",
            RegistrySourceCompleteness::Unavailable => "unavailable",
            RegistrySourceCompleteness::Cancelled => return None,
        };
        summary.source_states.push(AppMapSourceStateV1 {
            source: view.provenance_label(),
            state: state.into(),
            issue_count: view.issues.len() as u32,
        });
        // An unavailable source cannot contribute identity, even if an adapter
        // unexpectedly returns stale or inconsistent records with that status.
        if view.completeness == RegistrySourceCompleteness::Unavailable {
            continue;
        }
        for record in &view.records {
            if cancelled.load(Ordering::Relaxed) {
                return None;
            }
            if record.is_system_component() || record.is_update_or_hotfix() {
                continue;
            }
            let Some(display_name) = record
                .display_name
                .as_deref()
                .filter(|name| !name.trim().is_empty())
            else {
                continue;
            };
            let Some(location) = record
                .install_location
                .as_deref()
                .filter(|path| accepts(path))
            else {
                continue;
            };
            let Some(key) = local_path_comparison_key(location) else {
                continue;
            };
            let Some(Some(node)) = index.get(&key) else {
                continue;
            };
            if !verify(location, node) {
                continue;
            }
            if summary.subjects.len() >= 1_000 {
                return None;
            }
            // UI tokens are generation-local; raw registry identities never cross IPC.
            let id = format!("application:observed:{}", summary.subjects.len() + 1);
            let display_name = safe_registry_display_name(display_name);
            let incomplete = registry_incomplete;
            let assessment = ownership_engine::ApplicationAssessment::verified_install_location(
                ownership_engine::ApplicationSubjectId::from_raw(id.clone()),
                !incomplete,
                false,
            );
            summary.subjects.push(AppMapSubjectDtoV1 {
                subject_id: id.clone(),
                display_name: display_name.clone(),
                sources: vec![view.provenance_label()],
                has_stale_installation: false,
                is_incomplete: incomplete,
                install_location_count: 1,
                assigned_path_count: 1,
                source_count: 1,
                logical_bytes: Some(node.logical_size.to_string()),
            });
            let label = node
                .name
                .to_str()
                .filter(|name| !name.chars().any(char::is_control))
                .unwrap_or("已扫描目录");
            details.insert(
                id.clone(),
                AppMapSubjectDetailsV1 {
                    scan_task_id: task_id.into(),
                    catalog_generation: summary.catalog_generation.clone(),
                    subject_id: id.clone(),
                    display_name,
                    assignments: vec![AppMapPathAssignmentDtoV1 {
                        node_id: Some(node.id.0.to_string()),
                        logical_bytes: Some(node.logical_size.to_string()),
                        allocated_bytes: node.allocated_size.map(|bytes| bytes.to_string()),
                        evidence_strength: if assessment.max_evidence_strength
                            == Some(ownership_engine::ApplicationEvidenceStrength::Moderate)
                        {
                            "moderate"
                        } else {
                            "weak"
                        }
                        .into(),
                        evidence_codes: vec![
                            "registryInstallLocation".into(),
                            "scanFileIdentityVerified".into(),
                        ],
                        redacted_location: label.chars().take(256).collect(),
                        // InstallLocation does not classify caches, user data, or program files.
                        content_class: ContentClassDto::Unknown,
                        attribution_state: AttributionStateDto::Attributed,
                        is_shared: false,
                        has_conflict: false,
                        is_incomplete: assessment.is_incomplete,
                    }],
                    offset: 0,
                    limit: 50,
                    total_count: 1,
                    has_more: false,
                },
            );
            root_subjects.entry(node.id.0).or_default().push(id);
        }
    }
    for source in UNAVAILABLE_SOURCES {
        summary.source_states.push(AppMapSourceStateV1 {
            source: source.into(),
            state: "unavailable".into(),
            issue_count: 0,
        });
    }
    if catalog
        .views
        .iter()
        .all(|view| view.completeness == RegistrySourceCompleteness::Unavailable)
    {
        summary.catalog_status = CatalogStatusDto::Unavailable;
    }
    for subjects in root_subjects.values().filter(|subjects| subjects.len() > 1) {
        summary.conflicting_path_count += 1;
        for id in subjects {
            let assessment = ownership_engine::ApplicationAssessment::verified_install_location(
                ownership_engine::ApplicationSubjectId::from_raw(id.clone()),
                true,
                true,
            );
            let detail = details.get_mut(id)?;
            let assignment = detail.assignments.first_mut()?;
            assignment.attribution_state = AttributionStateDto::Conflicting;
            assignment.has_conflict = assessment.has_conflict;
            assignment.evidence_strength = "weak".into();
            assignment
                .evidence_codes
                .push("multipleInstallationRecords".into());
        }
        summary.diagnostics.push(AppMapDiagnosticDtoV1 {
            kind: "overlappingInstallationRecords".into(),
            subject_id: None,
            source_name: Some("registry".into()),
        });
    }
    let root_ids = root_subjects.keys().copied().collect();
    summary.unknown_path_count = count_unknown_nodes(nodes, &root_ids, cancelled)?;
    summary.total_path_assignment_count = root_subjects.len() as u32;
    summary.diagnostics.truncate(200);
    summary.subjects.sort_by(|a, b| {
        b.logical_bytes
            .as_ref()
            .and_then(|v| v.parse::<u64>().ok())
            .cmp(&a.logical_bytes.as_ref().and_then(|v| v.parse::<u64>().ok()))
            .then(a.subject_id.cmp(&b.subject_id))
    });
    (!cancelled.load(Ordering::Relaxed)).then_some(ScanBoundCatalog {
        summary,
        details,
        root_anchor: None,
    })
}

// A folded lookup key is only a search hint. Distinct scanned nodes with the same key are
// ambiguous (notably in case-sensitive directories), so neither may be selected as a root.
fn unique_directory_index<'a>(
    nodes: &'a [FileSystemNode],
    cancelled: &AtomicBool,
) -> Option<BTreeMap<String, Option<&'a FileSystemNode>>> {
    unique_node_index(nodes, NodeType::Directory, cancelled)
}

fn unique_node_index<'a>(
    nodes: &'a [FileSystemNode],
    kind: NodeType,
    cancelled: &AtomicBool,
) -> Option<BTreeMap<String, Option<&'a FileSystemNode>>> {
    if nodes.len() > 100_000 {
        return None;
    }
    let mut index = BTreeMap::new();
    for node in nodes.iter().filter(|node| node.node_type == kind) {
        if cancelled.load(Ordering::Relaxed) {
            return None;
        }
        let eligible = node.scan_state == ScanState::Complete
            && node.reparse_tag.is_none()
            && node.file_id.is_some();
        if let Some(key) = node.path.to_str().and_then(local_path_comparison_key) {
            index
                .entry(key)
                .and_modify(|entry| *entry = None)
                .or_insert(eligible.then_some(node));
        }
    }
    // Other node types can collide in a case-sensitive tree. They need not retain index entries,
    // but must invalidate an otherwise unique candidate key.
    for node in nodes.iter().filter(|node| node.node_type != kind) {
        if cancelled.load(Ordering::Relaxed) {
            return None;
        }
        if let Some(key) = node.path.to_str().and_then(local_path_comparison_key) {
            if let Some(entry) = index.get_mut(&key) {
                *entry = None;
            }
        }
    }
    Some(index)
}

// Follow the actual scan tree rather than case-folded path prefixes. This only counts association
// coverage; it does not classify contents, establish ownership, or authorize an operation.
fn count_unknown_nodes(
    nodes: &[FileSystemNode],
    roots: &BTreeSet<u64>,
    cancelled: &AtomicBool,
) -> Option<u32> {
    if nodes.len() > 100_000 {
        return None;
    }
    let mut by_id = HashMap::with_capacity(nodes.len());
    for node in nodes {
        if cancelled.load(Ordering::Relaxed) || by_id.insert(node.id.0, node).is_some() {
            return None;
        }
    }
    let mut memo: HashMap<u64, bool> = HashMap::with_capacity(nodes.len());
    let mut unknown = 0_u32;
    for node in nodes {
        if cancelled.load(Ordering::Relaxed) {
            return None;
        }
        let mut current = node;
        let mut visited = HashSet::new();
        let mut path = Vec::new();
        let associated = loop {
            if cancelled.load(Ordering::Relaxed) {
                return None;
            }
            if let Some(result) = memo.get(&current.id.0) {
                break *result;
            }
            if !visited.insert(current.id.0) {
                break false;
            }
            path.push(current.id.0);
            if current.reparse_tag.is_some()
                || current.node_type == NodeType::ReparsePoint
                || current.scan_state != ScanState::Complete
            {
                break false;
            }
            if roots.contains(&current.id.0) {
                break true;
            }
            let Some(parent) = current.parent_id.and_then(|id| by_id.get(&id.0)) else {
                break false;
            };
            let mut name_components = std::path::Path::new(&current.name).components();
            if parent.node_type != NodeType::Directory
                || !matches!(
                    name_components.next(),
                    Some(std::path::Component::Normal(_))
                )
                || name_components.next().is_some()
                || parent.path.join(&current.name) != current.path
            {
                break false;
            }
            current = parent;
        };
        for id in path {
            memo.insert(id, associated);
        }
        if !associated {
            unknown = unknown.checked_add(1)?;
        }
    }
    Some(unknown)
}

pub(crate) fn collect_scan_catalog(
    task_id: &str,
    generation: ownership_engine::CatalogGeneration,
    nodes: &[FileSystemNode],
    root_anchor: &windows_integration::filesystem::ScanRootAnchor,
    cancelled: &AtomicBool,
) -> Option<ScanBoundCatalog> {
    if cancelled.load(Ordering::Relaxed) {
        return None;
    }
    let mut scan_roots = nodes.iter().filter(|node| node.parent_id.is_none());
    let root = scan_roots.next()?;
    if !root_anchor.matches_root(root) || scan_roots.next().is_some() {
        return None;
    }
    use windows_integration::application_catalog::registry::{
        collect_registry_catalog, WindowsRegistryUninstallReader,
    };
    let policy = InstallationMappingPolicy::discover().ok()?;
    use windows_integration::application_catalog::app_paths_registry::{
        collect_app_paths, WindowsAppPathsReader,
    };
    let catalog = collect_registry_catalog(&WindowsRegistryUninstallReader, generation, cancelled);
    let locations =
        observe_scoped_registry_locations(&catalog, nodes, root_anchor, cancelled, |path| {
            policy.accepts(path)
        })?;
    let missing = missing_registry_records(&catalog, &locations, cancelled)?;
    let missing_keys: HashSet<_> = missing
        .iter()
        .filter_map(|&(view, record)| {
            catalog
                .views
                .get(view)?
                .records
                .get(record)?
                .install_location
                .as_deref()
                .and_then(local_path_comparison_key)
        })
        .collect();
    let mut result = map_registry_scan(
        &catalog,
        task_id,
        nodes,
        cancelled,
        |path| {
            policy.accepts(path)
                && local_path_comparison_key(path).is_some_and(|key| !missing_keys.contains(&key))
        },
        |path, node| verify_scanned_identity(path, node, root_anchor),
    )?;
    append_missing_registry_records(&mut result, &catalog, &missing, cancelled)?;
    result.root_anchor = Some(root_anchor.clone());
    let packages =
        windows_integration::application_catalog::msix::collect_current_user_packages(cancelled);
    msix::map_packages(
        &mut result,
        &packages,
        nodes,
        cancelled,
        |path| policy.accepts(path),
        |path, node| verify_scanned_identity(path, node, root_anchor),
    )?;
    let app_paths = collect_app_paths(&WindowsAppPathsReader, cancelled);
    corroborate_app_paths(&mut result, &app_paths, nodes, cancelled, |node| {
        node.path
            .to_str()
            .is_some_and(|path| verify_scanned_identity(path, node, root_anchor))
    })?;
    let shortcuts =
        windows_integration::application_catalog::shortcuts::collect_start_menu(cancelled);
    corroborate_shortcuts(&mut result, &shortcuts, nodes, cancelled, |node| {
        node.path
            .to_str()
            .is_some_and(|path| verify_scanned_identity(path, node, root_anchor))
    })?;
    let processes = windows_integration::application_catalog::process_snapshot::capture_current_session_processes(cancelled);
    process_snapshot::corroborate(&mut result, &processes, nodes, cancelled, |node| {
        node.path
            .to_str()
            .is_some_and(|path| verify_scanned_identity(path, node, root_anchor))
    })?;
    result.summary.source_states.push(AppMapSourceStateV1 {
        source: "embedded-signature-on-demand".into(),
        state: "ready".into(),
        issue_count: 0,
    });
    if let Some(source) = result
        .summary
        .source_states
        .iter_mut()
        .find(|s| s.source == "signatures")
    {
        source.state = "partial".into();
    }
    result
        .summary
        .unavailable_optional_sources
        .retain(|source| source != "signatures");
    Some(result)
}

fn observe_scoped_registry_locations(
    catalog: &RegistryCatalogObservation,
    nodes: &[FileSystemNode],
    root_anchor: &windows_integration::filesystem::ScanRootAnchor,
    cancelled: &AtomicBool,
    accepts: impl Fn(&str) -> bool,
) -> Option<RegistryLocationBatch> {
    use windows_integration::application_catalog::registry::observe_registry_locations;
    use windows_integration::application_catalog::scan_binding::probe_anchored_child;
    const MAX_LOCATION_PROBES: usize = 64;
    const LOCATION_BUDGET: std::time::Duration = std::time::Duration::from_secs(2);
    let started = std::time::Instant::now();
    let mut probes = 0;
    let mut roots = nodes.iter().filter(|node| node.parent_id.is_none());
    let root = roots.next()?;
    if !root_anchor.matches_root(root) || roots.next().is_some() {
        return None;
    }
    let directories = unique_directory_index(nodes, cancelled)?;
    let mut nodes_by_id = HashMap::with_capacity(nodes.len());
    for node in nodes {
        if cancelled.load(Ordering::Relaxed) || nodes_by_id.insert(node.id.0, node).is_some() {
            return None;
        }
    }
    let parent_for = |path: &str| -> Option<&FileSystemNode> {
        let parent = std::path::Path::new(path).parent()?;
        let text = parent.to_str()?;
        let key = local_path_comparison_key(text)?;
        let node = directories.get(&key)?.as_ref()?;
        (same_literal_local_path(text, &node.path)
            && root_anchor.expected_final_path(node).is_some())
        .then_some(*node)
    };
    observe_registry_locations(
        catalog,
        cancelled,
        |path| accepts(path) && parent_for(path).is_some(),
        |path| {
            if probes >= MAX_LOCATION_PROBES || started.elapsed() >= LOCATION_BUDGET {
                return RegistryLocationProbe::Indeterminate;
            }
            probes += 1;
            let Some(parent) = parent_for(path) else {
                return RegistryLocationProbe::Indeterminate;
            };
            let mut chain = Vec::new();
            let mut current = parent;
            loop {
                if cancelled.load(Ordering::Relaxed) || chain.len() >= 64 {
                    return RegistryLocationProbe::Indeterminate;
                }
                chain.push(current.clone());
                let Some(id) = current.parent_id else { break };
                let Some(next) = nodes_by_id.get(&id.0) else {
                    return RegistryLocationProbe::Indeterminate;
                };
                current = next;
            }
            chain.reverse();
            probe_anchored_child(&chain, root_anchor, std::path::Path::new(path), cancelled)
        },
    )
}

fn missing_registry_records(
    catalog: &RegistryCatalogObservation,
    observations: &RegistryLocationBatch,
    cancelled: &AtomicBool,
) -> Option<Vec<(usize, usize)>> {
    let mut missing = Vec::new();
    for index in 0..observations.len() {
        if cancelled.load(Ordering::Relaxed) {
            return None;
        }
        let (view, record, outcome) = observations.result_for(catalog, index)?;
        if outcome == Some(RegistryLocationProbe::NotFound) {
            missing.push((view, record));
        }
    }
    Some(missing)
}

fn append_missing_registry_records(
    result: &mut ScanBoundCatalog,
    catalog: &RegistryCatalogObservation,
    missing: &[(usize, usize)],
    cancelled: &AtomicBool,
) -> Option<()> {
    if result.summary.catalog_generation != CatalogGenerationDto::from_u64(catalog.generation.0) {
        return None;
    }
    for &(view_index, record_index) in missing {
        if cancelled.load(Ordering::Relaxed) {
            return None;
        }
        let view = catalog.views.get(view_index)?;
        let record = view.records.get(record_index)?;
        if view.completeness == RegistrySourceCompleteness::Unavailable
            || record.is_system_component()
            || record.is_update_or_hotfix()
        {
            continue;
        }
        let Some(name) = record
            .display_name
            .as_deref()
            .filter(|name| !name.trim().is_empty())
        else {
            continue;
        };
        if result.summary.subjects.len() >= 1_000 {
            break;
        }
        let name = safe_registry_display_name(name);
        let id = format!("application:observed:{}", result.summary.subjects.len() + 1);
        result.summary.subjects.push(AppMapSubjectDtoV1 {
            subject_id: id.clone(),
            display_name: name.clone(),
            sources: vec![view.provenance_label()],
            has_stale_installation: true,
            is_incomplete: !catalog.is_fully_complete(),
            install_location_count: 1,
            assigned_path_count: 0,
            source_count: 1,
            logical_bytes: None,
        });
        result.summary.diagnostics.push(AppMapDiagnosticDtoV1 {
            kind: "staleInstallation".into(),
            subject_id: Some(id.clone()),
            source_name: Some(view.provenance_label()),
        });
        result.details.insert(
            id.clone(),
            AppMapSubjectDetailsV1 {
                scan_task_id: result.summary.scan_task_id.clone(),
                catalog_generation: result.summary.catalog_generation.clone(),
                subject_id: id,
                display_name: name,
                assignments: vec![],
                offset: 0,
                limit: 50,
                total_count: 0,
                has_more: false,
            },
        );
    }
    result.summary.diagnostics.truncate(200);
    (!cancelled.load(Ordering::Relaxed)).then_some(())
}

fn safe_registry_display_name(name: &str) -> String {
    if name.contains(['\\', '/']) || name.chars().any(char::is_control) {
        return "已注册应用".into();
    }
    let mut units = 0;
    name.chars()
        .take_while(|character| {
            units += character.len_utf16();
            units <= 256
        })
        .collect()
}

fn verify_scanned_identity(
    path: &str,
    node: &FileSystemNode,
    root_anchor: &windows_integration::filesystem::ScanRootAnchor,
) -> bool {
    let Some(expected_final_path) = root_anchor.expected_final_path(node) else {
        return false;
    };
    windows_integration::inspect_path(std::path::Path::new(path))
        .ok()
        .is_some_and(|observed| scanned_identity_matches(node, &observed, &expected_final_path))
}

fn scanned_identity_matches(
    node: &FileSystemNode,
    observed: &windows_integration::WindowsPathMetadata,
    expected_final_path: &std::path::Path,
) -> bool {
    let Some(expected) = node.file_id.as_ref() else {
        return false;
    };
    observed.reparse_tag.is_none()
        && observed.file_identity.as_ref() == Some(expected)
        && observed
            .final_path
            .to_str()
            .is_some_and(|path| same_literal_local_path(path, expected_final_path))
}

/// App Paths can only corroborate an existing non-conflicting root. It never creates a
/// subject/root, adds bytes, classifies content, upgrades confidence, or authorizes actions.
fn corroborate_app_paths(
    result: &mut ScanBoundCatalog,
    views: &[AppPathsRegistryView],
    nodes: &[FileSystemNode],
    cancelled: &AtomicBool,
    verify: impl Fn(&FileSystemNode) -> bool,
) -> Option<()> {
    if cancelled.load(Ordering::Relaxed)
        || views
            .iter()
            .any(|view| view.completeness == RegistrySourceCompleteness::Cancelled)
    {
        return None;
    }
    let targets: Vec<_> = views
        .iter()
        .filter(|view| view.completeness != RegistrySourceCompleteness::Unavailable)
        .flat_map(|view| {
            view.records
                .iter()
                .map(|record| (view.provenance_label(), record.target_path.as_str()))
        })
        .collect();
    corroborate_executables(
        result,
        &targets,
        "appPathsScannedExecutableVerified",
        nodes,
        cancelled,
        verify,
    )?;
    result
        .summary
        .source_states
        .retain(|state| state.source != "appPaths");
    let unavailable = views.is_empty()
        || views
            .iter()
            .all(|v| v.completeness == RegistrySourceCompleteness::Unavailable);
    if !unavailable {
        result
            .summary
            .unavailable_optional_sources
            .retain(|source| source != "appPaths");
    }
    result.summary.source_states.push(AppMapSourceStateV1 {
        source: "appPaths".into(),
        state: if unavailable {
            "unavailable"
        } else if views.len() == ALL_VIEWS.len()
            && ALL_VIEWS.iter().all(|(hive, bitness)| {
                views.iter().any(|view| {
                    view.hive == *hive
                        && view.view == *bitness
                        && view.completeness == RegistrySourceCompleteness::Complete
                })
            })
        {
            "ready"
        } else {
            "partial"
        }
        .into(),
        issue_count: views.iter().map(|view| view.issues.len() as u32).sum(),
    });
    for view in views {
        result.summary.source_states.push(AppMapSourceStateV1 {
            source: view.provenance_label(),
            state: match view.completeness {
                RegistrySourceCompleteness::Complete => "ready",
                RegistrySourceCompleteness::Partial => "partial",
                RegistrySourceCompleteness::Unavailable => "unavailable",
                RegistrySourceCompleteness::Cancelled => return None,
            }
            .into(),
            issue_count: view.issues.len() as u32,
        });
    }
    (!cancelled.load(Ordering::Relaxed)).then_some(())
}

fn corroborate_shortcuts(
    result: &mut ScanBoundCatalog,
    scopes: &[windows_integration::application_catalog::shortcuts::StartMenuObservation],
    nodes: &[FileSystemNode],
    cancelled: &AtomicBool,
    verify: impl Fn(&FileSystemNode) -> bool,
) -> Option<()> {
    if cancelled.load(Ordering::Relaxed)
        || scopes
            .iter()
            .any(|scope| scope.completeness == RegistrySourceCompleteness::Cancelled)
    {
        return None;
    }
    let targets: Vec<_> = scopes
        .iter()
        .filter(|scope| scope.completeness != RegistrySourceCompleteness::Unavailable)
        .flat_map(|scope| {
            scope
                .targets
                .iter()
                .map(|target| (scope.scope.label().to_owned(), target.target_path.as_str()))
        })
        .collect();
    corroborate_executables(
        result,
        &targets,
        "shortcutCachedTargetScannedIdentityVerified",
        nodes,
        cancelled,
        verify,
    )?;
    result
        .summary
        .source_states
        .retain(|source| source.source != "shortcuts");
    let unavailable = scopes.is_empty()
        || scopes
            .iter()
            .all(|scope| scope.completeness == RegistrySourceCompleteness::Unavailable);
    if !unavailable {
        result
            .summary
            .unavailable_optional_sources
            .retain(|source| source != "shortcuts");
    }
    result.summary.source_states.push(AppMapSourceStateV1 {
        source: "shortcuts".into(),
        state: if unavailable {
            "unavailable"
        } else {
            "partial"
        }
        .into(),
        issue_count: scopes
            .iter()
            .fold(0_u32, |sum, scope| sum.saturating_add(scope.issue_count())),
    });
    for scope in scopes {
        result.summary.source_states.push(AppMapSourceStateV1 {
            source: scope.scope.label().into(),
            state: if scope.completeness == RegistrySourceCompleteness::Unavailable {
                "unavailable"
            } else {
                "partial"
            }
            .into(),
            issue_count: scope.issue_count(),
        });
    }
    (!cancelled.load(Ordering::Relaxed)).then_some(())
}

/// Common correlation rule; sources can only corroborate a unique, verified scanned root.
fn corroborate_executables(
    result: &mut ScanBoundCatalog,
    targets: &[(String, &str)],
    evidence_code: &str,
    nodes: &[FileSystemNode],
    cancelled: &AtomicBool,
    verify: impl Fn(&FileSystemNode) -> bool,
) -> Option<()> {
    let mut by_id = HashMap::with_capacity(nodes.len());
    for node in nodes {
        if cancelled.load(Ordering::Relaxed) || by_id.insert(node.id.0, node).is_some() {
            return None;
        }
    }
    let mut roots: HashMap<u64, Vec<String>> = HashMap::new();
    for (id, detail) in &result.details {
        for assignment in &detail.assignments {
            let node_id = assignment.node_id.as_ref()?.parse::<u64>().ok()?;
            let node = by_id.get(&node_id)?;
            roots.entry(node.id.0).or_default().push(id.clone());
        }
    }
    let files = unique_node_index(nodes, NodeType::File, cancelled)?;
    let mut verified = BTreeMap::new();
    for (source, target) in targets {
        if cancelled.load(Ordering::Relaxed) {
            return None;
        }
        let Some(key) = app_path_target_key(target) else {
            continue;
        };
        let Some(Some(node)) = files.get(&key) else {
            continue;
        };
        let expected_path = match &result.root_anchor {
            Some(anchor) => match anchor.expected_final_path(node) {
                Some(path) => path,
                None => continue,
            },
            None => node.path.clone(),
        };
        if !same_literal_local_path(target, &expected_path) {
            continue;
        }
        // Resolve ancestry through the completed scan, not a folded string prefix.
        let mut candidates = Vec::new();
        let mut current = *node;
        let mut seen = HashSet::new();
        let valid_chain = loop {
            if cancelled.load(Ordering::Relaxed) {
                return None;
            }
            if !seen.insert(current.id.0)
                || current.reparse_tag.is_some()
                || current.scan_state != ScanState::Complete
                || current.node_type == NodeType::ReparsePoint
            {
                break false;
            }
            let Some(parent_id) = current.parent_id else {
                break current.node_type == NodeType::Directory;
            };
            let Some(parent) = by_id.get(&parent_id.0) else {
                break false;
            };
            let mut components = std::path::Path::new(&current.name).components();
            if parent.node_type != NodeType::Directory
                || !matches!(components.next(), Some(std::path::Component::Normal(_)))
                || components.next().is_some()
                || parent.path.join(&current.name) != current.path
            {
                break false;
            }
            if let Some(ids) = roots.get(&parent.id.0) {
                candidates.extend(ids);
            }
            current = parent;
        };
        if !valid_chain || candidates.len() != 1 {
            continue;
        }
        let id = candidates[0];
        let detail = result.details.get_mut(id)?;
        if detail.assignments.iter().any(|a| a.has_conflict) {
            continue;
        }
        if !*verified.entry(key).or_insert_with(|| verify(node)) {
            continue;
        }
        let subject = result
            .summary
            .subjects
            .iter_mut()
            .find(|subject| subject.subject_id == *id)?;
        if !subject.sources.contains(source) {
            subject.sources.push(source.clone());
            subject.source_count = subject.sources.len() as u32;
        }
        for assignment in &mut detail.assignments {
            if !assignment
                .evidence_codes
                .iter()
                .any(|code| code == evidence_code)
            {
                assignment.evidence_codes.push(evidence_code.into());
            }
        }
    }
    (!cancelled.load(Ordering::Relaxed)).then_some(())
}

// Source paths are untrusted. A case-folded key is a search hint, not proof that a source
// refers to this scanned path; per-directory Windows case sensitivity makes folding unsafe.
fn same_literal_local_path(source: &str, scanned: &std::path::Path) -> bool {
    let source = source
        .strip_prefix('"')
        .and_then(|value| value.strip_suffix('"'))
        .unwrap_or(source);
    let source = source
        .strip_prefix(r"\\?\")
        .unwrap_or(source)
        .replace('/', "\\");
    let Some(scanned) = scanned.to_str() else {
        return false;
    };
    let scanned = scanned
        .strip_prefix(r"\\?\")
        .unwrap_or(scanned)
        .replace('/', "\\");
    let (source_bytes, scanned_bytes) = (source.as_bytes(), scanned.as_bytes());
    if source_bytes.len() < 3
        || scanned_bytes.len() < 3
        || !source_bytes[0].is_ascii_alphabetic()
        || !scanned_bytes[0].is_ascii_alphabetic()
        || source_bytes[1..3] != *b":\\"
        || scanned_bytes[1..3] != *b":\\"
    {
        return false;
    }
    source_bytes[0].eq_ignore_ascii_case(&scanned_bytes[0])
        && source[1..].trim_end_matches('\\') == scanned[1..].trim_end_matches('\\')
}

#[cfg(test)]
mod tests {
    use super::*;
    use fs_model::{FileIdentity, NodeId};
    use ownership_engine::CatalogGeneration;
    use windows_integration::application_catalog::registry::{
        collect_registry_catalog, FixtureRegistryReader, RawRegistryRecord, RegistryBitnessView,
        RegistryHive,
    };

    pub(super) fn node(id: u64, path: &str) -> FileSystemNode {
        FileSystemNode {
            id: NodeId(id),
            parent_id: (id > 1).then_some(NodeId(id.saturating_sub(1))),
            path: path.into(),
            name: std::path::Path::new(path)
                .file_name()
                .expect("fixture node has a name")
                .to_os_string(),
            node_type: NodeType::Directory,
            logical_size: 9_007_199_254_740_993,
            allocated_size: None,
            storage_flags: None,
            file_count: 1,
            directory_count: 0,
            modified_at: None,
            created_at: None,
            file_id: Some(FileIdentity {
                volume_serial: 1,
                file_index: id.into(),
            }),
            hard_link_count: None,
            reparse_tag: None,
            extension: None,
            category: None,
            scan_state: ScanState::Complete,
        }
    }

    pub(super) fn catalog(paths: &[&str]) -> RegistryCatalogObservation {
        let records = paths
            .iter()
            .enumerate()
            .map(|(index, path)| RawRegistryRecord {
                key_name: format!("PRIVATE-REGISTRY-KEY-{index}"),
                display_name: Some("Fixture App".into()),
                install_location: Some((*path).into()),
                estimated_size_kib: Some(u32::MAX),
                ..Default::default()
            })
            .collect();
        let reader = FixtureRegistryReader::empty().with_records(
            RegistryHive::CurrentUser,
            RegistryBitnessView::View64,
            records,
        );
        collect_registry_catalog(&reader, CatalogGeneration(7), &AtomicBool::new(false))
    }

    fn app_path_views(targets: &[&str]) -> Vec<AppPathsRegistryView> {
        use windows_integration::application_catalog::app_paths_registry::RawAppPathRecord;
        vec![AppPathsRegistryView {
            hive: RegistryHive::CurrentUser,
            view: RegistryBitnessView::View64,
            records: targets
                .iter()
                .map(|path| RawAppPathRecord {
                    executable_name: "PRIVATE-KEY-alias.exe".into(),
                    target_path: (*path).into(),
                })
                .collect(),
            issues: vec![],
            completeness: RegistrySourceCompleteness::Complete,
        }]
    }

    pub(super) fn mapped(paths: &[&str], nodes: &[FileSystemNode]) -> ScanBoundCatalog {
        map_registry_scan(
            &catalog(paths),
            "scan-00000001",
            nodes,
            &AtomicBool::new(false),
            |_| true,
            |_, _| true,
        )
        .unwrap()
    }

    pub(super) fn file(id: u64, path: &str) -> FileSystemNode {
        let mut node = node(id, path);
        node.node_type = NodeType::File;
        node
    }

    #[test]
    fn scanned_identity_rejects_case_changed_final_path_and_missing_metadata() {
        let node = node(1, r"C:\fixture\App");
        let mut observed = windows_integration::WindowsPathMetadata {
            final_path: r"\\?\c:\fixture\App".into(),
            attributes: 0,
            reparse_tag: None,
            file_identity: node.file_id,
            hard_link_count: None,
            allocated_size: None,
            is_sparse: false,
            is_compressed: false,
            limitations: vec![],
        };
        assert!(scanned_identity_matches(&node, &observed, &node.path));
        observed.final_path = r"\\?\C:\fixture\app".into();
        assert!(!scanned_identity_matches(&node, &observed, &node.path));
        let result = map_registry_scan(
            &catalog(&[r"C:\fixture\App"]),
            "scan-00000001",
            std::slice::from_ref(&node),
            &AtomicBool::new(false),
            |_| true,
            |_, node| scanned_identity_matches(node, &observed, &node.path),
        )
        .unwrap();
        assert!(result.summary.subjects.is_empty());
        assert_eq!(result.summary.unknown_path_count, 1);
        observed.final_path = r"\\?\C:\fixture\App-other".into();
        assert!(!scanned_identity_matches(&node, &observed, &node.path));
        observed.final_path = r"\\?\C:\fixture\App".into();
        observed.reparse_tag = Some(0xa0000003);
        assert!(!scanned_identity_matches(&node, &observed, &node.path));
        observed.reparse_tag = None;
        observed.file_identity = None;
        assert!(!scanned_identity_matches(&node, &observed, &node.path));
        observed.file_identity = node.file_id;
        let mut no_identity = node.clone();
        no_identity.file_id = None;
        assert!(!scanned_identity_matches(
            &no_identity,
            &observed,
            &node.path
        ));
        let mut selected_alias = node.clone();
        selected_alias.path = r"C:\fixture\app".into();
        assert!(!scanned_identity_matches(
            &selected_alias,
            &observed,
            &selected_alias.path
        ));
        assert!(scanned_identity_matches(
            &selected_alias,
            &observed,
            &node.path
        ));
        assert!(!same_literal_local_path(
            "relative",
            std::path::Path::new("relative")
        ));
        assert!(!same_literal_local_path(
            r"\\server\share",
            std::path::Path::new(r"\\server\share")
        ));
        assert!(same_literal_local_path(
            r"\\?\C:\fixture\App\",
            std::path::Path::new(r"c:\fixture\App")
        ));
    }

    #[test]
    fn association_count_follows_scan_parent_ids_and_rejects_invalid_edges() {
        let root = node(1, r"C:\fixture\App");
        let mut good = file(2, r"C:\fixture\App\good.txt");
        good.parent_id = Some(root.id);
        good.name = "good.txt".into();
        let mut sibling = node(3, r"C:\fixture\app");
        sibling.name = "app".into();
        let mut sibling_child = file(4, r"C:\fixture\app\other.txt");
        sibling_child.parent_id = Some(sibling.id);
        sibling_child.name = "other.txt".into();
        let mut invalid_edge = file(5, r"C:\fixture\outside.txt");
        invalid_edge.parent_id = Some(root.id);
        invalid_edge.name = "outside.txt".into();
        let mut link = node(6, r"C:\fixture\App\link");
        link.parent_id = Some(root.id);
        link.name = "link".into();
        link.node_type = NodeType::ReparsePoint;
        link.reparse_tag = Some(0xa0000003);
        let mut link_child = file(7, r"C:\fixture\App\link\hidden.txt");
        link_child.parent_id = Some(link.id);
        link_child.name = "hidden.txt".into();
        let nodes = vec![
            root,
            good,
            sibling,
            sibling_child,
            invalid_edge,
            link,
            link_child,
        ];
        let roots = BTreeSet::from([1]);
        assert_eq!(
            count_unknown_nodes(&nodes, &roots, &AtomicBool::new(false)),
            Some(5)
        );
        let mut reversed = nodes.clone();
        reversed.reverse();
        assert_eq!(
            count_unknown_nodes(&reversed, &roots, &AtomicBool::new(false)),
            Some(5)
        );
        reversed.push(nodes[0].clone());
        assert_eq!(
            count_unknown_nodes(&reversed, &roots, &AtomicBool::new(false)),
            None
        );
        assert_eq!(
            count_unknown_nodes(&nodes, &roots, &AtomicBool::new(true)),
            None
        );
        let mut cycle_a = node(8, r"C:\fixture\cycle");
        let mut cycle_b = node(9, r"C:\fixture\cycle");
        cycle_a.name = ".".into();
        cycle_b.name = ".".into();
        cycle_a.parent_id = Some(cycle_b.id);
        cycle_b.parent_id = Some(cycle_a.id);
        assert_eq!(
            count_unknown_nodes(&[cycle_a, cycle_b], &roots, &AtomicBool::new(false)),
            Some(2)
        );
    }

    #[test]
    fn case_fold_colliding_roots_are_never_selected_by_registry() {
        let a = node(1, r"C:\fixture\App");
        let b = node(2, r"C:\fixture\app");
        let mut incomplete = b.clone();
        incomplete.file_id = None;
        let collision_with_file = file(3, r"C:\fixture\app");
        for nodes in [
            vec![a.clone(), b.clone()],
            vec![b.clone(), a.clone()],
            vec![a.clone(), incomplete],
            vec![a.clone(), collision_with_file],
        ] {
            let result = map_registry_scan(
                &catalog(&[r"C:\fixture\App"]),
                "scan-00000001",
                &nodes,
                &AtomicBool::new(false),
                |_| true,
                |_, _| panic!("ambiguous roots must not reach identity verification"),
            )
            .unwrap();
            assert!(result.summary.subjects.is_empty());
            assert_eq!(result.summary.unknown_path_count, 2);
        }
    }

    #[test]
    #[ignore = "explicit synthetic App Map association cost sample"]
    fn synthetic_scan_tree_association_cost() {
        let root = node(1, r"C:\fixture\App");
        let mut nodes = Vec::with_capacity(100_000);
        nodes.push(root.clone());
        for id in 2..=100_000 {
            let name = format!("entry-{id}.dat");
            let mut child = file(id, &format!(r"C:\fixture\App\{name}"));
            child.parent_id = Some(root.id);
            child.name = name.into();
            nodes.push(child);
        }
        let cancelled = AtomicBool::new(false);
        for iteration in 0..3 {
            let start = std::time::Instant::now();
            let index = unique_directory_index(&nodes, &cancelled).unwrap();
            let count = count_unknown_nodes(&nodes, &BTreeSet::from([1]), &cancelled);
            assert_eq!(count, Some(0));
            assert_eq!(index.len(), 1);
            println!(
                "association_fixture iteration={iteration} nodes={} elapsed_ms={}",
                nodes.len(),
                start.elapsed().as_millis()
            );
        }
    }

    #[test]
    #[ignore = "explicit synthetic executable-corroboration cost sample"]
    fn synthetic_executable_corroboration_cost() {
        let root = node(1, r"C:\fixture\App");
        let mut nodes = Vec::with_capacity(100_000);
        nodes.push(root.clone());
        for id in 2..=100_000 {
            let name = format!("entry-{id}.exe");
            let mut child = file(id, &format!(r"C:\fixture\App\{name}"));
            child.parent_id = Some(root.id);
            nodes.push(child);
        }
        let mut result = mapped(&[r"C:\fixture\App"], &nodes);
        for iteration in 0..3 {
            let start = std::time::Instant::now();
            corroborate_executables(
                &mut result,
                &[("fixture-source".into(), r"C:\fixture\App\entry-100000.exe")],
                "fixture-evidence",
                &nodes,
                &AtomicBool::new(false),
                |_| true,
            )
            .unwrap();
            assert_eq!(result.summary.subjects[0].source_count, 2);
            println!(
                "corroboration_fixture iteration={iteration} nodes={} elapsed_ms={}",
                nodes.len(),
                start.elapsed().as_millis()
            );
        }
    }

    #[test]
    fn registry_unavailable_records_never_create_ownership_even_with_healthy_views() {
        let nodes = vec![node(1, r"C:\fixture\App"), node(2, r"C:\fixture\Other")];
        let mut observed = catalog(&[r"C:\fixture\App"]);
        let index = observed
            .views
            .iter()
            .position(|view| !view.records.is_empty())
            .unwrap();
        observed.views[index].completeness = RegistrySourceCompleteness::Unavailable;
        let calls = std::cell::Cell::new(0);
        let result = map_registry_scan(
            &observed,
            "scan-00000001",
            &nodes,
            &AtomicBool::new(false),
            |_| true,
            |_, _| {
                calls.set(calls.get() + 1);
                true
            },
        )
        .unwrap();
        assert_eq!(calls.get(), 0);
        assert!(result.summary.subjects.is_empty());
        assert!(result.details.is_empty());
        assert_eq!(result.summary.total_path_assignment_count, 0);
        assert_eq!(result.summary.unknown_path_count, 2);
        assert!(result.summary.source_states.iter().any(|state| state.source
            == observed.views[index].provenance_label()
            && state.state == "unavailable"));

        let healthy = (0..observed.views.len()).find(|&i| i != index).unwrap();
        let mut healthy_record = observed.views[index].records[0].clone();
        healthy_record.install_location = Some(r"C:\fixture\Other".into());
        observed.views[healthy].records.push(healthy_record);
        let result = map_registry_scan(
            &observed,
            "scan-00000001",
            &nodes,
            &AtomicBool::new(false),
            |_| true,
            |path, _| {
                assert_eq!(path, r"C:\fixture\Other");
                true
            },
        )
        .unwrap();
        assert_eq!(result.summary.subjects.len(), 1);
        assert_eq!(result.summary.unknown_path_count, 1);
        observed.views[healthy].records.clear();

        observed.views[index].completeness = RegistrySourceCompleteness::Partial;
        let result = map_registry_scan(
            &observed,
            "scan-00000001",
            &nodes,
            &AtomicBool::new(false),
            |_| true,
            |_, _| true,
        )
        .unwrap();
        assert_eq!(result.summary.subjects.len(), 1);
        assert!(result.summary.subjects[0].is_incomplete);
        assert_eq!(
            result.details.values().next().unwrap().assignments[0].evidence_strength,
            "weak"
        );
        let cancelled_during_verify = AtomicBool::new(false);
        assert!(map_registry_scan(
            &observed,
            "scan-00000001",
            &nodes,
            &cancelled_during_verify,
            |_| true,
            |_, _| {
                cancelled_during_verify.store(true, Ordering::Relaxed);
                true
            }
        )
        .is_none());

        observed.views[index].completeness = RegistrySourceCompleteness::Cancelled;
        assert!(map_registry_scan(
            &observed,
            "scan-00000001",
            &nodes,
            &AtomicBool::new(false),
            |_| true,
            |_, _| panic!("cancelled view cannot be read")
        )
        .is_none());
        observed.views.clear();
        assert!(map_registry_scan(
            &observed,
            "scan-00000001",
            &nodes,
            &AtomicBool::new(true),
            |_| true,
            |_, _| panic!("cancelled catalog cannot be read")
        )
        .is_none());
    }

    #[test]
    fn registry_four_view_mixed_failure_and_unobserved_location_are_conservative() {
        let nodes = vec![node(1, r"C:\fixture\Present"), node(2, r"C:\fixture\Other")];
        let mut observed = catalog(&[r"C:\fixture\Present"]);
        let record_index = observed
            .views
            .iter()
            .position(|v| !v.records.is_empty())
            .unwrap();
        let others: Vec<_> = (0..observed.views.len())
            .filter(|i| *i != record_index)
            .collect();
        let mut stale = observed.views[record_index].records[0].clone();
        stale.install_location = Some(r"C:\fixture\Unobserved".into());
        observed.views[record_index].records.push(stale);
        let mut invalid = observed.views[record_index].records[0].clone();
        invalid.install_location = Some(r"C:\fixture\Other".into());
        observed.views[others[0]].records.push(invalid);
        observed.views[others[0]].completeness = RegistrySourceCompleteness::Unavailable;
        observed.views[others[1]].completeness = RegistrySourceCompleteness::Partial;
        let result = map_registry_scan(
            &observed,
            "scan-00000001",
            &nodes,
            &AtomicBool::new(false),
            |_| true,
            |path, _| {
                assert_eq!(path, r"C:\fixture\Present");
                true
            },
        )
        .unwrap();
        assert_eq!(result.summary.subjects.len(), 1);
        assert_eq!(result.summary.total_path_assignment_count, 1);
        assert_eq!(result.summary.unknown_path_count, 1);
        assert_eq!(
            result
                .summary
                .source_states
                .iter()
                .filter(|s| observed
                    .views
                    .iter()
                    .any(|v| v.provenance_label() == s.source))
                .count(),
            4
        );
        assert!(result
            .summary
            .source_states
            .iter()
            .any(|s| s.source == observed.views[others[0]].provenance_label()
                && s.state == "unavailable"));
        assert!(result
            .summary
            .source_states
            .iter()
            .any(|s| s.source == observed.views[others[1]].provenance_label()
                && s.state == "partial"));
    }

    #[test]
    fn incomplete_registry_view_downgrades_other_view_subjects() {
        let nodes = vec![node(1, r"C:\fixture\App")];
        let mut observed = catalog(&[r"C:\fixture\App"]);
        let healthy = observed
            .views
            .iter()
            .position(|v| !v.records.is_empty())
            .unwrap();
        let failed = (0..observed.views.len()).find(|&i| i != healthy).unwrap();
        for state in [
            RegistrySourceCompleteness::Partial,
            RegistrySourceCompleteness::Unavailable,
        ] {
            observed.views[failed].completeness = state;
            let result = map_registry_scan(
                &observed,
                "scan-00000001",
                &nodes,
                &AtomicBool::new(false),
                |_| true,
                |_, _| true,
            )
            .unwrap();
            assert!(result.summary.subjects[0].is_incomplete);
            let assignment = &result.details.values().next().unwrap().assignments[0];
            assert!(assignment.is_incomplete);
            assert_eq!(assignment.evidence_strength, "weak");
        }
    }

    #[test]
    fn missing_registry_record_is_retained_without_path_assignment_or_private_path() {
        use windows_integration::application_catalog::registry::observe_registry_locations;
        let observed = catalog(&[
            r"C:\fixture\missing-app",
            r"C:\fixture\present-app",
            r"C:\fixture\unverified-app",
        ]);
        let cancel = AtomicBool::new(false);
        let batch = observe_registry_locations(
            &observed,
            &cancel,
            |_| true,
            |path| {
                if path.ends_with("missing-app") {
                    RegistryLocationProbe::NotFound
                } else if path.ends_with("present-app") {
                    RegistryLocationProbe::Present
                } else {
                    RegistryLocationProbe::Indeterminate
                }
            },
        )
        .unwrap();
        let missing = missing_registry_records(&observed, &batch, &cancel).unwrap();
        let nodes = vec![node(1, r"C:\fixture\other")];
        let mut result = map_registry_scan(
            &observed,
            "scan-00000001",
            &nodes,
            &cancel,
            |_| true,
            |_, _| true,
        )
        .unwrap();
        append_missing_registry_records(&mut result, &observed, &missing, &cancel).unwrap();
        assert_eq!(result.summary.subjects.len(), 1);
        let subject = &result.summary.subjects[0];
        assert!(subject.has_stale_installation);
        assert_eq!(subject.assigned_path_count, 0);
        assert_eq!(subject.logical_bytes, None);
        assert_eq!(result.summary.total_path_assignment_count, 0);
        assert_eq!(result.summary.unknown_path_count, 1);
        assert_eq!(result.summary.diagnostics[0].kind, "staleInstallation");
        let detail = result.details.get(&subject.subject_id).unwrap();
        assert!(detail.assignments.is_empty());
        assert!(!serde_json::to_string(&result.summary)
            .unwrap()
            .contains("missing-app"));
        let existing = subject.clone();
        result.summary.subjects = vec![existing; 1_000];
        assert!(
            append_missing_registry_records(&mut result, &observed, &missing, &cancel).is_some()
        );
        assert_eq!(result.summary.subjects.len(), 1_000);
        cancel.store(true, Ordering::Relaxed);
        assert!(missing_registry_records(&observed, &batch, &cancel).is_none());
    }

    #[test]
    fn registry_display_name_respects_frontend_utf16_limit_and_redacts_paths() {
        let name = format!("{}尾", "😀".repeat(128));
        let safe = safe_registry_display_name(&name);
        assert_eq!(safe.encode_utf16().count(), 256);
        assert!(!safe.ends_with('尾'));
        assert_eq!(safe_registry_display_name(r"C:\private\name"), "已注册应用");
        assert_eq!(safe_registry_display_name("name\nprivate"), "已注册应用");
    }

    #[test]
    fn app_paths_corroborate_only_scanned_identity_without_adding_size_or_confidence() {
        let nodes = vec![
            node(1, r"C:\fixture\App"),
            node(2, r"C:\fixture\App\bin"),
            file(3, r"C:\fixture\App\bin\tool.exe"),
        ];
        let mut result = mapped(&[r"C:\fixture\App"], &nodes);
        let before = serde_json::to_value(&result.details).unwrap();
        let views = app_path_views(&[
            r#""C:\fixture\App\bin\tool.exe""#,
            r"C:\fixture\App\bin\tool.exe",
        ]);
        let calls = std::cell::Cell::new(0);
        corroborate_app_paths(&mut result, &views, &nodes, &AtomicBool::new(false), |_| {
            calls.set(calls.get() + 1);
            true
        })
        .unwrap();
        assert_eq!(
            calls.get(),
            1,
            "duplicate registrations must not cause repeated metadata reads"
        );
        assert_eq!(result.summary.subjects.len(), 1);
        assert_eq!(result.summary.subjects[0].source_count, 2);
        assert_eq!(result.summary.total_path_assignment_count, 1);
        let assignment = &result.details.values().next().unwrap().assignments[0];
        assert_eq!(assignment.evidence_strength, "moderate");
        assert_eq!(
            assignment.logical_bytes.as_deref(),
            Some("9007199254740993")
        );
        assert!(matches!(assignment.content_class, ContentClassDto::Unknown));
        assert_eq!(
            assignment
                .evidence_codes
                .iter()
                .filter(|code| code.as_str() == "appPathsScannedExecutableVerified")
                .count(),
            1
        );
        let mut after = serde_json::to_value(&result.details).unwrap();
        // The only details change is an evidence code; no new assignment or authority.
        for detail in after.as_object_mut().unwrap().values_mut() {
            detail["assignments"][0]["evidenceCodes"] =
                before["application:observed:1"]["assignments"][0]["evidenceCodes"].clone();
        }
        assert_eq!(before, after);
        let json = format!(
            "{}{}",
            serde_json::to_string(&result.summary).unwrap(),
            serde_json::to_string(&result.details).unwrap()
        );
        assert!(!json.contains("PRIVATE-KEY"));
        assert!(!json.contains("C:"));
        assert!(!json.contains("tool.exe"));
    }

    #[test]
    fn app_paths_never_create_an_application_or_follow_scan_external_targets() {
        let nodes = vec![
            node(1, r"C:\fixture\App"),
            file(2, r"C:\fixture\AppTwo\tool.exe"),
        ];
        let targets = [
            r"C:\fixture\App\missing.exe",
            r"C:\fixture\AppTwo\tool.exe",
            r"C:\outside\App\tool.exe",
            r"%PRIVATE%\tool.exe",
            r#""C:\fixture\App\tool.exe" --flag"#,
        ];
        for roots in [vec![], vec![r"C:\fixture\App"]] {
            let mut result = mapped(&roots, &nodes);
            let count = result.summary.subjects.len();
            corroborate_app_paths(
                &mut result,
                &app_path_views(&targets),
                &nodes,
                &AtomicBool::new(false),
                |_| panic!("must not inspect unmatched targets"),
            )
            .unwrap();
            assert_eq!(result.summary.subjects.len(), count);
            assert!(result.summary.subjects.iter().all(|s| s.source_count == 1));
        }
    }

    #[test]
    fn executable_evidence_requires_literal_target_and_real_unambiguous_scan_ancestry() {
        let root = node(1, r"C:\fixture\App");
        let good = file(2, r"C:\fixture\App\tool.exe");
        let mut collision = file(3, r"C:\fixture\App\TOOL.exe");
        collision.parent_id = Some(root.id);
        let mut missing_parent = good.clone();
        missing_parent.parent_id = None;
        let mut false_parent = good.clone();
        false_parent.name = "different.exe".into();
        for (nodes, target) in [
            (vec![root.clone(), good.clone()], r"C:\fixture\app\tool.exe"),
            (
                vec![root.clone(), good.clone(), collision.clone()],
                r"C:\fixture\App\tool.exe",
            ),
            (
                vec![collision, root.clone(), good.clone()],
                r"C:\fixture\App\tool.exe",
            ),
            (
                vec![root.clone(), missing_parent],
                r"C:\fixture\App\tool.exe",
            ),
            (vec![root.clone(), false_parent], r"C:\fixture\App\tool.exe"),
        ] {
            let mut result = mapped(&[r"C:\fixture\App"], &nodes);
            corroborate_executables(
                &mut result,
                &[("fixture-source".into(), target)],
                "fixture-evidence",
                &nodes,
                &AtomicBool::new(false),
                |_| panic!("unmatched or ambiguous evidence must not be probed"),
            )
            .unwrap();
            assert_eq!(result.summary.subjects[0].source_count, 1);
        }
        let nodes = vec![root, good];
        let mut result = mapped(&[r"C:\fixture\App"], &nodes);
        corroborate_executables(
            &mut result,
            &[("fixture-source".into(), r#""c:\fixture\App\tool.exe""#)],
            "fixture-evidence",
            &nodes,
            &AtomicBool::new(false),
            |_| true,
        )
        .unwrap();
        assert_eq!(result.summary.subjects[0].source_count, 2);
    }

    #[cfg(windows)]
    #[test]
    fn source_evidence_uses_handle_root_spelling_for_selected_alias() {
        use scan_core::{
            CancellationToken, ScanEngine, ScanEvent, ScanLimits, ScanRequest, ScanTerminalStatus,
            Scanner,
        };
        use std::fs;
        struct OwnedRoot(std::path::PathBuf);
        impl Drop for OwnedRoot {
            fn drop(&mut self) {
                let temp = std::env::temp_dir().canonicalize().unwrap();
                assert_eq!(
                    self.0.canonicalize().unwrap().parent(),
                    Some(temp.as_path())
                );
                assert_eq!(
                    fs::read(self.0.join(".owner")).unwrap(),
                    b"app-map-alias-fixture"
                );
                assert!(fs::symlink_metadata(&self.0).unwrap().is_dir());
                fs::remove_file(self.0.join("fixture.exe")).unwrap();
                fs::remove_dir(self.0.join("App")).unwrap();
                fs::remove_file(self.0.join(".owner")).unwrap();
                fs::remove_dir(&self.0).unwrap();
            }
        }
        let canonical_temp = std::env::temp_dir().canonicalize().unwrap();
        let temp = match canonical_temp
            .to_str()
            .and_then(|s| s.strip_prefix(r"\\?\"))
        {
            Some(stripped) => std::path::PathBuf::from(stripped),
            None => canonical_temp,
        };
        let root = temp.join(format!(
            "slothspace-AppMapAlias-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&root).unwrap();
        fs::write(root.join(".owner"), b"app-map-alias-fixture").unwrap();
        fs::write(root.join("fixture.exe"), b"MZ owned fixture").unwrap();
        fs::create_dir(root.join("App")).unwrap();
        let owned = OwnedRoot(root.clone());
        let alias = temp.join(
            root.file_name()
                .unwrap()
                .to_string_lossy()
                .to_ascii_lowercase(),
        );
        let actual = windows_integration::inspect_path(&root).unwrap();
        if !windows_integration::inspect_path(&alias)
            .is_ok_and(|value| value.file_identity == actual.file_identity)
        {
            eprintln!("SKIP: fixture parent does not support a case-insensitive root alias");
            return;
        }
        let engine = ScanEngine::new(
            windows_integration::WindowsReadOnlyScanSource::default(),
            ScanLimits::default(),
        );
        let mut nodes = Vec::new();
        let summary = engine.scan(
            &ScanRequest::safe_default(&alias),
            &CancellationToken::default(),
            &mut |event| {
                if let ScanEvent::Node(node) = event {
                    nodes.push(node);
                }
            },
        );
        assert_eq!(summary.status, ScanTerminalStatus::Completed);
        let anchor = engine.source().capture_root_anchor().unwrap();
        let alias_text = alias.to_str().unwrap();
        let mut result = map_registry_scan(
            &catalog(&[alias_text]),
            "scan-00000001",
            &nodes,
            &AtomicBool::new(false),
            |_| true,
            |path, node| verify_scanned_identity(path, node, &anchor),
        )
        .unwrap();
        assert_eq!(result.summary.subjects.len(), 1);
        let target = actual.final_path.join("fixture.exe");
        let target = target
            .to_str()
            .unwrap()
            .strip_prefix(r"\\?\")
            .unwrap()
            .to_owned();
        let views = app_path_views(&[&target]);
        corroborate_app_paths(
            &mut result,
            &views,
            &nodes,
            &AtomicBool::new(false),
            |node| verify_scanned_identity(node.path.to_str().unwrap(), node, &anchor),
        )
        .unwrap();
        assert_eq!(result.summary.subjects[0].source_count, 1);
        result.root_anchor = Some(anchor.clone());
        let alias_target = alias.join("fixture.exe");
        let alias_views = app_path_views(&[alias_target.to_str().unwrap()]);
        corroborate_app_paths(
            &mut result,
            &alias_views,
            &nodes,
            &AtomicBool::new(false),
            |_| panic!("nonliteral source target must not be probed"),
        )
        .unwrap();
        assert_eq!(result.summary.subjects[0].source_count, 1);
        corroborate_app_paths(
            &mut result,
            &views,
            &nodes,
            &AtomicBool::new(false),
            |node| verify_scanned_identity(node.path.to_str().unwrap(), node, &anchor),
        )
        .unwrap();
        assert_eq!(result.summary.subjects[0].source_count, 2);
        let app = alias.join("App");
        let app_node = nodes.iter().find(|node| node.path == app).unwrap();
        let candidates: Vec<_> = (0..70)
            .map(|index| {
                alias
                    .join(format!("missing-{index}"))
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        let paths: Vec<_> = candidates.iter().map(String::as_str).collect();
        let bounded_catalog = catalog(&paths);
        let bounded_started = std::time::Instant::now();
        let bounded = observe_scoped_registry_locations(
            &bounded_catalog,
            &nodes,
            &anchor,
            &AtomicBool::new(false),
            |_| true,
        )
        .unwrap();
        let bounded_missing =
            missing_registry_records(&bounded_catalog, &bounded, &AtomicBool::new(false)).unwrap();
        eprintln!(
            "scoped missing-location fixture: records={}, missing={}, elapsed_us={}",
            candidates.len(),
            bounded_missing.len(),
            bounded_started.elapsed().as_micros()
        );
        assert!(bounded_missing.len() <= 64);
        assert!(verify_scanned_identity(
            app.to_str().unwrap(),
            app_node,
            &anchor
        ));
        let moved = root.join("App-moved");
        fs::rename(root.join("App"), &moved).unwrap();
        let outside = temp.join("slothspace-outside-unobserved");
        let observed_catalog = catalog(&[app.to_str().unwrap(), outside.to_str().unwrap()]);
        let scoped_missing = observe_scoped_registry_locations(
            &observed_catalog,
            &nodes,
            &anchor,
            &AtomicBool::new(false),
            |_| true,
        )
        .unwrap();
        let missing =
            missing_registry_records(&observed_catalog, &scoped_missing, &AtomicBool::new(false))
                .unwrap();
        let accepted_after_move = verify_scanned_identity(app.to_str().unwrap(), app_node, &anchor);
        let stale_result = map_registry_scan(
            &catalog(&[app.to_str().unwrap()]),
            "scan-00000001",
            &nodes,
            &AtomicBool::new(false),
            |_| true,
            |path, node| verify_scanned_identity(path, node, &anchor),
        );
        fs::create_dir(root.join("App")).unwrap();
        let replacement_identity = windows_integration::inspect_path(&app)
            .unwrap()
            .file_identity;
        let scoped_replacement = observe_scoped_registry_locations(
            &observed_catalog,
            &nodes,
            &anchor,
            &AtomicBool::new(false),
            |_| true,
        )
        .unwrap();
        let replacement_missing = missing_registry_records(
            &observed_catalog,
            &scoped_replacement,
            &AtomicBool::new(false),
        )
        .unwrap();
        let nested = app.join("missing-child");
        let nested_catalog = catalog(&[nested.to_str().unwrap()]);
        let changed_parent = observe_scoped_registry_locations(
            &nested_catalog,
            &nodes,
            &anchor,
            &AtomicBool::new(false),
            |_| true,
        )
        .unwrap();
        let changed_parent_missing =
            missing_registry_records(&nested_catalog, &changed_parent, &AtomicBool::new(false))
                .unwrap();
        let accepted_replacement =
            verify_scanned_identity(app.to_str().unwrap(), app_node, &anchor);
        let replacement_result = map_registry_scan(
            &catalog(&[app.to_str().unwrap()]),
            "scan-00000001",
            &nodes,
            &AtomicBool::new(false),
            |_| true,
            |path, node| verify_scanned_identity(path, node, &anchor),
        );
        fs::remove_dir(root.join("App")).unwrap();
        fs::rename(&moved, root.join("App")).unwrap();
        assert!(!accepted_after_move);
        assert_eq!(missing.len(), 1);
        assert!(replacement_missing.is_empty());
        assert!(changed_parent_missing.is_empty());
        assert!(stale_result.unwrap().summary.subjects.is_empty());
        assert_ne!(replacement_identity, app_node.file_id);
        assert!(!accepted_replacement);
        assert!(replacement_result.unwrap().summary.subjects.is_empty());
        drop(engine);
        drop(owned);
    }

    #[test]
    fn app_paths_reject_unverified_changed_missing_identity_and_reparse_files() {
        for variant in 0..5 {
            let mut observed = file(2, r"C:\fixture\App\tool.exe");
            match variant {
                0 => observed.reparse_tag = Some(0xa0000003),
                1 => observed.file_id = None,
                2 => observed.scan_state = ScanState::ChangedDuringScan,
                3 => observed.node_type = NodeType::Directory,
                _ => (),
            }
            let nodes = vec![node(1, r"C:\fixture\App"), observed];
            let mut result = mapped(&[r"C:\fixture\App"], &nodes);
            corroborate_app_paths(
                &mut result,
                &app_path_views(&[r"C:\fixture\App\tool.exe"]),
                &nodes,
                &AtomicBool::new(false),
                |_| false,
            )
            .unwrap();
            assert_eq!(result.summary.subjects[0].source_count, 1);
        }
    }

    #[test]
    fn app_paths_do_not_resolve_duplicate_or_nested_installation_conflicts() {
        for roots in [
            vec![r"C:\fixture\App", r"C:\fixture\App"],
            vec![r"C:\fixture\App", r"C:\fixture\App\Nested"],
        ] {
            let nodes = vec![
                node(1, r"C:\fixture\App"),
                node(2, r"C:\fixture\App\Nested"),
                file(3, r"C:\fixture\App\Nested\tool.exe"),
            ];
            let mut result = mapped(&roots, &nodes);
            corroborate_app_paths(
                &mut result,
                &app_path_views(&[r"C:\fixture\App\Nested\tool.exe"]),
                &nodes,
                &AtomicBool::new(false),
                |_| panic!("ambiguous ownership must not cause metadata reads"),
            )
            .unwrap();
            assert!(result.summary.subjects.iter().all(|s| s.source_count == 1));
        }
    }

    #[test]
    fn app_paths_source_failures_are_visible_and_cancellation_discards_collection() {
        let nodes = vec![
            node(1, r"C:\fixture\App"),
            file(2, r"C:\fixture\App\tool.exe"),
        ];
        let mut result = mapped(&[r"C:\fixture\App"], &nodes);
        let mut views = app_path_views(&[r"C:\fixture\App\tool.exe"]);
        views[0].completeness = RegistrySourceCompleteness::Unavailable;
        views[0].issues.push(
            windows_integration::application_catalog::registry::RegistrySourceIssue::AccessDenied {
                hive: RegistryHive::CurrentUser,
                view: RegistryBitnessView::View64,
            },
        );
        corroborate_app_paths(&mut result, &views, &nodes, &AtomicBool::new(false), |_| {
            panic!("unavailable view must not contribute evidence")
        })
        .unwrap();
        assert!(result
            .summary
            .unavailable_optional_sources
            .iter()
            .any(|s| s == "appPaths"));
        assert!(result
            .summary
            .source_states
            .iter()
            .any(|s| s.source == "appPaths" && s.state == "unavailable" && s.issue_count == 1));
        views[0].completeness = RegistrySourceCompleteness::Partial;
        corroborate_app_paths(&mut result, &views, &nodes, &AtomicBool::new(false), |_| {
            true
        })
        .unwrap();
        assert!(result
            .summary
            .source_states
            .iter()
            .any(|s| s.source == "appPaths" && s.state == "partial"));
        assert_eq!(
            result.details.values().next().unwrap().assignments[0].evidence_strength,
            "moderate"
        );
        assert!(corroborate_app_paths(
            &mut result,
            &views,
            &nodes,
            &AtomicBool::new(true),
            |_| panic!("cancelled")
        )
        .is_none());
        views[0].completeness = RegistrySourceCompleteness::Cancelled;
        assert!(corroborate_app_paths(
            &mut result,
            &views,
            &nodes,
            &AtomicBool::new(false),
            |_| panic!("cancelled source")
        )
        .is_none());
    }

    #[test]
    fn app_paths_ready_requires_each_distinct_registry_view() {
        use windows_integration::application_catalog::registry::ALL_VIEWS;

        let nodes = vec![node(1, r"C:\fixture\App")];
        let mut views = Vec::new();
        for (hive, view) in ALL_VIEWS {
            let mut observation = app_path_views(&[]).remove(0);
            observation.hive = hive;
            observation.view = view;
            views.push(observation);
        }
        let state = |views: &[AppPathsRegistryView]| {
            let mut result = mapped(&[r"C:\fixture\App"], &nodes);
            corroborate_app_paths(&mut result, views, &nodes, &AtomicBool::new(false), |_| {
                panic!("empty source has no executable to verify")
            })
            .unwrap();
            result
                .summary
                .source_states
                .into_iter()
                .find(|s| s.source == "appPaths")
                .unwrap()
                .state
        };
        assert_eq!(state(&views), "ready");
        views[3] = views[0].clone();
        assert_eq!(state(&views), "partial");
        views.pop();
        assert_eq!(state(&views), "partial");
    }

    #[test]
    fn app_paths_never_upgrade_weak_registry_evidence_and_discard_mid_mapping_cancel() {
        let nodes = vec![
            node(1, r"C:\fixture\App"),
            file(2, r"C:\fixture\App\tool.exe"),
        ];
        let mut registry = catalog(&[r"C:\fixture\App"]);
        for view in &mut registry.views {
            view.completeness = RegistrySourceCompleteness::Partial;
        }
        let mut result = map_registry_scan(
            &registry,
            "scan-00000001",
            &nodes,
            &AtomicBool::new(false),
            |_| true,
            |_, _| true,
        )
        .unwrap();
        let views = app_path_views(&[r"C:\fixture\App\tool.exe"]);
        corroborate_app_paths(&mut result, &views, &nodes, &AtomicBool::new(false), |_| {
            true
        })
        .unwrap();
        assert_eq!(
            result.details.values().next().unwrap().assignments[0].evidence_strength,
            "weak"
        );
        let cancelled = AtomicBool::new(false);
        assert!(
            corroborate_app_paths(&mut result, &views, &nodes, &cancelled, |_| {
                cancelled.store(true, Ordering::Relaxed);
                true
            })
            .is_none(),
            "no partially changed result may be published after cancellation"
        );
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "explicit read-only Chrome installation sample; aggregate output only"]
    fn native_scoped_location_probe_cost_for_authorized_chrome() {
        use scan_core::{
            CancellationToken, ScanEngine, ScanEvent, ScanLimits, ScanRequest, ScanTerminalStatus,
            Scanner,
        };
        use windows_integration::application_catalog::registry::WindowsRegistryUninstallReader;

        let root = std::path::PathBuf::from(r"C:\Program Files\Google\Chrome\Application");
        assert!(root.is_dir(), "authorized Chrome fixture is unavailable");
        let cancelled = AtomicBool::new(false);
        let observed_catalog = collect_registry_catalog(
            &WindowsRegistryUninstallReader,
            CatalogGeneration(1),
            &cancelled,
        );
        let policy = InstallationMappingPolicy::discover().expect("discover location policy");
        let cancellation = CancellationToken::default();
        let engine = ScanEngine::new(
            windows_integration::WindowsReadOnlyScanSource::default(),
            ScanLimits::default(),
        );
        let mut nodes = Vec::new();
        let started = std::time::Instant::now();
        let result = engine.scan(
            &ScanRequest::safe_default(root.clone()),
            &cancellation,
            &mut |event| {
                if let ScanEvent::Node(node) = event {
                    nodes.push(node);
                }
                if nodes.len() > 100_000 || started.elapsed().as_secs() > 15 {
                    cancellation.cancel();
                }
            },
        );
        assert_eq!(result.status, ScanTerminalStatus::Completed);
        let anchor = engine
            .source()
            .capture_root_anchor()
            .expect("scan root anchor");
        for sample in 0..3 {
            let started = std::time::Instant::now();
            let batch = observe_scoped_registry_locations(
                &observed_catalog,
                &nodes,
                &anchor,
                &cancelled,
                |path| policy.accepts(path),
            )
            .expect("scoped observations");
            let mut counts = [0_usize; 4];
            for index in 0..batch.len() {
                let (_, _, result) = batch
                    .result_for(&observed_catalog, index)
                    .expect("bound catalog");
                let bucket = match result {
                    Some(RegistryLocationProbe::Present) => 0,
                    Some(RegistryLocationProbe::NotFound) => 1,
                    Some(RegistryLocationProbe::Indeterminate) => 2,
                    None => 3,
                };
                counts[bucket] += 1;
            }
            eprintln!("native scoped registry location sample={sample} nodes={} present={} missing={} indeterminate={} unchecked={} elapsed_us={}", nodes.len(), counts[0], counts[1], counts[2], counts[3], started.elapsed().as_micros());
        }
        // This record exists only in memory; no registry or disk object is created.
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock after epoch")
            .as_nanos();
        let child = root.join(format!("slothspace-test-{}-{nonce}", std::process::id()));
        let synthetic = catalog(&[child.to_str().expect("Unicode fixture path")]);
        let batch =
            observe_scoped_registry_locations(&synthetic, &nodes, &anchor, &cancelled, |path| {
                policy.accepts(path)
            })
            .expect("fixture observations");
        let missing = missing_registry_records(&synthetic, &batch, &cancelled)
            .expect("fixture missing records");
        assert_eq!(missing.len(), 1);
        let mut mapped = map_registry_scan(
            &synthetic,
            "scan-00000001",
            &nodes,
            &cancelled,
            |path| policy.accepts(path),
            |path, node| verify_scanned_identity(path, node, &anchor),
        )
        .expect("map fixture");
        append_missing_registry_records(&mut mapped, &synthetic, &missing, &cancelled)
            .expect("append fixture");
        assert_eq!(mapped.summary.subjects.len(), 1);
        assert!(mapped.summary.subjects[0].has_stale_installation);
        assert_eq!(mapped.summary.subjects[0].assigned_path_count, 0);
        assert_eq!(mapped.summary.subjects[0].logical_bytes, None);
        assert!(mapped
            .details
            .values()
            .all(|detail| detail.assignments.is_empty()));
        assert!(!serde_json::to_string(&mapped.summary)
            .unwrap()
            .contains(child.to_str().unwrap()));
        eprintln!("native authorized root with in-memory missing registry fixture: one redacted record, zero assignments");
    }

    #[test]
    #[ignore = "explicit read-only installed Program Files sample; aggregate output only; no registry or file modification"]
    fn native_registry_to_scan_installed_sample_vertical_slice() {
        native_installed_sample(NativeSampleEvidence::Registry);
    }

    #[test]
    #[ignore = "explicit read-only installed sample with real App Paths corroboration; aggregate output only"]
    fn native_app_paths_to_scan_installed_sample_vertical_slice() {
        native_installed_sample(NativeSampleEvidence::AppPaths);
    }

    #[test]
    #[ignore = "explicit read-only installed sample with real cached Start Menu corroboration; aggregate output only"]
    fn native_shortcuts_to_scan_installed_sample_vertical_slice() {
        native_installed_sample(NativeSampleEvidence::Shortcuts);
    }

    #[test]
    #[ignore = "explicit read-only installed sample with real current-session process-path corroboration; aggregate output only"]
    fn native_process_snapshot_to_scan_installed_sample_vertical_slice() {
        native_installed_sample(NativeSampleEvidence::Processes);
    }

    enum NativeSampleEvidence {
        Registry,
        AppPaths,
        Shortcuts,
        Processes,
    }

    fn native_installed_sample(evidence: NativeSampleEvidence) {
        let require_app_paths = matches!(evidence, NativeSampleEvidence::AppPaths);
        let require_shortcuts = matches!(evidence, NativeSampleEvidence::Shortcuts);
        let require_processes = matches!(evidence, NativeSampleEvidence::Processes);
        use scan_core::{
            CancellationToken, ScanEngine, ScanEvent, ScanLimits, ScanRequest, ScanTerminalStatus,
            Scanner,
        };
        use windows_integration::application_catalog::registry::{
            collect_registry_catalog, WindowsRegistryUninstallReader,
        };
        let cancelled = AtomicBool::new(false);
        let catalog = collect_registry_catalog(
            &WindowsRegistryUninstallReader,
            CatalogGeneration(1),
            &cancelled,
        );
        let policy = InstallationMappingPolicy::discover().unwrap();
        let protected = windows_integration::discover_protected_locations().unwrap();
        use windows_integration::application_catalog::app_paths_registry::{
            collect_app_paths, WindowsAppPathsReader,
        };
        let app_paths = collect_app_paths(&WindowsAppPathsReader, &cancelled);
        let targets: Vec<_> = app_paths
            .iter()
            .flat_map(|view| &view.records)
            .filter_map(|record| app_path_target_key(&record.target_path))
            .collect();
        let shortcuts =
            windows_integration::application_catalog::shortcuts::collect_start_menu(&cancelled);
        let shortcut_targets: Vec<_> = shortcuts
            .iter()
            .flat_map(|scope| &scope.targets)
            .filter_map(|target| app_path_target_key(&target.target_path))
            .collect();
        let program_roots = [protected.program_files, protected.program_files_x86]
            .iter()
            .filter_map(|root| local_path_comparison_key(root))
            .collect::<Vec<_>>();
        let process_targets: Vec<_> = if require_processes {
            use windows_integration::application_catalog::process_snapshot::{
                capture_current_session_processes, process_image_path_key,
            };
            capture_current_session_processes(&cancelled)
                .records
                .iter()
                .filter_map(|record| process_image_path_key(&record.image_path))
                .collect()
        } else {
            vec![]
        };
        let mut candidates: Vec<_> = catalog
            .views
            .iter()
            .filter(|view| view.completeness != RegistrySourceCompleteness::Unavailable)
            .flat_map(|view| &view.records)
            .filter(|record| {
                !record.is_system_component()
                    && !record.is_update_or_hotfix()
                    && record
                        .display_name
                        .as_deref()
                        .is_some_and(|name| !name.trim().is_empty())
                    && record.install_location.as_deref().is_some_and(|path| {
                        policy.accepts(path)
                            && local_path_comparison_key(path).is_some_and(|key| {
                                program_roots
                                    .iter()
                                    .any(|root| key.starts_with(&format!("{root}\\")))
                                    && (!require_app_paths
                                        || targets
                                            .iter()
                                            .any(|target| target.starts_with(&format!("{key}\\"))))
                                    && (!require_shortcuts
                                        || shortcut_targets
                                            .iter()
                                            .any(|target| target.starts_with(&format!("{key}\\"))))
                                    && (!require_processes
                                        || process_targets
                                            .iter()
                                            .any(|target| target.starts_with(&format!("{key}\\"))))
                            })
                            && windows_integration::inspect_path(std::path::Path::new(path)).is_ok()
                    })
            })
            .collect();
        // Test selection only, never a measurement: prefer a smaller reported sample to
        // keep a native read-only validation bounded. Runtime bytes always come from scan.
        candidates.sort_by_key(|record| {
            record
                .estimated_size_kib
                .filter(|size| *size > 0)
                .unwrap_or(u32::MAX)
        });
        let root = candidates
            .first()
            .and_then(|record| record.install_location.clone())
            .expect("No installed Program Files sample with a narrow InstallLocation is available");
        let cancellation = CancellationToken::default();
        let started = std::time::Instant::now();
        let mut nodes = Vec::new();
        let engine = ScanEngine::new(
            windows_integration::WindowsReadOnlyScanSource::default(),
            ScanLimits::default(),
        );
        let result = engine.scan(
            &ScanRequest::safe_default(std::path::PathBuf::from(&root)),
            &cancellation,
            &mut |event| {
                if let ScanEvent::Node(node) = event {
                    nodes.push(node);
                }
                if nodes.len() > 100_000 || started.elapsed().as_secs() > 15 {
                    cancellation.cancel();
                }
            },
        );
        assert_eq!(
            result.status,
            ScanTerminalStatus::Completed,
            "Native sample must complete, not silently accept a partial scan"
        );
        let anchor = engine
            .source()
            .capture_root_anchor()
            .expect("scan root anchor");
        let snapshot = collect_scan_catalog(
            "scan-00000001",
            CatalogGeneration(2),
            &nodes,
            &anchor,
            &cancelled,
        )
        .unwrap();
        if snapshot.summary.subjects.is_empty() {
            let root_key = local_path_comparison_key(&root);
            let root_node = nodes
                .iter()
                .find(|node| node.path.to_str().and_then(local_path_comparison_key) == root_key);
            eprintln!("native registry sample diagnostics: candidate_named={}, scanned_nodes={}, root_found={}, root_identity_verified={}",
                candidates[0].display_name.as_deref().is_some_and(|name| !name.trim().is_empty()),
                nodes.len(), root_node.is_some(), root_node.is_some_and(|node| verify_scanned_identity(&root, node, &anchor)));
        }
        assert!(
            !snapshot.summary.subjects.is_empty(),
            "Actual installed tool must bind to its identity-verified observed root"
        );
        assert!(snapshot.details.values().all(|detail| detail
            .assignments
            .iter()
            .all(|assignment| assignment.node_id.is_some() && assignment.logical_bytes.is_some())));
        let corroborated = snapshot
            .details
            .values()
            .flat_map(|detail| &detail.assignments)
            .filter(|assignment| {
                assignment
                    .evidence_codes
                    .iter()
                    .any(|code| code == "appPathsScannedExecutableVerified")
            })
            .count();
        if require_app_paths {
            assert!(corroborated > 0, "Real App Paths must corroborate an actually scanned identity, not just be available");
        }
        let shortcut_corroborated = snapshot
            .details
            .values()
            .flat_map(|detail| &detail.assignments)
            .filter(|assignment| {
                assignment
                    .evidence_codes
                    .iter()
                    .any(|code| code == "shortcutCachedTargetScannedIdentityVerified")
            })
            .count();
        if require_shortcuts {
            assert!(
                shortcut_corroborated > 0,
                "A cached Start Menu target must corroborate a real scanned identity"
            );
        }
        let process_corroborated = snapshot
            .details
            .values()
            .flat_map(|detail| &detail.assignments)
            .filter(|assignment| {
                assignment
                    .evidence_codes
                    .iter()
                    .any(|code| code == "processSnapshotPathScannedIdentityVerified")
            })
            .count();
        if require_processes {
            assert!(process_corroborated > 0, "A process snapshot path must corroborate a real scanned identity within an existing unambiguous installation");
        }
        println!(
            "native installed sample: nodes={}, matched_records={}, unique_roots={}, app_paths_corroborated={}, shortcut_corroborated={}, process_corroborated={}, elapsed_ms={}",
            nodes.len(),
            snapshot.summary.subjects.len(),
            snapshot.summary.total_path_assignment_count,
            corroborated,
            shortcut_corroborated,
            process_corroborated,
            started.elapsed().as_millis()
        );
    }

    #[test]
    fn shortcuts_only_corroborate_existing_unique_verified_roots_and_keep_partial_state() {
        use windows_integration::application_catalog::shortcuts::{
            CachedShortcutTarget, StartMenuObservation, StartMenuScope,
        };
        let nodes = vec![
            node(1, r"C:\fixture\FixtureApp"),
            file(2, r"C:\fixture\FixtureApp\tool.exe"),
        ];
        let catalog = catalog(&[r"C:\fixture\FixtureApp"]);
        let mut result = map_registry_scan(
            &catalog,
            "scan-00000001",
            &nodes,
            &AtomicBool::new(false),
            |_| true,
            |_, _| true,
        )
        .unwrap();
        let before_bytes = result.summary.subjects[0].logical_bytes.clone();
        let scopes = vec![StartMenuObservation {
            scope: StartMenuScope::User,
            app_ids: vec![],
            contexts: vec![
                windows_integration::application_catalog::shortcuts::ShortcutPathContext {
                    working_directory_key: Some(
                        r"c:\synthetic-private-context-sentinel\work".into(),
                    ),
                    icon_location_key: Some(
                        r"c:\synthetic-private-context-sentinel\icon.dll".into(),
                    ),
                    has_arguments: true,
                    target_key: Some(r"c:\synthetic-private-context-sentinel\tool.exe".into()),
                },
            ],
            targets: vec![
                CachedShortcutTarget {
                    target_path: r"c:\fixture\FixtureApp\tool.exe".into()
                };
                2
            ],
            issues: windows_integration::application_catalog::shortcuts::ShortcutIssueCounts {
                unsupported: 1,
                ..Default::default()
            },
            metrics: Default::default(),
            completeness: RegistrySourceCompleteness::Partial,
        }];
        corroborate_shortcuts(
            &mut result,
            &scopes,
            &nodes,
            &AtomicBool::new(false),
            |_| true,
        )
        .unwrap();
        assert_eq!(result.summary.subjects.len(), 1);
        assert_eq!(result.summary.subjects[0].logical_bytes, before_bytes);
        assert_eq!(result.summary.subjects[0].source_count, 2);
        let assignment = &result.details.values().next().unwrap().assignments[0];
        assert_eq!(assignment.content_class, ContentClassDto::Unknown);
        assert_ne!(assignment.evidence_strength, "strong");
        assert_eq!(
            assignment
                .evidence_codes
                .iter()
                .filter(|code| *code == "shortcutCachedTargetScannedIdentityVerified")
                .count(),
            1
        );
        assert!(result
            .summary
            .source_states
            .iter()
            .any(|source| source.source == "shortcuts"
                && source.state == "partial"
                && source.issue_count == 1));
        let serialized = format!(
            "{}{}",
            serde_json::to_string(&result.summary).unwrap(),
            serde_json::to_string(&result.details).unwrap()
        );
        assert!(!serialized.to_lowercase().contains(r"c:\\fixture"));
        assert!(!serialized.contains("targetKey"));
        assert!(!serialized.contains("synthetic-private-context-sentinel"));
        assert!(result.summary.informational_only);
        for verify in [true, false] {
            let mut empty = mapped(&[], &nodes);
            corroborate_shortcuts(&mut empty, &scopes, &nodes, &AtomicBool::new(false), |_| {
                verify
            })
            .unwrap();
            assert!(empty.summary.subjects.is_empty());
        }
        let mut changed = map_registry_scan(
            &catalog,
            "scan-00000001",
            &nodes,
            &AtomicBool::new(false),
            |_| true,
            |_, _| true,
        )
        .unwrap();
        corroborate_shortcuts(
            &mut changed,
            &scopes,
            &nodes,
            &AtomicBool::new(false),
            |_| false,
        )
        .unwrap();
        assert_eq!(changed.summary.subjects[0].source_count, 1);
        assert!(corroborate_shortcuts(
            &mut changed,
            &scopes,
            &nodes,
            &AtomicBool::new(true),
            |_| panic!("cancelled target must not be opened")
        )
        .is_none());
    }

    #[test]
    fn shortcut_scope_failure_and_conflicts_do_not_manufacture_evidence() {
        use windows_integration::application_catalog::shortcuts::{
            CachedShortcutTarget, StartMenuObservation, StartMenuScope,
        };
        let scopes = vec![StartMenuObservation {
            scope: StartMenuScope::Public,
            app_ids: vec![],
            contexts: vec![],
            targets: vec![CachedShortcutTarget {
                target_path: r"C:\fixture\App\bin\tool.exe".into(),
            }],
            issues: windows_integration::application_catalog::shortcuts::ShortcutIssueCounts {
                unsupported: 1,
                ..Default::default()
            },
            metrics: Default::default(),
            completeness: RegistrySourceCompleteness::Partial,
        }];
        let nodes = vec![
            node(1, r"C:\fixture\App"),
            node(2, r"C:\fixture\App\bin"),
            file(3, r"C:\fixture\App\bin\tool.exe"),
        ];
        for roots in [
            vec![r"C:\fixture\App", r"C:\fixture\App"],
            vec![r"C:\fixture\App", r"C:\fixture\App\bin"],
            vec![r"C:\fixture\Other"],
        ] {
            let mut result = mapped(&roots, &nodes);
            corroborate_shortcuts(
                &mut result,
                &scopes,
                &nodes,
                &AtomicBool::new(false),
                |_| panic!("conflicting or outside target must not be opened"),
            )
            .unwrap();
            assert!(result
                .summary
                .subjects
                .iter()
                .all(|subject| subject.source_count == 1));
        }
        let mut unavailable = scopes.clone();
        unavailable[0].completeness = RegistrySourceCompleteness::Unavailable;
        let mut result = mapped(&[r"C:\fixture\App"], &nodes);
        corroborate_shortcuts(
            &mut result,
            &unavailable,
            &nodes,
            &AtomicBool::new(false),
            |_| panic!("unavailable source must not be opened"),
        )
        .unwrap();
        assert_eq!(result.summary.subjects[0].source_count, 1);
        assert!(result
            .summary
            .unavailable_optional_sources
            .iter()
            .any(|source| source == "shortcuts"));
        unavailable[0].completeness = RegistrySourceCompleteness::Cancelled;
        assert!(corroborate_shortcuts(
            &mut result,
            &unavailable,
            &nodes,
            &AtomicBool::new(false),
            |_| panic!("cancelled source must not be opened")
        )
        .is_none());
    }

    #[test]
    fn mapping_uses_scan_measurements_and_never_exports_registry_identity_or_absolute_paths() {
        let nodes = vec![node(1, r"C:\fixture\FixtureApp")];
        let result = map_registry_scan(
            &catalog(&[r"C:\fixture\FixtureApp"]),
            "scan-00000001",
            &nodes,
            &AtomicBool::new(false),
            |_| true,
            |_, _| true,
        )
        .unwrap();
        assert_eq!(
            result.summary.subjects[0].logical_bytes.as_deref(),
            Some("9007199254740993")
        );
        let detail = result.details.values().next().unwrap();
        assert!(matches!(
            detail.assignments[0].content_class,
            ContentClassDto::Unknown
        ));
        assert!(detail.assignments[0].allocated_bytes.is_none());
        assert_eq!(detail.assignments[0].evidence_strength, "moderate");
        let json = format!(
            "{}{}",
            serde_json::to_string(&result.summary).unwrap(),
            serde_json::to_string(detail).unwrap()
        );
        assert!(!json.contains("PRIVATE-REGISTRY-KEY"));
        assert!(!json.contains("C:"));
        assert!(!json.contains("reclaimable"));
        assert!(
            result.summary.informational_only
                && result.summary.redacted
                && result.summary.experimental
        );
    }

    #[test]
    fn same_basename_different_locations_do_not_merge() {
        let nodes = vec![
            node(1, r"C:\fixture\one\FixtureApp"),
            node(2, r"C:\fixture\two\FixtureApp"),
        ];
        let result = map_registry_scan(
            &catalog(&[r"C:\fixture\one\FixtureApp", r"C:\fixture\two\FixtureApp"]),
            "scan-00000001",
            &nodes,
            &AtomicBool::new(false),
            |_| true,
            |_, _| true,
        )
        .unwrap();
        assert_eq!(result.summary.subjects.len(), 2);
        assert_eq!(result.summary.total_path_assignment_count, 2);
        assert_eq!(result.summary.conflicting_path_count, 0);
    }

    #[test]
    fn overlapping_records_are_not_forced_into_exclusive_ownership() {
        let nodes = vec![node(1, r"C:\fixture\FixtureApp")];
        let result = map_registry_scan(
            &catalog(&[r"C:\fixture\FixtureApp", r"C:\fixture\FixtureApp"]),
            "scan-00000001",
            &nodes,
            &AtomicBool::new(false),
            |_| true,
            |_, _| true,
        )
        .unwrap();
        assert_eq!(result.summary.subjects.len(), 2);
        assert_eq!(result.summary.total_path_assignment_count, 1);
        assert_eq!(result.summary.conflicting_path_count, 1);
        assert!(result
            .details
            .values()
            .all(|detail| detail.assignments[0].has_conflict));
    }

    #[test]
    fn unverified_or_broad_locations_and_links_produce_no_assignment() {
        let mut nodes = vec![node(1, r"C:\fixture\FixtureApp")];
        for (accept, verify) in [(false, true), (true, false)] {
            let result = map_registry_scan(
                &catalog(&[r"C:\fixture\FixtureApp"]),
                "scan-00000001",
                &nodes,
                &AtomicBool::new(false),
                |_| accept,
                |_, _| verify,
            )
            .unwrap();
            assert!(result.summary.subjects.is_empty());
            assert_eq!(result.summary.unknown_path_count, 1);
        }
        nodes[0].reparse_tag = Some(0xa0000003);
        let result = map_registry_scan(
            &catalog(&[r"C:\fixture\FixtureApp"]),
            "scan-00000001",
            &nodes,
            &AtomicBool::new(false),
            |_| true,
            |_, _| true,
        )
        .unwrap();
        assert!(result.summary.subjects.is_empty());
        assert!(map_registry_scan(
            &catalog(&[r"C:\fixture\FixtureApp"]),
            "scan-00000001",
            &nodes,
            &AtomicBool::new(true),
            |_| true,
            |_, _| true
        )
        .is_none());
    }
}
