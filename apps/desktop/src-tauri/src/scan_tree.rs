//! 紧凑、无损、只读的扫描目录树内存索引。
//!
//! 将全量文件与目录节点保留在 Rust 侧的扁平连续数组中，避免向 WebView2 推送百万级
//! JSON 节点或在渲染进程重复克隆整棵树。对外仅提供有界、只读的视图分页与搜索查询，
//! 不接受任何渲染端传入路径，也不执行任何磁盘 I/O。

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use fs_model::{
    FileCategory, FileIdentity, FileSystemNode, NodeId, NodeType, ScanState, StorageFlags,
};
use serde::{Deserialize, Serialize};

use crate::scan_protocol::ScanNodeDto;

/// 单次视图查询允许返回的最大直接子节点数量。
pub(crate) const MAX_SCOPE_LIMIT: u32 = 1_024;
/// 单次搜索查询允许返回的最大匹配节点数量。
pub(crate) const MAX_SEARCH_LIMIT: u32 = 1_000;
/// 嵌套预览最多覆盖前 32 个子目录，每个子目录最多 16 个最大直接子项。
const MAX_NESTED_PREVIEW_DIRS: usize = 32;
const MAX_NESTED_PREVIEW_CHILDREN: usize = 16;
/// 稠密 ID 位图上限（覆盖至 16,777,216 个节点，仅占用约 2 MB 峰值内存，超出自动回退哈希集）。
const DENSE_BITMAP_MAX_ID: u64 = 16_777_216;

