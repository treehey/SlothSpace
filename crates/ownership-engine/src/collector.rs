//! Read-only scan-tree context collection for the development-workflow validation rules.
//!
//! This module accepts only `FileSystemNode` values and caller-provided hints. It deliberately
//! has no filesystem, registry, environment, manifest-parsing, or link-resolution dependency.
//! Its output records observations and contexts; `rules` remains responsible for semantic
//! assignments.

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fmt;
use std::path::{Path, PathBuf};

use fs_model::{FileSystemNode, NodeId, NodeType, ScanState};

use crate::{
    CollectedObservation, CollectedObservationKind, KnownRootSource, ObservationCompleteness,
    ObservationSource, ProjectContext, ProjectMarker, ProjectMarkerKind, ProjectRootCandidate,
    SemanticFact, SemanticObservation, Subject, SubjectKind, UnknownReason,
};

/// Version of the scan-tree collector fact schema.
pub const SCAN_TREE_COLLECTOR_SCHEMA_VERSION: &str = "scan-tree-context-v1";

/// Explicit, platform-adapter-selected path comparison behavior.
#[derive(Clone, Copy, Debug, Default, Eq, Ord, PartialEq, PartialOrd)]
pub enum PathMatchingPolicy {
    /// Windows-compatible component matching with ASCII case folding.
    #[default]
    WindowsCaseInsensitive,
    /// Component matching that preserves ASCII case.
    CaseSensitive,
}

/// An external root hint whose provenance must not be confused with scan discovery.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct KnownRootHint {
    /// Original root path supplied by the caller or fixture.
    pub root: PathBuf,
    /// Provenance retained in both observations and rule facts.
    pub source: KnownRootSource,
    /// Explicit project-root associations. Empty means no ownership/share association is known.
    pub associated_project_roots: Vec<PathBuf>,
}

impl KnownRootHint {
    /// Construct an explicit known root without claiming any project association.
    pub fn new(root: PathBuf, source: KnownRootSource) -> Self {
        Self {
            root,
            source,
            associated_project_roots: Vec::new(),
        }
    }
}

/// Context supplied to collection without host discovery.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct CollectionContext {
    /// Optional expected scan root. It validates the supplied tree when present.
    pub scan_root: Option<PathBuf>,
    /// Explicit pnpm store roots. Names alone never create these hints.
    pub known_pnpm_store_roots: Vec<KnownRootHint>,
    /// Explicit Cargo home roots. Names alone never create these hints.
    pub known_cargo_home_roots: Vec<KnownRootHint>,
    /// Platform path matching policy selected by the caller.
    pub path_matching_policy: PathMatchingPolicy,
}

/// Structural input failures that prevent a trustworthy ancestor graph.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ScanTreeCollectionError {
    /// A collector cannot infer a root from no nodes.
    EmptyTree,
    /// Two supplied nodes have one scan-local identifier.
    DuplicateNodeId(NodeId),
    /// A child references a parent absent from this input.
    MissingParent {
        /// Child that referenced an absent parent.
        node_id: NodeId,
        /// Absent parent identifier.
        parent_id: NodeId,
    },
    /// A non-directory node was used as a parent.
    ParentIsNotDirectory {
        /// Child whose parent is structurally invalid.
        node_id: NodeId,
        /// Parent that was not a directory.
        parent_id: NodeId,
    },
    /// The explicit parent relationship disagrees with component-safe observed paths.
    ParentPathMismatch {
        /// Child whose observed path does not sit below its explicit parent.
        node_id: NodeId,
        /// Explicit parent with a conflicting path.
        parent_id: NodeId,
    },
    /// Explicit parent relationships contain a cycle.
    ParentCycle(NodeId),
    /// Two different nodes have one normalized path under the selected policy.
    PathConflict {
        /// First node occupying this normalized path.
        first_node_id: NodeId,
        /// Second node occupying this normalized path.
        second_node_id: NodeId,
        /// Component-normalized path that conflicted.
        normalized_path: String,
    },
    /// More or fewer than one root node was supplied.
    RootAmbiguous {
        /// All nodes that declared no parent.
        root_node_ids: Vec<NodeId>,
    },
    /// The caller-provided scan root disagrees with the input root node.
    ScanRootMismatch {
        /// Root path supplied by the caller.
        expected: PathBuf,
        /// Root path carried by the unique root node.
        observed: PathBuf,
    },
}

