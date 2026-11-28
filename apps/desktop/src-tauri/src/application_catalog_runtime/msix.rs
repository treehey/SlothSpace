//! Exact scanned installation roots for a conservative current-user package subset.

use super::*;
use windows_integration::application_catalog::msix::{
    package_path_key, validated_family_key, MsixObservation, MsixPackageRecord,
};

pub(super) fn map_packages(
    result: &mut ScanBoundCatalog,
    observation: &MsixObservation,
    nodes: &[FileSystemNode],
    cancelled: &AtomicBool,
    accepts: impl Fn(&str) -> bool,
    verify: impl Fn(&str, &FileSystemNode) -> bool,
) -> Option<()> {
    if cancelled.load(Ordering::Relaxed)
        || observation.completeness == RegistrySourceCompleteness::Cancelled
    {
        return None;
    }
    result
        .summary
        .source_states
        .retain(|source| source.source != "msix");
    let unavailable = observation.completeness == RegistrySourceCompleteness::Unavailable;
    let state = if unavailable {
        "unavailable"
    } else {
        "partial"
    };
    result.summary.source_states.push(AppMapSourceStateV1 {
        source: "msix".into(),
        state: state.into(),
        issue_count: observation.issues.total(),
    });
    result.summary.source_states.push(AppMapSourceStateV1 {
        source: "msix-current-user".into(),
        state: match observation.completeness {
            RegistrySourceCompleteness::Complete => "ready",
            RegistrySourceCompleteness::Partial => "partial",
            _ => "unavailable",
        }
        .into(),
        issue_count: observation.issues.total(),
    });
    if unavailable {
        return Some(());
    }
    result.summary.catalog_status = CatalogStatusDto::Partial;
    result
        .summary
        .unavailable_optional_sources
        .retain(|source| source != "msix");
    let index = unique_directory_index(nodes, cancelled)?;
    let mut families: BTreeMap<String, Vec<&MsixPackageRecord>> = BTreeMap::new();
    for record in &observation.records {
        if cancelled.load(Ordering::Relaxed) {
            return None;
        }
        if record.eligible_for_install_mapping() {
            families
                .entry(validated_family_key(
                    &record.family_name,
                    &record.full_name,
                )?)
                .or_default()
                .push(record);
        }
    }
    let mut sequence = 0;
    for records in families.values() {
        if cancelled.load(Ordering::Relaxed) {
            return None;
        }
        // Multiple active instances/locations of one family need full version-aware fusion.
        // Duplicate identical observations collapse; disagreement never picks a winner.
        let identities: BTreeSet<_> = records
            .iter()
            .map(|record| {
                (
                    record.full_name.to_ascii_lowercase(),
                    record.installed_path.as_deref().and_then(package_path_key),
                )
            })
            .collect();
        if identities.len() != 1 {
            result.summary.diagnostics.push(AppMapDiagnosticDtoV1 {
                kind: "packageIdentityAmbiguous".into(),
                subject_id: None,
                source_name: Some("msix-current-user".into()),
            });
            continue;
        }
        let record = records
            .iter()
            .min_by(|a, b| a.display_name.cmp(&b.display_name))?;
        let Some(path) = record
            .installed_path
            .as_deref()
            .filter(|path| accepts(path))
        else {
            continue;
        };
        let Some(key) = package_path_key(path) else {
            continue;
        };
        let Some(Some(node)) = index.get(&key) else {
            continue;
        };
        if !verify(path, node) {
            continue;
        }
        if result.summary.subjects.len() >= 1_000 {
            return None;
        }
        sequence += 1;
        let id = format!("application:msix-observed:{sequence}");
        let display = &record.display_name;
        let lower = display.to_lowercase();
        let display_name = if display.trim().is_empty()
            || display.chars().any(char::is_control)
            || display.contains(['\\', '/'])
            || lower.contains(&record.family_name.to_ascii_lowercase())
            || lower.contains(&record.full_name.to_ascii_lowercase())
        {
            "已注册包".into()
        } else {
            display.chars().take(256).collect::<String>()
        };
        let incomplete = observation.completeness != RegistrySourceCompleteness::Complete;
        let assessment = ownership_engine::ApplicationAssessment::verified_install_location(
            ownership_engine::ApplicationSubjectId::from_raw(id.clone()),
            !incomplete,
            false,
        );
        result.summary.subjects.push(AppMapSubjectDtoV1 {
            subject_id: id.clone(),
            display_name: display_name.clone(),
            sources: vec!["msix-current-user".into()],
            has_stale_installation: false,
            is_incomplete: incomplete,
            install_location_count: 1,
            assigned_path_count: 1,
            source_count: 1,
            logical_bytes: Some(node.logical_size.to_string()),
        });
        result.details.insert(
            id.clone(),
            AppMapSubjectDetailsV1 {
                scan_task_id: result.summary.scan_task_id.clone(),
                catalog_generation: result.summary.catalog_generation.clone(),
                subject_id: id,
                display_name,
                assignments: vec![AppMapPathAssignmentDtoV1 {
                    node_id: Some(node.id.0.to_string()),
                    logical_bytes: Some(node.logical_size.to_string()),
                    allocated_bytes: node.allocated_size.map(|value| value.to_string()),
                    evidence_strength: if assessment.max_evidence_strength
                        == Some(ownership_engine::ApplicationEvidenceStrength::Moderate)
                    {
                        "moderate"
                    } else {
                        "weak"
                    }
                    .into(),
                    evidence_codes: vec![
                        "msixCurrentUserPackageIdentity".into(),
                        "msixInstalledPath".into(),
                        "scanFileIdentityVerified".into(),
                    ],
                    // WindowsApps folder basenames often contain the complete raw package ID.
                    redacted_location: "包安装目录".into(),
                    content_class: ContentClassDto::Unknown,
                    attribution_state: AttributionStateDto::Attributed,
                    is_shared: false,
                    has_conflict: false,
                    is_incomplete: incomplete,
                }],
                offset: 0,
                limit: 50,
                total_count: 1,
                has_more: false,
            },
        );
    }
    refresh_counts_and_conflicts(result, nodes, cancelled)?;
    result.summary.diagnostics.truncate(200);
    (!cancelled.load(Ordering::Relaxed)).then_some(())
}

