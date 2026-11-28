//! Pure, platform-neutral filesystem aggregation helpers.

use std::collections::{HashMap, HashSet};
use std::fmt;

use crate::{FileIdentity, FileSystemNode, NodeId, NodeType, ScanState};

/// Aggregate sizes and entry counts for a set of non-overlapping file observations.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct SizeSummary {
    /// Sum of visible logical lengths, including each hard-link path.
    pub logical_size: u64,
    /// Unique physical allocation, or `None` if any unique file has unknown allocation.
    pub allocated_size: Option<u64>,
    /// Sum of the allocations that were known, even when the exact total is unavailable.
    pub known_allocated_size: u64,
    /// Number of unique physical observations whose allocation is unknown.
    pub unknown_allocation_count: u64,
    /// Number of regular file entries.
    pub file_count: u64,
    /// Number of physical files distinguishable with the available identity data.
    pub unique_file_count: u64,
    /// Whether at least one counter overflowed and was clamped.
    pub overflowed: bool,
}

/// Structural error that prevents a tree from being aggregated safely.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AggregateError {
    /// Two nodes used the same scan-local identity.
    DuplicateNodeId(NodeId),
    /// A node references a parent that is not present in the same tree.
    MissingParent {
        /// The child containing the invalid reference.
        node_id: NodeId,
        /// The missing parent identity.
        parent_id: NodeId,
    },
    /// A regular file or non-followed reparse point was used as a parent.
    ParentIsNotDirectory {
        /// The child whose relationship is invalid.
        node_id: NodeId,
        /// The non-directory parent identity.
        parent_id: NodeId,
    },
    /// Parent relationships contain a cycle.
    ParentCycle(NodeId),
    /// A byte or entry counter exceeded `u64`.
    CounterOverflow(NodeId),
}

/// Outcome of a cooperatively cancellable directory aggregation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AggregationStatus {
    /// Every directory was finalized.
    Complete,
    /// The caller requested cancellation at a bounded checkpoint.
    Cancelled,
}

impl fmt::Display for AggregateError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicateNodeId(node_id) => {
                write!(formatter, "duplicate node id {}", node_id.0)
            }
            Self::MissingParent { node_id, parent_id } => write!(
                formatter,
                "node {} references missing parent {}",
                node_id.0, parent_id.0
            ),
            Self::ParentIsNotDirectory { node_id, parent_id } => write!(
                formatter,
                "node {} references non-directory parent {}",
                node_id.0, parent_id.0
            ),
            Self::ParentCycle(node_id) => {
                write!(formatter, "parent cycle includes node {}", node_id.0)
            }
            Self::CounterOverflow(node_id) => {
                write!(
                    formatter,
                    "aggregate counter overflow at node {}",
                    node_id.0
                )
            }
        }
    }
}

impl std::error::Error for AggregateError {}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum AllocationKnowledge {
    Known(u64),
    Unknown,
}

#[derive(Debug, Default)]
struct PhysicalAccumulator {
    identities: HashMap<FileIdentity, AllocationKnowledge>,
    known_identity_total: u64,
    anonymous_known_total: u64,
    unknown_identity_count: u64,
    anonymous_unknown_count: u64,
    anonymous_unique_count: u64,
    coverage_incomplete: bool,
}

impl PhysicalAccumulator {
    fn from_file(node: &FileSystemNode) -> Result<Self, AggregateError> {
        let mut accumulator = Self::default();
        let knowledge = node
            .allocated_size
            .map(AllocationKnowledge::Known)
            .unwrap_or(AllocationKnowledge::Unknown);

        if let Some(identity) = node.file_id {
            accumulator.insert_identity(identity, knowledge, node.id)?;
        } else {
            accumulator.anonymous_unique_count = 1;
            if node.hard_link_count.unwrap_or(1) > 1 {
                accumulator.anonymous_unknown_count = 1;
            } else {
                match knowledge {
                    AllocationKnowledge::Known(bytes) => {
                        accumulator.anonymous_known_total = bytes;
                    }
                    AllocationKnowledge::Unknown => {
                        accumulator.anonymous_unknown_count = 1;
                    }
                }
            }
        }

        Ok(accumulator)
    }