impl fmt::Display for ScanTreeCollectionError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyTree => write!(formatter, "scan-tree context collection received no nodes"),
            Self::DuplicateNodeId(node_id) => {
                write!(
                    formatter,
                    "scan-tree context collection found duplicate node id {}",
                    node_id.0
                )
            }
            Self::MissingParent { node_id, parent_id } => write!(
                formatter,
                "scan-tree node {} references missing parent {}",
                node_id.0, parent_id.0
            ),
            Self::ParentIsNotDirectory { node_id, parent_id } => write!(
                formatter,
                "scan-tree node {} references non-directory parent {}",
                node_id.0, parent_id.0
            ),
            Self::ParentPathMismatch { node_id, parent_id } => write!(
                formatter,
                "scan-tree node {} is not a component descendant of parent {}",
                node_id.0, parent_id.0
            ),
            Self::ParentCycle(node_id) => write!(
                formatter,
                "scan-tree parent relationships contain a cycle at node {}",
                node_id.0
            ),
            Self::PathConflict {
                first_node_id,
                second_node_id,
                normalized_path,
            } => write!(
                formatter,
                "scan-tree nodes {} and {} conflict at normalized path {normalized_path}",
                first_node_id.0, second_node_id.0
            ),
            Self::RootAmbiguous { root_node_ids } => write!(
                formatter,
                "scan-tree requires exactly one root, found {:?}",
                root_node_ids.iter().map(|id| id.0).collect::<Vec<_>>()
            ),
            Self::ScanRootMismatch { expected, observed } => write!(
                formatter,
                "caller scan root {} disagrees with observed root {}",
                expected.display(),
                observed.display()
            ),
        }
    }
}

impl Error for ScanTreeCollectionError {}

/// Deterministic structural index built exclusively from supplied scan facts.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ScannedTreeIndex {
    node_by_id: BTreeMap<NodeId, FileSystemNode>,
    parent_by_id: BTreeMap<NodeId, Option<NodeId>>,
    children_by_id: BTreeMap<NodeId, Vec<NodeId>>,
    normalized_path_index: BTreeMap<String, NodeId>,
    normalized_path_by_id: BTreeMap<NodeId, String>,
    scan_root: NodeId,
    subtree_completeness: BTreeMap<NodeId, ObservationCompleteness>,
    path_matching_policy: PathMatchingPolicy,
}

impl ScannedTreeIndex {
    /// Build an order-independent tree index without touching the host filesystem.
    pub fn build(
        nodes: &[FileSystemNode],
        context: &CollectionContext,
    ) -> Result<Self, ScanTreeCollectionError> {
        if nodes.is_empty() {
            return Err(ScanTreeCollectionError::EmptyTree);
        }

        let mut node_by_id = BTreeMap::new();
        let mut normalized_path_index = BTreeMap::new();
        let mut normalized_path_by_id = BTreeMap::new();
        for node in nodes {
            if node_by_id.insert(node.id, node.clone()).is_some() {
                return Err(ScanTreeCollectionError::DuplicateNodeId(node.id));
            }
            let normalized_path = normalize_path(&node.path, context.path_matching_policy);
            if let Some(first_node_id) =
                normalized_path_index.insert(normalized_path.clone(), node.id)
            {
                return Err(ScanTreeCollectionError::PathConflict {
                    first_node_id,
                    second_node_id: node.id,
                    normalized_path,
                });
            }
            normalized_path_by_id.insert(node.id, normalized_path);
        }

        let mut parent_by_id = BTreeMap::new();
        let mut children_by_id = BTreeMap::<NodeId, Vec<NodeId>>::new();
        let mut root_node_ids = Vec::new();
        for (&node_id, node) in &node_by_id {
            parent_by_id.insert(node_id, node.parent_id);
            let Some(parent_id) = node.parent_id else {
                root_node_ids.push(node_id);
                continue;
            };
            let Some(parent) = node_by_id.get(&parent_id) else {
                return Err(ScanTreeCollectionError::MissingParent { node_id, parent_id });
            };
            if parent.node_type != NodeType::Directory {
                return Err(ScanTreeCollectionError::ParentIsNotDirectory { node_id, parent_id });
            }
            let node_path = normalized_path_by_id
                .get(&node_id)
                .expect("path is indexed with every node");
            let parent_path = normalized_path_by_id
                .get(&parent_id)
                .expect("path is indexed with every parent");
            if !is_component_descendant(node_path, parent_path) {
                return Err(ScanTreeCollectionError::ParentPathMismatch { node_id, parent_id });
            }
            children_by_id.entry(parent_id).or_default().push(node_id);
        }
        for children in children_by_id.values_mut() {
            children.sort();
        }
        if root_node_ids.len() != 1 {
            return Err(ScanTreeCollectionError::RootAmbiguous { root_node_ids });
        }
        let scan_root = root_node_ids[0];
        if let Some(expected) = &context.scan_root {
            let observed = &node_by_id
                .get(&scan_root)
                .expect("selected root exists")
                .path;
            if normalize_path(expected, context.path_matching_policy)
                != normalize_path(observed, context.path_matching_policy)
            {
                return Err(ScanTreeCollectionError::ScanRootMismatch {
                    expected: expected.clone(),
                    observed: observed.clone(),
                });
            }
        }

        for &start in node_by_id.keys() {
            let mut seen = BTreeSet::new();
            let mut current = Some(start);
            while let Some(node_id) = current {
                if !seen.insert(node_id) {
                    return Err(ScanTreeCollectionError::ParentCycle(node_id));
                }
                current = parent_by_id.get(&node_id).copied().flatten();
            }
        }

        let mut index = Self {
            node_by_id,
            parent_by_id,
            children_by_id,
            normalized_path_index,
            normalized_path_by_id,
            scan_root,
            subtree_completeness: BTreeMap::new(),
            path_matching_policy: context.path_matching_policy,
        };
        for node_id in index.node_by_id.keys().copied().collect::<Vec<_>>() {
            let completeness = index.compute_completeness(node_id);
            index.subtree_completeness.insert(node_id, completeness);
        }
        Ok(index)
    }