fn refresh_counts_and_conflicts(
    result: &mut ScanBoundCatalog,
    nodes: &[FileSystemNode],
    cancelled: &AtomicBool,
) -> Option<()> {
    let by_id: BTreeMap<_, _> = nodes
        .iter()
        .map(|node| (node.id.0.to_string(), node))
        .collect();
    let mut roots: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut root_node_ids = BTreeSet::new();
    for (id, detail) in &result.details {
        for assignment in &detail.assignments {
            let node = by_id.get(assignment.node_id.as_ref()?)?;
            root_node_ids.insert(node.id.0);
            roots
                .entry(local_path_comparison_key(node.path.to_str()?)?)
                .or_default()
                .push(id.clone());
        }
    }
    let mut conflicts = BTreeSet::new();
    for detail in result.details.values() {
        for assignment in &detail.assignments {
            if assignment.has_conflict {
                let node = by_id.get(assignment.node_id.as_ref()?)?;
                conflicts.insert(local_path_comparison_key(node.path.to_str()?)?);
            }
        }
    }
    let has_package = |key: &str| {
        roots.get(key).is_some_and(|ids| {
            ids.iter().any(|id| {
                result.details.get(id).is_some_and(|detail| {
                    detail.assignments.iter().any(|assignment| {
                        assignment
                            .evidence_codes
                            .iter()
                            .any(|code| code == "msixInstalledPath")
                    })
                })
            })
        })
    };
    for (key, owners) in &roots {
        if cancelled.load(Ordering::Relaxed) {
            return None;
        }
        if owners.len() > 1 && has_package(key) {
            conflicts.insert(key.clone());
        }
        let mut prefix = key.as_str();
        for _ in 0..256 {
            let Some(end) = prefix.rfind('\\') else {
                break;
            };
            prefix = &prefix[..end];
            if roots.contains_key(prefix) && (has_package(key) || has_package(prefix)) {
                conflicts.insert(prefix.to_owned());
                conflicts.insert(key.clone());
            }
        }
    }
    for key in &conflicts {
        for id in roots.get(key)? {
            for assignment in &mut result.details.get_mut(id)?.assignments {
                assignment.has_conflict = true;
                assignment.attribution_state = AttributionStateDto::Conflicting;
                assignment.evidence_strength = "weak".into();
                if !assignment
                    .evidence_codes
                    .iter()
                    .any(|code| code == "multipleInstallationSources")
                {
                    assignment
                        .evidence_codes
                        .push("multipleInstallationSources".into());
                }
            }
        }
    }
    result.summary.conflicting_path_count = conflicts.len() as u32;
    result.summary.total_path_assignment_count = roots.len() as u32;
    result.summary.unknown_path_count = count_unknown_nodes(nodes, &root_node_ids, cancelled)?;
    result.summary.subjects.sort_by(|a, b| {
        b.logical_bytes
            .as_ref()
            .and_then(|value| value.parse::<u64>().ok())
            .cmp(
                &a.logical_bytes
                    .as_ref()
                    .and_then(|value| value.parse::<u64>().ok()),
            )
            .then(a.subject_id.cmp(&b.subject_id))
    });
    Some(())
}

#[cfg(test)]
mod tests;