    /// 将单个文件直接折叠进父目录累加器；对于全量扫描中仅出现一次的物理标识，
    /// 无需写入 `identities` 哈希表，大幅降低百万文件场景下的聚合内存与耗时。
    fn add_file(
        &mut self,
        node: &FileSystemNode,
        multi_link_identities: &HashSet<FileIdentity>,
        parent_id: NodeId,
    ) -> Result<(), AggregateError> {
        let knowledge = node
            .allocated_size
            .map(AllocationKnowledge::Known)
            .unwrap_or(AllocationKnowledge::Unknown);

        if let Some(identity) = node.file_id {
            if multi_link_identities.contains(&identity) {
                return self.insert_identity(identity, knowledge, parent_id);
            }
            self.anonymous_unique_count = self
                .anonymous_unique_count
                .checked_add(1)
                .ok_or(AggregateError::CounterOverflow(parent_id))?;
            match knowledge {
                AllocationKnowledge::Known(bytes) => {
                    self.anonymous_known_total = self
                        .anonymous_known_total
                        .checked_add(bytes)
                        .ok_or(AggregateError::CounterOverflow(parent_id))?;
                }
                AllocationKnowledge::Unknown => {
                    self.anonymous_unknown_count = self
                        .anonymous_unknown_count
                        .checked_add(1)
                        .ok_or(AggregateError::CounterOverflow(parent_id))?;
                }
            }
            return Ok(());
        }

        self.anonymous_unique_count = self
            .anonymous_unique_count
            .checked_add(1)
            .ok_or(AggregateError::CounterOverflow(parent_id))?;
        if node.hard_link_count.unwrap_or(1) > 1 {
            self.anonymous_unknown_count = self
                .anonymous_unknown_count
                .checked_add(1)
                .ok_or(AggregateError::CounterOverflow(parent_id))?;
        } else {
            match knowledge {
                AllocationKnowledge::Known(bytes) => {
                    self.anonymous_known_total = self
                        .anonymous_known_total
                        .checked_add(bytes)
                        .ok_or(AggregateError::CounterOverflow(parent_id))?;
                }
                AllocationKnowledge::Unknown => {
                    self.anonymous_unknown_count = self
                        .anonymous_unknown_count
                        .checked_add(1)
                        .ok_or(AggregateError::CounterOverflow(parent_id))?;
                }
            }
        }
        Ok(())
    }

    fn insert_identity(
        &mut self,
        identity: FileIdentity,
        incoming: AllocationKnowledge,
        node_id: NodeId,
    ) -> Result<(), AggregateError> {
        let existing = self.identities.get(&identity).copied();
        let merged = match (existing, incoming) {
            (None, value) => value,
            (Some(AllocationKnowledge::Known(left)), AllocationKnowledge::Known(right))
                if left == right =>
            {
                AllocationKnowledge::Known(left)
            }
            (Some(_), _) => AllocationKnowledge::Unknown,
        };

        if existing == Some(merged) {
            return Ok(());
        }

        if let Some(previous) = existing {
            match previous {
                AllocationKnowledge::Known(bytes) => {
                    self.known_identity_total = self
                        .known_identity_total
                        .checked_sub(bytes)
                        .ok_or(AggregateError::CounterOverflow(node_id))?;
                }
                AllocationKnowledge::Unknown => {
                    self.unknown_identity_count = self
                        .unknown_identity_count
                        .checked_sub(1)
                        .ok_or(AggregateError::CounterOverflow(node_id))?;
                }
            }
        }

        match merged {
            AllocationKnowledge::Known(bytes) => {
                self.known_identity_total = self
                    .known_identity_total
                    .checked_add(bytes)
                    .ok_or(AggregateError::CounterOverflow(node_id))?;
            }
            AllocationKnowledge::Unknown => {
                self.unknown_identity_count = self
                    .unknown_identity_count
                    .checked_add(1)
                    .ok_or(AggregateError::CounterOverflow(node_id))?;
            }
        }
        self.identities.insert(identity, merged);
        Ok(())
    }