    /// Return the sole structurally validated root node.
    pub fn scan_root(&self) -> &FileSystemNode {
        self.node(self.scan_root).expect("validated root exists")
    }

    /// Return a node by its scan-local identifier.
    pub fn node(&self, node_id: NodeId) -> Option<&FileSystemNode> {
        self.node_by_id.get(&node_id)
    }

    /// Return every node identifier in deterministic order.
    pub fn node_ids(&self) -> impl Iterator<Item = NodeId> + '_ {
        self.node_by_id.keys().copied()
    }

    /// Return direct child identifiers in deterministic order.
    pub fn children(&self, node_id: NodeId) -> &[NodeId] {
        self.children_by_id
            .get(&node_id)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    /// Return ancestor identifiers from the node through the validated root.
    pub fn ancestors_inclusive(&self, node_id: NodeId) -> Vec<NodeId> {
        let mut ancestors = Vec::new();
        let mut current = Some(node_id);
        while let Some(current_id) = current {
            ancestors.push(current_id);
            current = self.parent_by_id.get(&current_id).copied().flatten();
        }
        ancestors
    }

    /// Whether `node_id` is the same node as, or a structural descendant of, `ancestor_id`.
    pub fn is_descendant_or_same(&self, node_id: NodeId, ancestor_id: NodeId) -> bool {
        self.ancestors_inclusive(node_id)
            .into_iter()
            .any(|candidate| candidate == ancestor_id)
    }

    /// Return the normalized scan-tree path without mutating original path evidence.
    pub fn normalized_path(&self, node_id: NodeId) -> Option<&str> {
        self.normalized_path_by_id.get(&node_id).map(String::as_str)
    }

    /// Resolve an explicitly supplied root only when it exactly matches a scanned node.
    pub fn node_id_for_path(&self, path: &Path) -> Option<NodeId> {
        self.normalized_path_index
            .get(&normalize_path(path, self.path_matching_policy))
            .copied()
    }

    /// Completeness propagated from the node and every proven ancestor.
    pub fn completeness(&self, node_id: NodeId) -> &ObservationCompleteness {
        self.subtree_completeness
            .get(&node_id)
            .expect("all indexed nodes have completeness")
    }

    fn compute_completeness(&self, node_id: NodeId) -> ObservationCompleteness {
        let mut reasons = BTreeSet::new();
        let mut affected_node_ids = Vec::new();
        for ancestor_id in self.ancestors_inclusive(node_id) {
            let node = self.node(ancestor_id).expect("ancestor belongs to index");
            if let Some(reason) = scan_state_reason(&node.scan_state) {
                reasons.insert(reason);
                affected_node_ids.push(ancestor_id);
            }
        }
        if reasons.is_empty() {
            ObservationCompleteness::complete()
        } else {
            affected_node_ids.sort();
            affected_node_ids.dedup();
            ObservationCompleteness::incomplete(reasons.into_iter().collect(), affected_node_ids)
        }
    }
}

/// Scan-tree collection result. The flattened facts are separate from rule input observations.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CollectedSemanticTree {
    /// Collector schema used for the emitted contextual observations.
    pub collector_schema_version: String,
    /// Observations passed one-by-one to semantic rules.
    pub semantic_observations: Vec<SemanticObservation>,
    /// Read-only facts collected before rules interpret them.
    pub collected_observations: Vec<CollectedObservation>,
}

/// Pure collector converting a structural scan tree into semantic rule inputs.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ScanTreeSemanticCollector;

