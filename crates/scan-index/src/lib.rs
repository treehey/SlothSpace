//! 紧凑、无损、只读的扫描目录树内存索引。
//!
//! 将全量文件与目录节点保留在扁平连续数组中（CSR 子节点布局 + UTF-16 名称 Arena），
//! 对外仅提供有界、只读的视图分页、搜索、Top-K 占用排行、路径定位与安全摘要查询，
//! 不执行任何磁盘、注册表或 Shell I/O。

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::path::{Component, Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[cfg(windows)]
use std::os::windows::ffi::{OsStrExt, OsStringExt};

use fs_model::{
    FileCategory, FileIdentity, FileSystemNode, NodeId, NodeType, ScanState, StorageFlags,
};
use serde::Deserialize;

/// 单次视图查询允许返回的最大直接子节点数量。
pub const MAX_SCOPE_LIMIT: u32 = 1_024;
/// 单次搜索查询允许返回的最大匹配节点数量。
pub const MAX_SEARCH_LIMIT: u32 = 1_000;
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

/// 目录视图排序方式。
#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ScanScopeSort {
    /// 按大小降序。
    SizeDesc,
    /// 按名称不区分大小写升序。
    NameAsc,
    /// 按最近修改时间降序。
    ModifiedDesc,
}

/// 空间大小度量指标。
#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ScanSizeMetric {
    /// 文件逻辑大小。
    Logical,
    /// 磁盘实际分配占用（可能不可用）。
    Allocated,
}

/// 节点类型筛选器。
#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ScanTypeFilter {
    /// 全部类型。
    All,
    /// 仅文件。
    Files,
    /// 仅目录。
    Directories,
    /// 仅重解析点/链接。
    Links,
}

/// 修改时间范围筛选器。
#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ScanAgeFilter {
    /// 不限时间。
    All,
    /// 最近 7 天内。
    Week,
    /// 最近 90 天内。
    Quarter,
    /// 超过 365 天。
    Year,
    /// 修改时间未知。
    Unknown,
}

/// Top-K 空间占用查询目标类型。
#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TopConsumerKind {
    /// 仅统计目录（不含本次查询起始根自身）。
    Directories,
    /// 仅统计普通文件。
    Files,
    /// 同时包含文件与子目录。
    All,
}

/// 分页查询中被截断的剩余子项聚合统计。
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ScanScopeRemainder {
    /// 省略子项数量。
    pub item_count: u32,
    /// 省略子项逻辑字节总和。
    pub logical_bytes: u64,
    /// 省略子项实际占用总和（若任一项不可用则为 `None`）。
    pub allocated_bytes: Option<u64>,
    /// 省略子项覆盖的文件总数。
    pub file_count: u64,
    /// 省略子项覆盖的目录总数。
    pub directory_count: u64,
}

/// 子目录的次级最大子项预览切片。
#[derive(Clone, Debug, PartialEq)]
pub struct ScanNestedChildrenSlice {
    /// 父目录节点 ID。
    pub parent_id: u64,
    /// 前若干个最大直接子项。
    pub children: Vec<FileSystemNode>,
    /// 该子目录的实际直接子项总数。
    pub total_children: u32,
}

/// 单个目录作用域的分页查询结果。
#[derive(Clone, Debug, PartialEq)]
pub struct ScanScopeSlice {
    /// 查询目标节点 ID。
    pub node_id: u64,
    /// 从扫描根到目标节点的祖先链。
    pub ancestors: Vec<FileSystemNode>,
    /// 当前分页窗口内的直接子项。
    pub children: Vec<FileSystemNode>,
    /// 当前分页偏移量。
    pub offset: u32,
    /// 目标目录的全部直接子项数。
    pub total_children: u32,
    /// 满足筛选条件的直接子项总数。
    pub total_matching_children: u32,
    /// 是否还有更多未加载分页。
    pub has_more: bool,
    /// 首页发生截断时的省略子项汇总。
    pub remainder: Option<ScanScopeRemainder>,
    /// 可选的次级嵌套预览。
    pub nested_children: Vec<ScanNestedChildrenSlice>,
}