    fn merge(&mut self, mut other: Self, node_id: NodeId) -> Result<(), AggregateError> {
        self.anonymous_known_total = self
            .anonymous_known_total
            .checked_add(other.anonymous_known_total)
            .ok_or(AggregateError::CounterOverflow(node_id))?;
        self.anonymous_unknown_count = self
            .anonymous_unknown_count
            .checked_add(other.anonymous_unknown_count)
            .ok_or(AggregateError::CounterOverflow(node_id))?;
        self.anonymous_unique_count = self
            .anonymous_unique_count
            .checked_add(other.anonymous_unique_count)
            .ok_or(AggregateError::CounterOverflow(node_id))?;
        self.coverage_incomplete |= other.coverage_incomplete;

        if self.identities.len() < other.identities.len() {
            std::mem::swap(&mut self.identities, &mut other.identities);
            std::mem::swap(
                &mut self.known_identity_total,
                &mut other.known_identity_total,
            );
            std::mem::swap(
                &mut self.unknown_identity_count,
                &mut other.unknown_identity_count,
            );
        }

        for (identity, knowledge) in other.identities {
            self.insert_identity(identity, knowledge, node_id)?;
        }
        Ok(())
    }

    fn known_total(&self, node_id: NodeId) -> Result<u64, AggregateError> {
        self.known_identity_total
            .checked_add(self.anonymous_known_total)
            .ok_or(AggregateError::CounterOverflow(node_id))
    }

    fn unknown_count(&self, node_id: NodeId) -> Result<u64, AggregateError> {
        self.unknown_identity_count
            .checked_add(self.anonymous_unknown_count)
            .ok_or(AggregateError::CounterOverflow(node_id))
    }

    fn unique_count(&self, node_id: NodeId) -> Result<u64, AggregateError> {
        u64::try_from(self.identities.len())
            .ok()
            .and_then(|identity_count| identity_count.checked_add(self.anonymous_unique_count))
            .ok_or(AggregateError::CounterOverflow(node_id))
    }

    fn exact_total(&self, node_id: NodeId) -> Result<Option<u64>, AggregateError> {
        if self.coverage_incomplete || self.unknown_count(node_id)? != 0 {
            Ok(None)
        } else {
            self.known_total(node_id).map(Some)
        }
    }
}

/// Aggregate non-overlapping file nodes while counting a physical hard-linked file once.
///
/// Directory nodes are ignored because their values may already contain descendant totals.
pub fn aggregate_files(nodes: &[FileSystemNode]) -> SizeSummary {
    let mut logical_size = 0_u64;
    let mut file_count = 0_u64;
    let mut overflowed = false;
    let mut accumulator = PhysicalAccumulator::default();

    for node in nodes.iter().filter(|node| node.node_type == NodeType::File) {
        logical_size = logical_size
            .checked_add(node.logical_size)
            .unwrap_or_else(|| {
                overflowed = true;
                u64::MAX
            });
        file_count = file_count.checked_add(1).unwrap_or_else(|| {
            overflowed = true;
            u64::MAX
        });

        match PhysicalAccumulator::from_file(node).and_then(|file| accumulator.merge(file, node.id))
        {
            Ok(()) => {}
            Err(AggregateError::CounterOverflow(_)) => overflowed = true,
            Err(_) => unreachable!("a file-only aggregate has no structural errors"),
        }
    }

    let sentinel = NodeId(0);
    let known_allocated_size = accumulator.known_total(sentinel).unwrap_or_else(|_| {
        overflowed = true;
        u64::MAX
    });
    let unknown_allocation_count = accumulator.unknown_count(sentinel).unwrap_or_else(|_| {
        overflowed = true;
        u64::MAX
    });
    let unique_file_count = accumulator.unique_count(sentinel).unwrap_or_else(|_| {
        overflowed = true;
        u64::MAX
    });
    let allocated_size =
        (!overflowed && unknown_allocation_count == 0).then_some(known_allocated_size);

    SizeSummary {
        logical_size,
        allocated_size,
        known_allocated_size,
        unknown_allocation_count,
        file_count,
        unique_file_count,
        overflowed,
    }
}

/// Aggregate every directory in-place from its direct children.
///
/// Logical size and file counts include every visible hard-link path. Allocated size counts one
/// contribution per [`FileIdentity`] in each directory subtree. It remains `None` when identity,
/// allocation, subtree coverage, or arithmetic is not sufficiently reliable for an exact value.
pub fn aggregate_directories(nodes: &mut [FileSystemNode]) -> Result<(), AggregateError> {
    match aggregate_directories_cancellable(nodes, || false)? {
        AggregationStatus::Complete => Ok(()),
        AggregationStatus::Cancelled => unreachable!("the non-cancellable wrapper never cancels"),
    }
}