impl ScanTreeSemanticCollector {
    /// Collect contextual facts without reading the filesystem or deciding cleanup safety.
    pub fn collect(
        self,
        nodes: &[FileSystemNode],
        context: &CollectionContext,
    ) -> Result<CollectedSemanticTree, ScanTreeCollectionError> {
        let index = ScannedTreeIndex::build(nodes, context)?;
        let mut collected_observations = Vec::new();
        let mut observation_ids_by_node = BTreeMap::<NodeId, Vec<String>>::new();
        let mut root_signals = BTreeMap::<NodeId, RootSignals>::new();

        for node_id in index.node_ids() {
            let node = index.node(node_id).expect("id comes from index");
            let completeness = index.completeness(node_id).clone();
            if !completeness.is_complete {
                let incomplete_id = push_observation(
                    &mut collected_observations,
                    &mut observation_ids_by_node,
                    collected(
                        "incomplete-subtree",
                        CollectedObservationKind::IncompleteSubtreeObserved,
                        node,
                        Vec::new(),
                        ObservationSource::ScanTree,
                        completeness.clone(),
                        "The node or a proven ancestor was not completely scanned.",
                    ),
                );
                if matches!(node.scan_state, ScanState::AccessDenied) {
                    push_related_observation(
                        &mut collected_observations,
                        &mut observation_ids_by_node,
                        collected(
                            "permission-denied",
                            CollectedObservationKind::PermissionDeniedObserved,
                            node,
                            Vec::new(),
                            ObservationSource::ScanTree,
                            completeness.clone(),
                            "Access to this node was denied by the filesystem adapter.",
                        )
                        .with_related(vec![incomplete_id.clone()]),
                    );
                }
                if matches!(node.scan_state, ScanState::LinkNotFollowed) {
                    push_related_observation(
                        &mut collected_observations,
                        &mut observation_ids_by_node,
                        collected(
                            "link-not-followed",
                            CollectedObservationKind::LinkNotFollowedObserved,
                            node,
                            Vec::new(),
                            ObservationSource::ScanTree,
                            completeness.clone(),
                            "The adapter recorded this link without traversing its target.",
                        )
                        .with_related(vec![incomplete_id]),
                    );
                }
            }

            if node.node_type == NodeType::Directory
                && name_matches(node, "node_modules", context.path_matching_policy)
            {
                push_related_observation(
                    &mut collected_observations,
                    &mut observation_ids_by_node,
                    collected(
                        "dependency-directory",
                        CollectedObservationKind::DependencyDirectoryObserved,
                        node,
                        Vec::new(),
                        ObservationSource::ScanTree,
                        completeness.clone(),
                        "An exact node_modules directory was observed; no package-manager ownership is implied.",
                    ),
                );
            }
            if node.node_type == NodeType::Directory
                && ["target", "dist", "build", ".next"]
                    .iter()
                    .any(|name| name_matches(node, name, context.path_matching_policy))
            {
                push_related_observation(
                    &mut collected_observations,
                    &mut observation_ids_by_node,
                    collected(
                        "build-output-directory",
                        CollectedObservationKind::BuildOutputDirectoryObserved,
                        node,
                        Vec::new(),
                        ObservationSource::ScanTree,
                        completeness.clone(),
                        "An exact supported build-output directory name was observed; producer remains unresolved here.",
                    ),
                );
            }

            if node.node_type != NodeType::File {
                continue;
            }
            let Some(parent_id) = node.parent_id else {
                continue;
            };
            let Some(parent) = index.node(parent_id) else {
                continue;
            };
            let parent_candidate = project_root_candidate("node", parent_id, parent, &index);
            if name_matches(node, "package.json", context.path_matching_policy) {
                root_signals.entry(parent_id).or_default().has_node_manifest = true;
                push_related_observation(
                    &mut collected_observations,
                    &mut observation_ids_by_node,
                    collected(
                        "node-project-manifest",
                        CollectedObservationKind::ProjectManifestObserved,
                        node,
                        vec![parent_candidate],
                        ObservationSource::ScanTree,
                        completeness.clone(),
                        "A package.json file was observed. It establishes only a Node project candidate.",
                    ),
                );
            }
            if name_matches(node, "pnpm-lock.yaml", context.path_matching_policy) {
                let observation_id = push_observation(
                    &mut collected_observations,
                    &mut observation_ids_by_node,
                    collected(
                        "pnpm-lockfile",
                        CollectedObservationKind::LockfileObserved,
                        node,
                        vec![project_root_candidate("pnpm", parent_id, parent, &index)],
                        ObservationSource::ScanTree,
                        completeness.clone(),
                        "An exact pnpm-lock.yaml file was observed.",
                    ),
                );
                root_signals
                    .entry(parent_id)
                    .or_default()
                    .pnpm_markers
                    .push(MarkerSignal {
                        marker: ProjectMarker {
                            kind: ProjectMarkerKind::PnpmLockfile,
                            path: node.path.clone(),
                        },
                        observation_id,
                        completeness: completeness.clone(),
                    });
            }
            if name_matches(node, "pnpm-workspace.yaml", context.path_matching_policy) {
                let observation_id = push_observation(
                    &mut collected_observations,
                    &mut observation_ids_by_node,
                    collected(
                        "pnpm-workspace-marker",
                        CollectedObservationKind::WorkspaceMarkerObserved,
                        node,
                        vec![project_root_candidate("pnpm", parent_id, parent, &index)],
                        ObservationSource::ScanTree,
                        completeness.clone(),
                        "An exact pnpm-workspace.yaml file was observed.",
                    ),
                );
                root_signals
                    .entry(parent_id)
                    .or_default()
                    .pnpm_markers
                    .push(MarkerSignal {
                        marker: ProjectMarker {
                            kind: ProjectMarkerKind::PnpmMetadata,
                            path: node.path.clone(),
                        },
                        observation_id,
                        completeness: completeness.clone(),
                    });
            }
            if name_matches(node, "Cargo.toml", context.path_matching_policy) {
                let observation_id = push_observation(
                    &mut collected_observations,
                    &mut observation_ids_by_node,
                    collected(
                        "cargo-manifest",
                        CollectedObservationKind::ProjectManifestObserved,
                        node,
                        vec![project_root_candidate("cargo", parent_id, parent, &index)],
                        ObservationSource::ScanTree,
                        completeness.clone(),
                        "An exact Cargo.toml file was observed.",
                    ),
                );
                root_signals.entry(parent_id).or_default().cargo_manifest = Some(MarkerSignal {
                    marker: ProjectMarker {
                        kind: ProjectMarkerKind::CargoManifest,
                        path: node.path.clone(),
                    },
                    observation_id,
                    completeness: completeness.clone(),
                });
            }
            if name_matches(node, "Cargo.lock", context.path_matching_policy) {
                let observation_id = push_observation(
                    &mut collected_observations,
                    &mut observation_ids_by_node,
                    collected(
                        "cargo-lockfile",
                        CollectedObservationKind::LockfileObserved,
                        node,
                        vec![project_root_candidate("cargo", parent_id, parent, &index)],
                        ObservationSource::ScanTree,
                        completeness.clone(),
                        "An exact Cargo.lock file was observed. It does not establish a Cargo root alone.",
                    ),
                );
                root_signals.entry(parent_id).or_default().cargo_lock = Some(MarkerSignal {
                    marker: ProjectMarker {
                        kind: ProjectMarkerKind::CargoLockfile,
                        path: node.path.clone(),
                    },
                    observation_id,
                    completeness: completeness.clone(),
                });
            }
            if [
                ".npmrc",
                "package.json",
                "pnpm-lock.yaml",
                "pnpm-workspace.yaml",
                "Cargo.toml",
                "Cargo.lock",
            ]
            .iter()
            .any(|name| name_matches(node, name, context.path_matching_policy))
            {
                push_related_observation(
                    &mut collected_observations,
                    &mut observation_ids_by_node,
                    collected(
                        "configuration-file",
                        CollectedObservationKind::ConfigurationFileObserved,
                        node,
                        Vec::new(),
                        ObservationSource::ScanTree,
                        completeness,
                        "A supported project configuration or metadata filename was observed.",
                    ),
                );
            }
        }

        let project_contexts = build_project_contexts(&index, root_signals);
        for node_id in index.node_ids() {
            let node = index.node(node_id).expect("id comes from index");
            let related_contexts = project_contexts_for_node(&index, &project_contexts, node_id);
            if node.node_type == NodeType::Directory
                && name_matches(node, "src", context.path_matching_policy)
                && !related_contexts.is_empty()
            {
                let candidates = related_contexts
                    .iter()
                    .map(|candidate| candidate.root_candidate.clone())
                    .collect();
                let related_ids = related_contexts
                    .iter()
                    .flat_map(|candidate| candidate.marker_observation_ids.clone())
                    .collect();
                push_related_observation(
                    &mut collected_observations,
                    &mut observation_ids_by_node,
                    collected(
                        "source-tree-candidate",
                        CollectedObservationKind::SourceTreeCandidateObserved,
                        node,
                        candidates,
                        ObservationSource::ScanTree,
                        index.completeness(node_id).clone(),
                        "A src directory is structurally inside a reliable observed project root.",
                    )
                    .with_related(related_ids),
                );
            }
        }

        let known_roots = resolve_known_roots(&index, context, &project_contexts);
        for known_root in &known_roots {
            let root_node = index
                .node(known_root.root_node_id)
                .expect("known root is indexed");
            push_related_observation(
                &mut collected_observations,
                &mut observation_ids_by_node,
                collected(
                    known_root.observation_key,
                    CollectedObservationKind::KnownRootObserved,
                    root_node,
                    known_root.associated_projects.clone(),
                    known_root.source.observation_source(),
                    index.completeness(known_root.root_node_id).clone(),
                    known_root.explanation,
                ),
            );
        }

        let mut semantic_observations = Vec::new();
        for node_id in index.node_ids() {
            let node = index.node(node_id).expect("id comes from index");
            let mut contexts = project_contexts_for_node(&index, &project_contexts, node_id)
                .into_iter()
                .map(|candidate| candidate.context.clone())
                .collect::<Vec<_>>();
            contexts.sort_by(|left, right| {
                path_depth(&right.root)
                    .cmp(&path_depth(&left.root))
                    .then(left.project.id.cmp(&right.project.id))
            });
            let mut facts = Vec::new();
            let mut related_ids = observation_ids_by_node
                .get(&node_id)
                .cloned()
                .unwrap_or_default();
            for candidate in project_contexts_for_node(&index, &project_contexts, node_id) {
                related_ids.extend(candidate.marker_observation_ids.clone());
            }
            for known_root in &known_roots {
                if !index.is_descendant_or_same(node_id, known_root.root_node_id) {
                    continue;
                }
                related_ids.push(known_root.observation_id());
                match known_root.kind {
                    KnownRootKind::PnpmStore => facts.push(SemanticFact::KnownPnpmStore {
                        root: known_root.root_path.clone(),
                        source: known_root.source,
                    }),
                    KnownRootKind::CargoHome => facts.push(SemanticFact::KnownCargoHome {
                        root: known_root.root_path.clone(),
                        source: known_root.source,
                    }),
                }
                facts.extend(
                    known_root
                        .associated_projects
                        .iter()
                        .map(|candidate| SemanticFact::ReferencedBy(candidate.project.clone())),
                );
            }
            related_ids.sort();
            related_ids.dedup();
            semantic_observations.push(
                SemanticObservation::new(node.clone(), contexts, facts)
                    .with_collector_context(index.completeness(node_id).clone(), related_ids),
            );
        }
        collected_observations.sort_by(|left, right| left.id.cmp(&right.id));
        Ok(CollectedSemanticTree {
            collector_schema_version: SCAN_TREE_COLLECTOR_SCHEMA_VERSION.to_owned(),
            semantic_observations,
            collected_observations,
        })
    }
}