/// 全树有界搜索结果。
#[derive(Clone, Debug, PartialEq)]
pub struct ScanSearchSlice {
    /// 按相关性排序的前 `limit` 条命中节点。
    pub matches: Vec<FileSystemNode>,
    /// 命中总数（可能大于 `matches.len()`）。
    pub total_matches: u32,
    /// 结果是否因 `limit` 发生截断。
    pub truncated: bool,
}

/// 目录视图分页查询参数。
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ScanScopeQuery {
    /// 目标目录节点 ID。
    pub node_id: u64,
    /// 分页起始偏移。
    pub offset: u32,
    /// 单页上限（内部会钳制在 `1..=MAX_SCOPE_LIMIT`）。
    pub limit: u32,
    /// 排序方式。
    pub sort: ScanScopeSort,
    /// 大小指标。
    pub size_metric: ScanSizeMetric,
    /// 类型筛选。
    pub type_filter: ScanTypeFilter,
    /// 时间筛选。
    pub age_filter: ScanAgeFilter,
    /// 当前 Unix 毫秒时间戳。
    pub now_ms: u64,
    /// 是否附带子目录嵌套预览。
    pub include_nested_preview: bool,
}

/// 全树有界搜索参数。
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ScanSearchQuery<'a> {
    /// 搜索关键词。
    pub query: &'a str,
    /// 类型筛选。
    pub type_filter: ScanTypeFilter,
    /// 时间筛选。
    pub age_filter: ScanAgeFilter,
    /// 当前 Unix 毫秒时间戳。
    pub now_ms: u64,
    /// 返回条数上限（内部会钳制在 `1..=MAX_SEARCH_LIMIT`）。
    pub limit: u32,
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
pub struct ScanTreeBuilder {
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
    /// 向构建器追加一个扫描节点；若节点 ID 重复或名称超出索引上限则返回错误。
    pub fn insert(&mut self, node: &FileSystemNode) -> Result<(), &'static str> {
        if !self.mark_id_seen(node.id.0) {
            self.duplicate_detected = true;
            return Err("扫描节点标识重复，不能建立安全索引。");
        }

        let name_offset =
            u32::try_from(self.name_arena.len()).map_err(|_| "扫描名称缓冲区超出容量上限。")?;
        let wide_name_start = self.name_arena.len();
        encode_os_str_to_utf16(node.name.as_os_str(), &mut self.name_arena);
        let name_len = u32::try_from(self.name_arena.len() - wide_name_start)
            .map_err(|_| "单个节点名称超出容量上限。")?;

