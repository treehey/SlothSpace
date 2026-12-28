//! 桌面端 `ScanTree` DTO 适配层。
//!
//! 紧凑只读索引本体位于 `crates/scan-index`（供桌面端与本地 MCP Server 共享）。
//! 本模块仅将纯领域查询切片转换为 Tauri JSON 响应 DTO，不执行任何磁盘 I/O。

use serde::Serialize;

pub(crate) use scan_index::{
    ScanAgeFilter, ScanScopeQuery, ScanScopeRemainder, ScanScopeSlice, ScanScopeSort,
    ScanSearchQuery, ScanSearchSlice, ScanSizeMetric, ScanTree, ScanTreeBuilder, ScanTypeFilter,
    MAX_SCOPE_LIMIT, MAX_SEARCH_LIMIT,
};

use crate::scan_protocol::ScanNodeDto;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ScanScopeRemainderDto {
    pub(crate) item_count: u32,
    pub(crate) logical_bytes: String,
    pub(crate) allocated_bytes: Option<String>,
    pub(crate) file_count: String,
    pub(crate) directory_count: String,
}

impl From<ScanScopeRemainder> for ScanScopeRemainderDto {
    fn from(value: ScanScopeRemainder) -> Self {
        Self {
            item_count: value.item_count,
            logical_bytes: value.logical_bytes.to_string(),
            allocated_bytes: value.allocated_bytes.map(|bytes| bytes.to_string()),
            file_count: value.file_count.to_string(),
            directory_count: value.directory_count.to_string(),
        }
    }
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

pub(crate) fn query_scope_response(
    tree: &ScanTree,
    task_id: &str,
    query: &ScanScopeQuery,
) -> Option<ScanScopeResponse> {
    let slice: ScanScopeSlice = tree.query_scope(query)?;
    Some(ScanScopeResponse {
        task_id: task_id.to_string(),
        node_id: slice.node_id.to_string(),
        ancestors: slice.ancestors.into_iter().map(ScanNodeDto::from).collect(),
        children: slice.children.into_iter().map(ScanNodeDto::from).collect(),
        offset: slice.offset,
        total_children: slice.total_children,
        total_matching_children: slice.total_matching_children,
        has_more: slice.has_more,
        remainder: slice.remainder.map(ScanScopeRemainderDto::from),
        nested_children: slice
            .nested_children
            .into_iter()
            .map(|nested| ScanNestedChildrenDto {
                parent_id: nested.parent_id.to_string(),
                children: nested.children.into_iter().map(ScanNodeDto::from).collect(),
                total_children: nested.total_children,
            })
            .collect(),
    })
}

pub(crate) fn search_response(
    tree: &ScanTree,
    task_id: &str,
    query: &ScanSearchQuery<'_>,
) -> ScanSearchResponse {
    let slice: ScanSearchSlice = tree.search(query);
    ScanSearchResponse {
        task_id: task_id.to_string(),
        matches: slice.matches.into_iter().map(ScanNodeDto::from).collect(),
        total_matches: slice.total_matches,
        truncated: slice.truncated,
    }
}