#[derive(Clone, Debug, Default)]
struct RootSignals {
    has_node_manifest: bool,
    pnpm_markers: Vec<MarkerSignal>,
    cargo_manifest: Option<MarkerSignal>,
    cargo_lock: Option<MarkerSignal>,
}

#[derive(Clone, Debug)]
struct MarkerSignal {
    marker: ProjectMarker,
    observation_id: String,
    completeness: ObservationCompleteness,
}

#[derive(Clone, Debug)]
struct ProjectContextCandidate {
    root_node_id: NodeId,
    context: ProjectContext,
    root_candidate: ProjectRootCandidate,
    marker_observation_ids: Vec<String>,
}

fn build_project_contexts(
    index: &ScannedTreeIndex,
    root_signals: BTreeMap<NodeId, RootSignals>,
) -> Vec<ProjectContextCandidate> {
    let mut contexts = Vec::new();
    for (root_node_id, signals) in root_signals {
        let root = index
            .node(root_node_id)
            .expect("marker parent belongs to index");
        if !signals.pnpm_markers.is_empty() {
            let mut markers = signals
                .pnpm_markers
                .iter()
                .map(|signal| signal.marker.clone())
                .collect::<Vec<_>>();
            markers.sort_by(|left, right| left.path.cmp(&right.path));
            let completeness = merge_completeness(
                signals
                    .pnpm_markers
                    .iter()
                    .map(|signal| signal.completeness.clone()),
            );
            contexts.push(ProjectContextCandidate {
                root_node_id,
                context: ProjectContext {
                    project: project_subject("pnpm", root, index),
                    root: root.path.clone(),
                    markers,
                    completeness,
                },
                root_candidate: project_root_candidate("pnpm", root_node_id, root, index),
                marker_observation_ids: signals
                    .pnpm_markers
                    .iter()
                    .map(|signal| signal.observation_id.clone())
                    .collect(),
            });
        }
        if let Some(manifest) = signals.cargo_manifest {
            let mut markers = vec![manifest.marker.clone()];
            let mut completeness = manifest.completeness.clone();
            let mut marker_observation_ids = vec![manifest.observation_id];
            if let Some(lock) = signals.cargo_lock {
                markers.push(lock.marker);
                marker_observation_ids.push(lock.observation_id);
                completeness = merge_completeness([completeness, lock.completeness]);
            }
            markers.sort_by(|left, right| left.path.cmp(&right.path));
            marker_observation_ids.sort();
            contexts.push(ProjectContextCandidate {
                root_node_id,
                context: ProjectContext {
                    project: project_subject("cargo", root, index),
                    root: root.path.clone(),
                    markers,
                    completeness,
                },
                root_candidate: project_root_candidate("cargo", root_node_id, root, index),
                marker_observation_ids,
            });
        }
        let _ = signals.has_node_manifest;
    }
    contexts.sort_by(|left, right| {
        left.root_node_id
            .cmp(&right.root_node_id)
            .then(left.context.project.id.cmp(&right.context.project.id))
    });
    contexts
}

