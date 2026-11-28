//! Deterministic comparison of two in-memory snapshot values.

use std::collections::BTreeMap;

use fs_model::NodeId;

use crate::{Snapshot, SnapshotNode};

/// User-visible node change classification.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NodeChangeKind {
    /// Node appears only in the later snapshot.
    Added,
    /// Node appears only in the earlier snapshot.
    Removed,
    /// Logical size increased.
    Grown,
    /// Logical size decreased.
    Shrunk,
    /// Observed values are equal.
    Unchanged,
    /// At least one observation was incomplete.
    Indeterminate,
}

/// One stable-node comparison result.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NodeChange {
    /// Stable node identity.
    pub node_id: NodeId,
    /// Classification.
    pub kind: NodeChangeKind,
    /// Signed logical byte change when it can be determined.
    pub logical_delta: Option<i128>,
    /// Earlier observation when present.
    pub before: Option<SnapshotNode>,
    /// Later observation when present.
    pub after: Option<SnapshotNode>,
}

/// Compare snapshots using stable node IDs and deterministic ordering.
pub fn compare_snapshots(before: &Snapshot, after: &Snapshot) -> Vec<NodeChange> {
    let before_by_id = before
        .nodes
        .iter()
        .map(|node| (node.node_id, node))
        .collect::<BTreeMap<_, _>>();
    let after_by_id = after
        .nodes
        .iter()
        .map(|node| (node.node_id, node))
        .collect::<BTreeMap<_, _>>();
    let mut ids = before_by_id
        .keys()
        .chain(after_by_id.keys())
        .copied()
        .collect::<Vec<_>>();
    ids.sort_unstable();
    ids.dedup();

    ids.into_iter()
        .map(|node_id| {
            let before_node = before_by_id.get(&node_id).copied();
            let after_node = after_by_id.get(&node_id).copied();
            let (kind, logical_delta) = classify(before_node, after_node);
            NodeChange {
                node_id,
                kind,
                logical_delta,
                before: before_node.cloned(),
                after: after_node.cloned(),
            }
        })
        .collect()
}

fn classify(
    before: Option<&SnapshotNode>,
    after: Option<&SnapshotNode>,
) -> (NodeChangeKind, Option<i128>) {
    match (before, after) {
        (Some(before), Some(after))
            if !before.observation_complete || !after.observation_complete =>
        {
            (NodeChangeKind::Indeterminate, None)
        }
        (Some(before), Some(after)) => {
            let delta = i128::from(after.logical_size) - i128::from(before.logical_size);
            let kind = match delta.cmp(&0) {
                std::cmp::Ordering::Greater => NodeChangeKind::Grown,
                std::cmp::Ordering::Less => NodeChangeKind::Shrunk,
                std::cmp::Ordering::Equal => NodeChangeKind::Unchanged,
            };
            (kind, Some(delta))
        }
        (None, Some(after)) if after.observation_complete => {
            (NodeChangeKind::Added, Some(i128::from(after.logical_size)))
        }
        (Some(before), None) if before.observation_complete => (
            NodeChangeKind::Removed,
            Some(-i128::from(before.logical_size)),
        ),
        _ => (NodeChangeKind::Indeterminate, None),
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::SnapshotId;

    fn node(id: u64, bytes: u64, complete: bool) -> SnapshotNode {
        SnapshotNode {
            node_id: NodeId(id),
            parent_id: None,
            path: PathBuf::from(format!("synthetic-{id}")),
            logical_size: bytes,
            allocated_size: Some(bytes),
            file_count: 1,
            observation_complete: complete,
        }
    }

    fn snapshot(id: u64, nodes: Vec<SnapshotNode>) -> Snapshot {
        Snapshot {
            id: SnapshotId(id),
            volume_id: "synthetic".into(),
            captured_at_unix_ms: i64::try_from(id).expect("test snapshot id fits in i64"),
            total_bytes: 1_000,
            available_bytes: 500,
            nodes,
        }
    }

    #[test]
    fn distinguishes_growth_removal_and_addition() {
        let changes = compare_snapshots(
            &snapshot(1, vec![node(1, 10, true), node(2, 20, true)]),
            &snapshot(2, vec![node(1, 15, true), node(3, 30, true)]),
        );

        assert_eq!(changes[0].kind, NodeChangeKind::Grown);
        assert_eq!(changes[0].logical_delta, Some(5));
        assert_eq!(changes[1].kind, NodeChangeKind::Removed);
        assert_eq!(changes[2].kind, NodeChangeKind::Added);
    }

    #[test]
    fn incomplete_observation_is_not_reported_as_a_definite_change() {
        let changes = compare_snapshots(
            &snapshot(1, vec![node(1, 10, true)]),
            &snapshot(2, vec![node(1, 20, false)]),
        );

        assert_eq!(changes[0].kind, NodeChangeKind::Indeterminate);
        assert_eq!(changes[0].logical_delta, None);
    }
}