const FLAG_NODE_TYPE_MASK: u16 = 0b0000_0000_0000_0011;
const FLAG_SCAN_STATE_SHIFT: u16 = 2;
const FLAG_SCAN_STATE_MASK: u16 = 0b0000_0000_0001_1100;
const FLAG_HAS_PARENT: u16 = 1 << 5;
const FLAG_HAS_ALLOCATED: u16 = 1 << 6;
const FLAG_HAS_STORAGE_FLAGS: u16 = 1 << 7;
const FLAG_IS_SPARSE: u16 = 1 << 8;
const FLAG_IS_COMPRESSED: u16 = 1 << 9;
const FLAG_HAS_FILE_ID: u16 = 1 << 10;
const FLAG_HAS_HARD_LINK_COUNT: u16 = 1 << 11;
const FLAG_HAS_REPARSE_TAG: u16 = 1 << 12;
const FLAG_HAS_EXTENSION: u16 = 1 << 13;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum ScanScopeSort {
    SizeDesc,
    NameAsc,
    ModifiedDesc,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum ScanSizeMetric {
    Logical,
    Allocated,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum ScanTypeFilter {
    All,
    Files,
    Directories,
    Links,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum ScanAgeFilter {
    All,
    Week,
    Quarter,
    Year,
    Unknown,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ScanScopeRemainderDto {
    pub(crate) item_count: u32,
    pub(crate) logical_bytes: String,
    pub(crate) allocated_bytes: Option<String>,
    pub(crate) file_count: String,
    pub(crate) directory_count: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ScanNestedChildrenDto {
    pub(crate) parent_id: String,
    pub(crate) children: Vec<ScanNodeDto>,
    pub(crate) total_children: u32,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ScanScopeResponse {
    pub(crate) task_id: String,
    pub(crate) node_id: String,
    pub(crate) ancestors: Vec<ScanNodeDto>,
    pub(crate) children: Vec<ScanNodeDto>,
    pub(crate) offset: u32,
    pub(crate) total_children: u32,
    pub(crate) total_matching_children: u32,
    pub(crate) has_more: bool,
    pub(crate) remainder: Option<ScanScopeRemainderDto>,
    pub(crate) nested_children: Vec<ScanNestedChildrenDto>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ScanSearchResponse {
    pub(crate) task_id: String,
    pub(crate) matches: Vec<ScanNodeDto>,
    pub(crate) total_matches: u32,
    pub(crate) truncated: bool,
}

pub(crate) struct ScanScopeQuery {
    pub(crate) node_id: u64,
    pub(crate) offset: u32,
    pub(crate) limit: u32,
    pub(crate) sort: ScanScopeSort,
    pub(crate) size_metric: ScanSizeMetric,
    pub(crate) type_filter: ScanTypeFilter,
    pub(crate) age_filter: ScanAgeFilter,
    pub(crate) now_ms: u64,
    pub(crate) include_nested_preview: bool,
}

pub(crate) struct ScanSearchQuery<'a> {
    pub(crate) query: &'a str,
    pub(crate) type_filter: ScanTypeFilter,
    pub(crate) age_filter: ScanAgeFilter,
    pub(crate) now_ms: u64,
    pub(crate) limit: u32,
}

#[derive(Clone, Debug)]
struct CompactNode {
    id: u64,
    parent_id: u64,
    logical_size: u64,
    allocated_size: u64,
    file_count: u64,
    directory_count: u64,
    file_index: u128,
    modified_at: Option<SystemTime>,
    created_at: Option<SystemTime>,
    parent_index: u32,
    name_offset: u32,
    name_len: u32,
    ext_offset: u32,
    hard_link_count: u32,
    reparse_tag: u32,
    children_start: u32,
    children_len: u32,
    ext_len: u16,
    volume_serial_idx: u16,
    flags: u16,
    category: Option<FileCategory>,
}

impl CompactNode {
    fn node_type(&self) -> NodeType {
        match self.flags & FLAG_NODE_TYPE_MASK {
            0 => NodeType::File,
            1 => NodeType::Directory,
            _ => NodeType::ReparsePoint,
        }
    }

    #[cfg(test)]
    fn set_node_type(&mut self, node_type: NodeType) {
        let bits = match node_type {
            NodeType::File => 0,
            NodeType::Directory => 1,
            NodeType::ReparsePoint => 2,
        };
        self.flags = (self.flags & !FLAG_NODE_TYPE_MASK) | bits;
    }

    fn has_parent(&self) -> bool {
        self.flags & FLAG_HAS_PARENT != 0
    }

    fn parent_id(&self) -> Option<NodeId> {
        self.has_parent().then_some(NodeId(self.parent_id))
    }

    fn allocated_size(&self) -> Option<u64> {
        (self.flags & FLAG_HAS_ALLOCATED != 0).then_some(self.allocated_size)
    }

    fn storage_flags(&self) -> Option<StorageFlags> {
        (self.flags & FLAG_HAS_STORAGE_FLAGS != 0).then_some(StorageFlags {
            sparse: self.flags & FLAG_IS_SPARSE != 0,
            compressed: self.flags & FLAG_IS_COMPRESSED != 0,
        })
    }

    fn hard_link_count(&self) -> Option<u32> {
        (self.flags & FLAG_HAS_HARD_LINK_COUNT != 0).then_some(self.hard_link_count)
    }

    fn reparse_tag(&self) -> Option<u32> {
        (self.flags & FLAG_HAS_REPARSE_TAG != 0).then_some(self.reparse_tag)
    }

    fn scan_state_code(&self) -> u16 {
        (self.flags & FLAG_SCAN_STATE_MASK) >> FLAG_SCAN_STATE_SHIFT
    }

    fn scan_state(&self, incomplete_details: &HashMap<u64, String>) -> ScanState {
        match self.scan_state_code() {
            0 => ScanState::Complete,
            1 => ScanState::AccessDenied,
            2 => ScanState::LinkNotFollowed,
            3 => ScanState::Disappeared,
            4 => ScanState::ChangedDuringScan,
            5 => ScanState::DescendantIncomplete,
            _ => ScanState::Incomplete(
                incomplete_details
                    .get(&self.id)
                    .cloned()
                    .unwrap_or_default(),
            ),
        }
    }

    fn file_id(&self, volume_serials: &[u64]) -> Option<FileIdentity> {
        if self.flags & FLAG_HAS_FILE_ID == 0 {
            return None;
        }
        let volume_serial = *volume_serials.get(usize::from(self.volume_serial_idx))?;
        Some(FileIdentity {
            volume_serial,
            file_index: self.file_index,
        })
    }
}

/// 线程独占的扫描树构建器：在扫描期间以零锁方式连续追加节点，终态时一次性完成校验与 CSR 索引。
#[derive(Clone, Debug, Default)]
pub(crate) struct ScanTreeBuilder {
    nodes: Vec<CompactNode>,
    name_arena: Vec<u16>,
    volume_serials: Vec<u64>,
    root_path: Option<PathBuf>,
    incomplete_details: HashMap<u64, String>,
    path_overrides: HashMap<u64, PathBuf>,
    seen_bitmap: Vec<u64>,
    seen_overflow: HashSet<u64>,
    duplicate_detected: bool,
}

impl ScanTreeBuilder {
    pub(crate) fn insert(&mut self, node: &FileSystemNode) -> Result<(), &'static str> {
        if !self.mark_id_seen(node.id.0) {
            self.duplicate_detected = true;
            return Err("扫描节点标识重复，不能建立安全索引。");
        }

        let name_offset =
            u32::try_from(self.name_arena.len()).map_err(|_| "扫描名称缓冲区超出容量上限。")?;
        let wide_name_start = self.name_arena.len();
        self.name_arena.extend(node.name.encode_wide());
        let name_len = u32::try_from(self.name_arena.len() - wide_name_start)
            .map_err(|_| "单个节点名称超出容量上限。")?;

        let (ext_offset, ext_len, has_extension) = if let Some(extension) = &node.extension {
            let offset =
                u32::try_from(self.name_arena.len()).map_err(|_| "扫描名称缓冲区超出容量上限。")?;
            let start = self.name_arena.len();
            self.name_arena.extend(extension.encode_wide());
            let len = u16::try_from(self.name_arena.len() - start)
                .map_err(|_| "扩展名长度超出容量上限。")?;
            (offset, len, true)
        } else {
            (0, 0, false)
        };

        let mut flags = match node.node_type {
            NodeType::File => 0_u16,
            NodeType::Directory => 1_u16,
            NodeType::ReparsePoint => 2_u16,
        };
        let state_code: u16 = match &node.scan_state {
            ScanState::Complete => 0,
            ScanState::AccessDenied => 1,
            ScanState::LinkNotFollowed => 2,
            ScanState::Disappeared => 3,
            ScanState::ChangedDuringScan => 4,
            ScanState::DescendantIncomplete => 5,
            ScanState::Incomplete(detail) => {
                self.incomplete_details.insert(node.id.0, detail.clone());
                6
            }
        };
        flags |= (state_code << FLAG_SCAN_STATE_SHIFT) & FLAG_SCAN_STATE_MASK;
        if node.parent_id.is_some() {
            flags |= FLAG_HAS_PARENT;
        }
        if node.allocated_size.is_some() {
            flags |= FLAG_HAS_ALLOCATED;
        }
        if let Some(storage_flags) = node.storage_flags {
            flags |= FLAG_HAS_STORAGE_FLAGS;
            if storage_flags.sparse {
                flags |= FLAG_IS_SPARSE;
            }
            if storage_flags.compressed {
                flags |= FLAG_IS_COMPRESSED;
            }
        }
        let (volume_serial_idx, file_index) = if let Some(identity) = node.file_id {
            flags |= FLAG_HAS_FILE_ID;
            let idx = self.intern_volume_serial(identity.volume_serial)?;
            (idx, identity.file_index)
        } else {
            (0, 0)
        };
        if node.hard_link_count.is_some() {
            flags |= FLAG_HAS_HARD_LINK_COUNT;
        }
        if node.reparse_tag.is_some() {
            flags |= FLAG_HAS_REPARSE_TAG;
        }
        if has_extension {
            flags |= FLAG_HAS_EXTENSION;
        }

        if node.parent_id.is_none() {
            if self.root_path.is_none() {
                self.root_path = Some(node.path.clone());
            } else {
                self.path_overrides.insert(node.id.0, node.path.clone());
            }
        } else if node.path.file_name() != Some(node.name.as_os_str()) {
            // 真实扫描器始终由 parent.join(name) 构造路径；仅当异常测试夹具路径与名称不同时保留覆写。
            self.path_overrides.insert(node.id.0, node.path.clone());
        }

        self.nodes.push(CompactNode {
            id: node.id.0,
            parent_id: node.parent_id.map_or(0, |id| id.0),
            logical_size: node.logical_size,
            allocated_size: node.allocated_size.unwrap_or(0),
            file_count: node.file_count,
            directory_count: node.directory_count,
            file_index,
            modified_at: node.modified_at,
            created_at: node.created_at,
            parent_index: u32::MAX,
            name_offset,
            name_len,
            ext_offset,
            hard_link_count: node.hard_link_count.unwrap_or(0),
            reparse_tag: node.reparse_tag.unwrap_or(0),
            children_start: 0,
            children_len: 0,
            ext_len,
            volume_serial_idx,
            flags,
            category: node.category,
        });
        Ok(())
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// 校验树完整性（单根、父节点存在且为目录、无环）并构建按逻辑大小降序排列的 CSR 子节点索引。
    pub(crate) fn build(
        mut self,
        expected_root_id: Option<u64>,
        strict_single_root: bool,
    ) -> Result<ScanTree, &'static str> {
        if self.duplicate_detected {
            return Err("扫描结果包含重复节点标识，已停止展示以避免错误聚合。");
        }
        // 释放仅用于构建期的去重位图。
        self.seen_bitmap = Vec::new();
        self.seen_overflow = HashSet::new();

        // 按节点 ID 排序后，真实扫描的连续 ID (1..=N) 可直接 O(1) 下标定位，零额外哈希表开销。
        self.nodes.sort_unstable_by_key(|node| node.id);
        let dense_one_based = self.nodes.iter().enumerate().all(|(idx, node)| {
            u64::try_from(idx)
                .ok()
                .and_then(|value| value.checked_add(1))
                == Some(node.id)
        });
        let id_lookup = if dense_one_based {
            None
        } else {
            let mut map = HashMap::<u64, u32>::with_capacity(self.nodes.len());
            for (idx, node) in self.nodes.iter().enumerate() {
                let idx_u32 = u32::try_from(idx).map_err(|_| "节点数量超出索引范围。")?;
                map.insert(node.id, idx_u32);
            }
            Some(map)
        };

        let node_count = self.nodes.len();
        let find_idx = |id: u64| -> Option<usize> {
            if let Some(map) = &id_lookup {
                map.get(&id).map(|&idx| idx as usize)
            } else {
                let idx = usize::try_from(id.checked_sub(1)?).ok()?;
                (idx < node_count).then_some(idx)
            }
        };

        let mut roots = Vec::<usize>::new();
        let mut child_counts = vec![0_u32; self.nodes.len()];
        for idx in 0..self.nodes.len() {
            if !self.nodes[idx].has_parent() {
                roots.push(idx);
                continue;
            }
            let parent_id = self.nodes[idx].parent_id;
            let Some(parent_idx) = find_idx(parent_id) else {
                return Err("扫描结果存在缺失的父节点，已停止展示。");
            };
            if self.nodes[parent_idx].node_type() != NodeType::Directory {
                return Err("扫描结果节点的父节点不是目录，已停止展示。");
            }
            let parent_idx_u32 = u32::try_from(parent_idx).map_err(|_| "父节点索引超出范围。")?;
            self.nodes[idx].parent_index = parent_idx_u32;
            child_counts[parent_idx] = child_counts[parent_idx]
                .checked_add(1)
                .ok_or("单个目录子节点数量超出索引上限。")?;
        }

        let root_index = if strict_single_root {
            if roots.len() != 1 {
                return Err("扫描结果必须且只能包含一个根节点，已停止展示。");
            }
            let idx = roots[0];
            let Some(expected) = expected_root_id else {
                return Err("扫描终态缺少根节点标识，已停止展示。");
            };
            if self.nodes[idx].id != expected {
                return Err("扫描终态声明的根节点与节点数据不一致。");
            }
            if self.nodes[idx].node_type() != NodeType::Directory {
                return Err("扫描根节点不是目录，已停止展示。");
            }
            Some(idx)
        } else {
            roots.first().copied()
        };

        // 三色迭代检测父链无环，避免深目录栈溢出。
        let mut colours = vec![0_u8; self.nodes.len()];
        let mut trail = Vec::<usize>::new();
        for start in 0..self.nodes.len() {
            if colours[start] == 2 {
                continue;
            }
            trail.clear();
            let mut current = Some(start);
            while let Some(idx) = current {
                match colours[idx] {
                    1 => return Err("扫描结果包含父子循环，已停止展示。"),
                    2 => break,
                    _ => {
                        colours[idx] = 1;
                        trail.push(idx);
                        let parent = self.nodes[idx].parent_index;
                        current = (parent != u32::MAX).then_some(parent as usize);
                    }
                }
            }
            for &idx in &trail {
                colours[idx] = 2;
            }
        }
        drop(colours);
        drop(trail);

        // 构建 CSR 连续子节点数组。
        let mut total_children = 0_u32;
        for (idx, &count) in child_counts.iter().enumerate() {
            self.nodes[idx].children_start = total_children;
            self.nodes[idx].children_len = count;
            total_children = total_children
                .checked_add(count)
                .ok_or("子节点总数超出索引上限。")?;
        }
        let mut write_cursors = vec![0_u32; self.nodes.len()];
        for (idx, node) in self.nodes.iter().enumerate() {
            write_cursors[idx] = node.children_start;
        }
        let mut children_indices = vec![0_u32; total_children as usize];
        for (idx, node) in self.nodes.iter().enumerate() {
            if node.parent_index == u32::MAX {
                continue;
            }
            let parent_idx = node.parent_index as usize;
            let cursor = write_cursors[parent_idx] as usize;
            children_indices[cursor] = u32::try_from(idx).map_err(|_| "节点索引超出范围。")?;
            write_cursors[parent_idx] += 1;
        }
        drop(write_cursors);
        drop(child_counts);

        let mut tree = ScanTree {
            nodes: self.nodes,
            name_arena: self.name_arena,
            volume_serials: self.volume_serials,
            root_path: self.root_path,
            root_index,
            children_indices,
            incomplete_details: self.incomplete_details,
            path_overrides: self.path_overrides,
            id_lookup,
        };

        // 对每个目录的直接子节点按默认排序（逻辑大小降序 -> 名称不区分大小写升序 -> ID 升序）预排序。
        let dir_ranges: Vec<(usize, usize)> = tree
            .nodes
            .iter()
            .filter(|node| node.children_len > 1)
            .map(|node| {
                let start = node.children_start as usize;
                (start, start + node.children_len as usize)
            })
            .collect();
        let mut children_buf = std::mem::take(&mut tree.children_indices);
        for (start, end) in dir_ranges {
            children_buf[start..end]
                .sort_unstable_by(|&a, &b| tree.compare_default_order(a as usize, b as usize));
        }
        tree.children_indices = children_buf;

        Ok(tree)
    }

    fn mark_id_seen(&mut self, id: u64) -> bool {
        if id <= DENSE_BITMAP_MAX_ID {
            let word = (id / 64) as usize;
            let bit = 1_u64 << (id % 64);
            if word >= self.seen_bitmap.len() {
                self.seen_bitmap.resize(word + 1, 0);
            }
            if self.seen_bitmap[word] & bit != 0 {
                return false;
            }
            self.seen_bitmap[word] |= bit;
            true
        } else {
            self.seen_overflow.insert(id)
        }
    }

    fn intern_volume_serial(&mut self, serial: u64) -> Result<u16, &'static str> {
        if let Some(pos) = self.volume_serials.iter().position(|&item| item == serial) {
            return u16::try_from(pos).map_err(|_| "卷序列号索引超出上限。");
        }
        let idx = u16::try_from(self.volume_serials.len()).map_err(|_| "卷序列号数量超出上限。")?;
        self.volume_serials.push(serial);
        Ok(idx)
    }
}

/// 不可变、紧凑的已扫描目录树。支持 O(1) 节点查找、按需路径重建与有界视图/搜索查询。
#[derive(Clone, Debug)]
pub(crate) struct ScanTree {
    nodes: Vec<CompactNode>,
    name_arena: Vec<u16>,
    volume_serials: Vec<u64>,
    root_path: Option<PathBuf>,
    root_index: Option<usize>,
    children_indices: Vec<u32>,
    incomplete_details: HashMap<u64, String>,
    path_overrides: HashMap<u64, PathBuf>,
    id_lookup: Option<HashMap<u64, u32>>,
}

impl ScanTree {
    #[cfg(any(test, feature = "experimental-app-map"))]
    pub(crate) fn len(&self) -> usize {
        self.nodes.len()
    }

    pub(crate) fn find_index(&self, node_id: u64) -> Option<usize> {
        if let Some(map) = &self.id_lookup {
            map.get(&node_id).map(|&idx| idx as usize)
        } else {
            let idx = usize::try_from(node_id.checked_sub(1)?).ok()?;
            self.nodes
                .get(idx)
                .filter(|node| node.id == node_id)
                .map(|_| idx)
        }
    }

    pub(crate) fn root_id(&self) -> Option<u64> {
        self.root_index.map(|idx| self.nodes[idx].id)
    }

    pub(crate) fn root_node(&self) -> Option<FileSystemNode> {
        self.root_index.map(|idx| self.reconstruct_node(idx))
    }

    pub(crate) fn get_node(&self, node_id: u64) -> Option<FileSystemNode> {
        self.find_index(node_id)
            .map(|idx| self.reconstruct_node(idx))
    }

    pub(crate) fn all_nodes(&self) -> Vec<FileSystemNode> {
        (0..self.nodes.len())
            .map(|idx| self.reconstruct_node(idx))
            .collect()
    }

    #[cfg(any(test, feature = "cleanup-basket"))]
    pub(crate) fn find_complete_node_by_path(
        &self,
        target: &std::path::Path,
    ) -> Option<FileSystemNode> {
        // 优先检查根节点（清理后复扫最常命中的范围），必要时再遍历目录节点。
        if let Some(root_idx) = self.root_index {
            let root = &self.nodes[root_idx];
            if root.scan_state_code() == 0 && self.reconstruct_path(root_idx) == target {
                return Some(self.reconstruct_node(root_idx));
            }
        }
        for idx in 0..self.nodes.len() {
            if self.nodes[idx].scan_state_code() == 0 && self.reconstruct_path(idx) == target {
                return Some(self.reconstruct_node(idx));
            }
        }
        None
    }

    /// 沿 CSR 子树迭代检查是否存在重解析点或未完整观测的后代节点（O(子树大小)）。
    #[cfg(any(test, feature = "cleanup-basket"))]
    pub(crate) fn descendant_safety_summary(&self, target_id: u64) -> (bool, bool) {
        let Some(start_idx) = self.find_index(target_id) else {
            return (false, false);
        };
        let mut has_reparse = false;
        let mut has_incomplete = false;
        let mut stack: Vec<usize> = self
            .children_slice(start_idx)
            .iter()
            .map(|&c| c as usize)
            .collect();
        while let Some(idx) = stack.pop() {
            let node = &self.nodes[idx];
            has_reparse |= node.node_type() == NodeType::ReparsePoint;
            has_incomplete |= node.scan_state_code() != 0;
            if has_reparse && has_incomplete {
                break;
            }
            for &child in self.children_slice(idx) {
                stack.push(child as usize);
            }
        }
        (has_reparse, has_incomplete)
    }

    #[cfg(any(test, feature = "cleanup-basket"))]
    pub(crate) fn observed_hard_link_count(&self, identity: FileIdentity) -> u32 {
        let Some(serial_idx) = self
            .volume_serials
            .iter()
            .position(|&serial| serial == identity.volume_serial)
        else {
            return 0;
        };
        let serial_idx = serial_idx as u16;
        let count = self
            .nodes
            .iter()
            .filter(|node| {
                node.flags & FLAG_HAS_FILE_ID != 0
                    && node.volume_serial_idx == serial_idx
                    && node.file_index == identity.file_index
            })
            .count();
        u32::try_from(count).unwrap_or(u32::MAX)
    }

    #[cfg(test)]
    pub(crate) fn set_node_type_for_test(&mut self, node_id: u64, node_type: NodeType) {
        if let Some(idx) = self.find_index(node_id) {
            self.nodes[idx].set_node_type(node_type);
        }
    }

    pub(crate) fn reconstruct_node(&self, idx: usize) -> FileSystemNode {
        let node = &self.nodes[idx];
        FileSystemNode {
            id: NodeId(node.id),
            parent_id: node.parent_id(),
            path: self.reconstruct_path(idx),
            name: self.name_os_string(idx),
            node_type: node.node_type(),
            logical_size: node.logical_size,
            allocated_size: node.allocated_size(),
            storage_flags: node.storage_flags(),
            file_count: node.file_count,
            directory_count: node.directory_count,
            modified_at: node.modified_at,
            created_at: node.created_at,
            file_id: node.file_id(&self.volume_serials),
            hard_link_count: node.hard_link_count(),
            reparse_tag: node.reparse_tag(),
            extension: self.extension_os_string(idx),
            category: node.category,
            scan_state: node.scan_state(&self.incomplete_details),
        }
    }

    pub(crate) fn reconstruct_path(&self, idx: usize) -> PathBuf {
        let node = &self.nodes[idx];
        if let Some(overridden) = self.path_overrides.get(&node.id) {
            return overridden.clone();
        }
        if !node.has_parent() {
            return self
                .root_path
                .clone()
                .unwrap_or_else(|| PathBuf::from(self.name_os_string(idx)));
        }
        let mut chain = Vec::<usize>::with_capacity(16);
        let mut current = idx;
        while self.nodes[current].has_parent() {
            if let Some(overridden) = self.path_overrides.get(&self.nodes[current].id) {
                let mut path = overridden.clone();
                for &desc in chain.iter().rev() {
                    path.push(self.name_os_string(desc));
                }
                return path;
            }
            chain.push(current);
            let parent = self.nodes[current].parent_index;
            if parent == u32::MAX {
                break;
            }
            current = parent as usize;
        }
        let mut path = self
            .path_overrides
            .get(&self.nodes[current].id)
            .cloned()
            .or_else(|| self.root_path.clone())
            .unwrap_or_else(|| PathBuf::from(self.name_os_string(current)));
        for &desc in chain.iter().rev() {
            path.push(self.name_os_string(desc));
        }
        path
    }

    /// 查询单个聚焦目录的祖先链、分页直接子项、省略项精确汇总与次级嵌套预览。
    pub(crate) fn query_scope(
        &self,
        task_id: &str,
        query: &ScanScopeQuery,
    ) -> Option<ScanScopeResponse> {
        let target_idx = self.find_index(query.node_id)?;
        let limit = query.limit.clamp(1, MAX_SCOPE_LIMIT) as usize;
        let offset = query.offset as usize;

        // 收集从根到目标节点的祖先链。
        let mut ancestor_indices = Vec::<usize>::with_capacity(16);
        let mut cursor = Some(target_idx);
        while let Some(idx) = cursor {
            ancestor_indices.push(idx);
            let parent = self.nodes[idx].parent_index;
            cursor = (parent != u32::MAX).then_some(parent as usize);
        }
        ancestor_indices.reverse();
        let ancestors = ancestor_indices
            .into_iter()
            .map(|idx| self.to_dto(idx))
            .collect::<Vec<_>>();

        let raw_children = self.children_slice(target_idx);
        let total_children = u32::try_from(raw_children.len()).unwrap_or(u32::MAX);

        let is_default_order = query.sort == ScanScopeSort::SizeDesc
            && query.size_metric == ScanSizeMetric::Logical
            && query.type_filter == ScanTypeFilter::All
            && query.age_filter == ScanAgeFilter::All;

        let (selected_indices, total_matching, remainder) = if is_default_order {
            let total_matching = raw_children.len();
            let start = offset.min(total_matching);
            let end = start.saturating_add(limit).min(total_matching);
            let selected: Vec<usize> = raw_children[start..end]
                .iter()
                .map(|&child| child as usize)
                .collect();
            let remainder = if offset == 0 && end < total_matching {
                Some(self.summarize_remainder(&raw_children[end..]))
            } else {
                None
            };
            (selected, total_matching, remainder)
        } else {
            let mut filtered: Vec<u32> = raw_children
                .iter()
                .copied()
                .filter(|&child| {
                    let idx = child as usize;
                    self.matches_type(idx, query.type_filter)
                        && self.matches_age(idx, query.age_filter, query.now_ms)
                })
                .collect();
            if !(query.sort == ScanScopeSort::SizeDesc
                && query.size_metric == ScanSizeMetric::Logical)
            {
                filtered.sort_unstable_by(|&a, &b| {
                    self.compare_custom_order(a as usize, b as usize, query.sort, query.size_metric)
                });
            }
            let total_matching = filtered.len();
            let start = offset.min(total_matching);
            let end = start.saturating_add(limit).min(total_matching);
            let selected: Vec<usize> = filtered[start..end]
                .iter()
                .map(|&child| child as usize)
                .collect();
            let remainder = if offset == 0 && end < total_matching {
                Some(self.summarize_remainder(&filtered[end..]))
            } else {
                None
            };
            (selected, total_matching, remainder)
        };

        let has_more = offset.saturating_add(selected_indices.len()) < total_matching;
        let children = selected_indices
            .iter()
            .map(|&idx| self.to_dto(idx))
            .collect::<Vec<_>>();

        let mut nested_children = Vec::new();
        if query.include_nested_preview {
            for &child_idx in &selected_indices {
                if nested_children.len() >= MAX_NESTED_PREVIEW_DIRS {
                    break;
                }
                if self.nodes[child_idx].node_type() != NodeType::Directory {
                    continue;
                }
                let grand_children = self.children_slice(child_idx);
                if grand_children.is_empty() {
                    continue;
                }
                let preview = grand_children
                    .iter()
                    .take(MAX_NESTED_PREVIEW_CHILDREN)
                    .map(|&grand| self.to_dto(grand as usize))
                    .collect::<Vec<_>>();
                nested_children.push(ScanNestedChildrenDto {
                    parent_id: self.nodes[child_idx].id.to_string(),
                    children: preview,
                    total_children: u32::try_from(grand_children.len()).unwrap_or(u32::MAX),
                });
            }
        }

        Some(ScanScopeResponse {
            task_id: task_id.to_string(),
            node_id: query.node_id.to_string(),
            ancestors,
            children,
            offset: query.offset,
            total_children,
            total_matching_children: u32::try_from(total_matching).unwrap_or(u32::MAX),
            has_more,
            remainder,
            nested_children,
        })
    }

    /// 在全量扫描树中执行有界、只读的关键词与类型/时间筛选搜索，返回最相关的前 `limit` 项。
    pub(crate) fn search(
        &self,
        task_id: &str,
        request: &ScanSearchQuery<'_>,
    ) -> ScanSearchResponse {
        let trimmed = request.query.trim();
        if trimmed.is_empty() {
            return ScanSearchResponse {
                task_id: task_id.to_string(),
                matches: Vec::new(),
                total_matches: 0,
                truncated: false,
            };
        }
        let needle = trimmed.to_lowercase();
        let needle_ext = needle.strip_prefix('.').unwrap_or(&needle);
        let limit = request.limit.clamp(1, MAX_SEARCH_LIMIT) as usize;
        let query_mentions_path =
            needle.contains('\\') || needle.contains('/') || needle.contains(':');

        let mut candidates: Vec<(u8, String, u64, usize)> = Vec::with_capacity(limit.min(256));
        let mut total_matches = 0_u32;
        // 当查询不含路径分隔符时，缓存目录路径是否命中，避免为百万普通文件重复拼接完整路径。
        // 0 = 未计算, 1 = 未命中, 2 = 命中
        let mut dir_path_hit = if query_mentions_path {
            Vec::new()
        } else {
            vec![0_u8; self.nodes.len()]
        };

        for idx in 0..self.nodes.len() {
            if !self.matches_type(idx, request.type_filter)
                || !self.matches_age(idx, request.age_filter, request.now_ms)
            {
                continue;
            }
            let name_lower = self.name_lowercase(idx);
            let ext_lower = self.extension_lowercase(idx);
            let mut score: Option<u8> = if name_lower == needle {
                Some(0)
            } else if name_lower.starts_with(&needle) {
                Some(1)
            } else if name_lower.contains(&needle) {
                Some(2)
            } else if ext_lower.as_deref() == Some(needle_ext) && !needle_ext.is_empty() {
                Some(3)
            } else {
                None
            };

            if score.is_none() {
                let ext_contains = ext_lower
                    .as_deref()
                    .is_some_and(|ext| ext.contains(&needle));
                if ext_contains {
                    score = Some(4);
                } else if query_mentions_path {
                    let path_lower = self.reconstruct_path(idx).to_string_lossy().to_lowercase();
                    if path_lower.contains(&needle) {
                        score = Some(4);
                    }
                } else if self.ancestor_or_self_path_matches(idx, &needle, &mut dir_path_hit) {
                    score = Some(4);
                }
            }

            let Some(matched_score) = score else {
                continue;
            };
            total_matches = total_matches.saturating_add(1);
            let candidate = (matched_score, name_lower, self.nodes[idx].id, idx);
            let insert_pos = candidates.partition_point(|existing| {
                compare_search_candidate(existing, &candidate) == Ordering::Less
            });
            if insert_pos < limit {
                candidates.insert(insert_pos, candidate);
                if candidates.len() > limit {
                    candidates.pop();
                }
            }
        }

        let matches = candidates
            .into_iter()
            .map(|(_, _, _, idx)| self.to_dto(idx))
            .collect::<Vec<_>>();
        let truncated = (total_matches as usize) > matches.len();
        ScanSearchResponse {
            task_id: task_id.to_string(),
            matches,
            total_matches,
            truncated,
        }
    }

    fn ancestor_or_self_path_matches(&self, idx: usize, needle: &str, cache: &mut [u8]) -> bool {
        let node = &self.nodes[idx];
        // 若存在路径覆写，则直接检查完整路径以保证与原语义一致。
        if self.path_overrides.contains_key(&node.id) {
            return self
                .reconstruct_path(idx)
                .to_string_lossy()
                .to_lowercase()
                .contains(needle);
        }
        let target_dir_idx = if node.node_type() == NodeType::Directory {
            idx
        } else if node.parent_index != u32::MAX {
            node.parent_index as usize
        } else {
            return self
                .reconstruct_path(idx)
                .to_string_lossy()
                .to_lowercase()
                .contains(needle);
        };
        if cache[target_dir_idx] != 0 {
            return cache[target_dir_idx] == 2;
        }
        // 沿祖先链自顶向下回填缓存，每个目录最多计算一次。
        let mut chain = Vec::<usize>::with_capacity(16);
        let mut cursor = Some(target_dir_idx);
        let mut inherited_hit = false;
        while let Some(dir_idx) = cursor {
            match cache[dir_idx] {
                2 => {
                    inherited_hit = true;
                    break;
                }
                1 => {
                    inherited_hit = false;
                    break;
                }
                _ => {
                    chain.push(dir_idx);
                    let parent = self.nodes[dir_idx].parent_index;
                    cursor = (parent != u32::MAX).then_some(parent as usize);
                }
            }
        }
        let mut hit = inherited_hit;
        for &dir_idx in chain.iter().rev() {
            if !hit {
                let dir_node = &self.nodes[dir_idx];
                if !dir_node.has_parent() || self.path_overrides.contains_key(&dir_node.id) {
                    hit = self
                        .reconstruct_path(dir_idx)
                        .to_string_lossy()
                        .to_lowercase()
                        .contains(needle);
                } else {
                    hit = self.name_lowercase(dir_idx).contains(needle);
                }
            }
            cache[dir_idx] = if hit { 2 } else { 1 };
        }
        hit
    }

    fn summarize_remainder(&self, indices: &[u32]) -> ScanScopeRemainderDto {
        let mut logical_bytes = 0_u64;
        let mut allocated_known = true;
        let mut allocated_bytes = 0_u64;
        let mut file_count = 0_u64;
        let mut directory_count = 0_u64;
        for &child in indices {
            let node = &self.nodes[child as usize];
            logical_bytes = logical_bytes.saturating_add(node.logical_size);
            match node.allocated_size() {
                Some(bytes) if allocated_known => {
                    allocated_bytes = allocated_bytes.saturating_add(bytes);
                }
                _ => {
                    allocated_known = false;
                }
            }
            file_count = file_count.saturating_add(node.file_count);
            directory_count = directory_count.saturating_add(node.directory_count);
        }
        ScanScopeRemainderDto {
            item_count: u32::try_from(indices.len()).unwrap_or(u32::MAX),
            logical_bytes: logical_bytes.to_string(),
            allocated_bytes: allocated_known.then(|| allocated_bytes.to_string()),
            file_count: file_count.to_string(),
            directory_count: directory_count.to_string(),
        }
    }

    fn children_slice(&self, idx: usize) -> &[u32] {
        let node = &self.nodes[idx];
        let start = node.children_start as usize;
        let end = start + node.children_len as usize;
        &self.children_indices[start..end]
    }

    fn to_dto(&self, idx: usize) -> ScanNodeDto {
        ScanNodeDto::from(self.reconstruct_node(idx))
    }

    fn name_wide(&self, idx: usize) -> &[u16] {
        let node = &self.nodes[idx];
        let start = node.name_offset as usize;
        let end = start + node.name_len as usize;
        &self.name_arena[start..end]
    }

    fn name_os_string(&self, idx: usize) -> OsString {
        OsString::from_wide(self.name_wide(idx))
    }

    fn name_lowercase(&self, idx: usize) -> String {
        String::from_utf16_lossy(self.name_wide(idx)).to_lowercase()
    }

    fn extension_os_string(&self, idx: usize) -> Option<OsString> {
        let node = &self.nodes[idx];
        if node.flags & FLAG_HAS_EXTENSION == 0 {
            return None;
        }
        let start = node.ext_offset as usize;
        let end = start + usize::from(node.ext_len);
        Some(OsString::from_wide(&self.name_arena[start..end]))
    }

    fn extension_lowercase(&self, idx: usize) -> Option<String> {
        let node = &self.nodes[idx];
        if node.flags & FLAG_HAS_EXTENSION == 0 {
            return None;
        }
        let start = node.ext_offset as usize;
        let end = start + usize::from(node.ext_len);
        Some(String::from_utf16_lossy(&self.name_arena[start..end]).to_lowercase())
    }

    fn modified_at_ms(&self, idx: usize) -> Option<u64> {
        self.nodes[idx]
            .modified_at
            .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
            .and_then(|duration| u64::try_from(duration.as_millis()).ok())
    }

    fn matches_type(&self, idx: usize, filter: ScanTypeFilter) -> bool {
        match filter {
            ScanTypeFilter::All => true,
            ScanTypeFilter::Files => self.nodes[idx].node_type() == NodeType::File,
            ScanTypeFilter::Directories => self.nodes[idx].node_type() == NodeType::Directory,
            ScanTypeFilter::Links => self.nodes[idx].node_type() == NodeType::ReparsePoint,
        }
    }

    fn matches_age(&self, idx: usize, filter: ScanAgeFilter, now_ms: u64) -> bool {
        const DAY_MS: u64 = 86_400_000;
        match filter {
            ScanAgeFilter::All => true,
            ScanAgeFilter::Unknown => self.modified_at_ms(idx).is_none(),
            ScanAgeFilter::Week => self
                .modified_at_ms(idx)
                .is_some_and(|ms| now_ms.saturating_sub(ms) <= 7 * DAY_MS),
            ScanAgeFilter::Quarter => self
                .modified_at_ms(idx)
                .is_some_and(|ms| now_ms.saturating_sub(ms) <= 90 * DAY_MS),
            ScanAgeFilter::Year => self
                .modified_at_ms(idx)
                .is_some_and(|ms| now_ms.saturating_sub(ms) >= 365 * DAY_MS),
        }
    }

    fn compare_default_order(&self, left_idx: usize, right_idx: usize) -> Ordering {
        let left = &self.nodes[left_idx];
        let right = &self.nodes[right_idx];
        right
            .logical_size
            .cmp(&left.logical_size)
            .then_with(|| {
                self.name_lowercase(left_idx)
                    .cmp(&self.name_lowercase(right_idx))
            })
            .then_with(|| left.id.cmp(&right.id))
    }

    fn compare_custom_order(
        &self,
        left_idx: usize,
        right_idx: usize,
        sort: ScanScopeSort,
        metric: ScanSizeMetric,
    ) -> Ordering {
        let left = &self.nodes[left_idx];
        let right = &self.nodes[right_idx];
        match sort {
            ScanScopeSort::NameAsc => self
                .name_lowercase(left_idx)
                .cmp(&self.name_lowercase(right_idx))
                .then_with(|| left.id.cmp(&right.id)),
            ScanScopeSort::ModifiedDesc => self
                .modified_at_ms(right_idx)
                .unwrap_or(0)
                .cmp(&self.modified_at_ms(left_idx).unwrap_or(0))
                .then_with(|| left.id.cmp(&right.id)),
            ScanScopeSort::SizeDesc => {
                let left_size = match metric {
                    ScanSizeMetric::Logical => left.logical_size,
                    ScanSizeMetric::Allocated => left.allocated_size().unwrap_or(0),
                };
                let right_size = match metric {
                    ScanSizeMetric::Logical => right.logical_size,
                    ScanSizeMetric::Allocated => right.allocated_size().unwrap_or(0),
                };
                right_size
                    .cmp(&left_size)
                    .then_with(|| {
                        self.name_lowercase(left_idx)
                            .cmp(&self.name_lowercase(right_idx))
                    })
                    .then_with(|| left.id.cmp(&right.id))
            }
        }
    }
}

fn compare_search_candidate(
    left: &(u8, String, u64, usize),
    right: &(u8, String, u64, usize),
) -> Ordering {
    left.0
        .cmp(&right.0)
        .then_with(|| left.1.cmp(&right.1))
        .then_with(|| left.2.cmp(&right.2))
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;
    use std::path::PathBuf;
    use std::time::{Duration, UNIX_EPOCH};

    use fs_model::{
        FileCategory, FileIdentity, FileSystemNode, NodeId, NodeType, ScanState, StorageFlags,
    };

    use super::{
        ScanAgeFilter, ScanScopeQuery, ScanScopeSort, ScanSearchQuery, ScanSizeMetric,
        ScanTreeBuilder, ScanTypeFilter,
    };

    fn make_node(
        id: u64,
        parent_id: Option<u64>,
        path: PathBuf,
        name: OsString,
        node_type: NodeType,
        logical_size: u64,
    ) -> FileSystemNode {
        FileSystemNode {
            id: NodeId(id),
            parent_id: parent_id.map(NodeId),
            path,
            name,
            node_type,
            logical_size,
            allocated_size: Some(logical_size),
            storage_flags: Some(StorageFlags {
                sparse: false,
                compressed: false,
            }),
            file_count: u64::from(node_type == NodeType::File),
            directory_count: 0,
            modified_at: Some(UNIX_EPOCH + Duration::from_secs(1_700_000_000)),
            created_at: Some(UNIX_EPOCH + Duration::from_secs(1_600_000_000)),
            file_id: Some(FileIdentity {
                volume_serial: 42,
                file_index: u128::from(id) * 10,
            }),
            hard_link_count: Some(1),
            reparse_tag: None,
            extension: None,
            category: Some(FileCategory::Ordinary),
            scan_state: ScanState::Complete,
        }
    }

    #[test]
    fn lossless_round_trip_preserves_metadata_and_invalid_utf16() {
        let root_path = PathBuf::from(r"D:\fixture");
        let bad_name = OsString::from_wide(&[b'b' as u16, 0xD800, b'.' as u16, b'b' as u16]);
        let mut root = make_node(
            1,
            None,
            root_path.clone(),
            OsString::from("fixture"),
            NodeType::Directory,
            4096,
        );
        root.file_count = 1;
        root.scan_state = ScanState::DescendantIncomplete;

        let mut file = make_node(
            2,
            Some(1),
            root_path.join(&bad_name),
            bad_name,
            NodeType::File,
            4096,
        );
        file.allocated_size = None;
        file.storage_flags = Some(StorageFlags {
            sparse: true,
            compressed: true,
        });
        file.extension = Some(OsString::from("b"));
        file.hard_link_count = Some(3);
        file.reparse_tag = Some(0xA000_000C);
        file.category = Some(FileCategory::Unknown);
        file.scan_state = ScanState::Incomplete("custom-detail".to_string());

        let mut builder = ScanTreeBuilder::default();
        // 模拟真实扫描顺序：文件先于目录到达。
        builder.insert(&file).unwrap();
        builder.insert(&root).unwrap();
        let tree = builder.build(Some(1), true).unwrap();

        assert_eq!(tree.get_node(1).unwrap(), root);
        assert_eq!(tree.get_node(2).unwrap(), file);
    }

    #[test]
    fn scope_query_paginates_summarizes_remainder_and_attaches_nested_preview() {
        let root_path = PathBuf::from(r"D:\drive");
        let mut builder = ScanTreeBuilder::default();
        let mut root = make_node(
            1,
            None,
            root_path.clone(),
            OsString::from("drive"),
            NodeType::Directory,
            10_000,
        );
        root.file_count = 5;
        root.directory_count = 1;

        let mut sub = make_node(
            2,
            Some(1),
            root_path.join("games"),
            OsString::from("games"),
            NodeType::Directory,
            6_000,
        );
        sub.file_count = 2;

        let g1 = make_node(
            3,
            Some(2),
            root_path.join("games").join("pak0.bin"),
            OsString::from("pak0.bin"),
            NodeType::File,
            4_000,
        );
        let g2 = make_node(
            4,
            Some(2),
            root_path.join("games").join("pak1.bin"),
            OsString::from("pak1.bin"),
            NodeType::File,
            2_000,
        );
        let f1 = make_node(
            5,
            Some(1),
            root_path.join("big.iso"),
            OsString::from("big.iso"),
            NodeType::File,
            3_000,
        );
        let f2 = make_node(
            6,
            Some(1),
            root_path.join("small.txt"),
            OsString::from("small.txt"),
            NodeType::File,
            1_000,
        );

        for node in [&g1, &g2, &f1, &f2, &sub, &root] {
            builder.insert(node).unwrap();
        }
        let tree = builder.build(Some(1), true).unwrap();

        let scope = tree
            .query_scope(
                "scan-1",
                &ScanScopeQuery {
                    node_id: 1,
                    offset: 0,
                    limit: 2,
                    sort: ScanScopeSort::SizeDesc,
                    size_metric: ScanSizeMetric::Logical,
                    type_filter: ScanTypeFilter::All,
                    age_filter: ScanAgeFilter::All,
                    now_ms: 1_800_000_000_000,
                    include_nested_preview: true,
                },
            )
            .unwrap();

        assert_eq!(scope.ancestors.len(), 1);
        assert_eq!(scope.children.len(), 2);
        assert_eq!(scope.total_children, 3);
        assert_eq!(scope.total_matching_children, 3);
        assert!(scope.has_more);
        let remainder = scope
            .remainder
            .expect("remainder present on truncated page 0");
        assert_eq!(remainder.item_count, 1);
        assert_eq!(remainder.logical_bytes, "1000");
        assert_eq!(scope.nested_children.len(), 1);
        assert_eq!(scope.nested_children[0].parent_id, "2");
        assert_eq!(scope.nested_children[0].children.len(), 2);
    }

    #[test]
    fn search_ranks_matches_and_respects_bounds() {
        let root_path = PathBuf::from(r"D:\search");
        let mut builder = ScanTreeBuilder::default();
        builder
            .insert(&make_node(
                1,
                None,
                root_path.clone(),
                OsString::from("search"),
                NodeType::Directory,
                30,
            ))
            .unwrap();
        builder
            .insert(&make_node(
                2,
                Some(1),
                root_path.join("report"),
                OsString::from("report"),
                NodeType::File,
                10,
            ))
            .unwrap();
        builder
            .insert(&make_node(
                3,
                Some(1),
                root_path.join("report-2026.log"),
                OsString::from("report-2026.log"),
                NodeType::File,
                10,
            ))
            .unwrap();
        builder
            .insert(&make_node(
                4,
                Some(1),
                root_path.join("my-report.txt"),
                OsString::from("my-report.txt"),
                NodeType::File,
                10,
            ))
            .unwrap();

        let tree = builder.build(Some(1), true).unwrap();
        let result = tree.search(
            "scan-1",
            &ScanSearchQuery {
                query: "report",
                type_filter: ScanTypeFilter::Files,
                age_filter: ScanAgeFilter::All,
                now_ms: 1_800_000_000_000,
                limit: 2,
            },
        );
        assert_eq!(result.total_matches, 3);
        assert!(result.truncated);
        assert_eq!(result.matches.len(), 2);
        let ids: Vec<String> = result
            .matches
            .iter()
            .map(|dto| {
                serde_json::to_value(dto).unwrap()["id"]
                    .as_str()
                    .unwrap()
                    .to_string()
            })
            .collect();
        assert_eq!(ids, vec!["2", "3"]);
    }

    #[test]
    fn builder_rejects_duplicate_ids_missing_parent_and_cycles() {
        let root_path = PathBuf::from(r"D:\bad");
        let mut dup = ScanTreeBuilder::default();
        dup.insert(&make_node(
            1,
            None,
            root_path.clone(),
            OsString::from("bad"),
            NodeType::Directory,
            0,
        ))
        .unwrap();
        assert!(dup
            .insert(&make_node(
                1,
                None,
                root_path.clone(),
                OsString::from("bad"),
                NodeType::Directory,
                0,
            ))
            .is_err());

        let mut missing = ScanTreeBuilder::default();
        missing
            .insert(&make_node(
                2,
                Some(99),
                root_path.join("orphan"),
                OsString::from("orphan"),
                NodeType::File,
                1,
            ))
            .unwrap();
        assert!(missing.build(Some(1), true).is_err());

        let mut cycle = ScanTreeBuilder::default();
        cycle
            .insert(&make_node(
                1,
                None,
                root_path.clone(),
                OsString::from("bad"),
                NodeType::Directory,
                0,
            ))
            .unwrap();
        cycle
            .insert(&make_node(
                2,
                Some(3),
                root_path.join("a"),
                OsString::from("a"),
                NodeType::Directory,
                0,
            ))
            .unwrap();
        cycle
            .insert(&make_node(
                3,
                Some(2),
                root_path.join("b"),
                OsString::from("b"),
                NodeType::Directory,
                0,
            ))
            .unwrap();
        assert!(cycle.build(Some(1), true).is_err());
    }
}