        let (ext_offset, ext_len, has_extension) = if let Some(extension) = &node.extension {
            let offset =
                u32::try_from(self.name_arena.len()).map_err(|_| "扫描名称缓冲区超出容量上限。")?;
            let start = self.name_arena.len();
            encode_os_str_to_utf16(extension.as_os_str(), &mut self.name_arena);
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

    /// 构建器中是否尚未插入任何节点。
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// 校验树完整性（单根、父节点存在且为目录、无环）并构建按逻辑大小降序排列的 CSR 子节点索引。
    pub fn build(
        mut self,
        expected_root_id: Option<u64>,
        strict_single_root: bool,
    ) -> Result<ScanTree, &'static str> {
        if self.duplicate_detected {
            return Err("扫描结果包含重复节点标识，已停止展示以避免错误聚合。");
        }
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
pub struct ScanTree {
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
    /// 索引中包含的节点总数。
    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    /// 索引是否为空。
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// 按节点 ID 执行 O(1) 内部数组下标定位。
    pub fn find_index(&self, node_id: u64) -> Option<usize> {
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

    /// 返回扫描根节点 ID（若存在）。
    pub fn root_id(&self) -> Option<u64> {
        self.root_index.map(|idx| self.nodes[idx].id)
    }

    /// 返回扫描根路径（若存在）。
    pub fn root_path(&self) -> Option<&Path> {
        self.root_path.as_deref()
    }

    /// 重建并返回扫描根节点。
    pub fn root_node(&self) -> Option<FileSystemNode> {
        self.root_index.map(|idx| self.reconstruct_node(idx))
    }

    /// 按节点 ID 重建并返回对应 `FileSystemNode`。
    pub fn get_node(&self, node_id: u64) -> Option<FileSystemNode> {
        self.find_index(node_id)
            .map(|idx| self.reconstruct_node(idx))
    }

    /// 重建全量节点列表（仅用于有界分析或测试，大卷上应优先使用分页与流式 API）。
    pub fn all_nodes(&self) -> Vec<FileSystemNode> {
        (0..self.nodes.len())
            .map(|idx| self.reconstruct_node(idx))
            .collect()
    }

    /// 返回指定节点自根到自身的祖先节点链（包含自身）。
    pub fn ancestors_of(&self, node_id: u64) -> Option<Vec<FileSystemNode>> {
        let target_idx = self.find_index(node_id)?;
        let mut indices = Vec::<usize>::with_capacity(16);
        let mut cursor = Some(target_idx);
        while let Some(idx) = cursor {
            indices.push(idx);
            let parent = self.nodes[idx].parent_index;
            cursor = (parent != u32::MAX).then_some(parent as usize);
        }
        indices.reverse();
        Some(
            indices
                .into_iter()
                .map(|idx| self.reconstruct_node(idx))
                .collect(),
        )
    }

    /// 沿 CSR 子树自顶向下按路径组件查找完整观测（`ScanState::Complete`）的精确节点。
    ///
    /// 真实扫描树的复杂度为 `O(路径深度 × 沿途平均子节点数)`，彻底避免对数百万节点逐一
    /// 重建完整 `PathBuf`。仅当特殊夹具存在 `path_overrides` 时才检查覆写锚点。
    pub fn find_complete_node_by_path(&self, target: &Path) -> Option<FileSystemNode> {
        if let Some(root_idx) = self.root_index {
            let root_path = self.reconstruct_path(root_idx);
            if paths_equal_windows(&root_path, target) {
                return (self.nodes[root_idx].scan_state_code() == 0)
                    .then(|| self.reconstruct_node(root_idx));
            }
            if let Some(relative_components) = strip_path_prefix_windows(&root_path, target) {
                if let Some(found_idx) = self.descend_by_components(root_idx, &relative_components)
                {
                    if self.nodes[found_idx].scan_state_code() == 0
                        && paths_equal_windows(&self.reconstruct_path(found_idx), target)
                    {
                        return Some(self.reconstruct_node(found_idx));
                    }
                }
            }
        }

        // 仅特殊测试夹具存在 path_overrides；作为次级锚点同样按组件下降匹配。
        for (&override_id, override_path) in &self.path_overrides {
            let Some(anchor_idx) = self.find_index(override_id) else {
                continue;
            };
            if paths_equal_windows(override_path, target) {
                if self.nodes[anchor_idx].scan_state_code() == 0 {
                    return Some(self.reconstruct_node(anchor_idx));
                }
                continue;
            }
            if let Some(relative_components) = strip_path_prefix_windows(override_path, target) {
                if let Some(found_idx) =
                    self.descend_by_components(anchor_idx, &relative_components)
                {
                    if self.nodes[found_idx].scan_state_code() == 0
                        && paths_equal_windows(&self.reconstruct_path(found_idx), target)
                    {
                        return Some(self.reconstruct_node(found_idx));
                    }
                }
            }
        }

        None
    }

    fn descend_by_components(&self, start_idx: usize, components: &[OsString]) -> Option<usize> {
        let mut current = start_idx;
        let mut expected_wide = Vec::<u16>::new();
        for component in components {
            expected_wide.clear();
            encode_os_str_to_utf16(component.as_os_str(), &mut expected_wide);
            let mut matched = None;
            // 快路径：先尝试精确 UTF-16 切片匹配，零 String 分配。
            for &child in self.children_slice(current) {
                let child_idx = child as usize;
                if self.name_wide(child_idx) == expected_wide.as_slice() {
                    matched = Some(child_idx);
                    break;
                }
            }
            // 回退：Windows 路径大小写不敏感匹配。
            if matched.is_none() {
                let expected_lower = String::from_utf16_lossy(&expected_wide).to_lowercase();
                for &child in self.children_slice(current) {
                    let child_idx = child as usize;
                    if self.name_lowercase(child_idx) == expected_lower {
                        matched = Some(child_idx);
                        break;
                    }
                }
            }
            current = matched?;
        }
        Some(current)
    }

    /// 沿 CSR 子树迭代检查是否存在重解析点或未完整观测的后代节点（`O(子树大小)`，带双真早停）。
    pub fn descendant_safety_summary(&self, target_id: u64) -> (bool, bool) {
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

    /// 批量统计一组物理文件身份在整棵扫描树中出现的硬链接次数（单次遍历全树，空集零开销）。
    pub fn observed_hard_link_counts(
        &self,
        identities: &HashSet<FileIdentity>,
    ) -> HashMap<FileIdentity, u32> {
        if identities.is_empty() {
            return HashMap::new();
        }
        let mut serial_to_idx = HashMap::<u64, u16>::with_capacity(self.volume_serials.len());
        for (idx, &serial) in self.volume_serials.iter().enumerate() {
            if let Ok(idx_u16) = u16::try_from(idx) {
                serial_to_idx.insert(serial, idx_u16);
            }
        }
        let mut targets =
            HashMap::<(u16, u128), (FileIdentity, u32)>::with_capacity(identities.len());
        for &identity in identities {
            if let Some(&serial_idx) = serial_to_idx.get(&identity.volume_serial) {
                targets.insert((serial_idx, identity.file_index), (identity, 0));
            }
        }
        if targets.is_empty() {
            return HashMap::new();
        }
        for node in &self.nodes {
            if node.flags & FLAG_HAS_FILE_ID == 0 {
                continue;
            }
            if let Some((_, count)) = targets.get_mut(&(node.volume_serial_idx, node.file_index)) {
                *count = count.saturating_add(1);
            }
        }
        targets
            .into_values()
            .filter(|&(_, count)| count > 0)
            .collect()
    }

    /// 统计单个物理文件身份在整棵扫描树中出现的硬链接次数。
    pub fn observed_hard_link_count(&self, identity: FileIdentity) -> u32 {
        let mut set = HashSet::with_capacity(1);
        set.insert(identity);
        self.observed_hard_link_counts(&set)
            .get(&identity)
            .copied()
            .unwrap_or(0)
    }

    /// 测试辅助方法：修改指定节点的类型位，用于验证安全回退路径。
    pub fn set_node_type_for_test(&mut self, node_id: u64, node_type: NodeType) {
        if let Some(idx) = self.find_index(node_id) {
            self.nodes[idx].set_node_type(node_type);
        }
    }

    /// 重建单个内部下标对应的完整 `FileSystemNode`。
    pub fn reconstruct_node(&self, idx: usize) -> FileSystemNode {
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

    /// 沿父链按需重建节点的完整路径。
    pub fn reconstruct_path(&self, idx: usize) -> PathBuf {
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
    pub fn query_scope(&self, query: &ScanScopeQuery) -> Option<ScanScopeSlice> {
        let target_idx = self.find_index(query.node_id)?;
        let limit = query.limit.clamp(1, MAX_SCOPE_LIMIT) as usize;
        let offset = query.offset as usize;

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
            .map(|idx| self.reconstruct_node(idx))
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
            .map(|&idx| self.reconstruct_node(idx))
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
                    .map(|&grand| self.reconstruct_node(grand as usize))
                    .collect::<Vec<_>>();
                nested_children.push(ScanNestedChildrenSlice {
                    parent_id: self.nodes[child_idx].id,
                    children: preview,
                    total_children: u32::try_from(grand_children.len()).unwrap_or(u32::MAX),
                });
            }
        }

        Some(ScanScopeSlice {
            node_id: query.node_id,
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

    /// 在指定子树内按大小降序返回前 `limit` 个最大目录或文件（有界内存 `O(limit)`）。
    pub fn top_consumers(
        &self,
        start_node_id: Option<u64>,
        kind: TopConsumerKind,
        metric: ScanSizeMetric,
        limit: usize,
    ) -> Option<Vec<FileSystemNode>> {
        let clamped_limit = limit.clamp(1, 200);
        let start_idx = match start_node_id {
            Some(id) => self.find_index(id)?,
            None => self.root_index?,
        };
        let mut top: Vec<(u64, u64, usize)> = Vec::with_capacity(clamped_limit.min(64) + 1);
        let mut stack: Vec<usize> = self
            .children_slice(start_idx)
            .iter()
            .map(|&child| child as usize)
            .collect();
        while let Some(idx) = stack.pop() {
            let node = &self.nodes[idx];
            let include = match kind {
                TopConsumerKind::Directories => node.node_type() == NodeType::Directory,
                TopConsumerKind::Files => node.node_type() == NodeType::File,
                TopConsumerKind::All => {
                    matches!(node.node_type(), NodeType::File | NodeType::Directory)
                }
            };
            if include {
                let bytes = match metric {
                    ScanSizeMetric::Logical => node.logical_size,
                    ScanSizeMetric::Allocated => node.allocated_size().unwrap_or(0),
                };
                let entry = (bytes, node.id, idx);
                let pos = top.partition_point(|existing| {
                    existing
                        .0
                        .cmp(&entry.0)
                        .reverse()
                        .then_with(|| existing.1.cmp(&entry.1))
                        == Ordering::Less
                });
                if pos < clamped_limit {
                    top.insert(pos, entry);
                    if top.len() > clamped_limit {
                        top.pop();
                    }
                }
            }
            for &child in self.children_slice(idx) {
                stack.push(child as usize);
            }
        }
        Some(
            top.into_iter()
                .map(|(_, _, idx)| self.reconstruct_node(idx))
                .collect(),
        )
    }

    /// 在全量扫描树中执行有界、只读的关键词与类型/时间筛选搜索，返回最相关的前 `limit` 项。
    pub fn search(&self, request: &ScanSearchQuery<'_>) -> ScanSearchSlice {
        let trimmed = request.query.trim();
        if trimmed.is_empty() {
            return ScanSearchSlice {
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
            .map(|(_, _, _, idx)| self.reconstruct_node(idx))
            .collect::<Vec<_>>();
        let truncated = (total_matches as usize) > matches.len();
        ScanSearchSlice {
            matches,
            total_matches,
            truncated,
        }
    }

    fn ancestor_or_self_path_matches(&self, idx: usize, needle: &str, cache: &mut [u8]) -> bool {
        let node = &self.nodes[idx];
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

    fn summarize_remainder(&self, indices: &[u32]) -> ScanScopeRemainder {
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
        ScanScopeRemainder {
            item_count: u32::try_from(indices.len()).unwrap_or(u32::MAX),
            logical_bytes,
            allocated_bytes: allocated_known.then_some(allocated_bytes),
            file_count,
            directory_count,
        }
    }

    fn children_slice(&self, idx: usize) -> &[u32] {
        let node = &self.nodes[idx];
        let start = node.children_start as usize;
        let end = start + node.children_len as usize;
        &self.children_indices[start..end]
    }

    fn name_wide(&self, idx: usize) -> &[u16] {
        let node = &self.nodes[idx];
        let start = node.name_offset as usize;
        let end = start + node.name_len as usize;
        &self.name_arena[start..end]
    }

    fn name_os_string(&self, idx: usize) -> OsString {
        decode_utf16_to_os_string(self.name_wide(idx))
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
        Some(decode_utf16_to_os_string(&self.name_arena[start..end]))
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

#[cfg(windows)]
fn encode_os_str_to_utf16(value: &std::ffi::OsStr, out: &mut Vec<u16>) {
    out.extend(value.encode_wide());
}

#[cfg(not(windows))]
fn encode_os_str_to_utf16(value: &std::ffi::OsStr, out: &mut Vec<u16>) {
    out.extend(value.to_string_lossy().encode_utf16());
}

#[cfg(windows)]
fn decode_utf16_to_os_string(units: &[u16]) -> OsString {
    OsString::from_wide(units)
}

#[cfg(not(windows))]
fn decode_utf16_to_os_string(units: &[u16]) -> OsString {
    OsString::from(String::from_utf16_lossy(units))
}

fn paths_equal_windows(left: &Path, right: &Path) -> bool {
    if left == right {
        return true;
    }
    let left_components: Vec<_> = left.components().collect();
    let right_components: Vec<_> = right.components().collect();
    if left_components.len() != right_components.len() {
        return false;
    }
    left_components
        .iter()
        .zip(right_components.iter())
        .all(|(a, b)| components_equal_windows(*a, *b))
}

fn strip_path_prefix_windows(base: &Path, target: &Path) -> Option<Vec<OsString>> {
    let base_components: Vec<_> = base.components().collect();
    let target_components: Vec<_> = target.components().collect();
    if target_components.len() <= base_components.len() {
        return None;
    }
    for (base_c, target_c) in base_components.iter().zip(target_components.iter()) {
        if !components_equal_windows(*base_c, *target_c) {
            return None;
        }
    }
    let mut relative = Vec::with_capacity(target_components.len() - base_components.len());
    for component in &target_components[base_components.len()..] {
        match component {
            Component::Normal(part) => relative.push((*part).to_os_string()),
            _ => return None,
        }
    }
    Some(relative)
}

fn components_equal_windows(left: Component<'_>, right: Component<'_>) -> bool {
    match (left, right) {
        (Component::RootDir, Component::RootDir) => true,
        (Component::CurDir, Component::CurDir) => true,
        (Component::ParentDir, Component::ParentDir) => true,
        (Component::Prefix(a), Component::Prefix(b)) => a
            .as_os_str()
            .to_string_lossy()
            .eq_ignore_ascii_case(&b.as_os_str().to_string_lossy()),
        (Component::Normal(a), Component::Normal(b)) => {
            a == b || a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::ffi::OsString;
    use std::path::PathBuf;
    use std::time::{Duration, Instant, UNIX_EPOCH};

    #[cfg(windows)]
    use std::os::windows::ffi::OsStringExt;

    use fs_model::{
        FileCategory, FileIdentity, FileSystemNode, NodeId, NodeType, ScanState, StorageFlags,
    };

    use super::{
        ScanAgeFilter, ScanScopeQuery, ScanScopeSort, ScanSearchQuery, ScanSizeMetric,
        ScanTreeBuilder, ScanTypeFilter, TopConsumerKind,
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

    #[cfg(windows)]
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
            .query_scope(&ScanScopeQuery {
                node_id: 1,
                offset: 0,
                limit: 2,
                sort: ScanScopeSort::SizeDesc,
                size_metric: ScanSizeMetric::Logical,
                type_filter: ScanTypeFilter::All,
                age_filter: ScanAgeFilter::All,
                now_ms: 1_800_000_000_000,
                include_nested_preview: true,
            })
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
        assert_eq!(remainder.logical_bytes, 1000);
        assert_eq!(scope.nested_children.len(), 1);
        assert_eq!(scope.nested_children[0].parent_id, 2);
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
        let result = tree.search(&ScanSearchQuery {
            query: "report",
            type_filter: ScanTypeFilter::Files,
            age_filter: ScanAgeFilter::All,
            now_ms: 1_800_000_000_000,
            limit: 2,
        });
        assert_eq!(result.total_matches, 3);
        assert!(result.truncated);
        assert_eq!(result.matches.len(), 2);
        let ids: Vec<u64> = result.matches.iter().map(|node| node.id.0).collect();
        assert_eq!(ids, vec![2, 3]);
    }

    #[test]
    fn find_complete_node_by_path_descends_csr_and_rejects_incomplete_nodes() {
        let root_path = PathBuf::from(r"D:\Workspace");
        let mut builder = ScanTreeBuilder::default();
        builder
            .insert(&make_node(
                1,
                None,
                root_path.clone(),
                OsString::from("Workspace"),
                NodeType::Directory,
                5_000,
            ))
            .unwrap();
        builder
            .insert(&make_node(
                2,
                Some(1),
                root_path.join("Cache"),
                OsString::from("Cache"),
                NodeType::Directory,
                4_000,
            ))
            .unwrap();
        let mut incomplete = make_node(
            3,
            Some(2),
            root_path.join("Cache").join("Locked"),
            OsString::from("Locked"),
            NodeType::Directory,
            1_000,
        );
        incomplete.scan_state = ScanState::DescendantIncomplete;
        builder.insert(&incomplete).unwrap();

        let tree = builder.build(Some(1), true).unwrap();

        assert_eq!(
            tree.find_complete_node_by_path(&PathBuf::from(r"d:\workspace\cache"))
                .expect("case-insensitive lookup")
                .id,
            NodeId(2)
        );
        assert!(tree
            .find_complete_node_by_path(&PathBuf::from(r"D:\Workspace\Cache\Locked"))
            .is_none());
        assert!(tree
            .find_complete_node_by_path(&PathBuf::from(r"D:\Workspace\Missing"))
            .is_none());
    }

    #[test]
    fn batch_hard_link_counts_and_top_consumers_handle_large_tree_quickly() {
        let root_path = PathBuf::from(r"D:\large");
        let mut builder = ScanTreeBuilder::default();
        builder
            .insert(&make_node(
                1,
                None,
                root_path.clone(),
                OsString::from("large"),
                NodeType::Directory,
                100_000_000,
            ))
            .unwrap();
        let shared_a = FileIdentity {
            volume_serial: 42,
            file_index: 999_001,
        };
        let shared_b = FileIdentity {
            volume_serial: 42,
            file_index: 999_002,
        };
        for idx in 2_u64..=100_001 {
            let mut node = make_node(
                idx,
                Some(1),
                root_path.join(format!("f-{idx}.bin")),
                OsString::from(format!("f-{idx}.bin")),
                NodeType::File,
                idx,
            );
            if idx == 10 || idx == 20 || idx == 30 {
                node.file_id = Some(shared_a);
                node.hard_link_count = Some(3);
            } else if idx == 40 || idx == 50 {
                node.file_id = Some(shared_b);
                node.hard_link_count = Some(2);
            }
            builder.insert(&node).unwrap();
        }
        let tree = builder.build(Some(1), true).unwrap();

        let started = Instant::now();
        let mut query_ids = HashSet::new();
        query_ids.insert(shared_a);
        query_ids.insert(shared_b);
        let counts = tree.observed_hard_link_counts(&query_ids);
        assert_eq!(counts.get(&shared_a), Some(&3));
        assert_eq!(counts.get(&shared_b), Some(&2));
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "single-pass batch hard-link count must stay fast on 100k nodes"
        );

        let top = tree
            .top_consumers(None, TopConsumerKind::Files, ScanSizeMetric::Logical, 3)
            .unwrap();
        assert_eq!(top.len(), 3);
        assert_eq!(top[0].id, NodeId(100_001));
        assert_eq!(top[1].id, NodeId(100_000));
        assert_eq!(top[2].id, NodeId(99_999));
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