fn project_contexts_for_node<'a>(
    index: &ScannedTreeIndex,
    contexts: &'a [ProjectContextCandidate],
    node_id: NodeId,
) -> Vec<&'a ProjectContextCandidate> {
    let mut relevant = contexts
        .iter()
        .filter(|candidate| index.is_descendant_or_same(node_id, candidate.root_node_id))
        .collect::<Vec<_>>();
    relevant.sort_by(|left, right| {
        path_depth(&right.context.root)
            .cmp(&path_depth(&left.context.root))
            .then(left.context.project.id.cmp(&right.context.project.id))
    });
    relevant
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
enum KnownRootKind {
    PnpmStore,
    CargoHome,
}

#[derive(Clone, Debug)]
struct ResolvedKnownRoot {
    kind: KnownRootKind,
    root_node_id: NodeId,
    root_path: PathBuf,
    source: KnownRootSource,
    associated_projects: Vec<ProjectRootCandidate>,
    observation_key: &'static str,
    explanation: &'static str,
}

impl ResolvedKnownRoot {
    fn observation_id(&self) -> String {
        observation_id(self.observation_key, self.root_node_id)
    }
}

fn resolve_known_roots(
    index: &ScannedTreeIndex,
    context: &CollectionContext,
    project_contexts: &[ProjectContextCandidate],
) -> Vec<ResolvedKnownRoot> {
    let mut roots = Vec::new();
    append_known_roots(
        &mut roots,
        index,
        &context.known_pnpm_store_roots,
        project_contexts,
        KnownRootKind::PnpmStore,
    );
    append_known_roots(
        &mut roots,
        index,
        &context.known_cargo_home_roots,
        project_contexts,
        KnownRootKind::CargoHome,
    );
    roots.sort_by(|left, right| {
        left.kind
            .cmp(&right.kind)
            .then(left.root_node_id.cmp(&right.root_node_id))
            .then(left.source.cmp(&right.source))
    });
    roots.dedup_by(|left, right| {
        left.kind == right.kind
            && left.root_node_id == right.root_node_id
            && left.source == right.source
    });
    roots
}