/// Aggregate directories while checking `should_cancel` between bounded units of work.
///
/// When cancellation wins, callers must treat any already-updated directory values as partial and
/// must not publish them as a completed tree.
pub fn aggregate_directories_cancellable(
    nodes: &mut [FileSystemNode],
    mut should_cancel: impl FnMut() -> bool,
) -> Result<AggregationStatus, AggregateError> {
    let mut sequential_ids = true;
    for (index, node) in nodes.iter().enumerate() {
        if should_cancel() {
            return Ok(AggregationStatus::Cancelled);
        }
        if u64::try_from(index)
            .ok()
            .and_then(|value| value.checked_add(1))
            != Some(node.id.0)
        {
            sequential_ids = false;
            break;
        }
    }
    let index_by_id = if sequential_ids {
        None
    } else {
        let mut map = HashMap::<NodeId, usize>::with_capacity(nodes.len());
        for (index, node) in nodes.iter().enumerate() {
            if should_cancel() {
                return Ok(AggregationStatus::Cancelled);
            }
            if map.insert(node.id, index).is_some() {
                return Err(AggregateError::DuplicateNodeId(node.id));
            }
        }
        Some(map)
    };

    let mut children = vec![Vec::<usize>::new(); nodes.len()];
    let mut observed_file_ids = Vec::<FileIdentity>::new();
    for (index, node) in nodes.iter().enumerate() {
        if should_cancel() {
            return Ok(AggregationStatus::Cancelled);
        }
        if node.node_type == NodeType::File {
            if let Some(identity) = node.file_id {
                observed_file_ids.push(identity);
            }
        }
        let Some(parent_id) = node.parent_id else {
            continue;
        };
        let parent_index = if let Some(map) = &index_by_id {
            map.get(&parent_id).copied()
        } else {
            parent_id
                .0
                .checked_sub(1)
                .and_then(|value| usize::try_from(value).ok())
                .filter(|&idx| idx < nodes.len())
        };
        let Some(parent_index) = parent_index else {
            return Err(AggregateError::MissingParent {
                node_id: node.id,
                parent_id,
            });
        };
        if nodes[parent_index].node_type != NodeType::Directory {
            return Err(AggregateError::ParentIsNotDirectory {
                node_id: node.id,
                parent_id,
            });
        }
        children[parent_index].push(index);
    }
    drop(index_by_id);

    // 仅追踪在整个扫描结果中出现至少两次的 FileIdentity（真正的硬链接候选），
    // 单次出现的物理文件直接计入匿名统计，避免百万文件各自构造哈希表。
    observed_file_ids.sort_unstable();
    let mut multi_link_identities = HashSet::<FileIdentity>::new();
    for pair in observed_file_ids.windows(2) {
        if should_cancel() {
            return Ok(AggregationStatus::Cancelled);
        }
        if pair[0] == pair[1] {
            multi_link_identities.insert(pair[0]);
        }
    }
    drop(observed_file_ids);

    let mut visit_state = vec![0_u8; nodes.len()];
    let mut postorder = Vec::<usize>::with_capacity(nodes.len());
    for start in 0..nodes.len() {
        if should_cancel() {
            return Ok(AggregationStatus::Cancelled);
        }
        if visit_state[start] != 0 {
            continue;
        }
        let mut stack = vec![(start, false)];
        while let Some((index, exiting)) = stack.pop() {
            if should_cancel() {
                return Ok(AggregationStatus::Cancelled);
            }
            if exiting {
                visit_state[index] = 2;
                if nodes[index].node_type == NodeType::Directory {
                    postorder.push(index);
                }
                continue;
            }
            match visit_state[index] {
                2 => continue,
                1 => return Err(AggregateError::ParentCycle(nodes[index].id)),
                _ => {}
            }
            visit_state[index] = 1;
            stack.push((index, true));
            for &child in children[index].iter().rev() {
                if visit_state[child] == 1 {
                    return Err(AggregateError::ParentCycle(nodes[child].id));
                }
                if visit_state[child] == 0 {
                    stack.push((child, false));
                }
            }
        }
    }

    let mut physical = (0..nodes.len())
        .map(|_| None::<PhysicalAccumulator>)
        .collect::<Vec<_>>();
    for index in postorder {
        if should_cancel() {
            return Ok(AggregationStatus::Cancelled);
        }
        debug_assert_eq!(nodes[index].node_type, NodeType::Directory);

        let node_id = nodes[index].id;
        let mut logical_size = 0_u64;
        let mut file_count = 0_u64;
        let mut directory_count = 0_u64;
        let mut accumulator = PhysicalAccumulator::default();
        let mut descendant_incomplete = false;

        for &child_index in &children[index] {
            if should_cancel() {
                return Ok(AggregationStatus::Cancelled);
            }
            let child = &nodes[child_index];
            match child.node_type {
                NodeType::File => {
                    logical_size = logical_size
                        .checked_add(child.logical_size)
                        .ok_or(AggregateError::CounterOverflow(node_id))?;
                    file_count = file_count
                        .checked_add(1)
                        .ok_or(AggregateError::CounterOverflow(node_id))?;
                    accumulator.add_file(child, &multi_link_identities, node_id)?;
                }
                NodeType::Directory => {
                    logical_size = logical_size
                        .checked_add(child.logical_size)
                        .ok_or(AggregateError::CounterOverflow(node_id))?;
                    file_count = file_count
                        .checked_add(child.file_count)
                        .ok_or(AggregateError::CounterOverflow(node_id))?;
                    directory_count = directory_count
                        .checked_add(1)
                        .and_then(|count| count.checked_add(child.directory_count))
                        .ok_or(AggregateError::CounterOverflow(node_id))?;
                    if let Some(child_physical) = physical[child_index].take() {
                        accumulator.merge(child_physical, node_id)?;
                    }
                }
                NodeType::ReparsePoint => {}
            }
            descendant_incomplete |= !matches!(
                child.scan_state,
                ScanState::Complete | ScanState::LinkNotFollowed
            );
        }

        if !matches!(nodes[index].scan_state, ScanState::Complete) || descendant_incomplete {
            accumulator.coverage_incomplete = true;
        }
        if descendant_incomplete && matches!(nodes[index].scan_state, ScanState::Complete) {
            nodes[index].scan_state = ScanState::DescendantIncomplete;
        }
        nodes[index].logical_size = logical_size;
        nodes[index].file_count = file_count;
        nodes[index].directory_count = directory_count;
        nodes[index].allocated_size = accumulator.exact_total(node_id)?;
        physical[index] = Some(accumulator);
    }

    Ok(AggregationStatus::Complete)
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;
    use std::path::PathBuf;

    use super::*;
    use crate::{NodeId, ScanState};

    fn file(
        id: u64,
        logical: u64,
        allocated: Option<u64>,
        identity: FileIdentity,
    ) -> FileSystemNode {
        FileSystemNode {
            id: NodeId(id),
            parent_id: None,
            path: PathBuf::from(format!("synthetic-{id}")),
            name: format!("synthetic-{id}").into(),
            node_type: NodeType::File,
            logical_size: logical,
            allocated_size: allocated,
            storage_flags: None,
            file_count: 1,
            directory_count: 0,
            modified_at: None,
            created_at: None,
            file_id: Some(identity),
            hard_link_count: Some(2),
            reparse_tag: None,
            extension: None,
            category: None,
            scan_state: ScanState::Complete,
        }
    }

    fn tree_node(
        id: u64,
        parent: Option<u64>,
        node_type: NodeType,
        logical: u64,
        allocated: Option<u64>,
        identity: Option<FileIdentity>,
        scan_state: ScanState,
    ) -> FileSystemNode {
        FileSystemNode {
            id: NodeId(id),
            parent_id: parent.map(NodeId),
            path: PathBuf::from(format!("node-{id}")),
            name: OsString::from(format!("node-{id}")),
            node_type,
            logical_size: logical,
            allocated_size: allocated,
            storage_flags: None,
            file_count: u64::from(node_type == NodeType::File),
            directory_count: 0,
            modified_at: None,
            created_at: None,
            file_id: identity,
            hard_link_count: identity.map(|_| 2),
            reparse_tag: None,
            extension: None,
            category: None,
            scan_state,
        }
    }

    fn node(nodes: &[FileSystemNode], id: u64) -> &FileSystemNode {
        nodes.iter().find(|node| node.id == NodeId(id)).unwrap()
    }

    #[test]
    fn hard_links_count_logically_at_each_path_but_allocate_once() {
        let identity = FileIdentity {
            volume_serial: 7,
            file_index: 42,
        };
        let summary = aggregate_files(&[
            file(1, 1_000, Some(1_024), identity),
            file(2, 1_000, Some(1_024), identity),
        ]);

        assert_eq!(summary.logical_size, 2_000);
        assert_eq!(summary.allocated_size, Some(1_024));
        assert_eq!(summary.known_allocated_size, 1_024);
        assert_eq!(summary.unknown_allocation_count, 0);
        assert_eq!(summary.file_count, 2);
        assert_eq!(summary.unique_file_count, 1);
        assert!(!summary.overflowed);
    }

    #[test]
    fn allocation_unknown_is_order_independent_for_one_identity() {
        let identity = FileIdentity {
            volume_serial: 7,
            file_index: 42,
        };
        let known = file(1, 1_000, Some(1_024), identity);
        let unknown = file(2, 1_000, None, identity);

        let forward = aggregate_files(&[known.clone(), unknown.clone()]);
        let reverse = aggregate_files(&[unknown, known]);

        assert_eq!(forward, reverse);
        assert_eq!(forward.allocated_size, None);
        assert_eq!(forward.unknown_allocation_count, 1);
    }

    #[test]
    fn conflicting_allocation_for_one_identity_is_unknown_in_every_order() {
        let identity = FileIdentity {
            volume_serial: 7,
            file_index: 42,
        };
        let first = file(1, 1_000, Some(1_024), identity);
        let second = file(2, 1_000, Some(2_048), identity);

        let forward = aggregate_files(&[first.clone(), second.clone()]);
        let reverse = aggregate_files(&[second, first]);

        assert_eq!(forward, reverse);
        assert_eq!(forward.allocated_size, None);
        assert_eq!(forward.unknown_allocation_count, 1);
    }

    #[test]
    fn missing_identity_for_reported_hard_link_preserves_unknown() {
        let mut anonymous = tree_node(
            1,
            None,
            NodeType::File,
            4_096,
            Some(4_096),
            None,
            ScanState::Complete,
        );
        anonymous.hard_link_count = Some(2);

        let summary = aggregate_files(&[anonymous]);

        assert_eq!(summary.logical_size, 4_096);
        assert_eq!(summary.known_allocated_size, 0);
        assert_eq!(summary.allocated_size, None);
        assert_eq!(summary.unknown_allocation_count, 1);
    }

    #[test]
    fn directories_deduplicate_hard_links_within_each_subtree() {
        let identity = FileIdentity {
            volume_serial: 9,
            file_index: 77,
        };
        let mut nodes = vec![
            tree_node(
                5,
                Some(3),
                NodeType::File,
                1_000,
                Some(1_024),
                Some(identity),
                ScanState::Complete,
            ),
            tree_node(
                1,
                None,
                NodeType::Directory,
                99,
                Some(99),
                None,
                ScanState::Complete,
            ),
            tree_node(
                2,
                Some(1),
                NodeType::Directory,
                0,
                Some(0),
                None,
                ScanState::Complete,
            ),
            tree_node(
                4,
                Some(2),
                NodeType::File,
                1_000,
                Some(1_024),
                Some(identity),
                ScanState::Complete,
            ),
            tree_node(
                3,
                Some(1),
                NodeType::Directory,
                0,
                Some(0),
                None,
                ScanState::Complete,
            ),
        ];

        aggregate_directories(&mut nodes).unwrap();

        assert_eq!(node(&nodes, 2).logical_size, 1_000);
        assert_eq!(node(&nodes, 2).allocated_size, Some(1_024));
        assert_eq!(node(&nodes, 3).allocated_size, Some(1_024));
        assert_eq!(node(&nodes, 1).logical_size, 2_000);
        assert_eq!(node(&nodes, 1).allocated_size, Some(1_024));
        assert_eq!(node(&nodes, 1).file_count, 2);
        assert_eq!(node(&nodes, 1).directory_count, 2);
    }

    #[test]
    fn unknown_allocation_and_incomplete_coverage_propagate_to_ancestors() {
        let identity = FileIdentity {
            volume_serial: 3,
            file_index: 8,
        };
        let mut nodes = vec![
            tree_node(
                1,
                None,
                NodeType::Directory,
                0,
                Some(0),
                None,
                ScanState::Complete,
            ),
            tree_node(
                2,
                Some(1),
                NodeType::Directory,
                0,
                None,
                None,
                ScanState::AccessDenied,
            ),
            tree_node(
                3,
                Some(1),
                NodeType::File,
                5,
                None,
                Some(identity),
                ScanState::Complete,
            ),
        ];

        aggregate_directories(&mut nodes).unwrap();

        assert_eq!(node(&nodes, 1).logical_size, 5);
        assert_eq!(node(&nodes, 1).allocated_size, None);
        assert_eq!(node(&nodes, 1).scan_state, ScanState::DescendantIncomplete);
        assert_eq!(node(&nodes, 2).allocated_size, None);
    }

    #[test]
    fn deep_tree_aggregates_iteratively_without_recursion() {
        const DEPTH: u64 = 2_048;
        let mut nodes = Vec::new();
        for id in 1..=DEPTH {
            nodes.push(tree_node(
                id,
                (id > 1).then_some(id - 1),
                NodeType::Directory,
                0,
                Some(0),
                None,
                ScanState::Complete,
            ));
        }
        nodes.push(tree_node(
            DEPTH + 1,
            Some(DEPTH),
            NodeType::File,
            1,
            Some(4_096),
            None,
            ScanState::Complete,
        ));

        aggregate_directories(&mut nodes).unwrap();

        assert_eq!(node(&nodes, 1).logical_size, 1);
        assert_eq!(node(&nodes, 1).file_count, 1);
        assert_eq!(node(&nodes, 1).directory_count, DEPTH - 1);
        assert_eq!(node(&nodes, 1).allocated_size, Some(4_096));
    }

    #[test]
    fn wide_tree_counts_every_visible_file() {
        const WIDTH: u64 = 4_096;
        let mut nodes = vec![tree_node(
            1,
            None,
            NodeType::Directory,
            0,
            Some(0),
            None,
            ScanState::Complete,
        )];
        for id in 2..=WIDTH + 1 {
            nodes.push(tree_node(
                id,
                Some(1),
                NodeType::File,
                2,
                Some(4_096),
                None,
                ScanState::Complete,
            ));
        }

        aggregate_directories(&mut nodes).unwrap();

        assert_eq!(nodes[0].logical_size, WIDTH * 2);
        assert_eq!(nodes[0].file_count, WIDTH);
        assert_eq!(nodes[0].allocated_size, Some(WIDTH * 4_096));
    }

    #[test]
    fn malformed_parent_graph_is_rejected() {
        let mut missing = vec![tree_node(
            1,
            Some(99),
            NodeType::File,
            1,
            Some(1),
            None,
            ScanState::Complete,
        )];
        assert!(matches!(
            aggregate_directories(&mut missing),
            Err(AggregateError::MissingParent { .. })
        ));

        let mut cycle = vec![
            tree_node(
                1,
                Some(2),
                NodeType::Directory,
                0,
                Some(0),
                None,
                ScanState::Complete,
            ),
            tree_node(
                2,
                Some(1),
                NodeType::Directory,
                0,
                Some(0),
                None,
                ScanState::Complete,
            ),
        ];
        assert!(matches!(
            aggregate_directories(&mut cycle),
            Err(AggregateError::ParentCycle(_))
        ));
    }

    #[test]
    fn cancellable_aggregation_checks_between_units() {
        let mut nodes = vec![tree_node(
            1,
            None,
            NodeType::Directory,
            0,
            Some(0),
            None,
            ScanState::Complete,
        )];
        for id in 2..=100 {
            nodes.push(tree_node(
                id,
                Some(1),
                NodeType::File,
                1,
                Some(1),
                None,
                ScanState::Complete,
            ));
        }
        let mut checks = 0_u64;
        let status = aggregate_directories_cancellable(&mut nodes, || {
            checks += 1;
            checks > 10
        })
        .unwrap();

        assert_eq!(status, AggregationStatus::Cancelled);
        assert_eq!(nodes[0].logical_size, 0);
    }
}