fn append_known_roots(
    output: &mut Vec<ResolvedKnownRoot>,
    index: &ScannedTreeIndex,
    hints: &[KnownRootHint],
    project_contexts: &[ProjectContextCandidate],
    kind: KnownRootKind,
) {
    for hint in hints {
        let Some(root_node_id) = index.node_id_for_path(&hint.root) else {
            continue;
        };
        let Some(root_node) = index.node(root_node_id) else {
            continue;
        };
        if root_node.node_type != NodeType::Directory {
            continue;
        }
        let mut associated_projects = hint
            .associated_project_roots
            .iter()
            .filter_map(|root| {
                project_contexts.iter().find_map(|candidate| {
                    (index.normalized_path(candidate.root_node_id)
                        == Some(normalize_path(root, index.path_matching_policy).as_str()))
                    .then(|| candidate.root_candidate.clone())
                })
            })
            .collect::<Vec<_>>();
        associated_projects.sort_by(|left, right| left.project.id.cmp(&right.project.id));
        associated_projects.dedup_by(|left, right| left.project.id == right.project.id);
        let (observation_key, explanation) = match kind {
            KnownRootKind::PnpmStore => (
                "known-pnpm-store-root",
                "A caller- or fixture-provided pnpm store root exactly matched a scanned directory.",
            ),
            KnownRootKind::CargoHome => (
                "known-cargo-home-root",
                "A caller- or fixture-provided Cargo home root exactly matched a scanned directory.",
            ),
        };
        output.push(ResolvedKnownRoot {
            kind,
            root_node_id,
            root_path: root_node.path.clone(),
            source: hint.source,
            associated_projects,
            observation_key,
            explanation,
        });
    }
}

fn merge_completeness(
    values: impl IntoIterator<Item = ObservationCompleteness>,
) -> ObservationCompleteness {
    let mut reasons = BTreeSet::new();
    let mut affected_node_ids = Vec::new();
    for value in values {
        reasons.extend(value.unknown_reasons);
        affected_node_ids.extend(value.affected_node_ids);
    }
    if reasons.is_empty() {
        ObservationCompleteness::complete()
    } else {
        affected_node_ids.sort();
        affected_node_ids.dedup();
        ObservationCompleteness::incomplete(reasons.into_iter().collect(), affected_node_ids)
    }
}

fn push_observation(
    observations: &mut Vec<CollectedObservation>,
    observation_ids_by_node: &mut BTreeMap<NodeId, Vec<String>>,
    observation: CollectedObservation,
) -> String {
    let id = observation.id.clone();
    observation_ids_by_node
        .entry(observation.node_id)
        .or_default()
        .push(id.clone());
    observations.push(observation);
    id
}

fn push_related_observation(
    observations: &mut Vec<CollectedObservation>,
    observation_ids_by_node: &mut BTreeMap<NodeId, Vec<String>>,
    observation: CollectedObservation,
) {
    let _ = push_observation(observations, observation_ids_by_node, observation);
}

fn collected(
    key: &str,
    kind: CollectedObservationKind,
    node: &FileSystemNode,
    project_root_candidates: Vec<ProjectRootCandidate>,
    source: ObservationSource,
    completeness: ObservationCompleteness,
    explanation: impl Into<String>,
) -> CollectedObservation {
    let has_permission_gap = completeness
        .unknown_reasons
        .contains(&UnknownReason::PermissionDenied);
    let crosses_unfollowed_link = completeness
        .unknown_reasons
        .contains(&UnknownReason::LinkNotFollowed);
    CollectedObservation {
        id: observation_id(key, node.id),
        kind,
        node_id: node.id,
        path: node.path.clone(),
        project_root_candidates,
        source,
        completeness,
        crosses_unfollowed_link,
        has_permission_gap,
        explanation: explanation.into(),
        related_observation_ids: Vec::new(),
    }
}

trait WithRelatedObservation {
    fn with_related(self, related_observation_ids: Vec<String>) -> Self;
}

impl WithRelatedObservation for CollectedObservation {
    fn with_related(mut self, mut related_observation_ids: Vec<String>) -> Self {
        related_observation_ids.sort();
        related_observation_ids.dedup();
        self.related_observation_ids = related_observation_ids;
        self
    }
}

fn observation_id(key: &str, node_id: NodeId) -> String {
    format!("{key}:{}", node_id.0)
}

fn project_root_candidate(
    flavor: &str,
    root_node_id: NodeId,
    root: &FileSystemNode,
    index: &ScannedTreeIndex,
) -> ProjectRootCandidate {
    ProjectRootCandidate {
        project: project_subject(flavor, root, index),
        root_node_id,
        root_path: root.path.clone(),
    }
}

fn project_subject(flavor: &str, root: &FileSystemNode, index: &ScannedTreeIndex) -> Subject {
    let normalized = index
        .normalized_path(root.id)
        .expect("root belongs to index");
    let display_name = root.name.to_string_lossy();
    Subject::new(
        format!("workflow.{flavor}.{:016x}", stable_hash(normalized)),
        SubjectKind::Workflow,
        format!("{flavor} project: {display_name}"),
    )
}

fn stable_hash(value: &str) -> u64 {
    value.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

fn name_matches(node: &FileSystemNode, expected: &str, policy: PathMatchingPolicy) -> bool {
    let observed = node.name.to_string_lossy();
    match policy {
        PathMatchingPolicy::WindowsCaseInsensitive => observed.eq_ignore_ascii_case(expected),
        PathMatchingPolicy::CaseSensitive => observed == expected,
    }
}

fn normalize_path(path: &Path, policy: PathMatchingPolicy) -> String {
    path.to_string_lossy()
        .split(['\\', '/'])
        .filter(|component| !component.is_empty())
        .map(|component| match policy {
            PathMatchingPolicy::WindowsCaseInsensitive => component.to_ascii_lowercase(),
            PathMatchingPolicy::CaseSensitive => component.to_owned(),
        })
        .collect::<Vec<_>>()
        .join("/")
}

fn is_component_descendant(path: &str, ancestor: &str) -> bool {
    path.strip_prefix(ancestor)
        .is_some_and(|remainder| remainder.starts_with('/'))
}

fn path_depth(path: &Path) -> usize {
    path.to_string_lossy()
        .split(['\\', '/'])
        .filter(|component| !component.is_empty())
        .count()
}

fn scan_state_reason(state: &ScanState) -> Option<UnknownReason> {
    match state {
        ScanState::Complete => None,
        ScanState::AccessDenied => Some(UnknownReason::PermissionDenied),
        ScanState::LinkNotFollowed => Some(UnknownReason::LinkNotFollowed),
        ScanState::Disappeared => Some(UnknownReason::IdentityUncertain),
        ScanState::ChangedDuringScan => Some(UnknownReason::ChangedDuringScan),
        ScanState::DescendantIncomplete | ScanState::Incomplete(_) => {
            Some(UnknownReason::IncompleteScan)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_duplicate_ids_missing_parents_and_ambiguous_roots_without_panicking() {
        let root = test_node(1, None, r"C:\tree", "tree", NodeType::Directory);
        let duplicate = test_node(
            1,
            Some(NodeId(1)),
            r"C:\tree\child",
            "child",
            NodeType::Directory,
        );
        assert_eq!(
            ScannedTreeIndex::build(&[root.clone(), duplicate], &CollectionContext::default()),
            Err(ScanTreeCollectionError::DuplicateNodeId(NodeId(1)))
        );

        let orphan = test_node(
            2,
            Some(NodeId(99)),
            r"C:\tree\orphan",
            "orphan",
            NodeType::Directory,
        );
        assert!(matches!(
            ScannedTreeIndex::build(&[root.clone(), orphan], &CollectionContext::default()),
            Err(ScanTreeCollectionError::MissingParent { .. })
        ));

        let second_root = test_node(3, None, r"C:\other", "other", NodeType::Directory);
        assert!(matches!(
            ScannedTreeIndex::build(&[root, second_root], &CollectionContext::default()),
            Err(ScanTreeCollectionError::RootAmbiguous { .. })
        ));
    }

    #[test]
    fn retains_original_path_and_propagates_incomplete_ancestor_state() {
        let root = FileSystemNode {
            scan_state: ScanState::AccessDenied,
            ..test_node(1, None, r"C:\Tree", "Tree", NodeType::Directory)
        };
        let child = test_node(
            2,
            Some(NodeId(1)),
            r"C:\Tree\child",
            "child",
            NodeType::Directory,
        );
        let index = ScannedTreeIndex::build(&[child, root], &CollectionContext::default())
            .expect("explicit parent graph is valid despite incomplete root metadata");

        assert_eq!(index.scan_root().path, PathBuf::from(r"C:\Tree"));
        assert_eq!(
            index.completeness(NodeId(2)).unknown_reasons,
            vec![UnknownReason::PermissionDenied]
        );
    }

    fn test_node(
        id: u64,
        parent_id: Option<NodeId>,
        path: &str,
        name: &str,
        node_type: NodeType,
    ) -> FileSystemNode {
        FileSystemNode {
            id: NodeId(id),
            parent_id,
            path: PathBuf::from(path),
            name: name.into(),
            node_type,
            logical_size: 0,
            allocated_size: Some(0),
            storage_flags: None,
            file_count: u64::from(node_type == NodeType::File),
            directory_count: u64::from(node_type == NodeType::Directory),
            modified_at: None,
            created_at: None,
            file_id: None,
            hard_link_count: None,
            reparse_tag: None,
            extension: None,
            category: None,
            scan_state: ScanState::Complete,
        }
    }
}
