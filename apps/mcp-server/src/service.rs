//! `slothspace-mcp` 业务服务：有界只读空间分析与 Draft-only 草案投递（ADR-009）。
//!
//! 严禁包含任何删除、回收站、卸载、提权、Shell 执行或读取文件正文的能力。

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::path::{Component, Path};
use std::sync::Arc;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use cleanup_proposal::{
    sanitize_untrusted_text, CleanupDraftProposalStatus, CleanupDraftProposalV1,
    DraftProposalItemV1, FileIdentityDto, LocalDraftInbox, ProposedActionKind,
    DRAFT_PROPOSAL_SCHEMA_VERSION, MAX_EVIDENCE_TAGS, MAX_PROPOSAL_ITEMS, MAX_REASON_CHARS,
    MAX_SOURCE_AGENT_CHARS, MAX_SUMMARY_CHARS, MAX_TAG_CHARS, MAX_TITLE_CHARS,
};
use fs_model::{FileIdentity, FileSystemNode, NodeType, ScanState};
use ownership_engine::{
    CollectionContext, DevelopmentWorkflowRules, ScanTreeSemanticCollector, SemanticAssessment,
};
use scan_core::{
    CancellationToken, ScanEngine, ScanEvent, ScanIssue, ScanIssueKind, ScanLimits, ScanRequest,
    ScanTerminalStatus, Scanner,
};
use scan_index::{
    ScanAgeFilter, ScanScopeQuery, ScanScopeSort, ScanSearchQuery, ScanSizeMetric, ScanTree,
    ScanTreeBuilder, ScanTypeFilter, TopConsumerKind,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use windows_integration::{
    discover_protected_locations, inspect_path, list_local_volumes, WindowsProtectedLocations,
    WindowsReadOnlyScanSource,
};

use crate::config::{format_display_path, AuthorizedRoot, McpServerConfig};

/// 单进程会话中最多保留的已扫描索引树数量（防长时间多目录扫描内存堆积）。
const MAX_RETAINED_SCANS: usize = 4;
/// 单次作用域分页最大返回子项数。
const MAX_MCP_SCOPE_LIMIT: u32 = 200;
/// 单次 Top-K 占用排行最大返回数。
const MAX_MCP_TOP_LIMIT: usize = 100;
/// 单次搜索最大返回匹配数。
const MAX_MCP_SEARCH_LIMIT: u32 = 100;
/// 单次搜索关键词最大字符数。
const MAX_MCP_QUERY_CHARS: usize = 128;
/// 单次扫描保留用于汇报的最大问题样例数。
const MAX_RETAINED_ISSUE_SAMPLES: usize = 50;
/// 内联执行 M4A 工作流语义解释时的最大树节点数（超出后保守跳过以免内存暴涨）。
const MAX_INLINE_WORKFLOW_NODES: usize = 100_000;

/// 工具调用结构化错误（不向外部泄露敏感内部状态）。
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ToolError {
    /// 稳定错误码。
    pub code: &'static str,
    /// 面向调用方的可读错误描述。
    pub message: String,
}

impl ToolError {
    fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

/// 单个工具的 MCP JSON Schema 声明。
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpToolDefinition {
    /// 工具名称（固定白名单）。
    pub name: &'static str,
    /// 工具用途与安全边界说明。
    pub description: &'static str,
    /// JSON Schema 2020-12 输入定义。
    pub input_schema: Value,
}

#[derive(Clone, Debug)]
struct RetainedScan {
    scan_id: String,
    root_id: String,
    root_display_label: String,
    root_identity: FileIdentity,
    status: ScanTerminalStatus,
    tree: Arc<ScanTree>,
    issue_count: u64,
    issue_counts_by_kind: BTreeMap<&'static str, u64>,
    issue_samples: Vec<IssueSample>,
    workflow_cache: Option<HashMap<u64, SemanticAssessment>>,
}

#[derive(Clone, Debug)]
struct IssueSample {
    kind: &'static str,
    display_path: String,
    platform_code: Option<u32>,
    detail: String,
}

/// 本地安全 MCP 存储查询与 Draft-only 草案协作服务。
pub struct McpStorageService {
    config: McpServerConfig,
    protected_locations: Option<WindowsProtectedLocations>,
    draft_inbox: Option<LocalDraftInbox>,
    next_scan_seq: u64,
    next_draft_seq: u64,
    scans: HashMap<String, RetainedScan>,
    scan_order: VecDeque<String>,
}

impl McpStorageService {
    /// 基于已核验配置初始化服务。
    pub fn new(config: McpServerConfig) -> Self {
        let draft_inbox = if config.disable_draft_submit {
            None
        } else {
            config.draft_inbox_dir.clone().map(LocalDraftInbox::new)
        };
        let protected_locations = discover_protected_locations().ok();
        Self {
            config,
            protected_locations,
            draft_inbox,
            next_scan_seq: 0,
            next_draft_seq: 0,
            scans: HashMap::new(),
            scan_order: VecDeque::new(),
        }
    }

    /// 返回当前启用的全部 MCP 工具白名单定义（绝不含任何写/删/卸载/Shell 工具）。
    pub fn tool_definitions(&self) -> Vec<McpToolDefinition> {
        let mut tools = vec![
            McpToolDefinition {
                name: "slothspace_list_authorized_roots",
                description: "List explicitly user-authorized local scan roots, volume capacity metadata, and cached scan IDs. Read-only; never scans arbitrary paths.",
                input_schema: json!({
                    "type": "object",
                    "additionalProperties": false,
                    "properties": {}
                }),
            },
            McpToolDefinition {
                name: "slothspace_scan_root",
                description: "Run a read-only, no-follow metadata scan on one startup-authorized rootId with NTFS hard-link allocation deduplication and store its bounded ScanTree under a new scanId.",
                input_schema: json!({
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["rootId"],
                    "properties": {
                        "rootId": { "type": "string", "description": "Opaque rootId returned by slothspace_list_authorized_roots." }
                    }
                }),
            },
            McpToolDefinition {
                name: "slothspace_get_scope",
                description: "Read-only paginated directory view from an in-memory ScanTree (zero disk I/O). Returns ancestors, bounded children (max 200), and remainder summary.",
                input_schema: json!({
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["scanId"],
                    "properties": {
                        "scanId": { "type": "string" },
                        "nodeId": { "type": "string", "description": "Opaque decimal nodeId; defaults to scan root." },
                        "offset": { "type": "integer", "minimum": 0 },
                        "limit": { "type": "integer", "minimum": 1, "maximum": 200 },
                        "sort": { "type": "string", "enum": ["size-desc", "name-asc", "modified-desc"] },
                        "sizeMetric": { "type": "string", "enum": ["logical", "allocated"] },
                        "typeFilter": { "type": "string", "enum": ["all", "files", "directories", "links"] },
                        "ageFilter": { "type": "string", "enum": ["all", "week", "quarter", "year", "unknown"] }
                    }
                }),
            },
            McpToolDefinition {
                name: "slothspace_get_top_consumers",
                description: "Return the Top-K largest directories or files (max 100) within a scanned subtree from memory (zero disk I/O).",
                input_schema: json!({
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["scanId"],
                    "properties": {
                        "scanId": { "type": "string" },
                        "nodeId": { "type": "string", "description": "Optional subtree nodeId; defaults to scan root." },
                        "kind": { "type": "string", "enum": ["directories", "files", "all"] },
                        "sizeMetric": { "type": "string", "enum": ["logical", "allocated"] },
                        "limit": { "type": "integer", "minimum": 1, "maximum": 100 }
                    }
                }),
            },
            McpToolDefinition {
                name: "slothspace_search_nodes",
                description: "Bounded in-memory substring search across a completed ScanTree (max 100 results; zero disk I/O).",
                input_schema: json!({
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["scanId", "query"],
                    "properties": {
                        "scanId": { "type": "string" },
                        "query": { "type": "string", "minLength": 1, "maxLength": 128 },
                        "typeFilter": { "type": "string", "enum": ["all", "files", "directories", "links"] },
                        "ageFilter": { "type": "string", "enum": ["all", "week", "quarter", "year", "unknown"] },
                        "limit": { "type": "integer", "minimum": 1, "maximum": 100 }
                    }
                }),
            },
            McpToolDefinition {
                name: "slothspace_get_scan_issues_summary",
                description: "Return structured read-only scan issue counts and bounded samples (access denied, skipped links, changed/missing files).",
                input_schema: json!({
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["scanId"],
                    "properties": {
                        "scanId": { "type": "string" },
                        "limit": { "type": "integer", "minimum": 1, "maximum": 50 }
                    }
                }),
            },
            McpToolDefinition {
                name: "slothspace_explain_rules",
                description: "Read-only explanation of Space Guard protection status and audited pnpm/Cargo workflow semantics for one node. Strictly inform_only; never recommends or authorizes deletion.",
                input_schema: json!({
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["scanId", "nodeId"],
                    "properties": {
                        "scanId": { "type": "string" },
                        "nodeId": { "type": "string" }
                    }
                }),
            },
        ];

        if self.draft_inbox.is_some() {
            tools.push(McpToolDefinition {
                name: "slothspace_submit_cleanup_draft",
                description: "Draft-only collaboration: submit a non-executing cleanup proposal (max 64 items) with evidence and rationale to SlothSpace Desktop's local Draft Inbox. NEVER modifies, deletes, or recycles any user files; the human user must manually review, preview, and confirm inside SlothSpace Desktop.",
                input_schema: json!({
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["scanId", "title", "items"],
                    "properties": {
                        "scanId": { "type": "string" },
                        "title": { "type": "string", "minLength": 1, "maxLength": 120 },
                        "summary": { "type": "string", "maxLength": 500 },
                        "sourceAgent": { "type": "string", "maxLength": 64 },
                        "items": {
                            "type": "array",
                            "minItems": 1,
                            "maxItems": 64,
                            "items": {
                                "type": "object",
                                "additionalProperties": false,
                                "required": ["nodeId", "reason"],
                                "properties": {
                                    "nodeId": { "type": "string" },
                                    "reason": { "type": "string", "minLength": 1, "maxLength": 500 },
                                    "evidenceTags": {
                                        "type": "array",
                                        "maxItems": 8,
                                        "items": { "type": "string", "maxLength": 48 }
                                    }
                                }
                            }
                        }
                    }
                }),
            });
            tools.push(McpToolDefinition {
                name: "slothspace_list_draft_statuses",
                description: "List current status (pending-user-review, imported, dismissed, expired) of Draft-only cleanup proposals in the local SlothSpace Draft Inbox.",
                input_schema: json!({
                    "type": "object",
                    "additionalProperties": false,
                    "properties": {
                        "draftId": { "type": "string" }
                    }
                }),
            });
        }

        tools
    }

    /// 路由并执行单个受控 MCP 工具调用。
    pub fn call_tool(&mut self, name: &str, arguments: Value) -> Result<Value, ToolError> {
        match name {
            "slothspace_list_authorized_roots" => self.tool_list_authorized_roots(arguments),
            "slothspace_scan_root" => self.tool_scan_root(arguments),
            "slothspace_get_scope" => self.tool_get_scope(arguments),
            "slothspace_get_top_consumers" => self.tool_get_top_consumers(arguments),
            "slothspace_search_nodes" => self.tool_search_nodes(arguments),
            "slothspace_get_scan_issues_summary" => self.tool_get_scan_issues_summary(arguments),
            "slothspace_explain_rules" => self.tool_explain_rules(arguments),
            "slothspace_submit_cleanup_draft" if self.draft_inbox.is_some() => {
                self.tool_submit_cleanup_draft(arguments)
            }
            "slothspace_list_draft_statuses" if self.draft_inbox.is_some() => {
                self.tool_list_draft_statuses(arguments)
            }
            _ => Err(ToolError::new(
                "unknown-tool",
                format!("工具 `{name}` 未注册或被安全策略禁用。"),
            )),
        }
    }

    fn tool_list_authorized_roots(&self, arguments: Value) -> Result<Value, ToolError> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct EmptyArgs {}
        let _: EmptyArgs = parse_args(arguments)?;

        let volumes = list_local_volumes().unwrap_or_default();
        let roots: Vec<Value> = self
            .config
            .roots
            .iter()
            .map(|root| {
                let latest_scan = self.scan_order.iter().rev().find_map(|scan_id| {
                    self.scans
                        .get(scan_id)
                        .filter(|scan| scan.root_id == root.root_id)
                });
                let volume_meta = volumes.iter().find(|volume| {
                    path_starts_with_windows(&root.raw_path, &volume.root)
                        || path_starts_with_windows(&root.final_path, &volume.root)
                });
                json!({
                    "rootId": root.root_id,
                    "displayLabel": root.display_label,
                    "redacted": self.config.redact_paths,
                    "volume": volume_meta.map(|v| json!({
                        "filesystem": v.filesystem,
                        "totalBytes": v.total_bytes.map(|n| n.to_string()),
                        "availableBytes": v.available_bytes.map(|n| n.to_string()),
                        "supportsHardLinks": v.supports_hard_links,
                    })),
                    "latestScanId": latest_scan.map(|s| s.scan_id.as_str()),
                    "latestScanStatus": latest_scan.map(|s| terminal_status_label(s.status)),
                })
            })
            .collect();

        Ok(json!({
            "untrustedFilesystemData": true,
            "safetyMode": if self.draft_inbox.is_some() {
                "read-only-query-and-draft-only-proposal"
            } else {
                "strictly-read-only"
            },
            "authorizedRoots": roots,
        }))
    }

    fn tool_scan_root(&mut self, arguments: Value) -> Result<Value, ToolError> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase", deny_unknown_fields)]
        struct ScanRootArgs {
            root_id: String,
        }
        let args: ScanRootArgs = parse_args(arguments)?;
        let root = self
            .find_authorized_root(&args.root_id)
            .ok_or_else(|| {
                ToolError::new(
                    "unauthorized-root",
                    "所请求的 rootId 不在启动授权白名单内；请先调用 slothspace_list_authorized_roots。",
                )
            })?
            .clone();

        // 扫描前再次无跟随核验锚定身份，防止启动后目录被替换为符号链接或其他位置。
        let current_meta = inspect_path(&root.raw_path)
            .map_err(|_| ToolError::new("root-unavailable", "授权扫描根当前不可访问。"))?;
        const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x10;
        if current_meta.reparse_tag.is_some()
            || current_meta.attributes & FILE_ATTRIBUTE_DIRECTORY == 0
            || current_meta.file_identity != Some(root.file_identity)
            || !paths_equal_windows(&current_meta.final_path, &root.final_path)
        {
            return Err(ToolError::new(
                "root-identity-changed",
                "授权扫描根的身份、类型或最终路径已发生变化，已安全拒绝扫描。",
            ));
        }

        let started = Instant::now();
        let engine = ScanEngine::new(WindowsReadOnlyScanSource::default(), ScanLimits::default());
        let cancellation = CancellationToken::default();
        let mut builder = ScanTreeBuilder::default();
        let mut issue_counts_by_kind = BTreeMap::<&'static str, u64>::new();
        let mut issue_samples = Vec::new();
        let mut builder_failed = false;

        let summary = engine.scan(
            &ScanRequest::safe_default(root.raw_path.clone()),
            &cancellation,
            &mut |event| match event {
                ScanEvent::Node(node) => {
                    if !builder_failed && builder.insert(&node).is_err() {
                        builder_failed = true;
                    }
                }
                ScanEvent::Issue(issue) => {
                    let kind = issue_kind_label(issue.kind);
                    *issue_counts_by_kind.entry(kind).or_insert(0) += 1;
                    if issue_samples.len() < MAX_RETAINED_ISSUE_SAMPLES {
                        issue_samples.push(self.format_issue_sample(&issue));
                    }
                }
                ScanEvent::Progress(_) | ScanEvent::Terminal(_) => {}
            },
        );
        let elapsed_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);

        if builder_failed {
            return Err(ToolError::new(
                "index-build-failed",
                "扫描结果节点索引构建失败（可能存在重复节点或超出容量上限）。",
            ));
        }
        if !matches!(
            summary.status,
            ScanTerminalStatus::Completed | ScanTerminalStatus::Partial
        ) {
            return Err(ToolError::new(
                "scan-incomplete",
                format!(
                    "扫描未产生可查询结果（状态：{}）。",
                    terminal_status_label(summary.status)
                ),
            ));
        }
        let expected_root_id = summary.root_id.map(|id| id.0);
        let tree = builder
            .build(expected_root_id, true)
            .map_err(|message| ToolError::new("index-validation-failed", message))?;
        let root_node_id = tree.root_id().map(|id| id.to_string());

        self.next_scan_seq = self.next_scan_seq.saturating_add(1);
        let scan_id = format!("mcp-scan-{:04}", self.next_scan_seq);
        let node_count = tree.len();

        let retained = RetainedScan {
            scan_id: scan_id.clone(),
            root_id: root.root_id.clone(),
            root_display_label: root.display_label.clone(),
            root_identity: root.file_identity,
            status: summary.status,
            tree: Arc::new(tree),
            issue_count: summary.issue_count,
            issue_counts_by_kind: issue_counts_by_kind.clone(),
            issue_samples,
            workflow_cache: None,
        };
        self.retain_scan(retained);

        Ok(json!({
            "untrustedFilesystemData": true,
            "scanId": scan_id,
            "rootId": root.root_id,
            "rootNodeId": root_node_id,
            "rootDisplayLabel": root.display_label,
            "status": terminal_status_label(summary.status),
            "entriesSeen": summary.entries_seen.to_string(),
            "directoriesSeen": summary.directories_seen.to_string(),
            "indexedNodeCount": node_count,
            "logicalBytes": summary.logical_bytes_seen.to_string(),
            "allocatedBytes": summary.allocated_size.map(|n| n.to_string()),
            "issueCount": summary.issue_count.to_string(),
            "issuesByKind": issue_counts_by_kind,
            "elapsedMs": elapsed_ms,
        }))
    }

    fn tool_get_scope(&self, arguments: Value) -> Result<Value, ToolError> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase", deny_unknown_fields)]
        struct ScopeArgs {
            scan_id: String,
            node_id: Option<String>,
            offset: Option<u32>,
            limit: Option<u32>,
            sort: Option<ScanScopeSort>,
            size_metric: Option<ScanSizeMetric>,
            type_filter: Option<ScanTypeFilter>,
            age_filter: Option<ScanAgeFilter>,
        }
        let args: ScopeArgs = parse_args(arguments)?;
        let scan = self.get_scan(&args.scan_id)?;
        let target_node_id = match args.node_id.as_deref() {
            Some(raw) => parse_node_id(raw)?,
            None => scan.tree.root_id().ok_or_else(|| {
                ToolError::new("scan-root-missing", "该扫描结果没有可用的根节点。")
            })?,
        };
        let limit = args.limit.unwrap_or(50).clamp(1, MAX_MCP_SCOPE_LIMIT);
        let slice = scan
            .tree
            .query_scope(&ScanScopeQuery {
                node_id: target_node_id,
                offset: args.offset.unwrap_or(0),
                limit,
                sort: args.sort.unwrap_or(ScanScopeSort::SizeDesc),
                size_metric: args.size_metric.unwrap_or(ScanSizeMetric::Logical),
                type_filter: args.type_filter.unwrap_or(ScanTypeFilter::All),
                age_filter: args.age_filter.unwrap_or(ScanAgeFilter::All),
                now_ms: current_unix_ms(),
                include_nested_preview: false,
            })
            .ok_or_else(|| ToolError::new("unknown-node-id", "指定 nodeId 不属于当前扫描结果。"))?;

        Ok(json!({
            "untrustedFilesystemData": true,
            "scanId": scan.scan_id,
            "nodeId": slice.node_id.to_string(),
            "ancestors": slice.ancestors.iter().map(|n| self.format_node(n)).collect::<Vec<_>>(),
            "children": slice.children.iter().map(|n| self.format_node(n)).collect::<Vec<_>>(),
            "offset": slice.offset,
            "totalChildren": slice.total_children,
            "totalMatchingChildren": slice.total_matching_children,
            "hasMore": slice.has_more,
            "remainder": slice.remainder.map(|rem| json!({
                "itemCount": rem.item_count,
                "logicalBytes": rem.logical_bytes.to_string(),
                "allocatedBytes": rem.allocated_bytes.map(|n| n.to_string()),
                "fileCount": rem.file_count.to_string(),
                "directoryCount": rem.directory_count.to_string(),
            })),
        }))
    }

    fn tool_get_top_consumers(&self, arguments: Value) -> Result<Value, ToolError> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase", deny_unknown_fields)]
        struct TopArgs {
            scan_id: String,
            node_id: Option<String>,
            kind: Option<TopConsumerKind>,
            size_metric: Option<ScanSizeMetric>,
            limit: Option<usize>,
        }
        let args: TopArgs = parse_args(arguments)?;
        let scan = self.get_scan(&args.scan_id)?;
        let start_node_id = match args.node_id.as_deref() {
            Some(raw) => Some(parse_node_id(raw)?),
            None => None,
        };
        let kind = args.kind.unwrap_or(TopConsumerKind::Directories);
        let metric = args.size_metric.unwrap_or(ScanSizeMetric::Logical);
        let limit = args.limit.unwrap_or(20).clamp(1, MAX_MCP_TOP_LIMIT);
        let nodes = scan
            .tree
            .top_consumers(start_node_id, kind, metric, limit)
            .ok_or_else(|| {
                ToolError::new("unknown-node-id", "指定子树 nodeId 不属于当前扫描结果。")
            })?;

        Ok(json!({
            "untrustedFilesystemData": true,
            "scanId": scan.scan_id,
            "kind": match kind {
                TopConsumerKind::Directories => "directories",
                TopConsumerKind::Files => "files",
                TopConsumerKind::All => "all",
            },
            "sizeMetric": match metric {
                ScanSizeMetric::Logical => "logical",
                ScanSizeMetric::Allocated => "allocated",
            },
            "items": nodes.iter().map(|n| self.format_node(n)).collect::<Vec<_>>(),
        }))
    }

    fn tool_search_nodes(&self, arguments: Value) -> Result<Value, ToolError> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase", deny_unknown_fields)]
        struct SearchArgs {
            scan_id: String,
            query: String,
            type_filter: Option<ScanTypeFilter>,
            age_filter: Option<ScanAgeFilter>,
            limit: Option<u32>,
        }
        let args: SearchArgs = parse_args(arguments)?;
        if args.query.trim().is_empty()
            || args.query.contains('\0')
            || args.query.chars().count() > MAX_MCP_QUERY_CHARS
        {
            return Err(ToolError::new(
                "invalid-query",
                "搜索关键词不能为空、不能含 NUL，且最多 128 个字符。",
            ));
        }
        let scan = self.get_scan(&args.scan_id)?;
        let limit = args.limit.unwrap_or(30).clamp(1, MAX_MCP_SEARCH_LIMIT);
        let result = scan.tree.search(&ScanSearchQuery {
            query: &args.query,
            type_filter: args.type_filter.unwrap_or(ScanTypeFilter::All),
            age_filter: args.age_filter.unwrap_or(ScanAgeFilter::All),
            now_ms: current_unix_ms(),
            limit,
        });
        Ok(json!({
            "untrustedFilesystemData": true,
            "scanId": scan.scan_id,
            "totalMatches": result.total_matches,
            "truncated": result.truncated,
            "matches": result.matches.iter().map(|n| self.format_node(n)).collect::<Vec<_>>(),
        }))
    }

    fn tool_get_scan_issues_summary(&self, arguments: Value) -> Result<Value, ToolError> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase", deny_unknown_fields)]
        struct IssueArgs {
            scan_id: String,
            limit: Option<usize>,
        }
        let args: IssueArgs = parse_args(arguments)?;
        let scan = self.get_scan(&args.scan_id)?;
        let limit = args
            .limit
            .unwrap_or(20)
            .clamp(1, MAX_RETAINED_ISSUE_SAMPLES);
        let samples: Vec<Value> = scan
            .issue_samples
            .iter()
            .take(limit)
            .map(|sample| {
                json!({
                    "kind": sample.kind,
                    "displayPath": sample.display_path,
                    "platformCode": sample.platform_code,
                    "detail": sample.detail,
                })
            })
            .collect();
        Ok(json!({
            "untrustedFilesystemData": true,
            "scanId": scan.scan_id,
            "status": terminal_status_label(scan.status),
            "totalIssues": scan.issue_count.to_string(),
            "issuesByKind": scan.issue_counts_by_kind,
            "samples": samples,
        }))
    }

    fn tool_explain_rules(&mut self, arguments: Value) -> Result<Value, ToolError> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase", deny_unknown_fields)]
        struct ExplainArgs {
            scan_id: String,
            node_id: String,
        }
        let args: ExplainArgs = parse_args(arguments)?;
        let node_id = parse_node_id(&args.node_id)?;
        let (node, descendant_reparse, descendant_incomplete, tree_for_workflow, already_cached) = {
            let scan = self.get_scan(&args.scan_id)?;
            let node = scan.tree.get_node(node_id).ok_or_else(|| {
                ToolError::new("unknown-node-id", "指定 nodeId 不属于当前扫描结果。")
            })?;
            let (has_reparse, has_incomplete) = scan.tree.descendant_safety_summary(node_id);
            (
                node,
                has_reparse,
                has_incomplete,
                Arc::clone(&scan.tree),
                scan.workflow_cache.is_some(),
            )
        };

        // 按需计算并缓存 M4A 工作流只读语义（仅在树规模 <= 100,000 且单根完整时执行）。
        let workflow_status = if tree_for_workflow.len() > MAX_INLINE_WORKFLOW_NODES {
            "skipped-large-tree"
        } else {
            if !already_cached {
                let computed = compute_workflow_semantics(&tree_for_workflow);
                if let Some(scan) = self.scans.get_mut(&args.scan_id) {
                    scan.workflow_cache = Some(computed);
                }
            }
            "evaluated-inform-only"
        };

        let assessment = self
            .scans
            .get(&args.scan_id)
            .and_then(|scan| scan.workflow_cache.as_ref())
            .and_then(|map| map.get(&node_id));

        let protected_reason = self.classify_space_guard_readonly(&node);
        let assignments: Vec<Value> = assessment
            .map(|value| {
                value
                    .assignments
                    .iter()
                    .map(|assignment| {
                        json!({
                            "subjectId": assignment.subject.id,
                            "subjectName": assignment.subject.display_name,
                            "subjectKind": format!("{:?}", assignment.subject.kind),
                            "dataType": format!("{:?}", assignment.data_type),
                            "relations": assignment.relations.iter().map(|r| format!("{r:?}")).collect::<Vec<_>>(),
                            "consequences": assignment.consequences.iter().map(|c| format!("{c:?}")).collect::<Vec<_>>(),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();

        Ok(json!({
            "untrustedFilesystemData": true,
            "informOnly": true,
            "reclaimableGuarantee": false,
            "scanId": args.scan_id,
            "node": self.format_node(&node),
            "spaceGuard": {
                "protected": protected_reason.is_some(),
                "reason": protected_reason,
                "isScanRoot": node.parent_id.is_none(),
                "isReparsePoint": node.node_type == NodeType::ReparsePoint,
                "hasReparseDescendant": descendant_reparse,
                "hasIncompleteDescendant": descendant_incomplete,
            },
            "workflowExplanation": {
                "status": workflow_status,
                "assignments": assignments,
                "disclaimer": "Associated workflow size is informational only and does not imply safe or automatic deletion.",
            }
        }))
    }

    fn tool_submit_cleanup_draft(&mut self, arguments: Value) -> Result<Value, ToolError> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase", deny_unknown_fields)]
        struct DraftItemArg {
            node_id: String,
            reason: String,
            #[serde(default)]
            evidence_tags: Vec<String>,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase", deny_unknown_fields)]
        struct SubmitDraftArgs {
            scan_id: String,
            title: String,
            #[serde(default)]
            summary: String,
            #[serde(default)]
            source_agent: String,
            items: Vec<DraftItemArg>,
        }

        let inbox = self.draft_inbox.clone().ok_or_else(|| {
            ToolError::new("draft-submit-disabled", "当前 MCP 实例已禁用草案提交。")
        })?;
        let args: SubmitDraftArgs = parse_args(arguments)?;
        if args.items.is_empty() || args.items.len() > MAX_PROPOSAL_ITEMS {
            return Err(ToolError::new(
                "invalid-item-count",
                format!("草案必须包含 1 到 {MAX_PROPOSAL_ITEMS} 个建议项。"),
            ));
        }

        let scan = self.get_scan(&args.scan_id)?.clone();
        let mut proposal_items = Vec::with_capacity(args.items.len());
        let mut rejected_nodes = Vec::new();
        for (idx, item) in args.items.into_iter().enumerate() {
            let parsed_id = parse_node_id(&item.node_id)?;
            let Some(node) = scan.tree.get_node(parsed_id) else {
                return Err(ToolError::new(
                    "unknown-node-id",
                    format!("节点 `{}` 不属于扫描 `{}`。", item.node_id, scan.scan_id),
                ));
            };
            if node.parent_id.is_none()
                || node.node_type == NodeType::ReparsePoint
                || node.scan_state != ScanState::Complete
                || self.classify_space_guard_readonly(&node).is_some()
            {
                rejected_nodes.push(json!({
                    "nodeId": item.node_id,
                    "reason": "Target is a scan root, reparse point, incomplete observation, or Space Guard protected location.",
                }));
                continue;
            }
            let Some(identity) = node.file_id else {
                rejected_nodes.push(json!({
                    "nodeId": item.node_id,
                    "reason": "Missing stable FileIdentity; excluded fail-closed.",
                }));
                continue;
            };
            let cleaned_reason = sanitize_untrusted_text(&item.reason, MAX_REASON_CHARS);
            if cleaned_reason.is_empty() {
                return Err(ToolError::new(
                    "empty-reason",
                    "每个草案项目必须附带非空理由。",
                ));
            }
            proposal_items.push(DraftProposalItemV1 {
                proposed_item_id: format!("prop-{idx:04}"),
                node_id: Some(node.id.0.to_string()),
                // 桌面端需要匹配真实路径 + 核验 FileIdentity；此处不使用不可信外部输入，完全来自 Rust ScanTree。
                target_path: node.path.to_string_lossy().to_string(),
                expected_identity: Some(FileIdentityDto::from(identity)),
                reason: cleaned_reason,
                evidence_tags: item
                    .evidence_tags
                    .into_iter()
                    .take(MAX_EVIDENCE_TAGS)
                    .map(|tag| sanitize_untrusted_text(&tag, MAX_TAG_CHARS))
                    .filter(|tag| !tag.is_empty())
                    .collect(),
                suggested_action: ProposedActionKind::ReviewForRecycle,
            });
        }

        if proposal_items.is_empty() {
            return Err(ToolError::new(
                "no-eligible-draft-items",
                "提交的所有节点均被安全策略排除（受保护路径、扫描根、链接或未完整节点）；未生成草案。",
            ));
        }

        self.next_draft_seq = self.next_draft_seq.saturating_add(1);
        let now_ms = current_unix_ms();
        let draft_id = format!(
            "mcp-draft-{now_ms}-{}-{:04}",
            std::process::id(),
            self.next_draft_seq
        );
        let source_agent = {
            let cleaned = sanitize_untrusted_text(&args.source_agent, MAX_SOURCE_AGENT_CHARS);
            if cleaned.is_empty() {
                "local-mcp-agent".to_string()
            } else {
                cleaned
            }
        };
        let proposal = CleanupDraftProposalV1 {
            schema_version: DRAFT_PROPOSAL_SCHEMA_VERSION,
            draft_id: draft_id.clone(),
            source_agent,
            created_at_unix_ms: now_ms,
            root_display_label: scan.root_display_label.clone(),
            root_identity: Some(FileIdentityDto::from(scan.root_identity)),
            title: sanitize_untrusted_text(&args.title, MAX_TITLE_CHARS),
            summary: sanitize_untrusted_text(&args.summary, MAX_SUMMARY_CHARS),
            status: CleanupDraftProposalStatus::PendingUserReview,
            items: proposal_items,
        };

        let saved = inbox
            .submit(proposal)
            .map_err(|error| ToolError::new("draft-inbox-rejected", error.to_string()))?;

        Ok(json!({
            "executed": false,
            "draftId": saved.draft_id,
            "status": "pending-user-review",
            "acceptedItemCount": saved.items.len(),
            "excludedBySafetyFilter": rejected_nodes,
            "nextStep": "No files were modified. Ask the user to open SlothSpace Desktop -> Cleanup Basket to inspect, preview, confirm, and move approved items to Windows Recycle Bin.",
        }))
    }

    fn tool_list_draft_statuses(&self, arguments: Value) -> Result<Value, ToolError> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase", deny_unknown_fields)]
        struct StatusArgs {
            draft_id: Option<String>,
        }
        let args: StatusArgs = parse_args(arguments)?;
        let inbox = self.draft_inbox.as_ref().ok_or_else(|| {
            ToolError::new("draft-submit-disabled", "当前 MCP 实例未启用草案队列。")
        })?;
        let drafts = if let Some(draft_id) = args.draft_id.as_deref() {
            vec![inbox
                .get(draft_id)
                .map_err(|error| ToolError::new("draft-not-found", error.to_string()))?]
        } else {
            inbox
                .list()
                .map_err(|error| ToolError::new("draft-inbox-error", error.to_string()))?
        };
        let summaries: Vec<Value> = drafts
            .into_iter()
            .map(|draft| {
                json!({
                    "draftId": draft.draft_id,
                    "title": draft.title,
                    "sourceAgent": draft.source_agent,
                    "status": draft.status,
                    "itemCount": draft.items.len(),
                    "createdAtUnixMs": draft.created_at_unix_ms.to_string(),
                })
            })
            .collect();
        Ok(json!({
            "drafts": summaries,
        }))
    }

    fn find_authorized_root(&self, root_id: &str) -> Option<&AuthorizedRoot> {
        self.config
            .roots
            .iter()
            .find(|root| root.root_id == root_id)
    }

    fn get_scan(&self, scan_id: &str) -> Result<&RetainedScan, ToolError> {
        self.scans.get(scan_id).ok_or_else(|| {
            ToolError::new(
                "unknown-scan-id",
                "未找到指定 scanId（可能尚未扫描或已被较新扫描淘汰）。",
            )
        })
    }

    fn retain_scan(&mut self, scan: RetainedScan) {
        let scan_id = scan.scan_id.clone();
        self.scans.insert(scan_id.clone(), scan);
        self.scan_order.push_back(scan_id);
        while self.scan_order.len() > MAX_RETAINED_SCANS {
            if let Some(oldest) = self.scan_order.pop_front() {
                self.scans.remove(&oldest);
            }
        }
    }

    fn format_node(&self, node: &FileSystemNode) -> Value {
        let display_name = sanitize_untrusted_text(&node.name.to_string_lossy(), 512);
        let display_path = format_display_path(&node.path, self.config.redact_paths);
        json!({
            "nodeId": node.id.0.to_string(),
            "parentId": node.parent_id.map(|id| id.0.to_string()),
            "name": display_name,
            "displayPath": display_path,
            "kind": match node.node_type {
                NodeType::Directory => "directory",
                NodeType::File => "file",
                NodeType::ReparsePoint => "link",
            },
            "logicalBytes": node.logical_size.to_string(),
            "allocatedBytes": node.allocated_size.map(|n| n.to_string()),
            "fileCount": node.file_count.to_string(),
            "directoryCount": node.directory_count.to_string(),
            "scanState": scan_state_label(&node.scan_state),
            "hardLinkCount": node.hard_link_count,
            "reparseTag": node.reparse_tag,
            "modifiedAtMs": node.modified_at.and_then(system_time_ms),
        })
    }

    fn format_issue_sample(&self, issue: &ScanIssue) -> IssueSample {
        IssueSample {
            kind: issue_kind_label(issue.kind),
            display_path: format_display_path(&issue.path, self.config.redact_paths),
            platform_code: issue.platform_code,
            detail: sanitize_untrusted_text(&issue.detail, 240),
        }
    }

    fn classify_space_guard_readonly(&self, node: &FileSystemNode) -> Option<&'static str> {
        let candidate = strip_verbatim(&node.path);
        // 卷根本身（如 C:\）永远受保护。
        let components: Vec<_> = candidate.components().collect();
        if components.len() <= 2
            && matches!(components.first(), Some(Component::Prefix(_)))
            && matches!(components.get(1), Some(Component::RootDir) | None)
        {
            return Some("Volume root is protected by Space Guard.");
        }
        // 卷级受保护系统目录。
        if let Some(Component::Normal(top_dir)) = components.get(2) {
            let lower = top_dir.to_string_lossy().to_lowercase();
            if lower == "$recycle.bin" || lower == "system volume information" {
                return Some("Windows volume system directory is protected by Space Guard.");
            }
        }
        let Some(locations) = self.protected_locations.as_ref() else {
            return Some("Protected Windows locations could not be verified (fail-closed).");
        };
        let protected_bases = [
            (
                Path::new(&locations.windows),
                "Windows system directory is protected by Space Guard.",
            ),
            (
                Path::new(&locations.program_files),
                "Program Files is protected; installed applications must use official uninstallers.",
            ),
            (
                Path::new(&locations.program_files_x86),
                "Program Files (x86) is protected; installed applications must use official uninstallers.",
            ),
            (
                Path::new(&locations.program_data),
                "ProgramData is protected by Space Guard.",
            ),
        ];
        for (base, reason) in protected_bases {
            if path_starts_with_windows(candidate, base) {
                return Some(reason);
            }
        }
        None
    }
}

fn compute_workflow_semantics(tree: &ScanTree) -> HashMap<u64, SemanticAssessment> {
    let nodes = tree.all_nodes();
    let Some(root) = tree.root_node() else {
        return HashMap::new();
    };
    if root.node_type != NodeType::Directory || root.scan_state != ScanState::Complete {
        return HashMap::new();
    }
    let context = CollectionContext {
        scan_root: Some(root.path),
        ..CollectionContext::default()
    };
    let Ok(collected) = ScanTreeSemanticCollector.collect(&nodes, &context) else {
        return HashMap::new();
    };
    collected
        .semantic_observations
        .iter()
        .map(|observation| {
            let assessment = DevelopmentWorkflowRules.assess(observation);
            (assessment.node_id.0, assessment)
        })
        .collect()
}

fn parse_args<T: for<'de> Deserialize<'de>>(arguments: Value) -> Result<T, ToolError> {
    let normalized = if arguments.is_null() {
        json!({})
    } else {
        arguments
    };
    serde_json::from_value(normalized).map_err(|error| {
        ToolError::new(
            "invalid-arguments",
            format!("工具参数格式无效或包含未允许字段：{error}"),
        )
    })
}

fn parse_node_id(raw: &str) -> Result<u64, ToolError> {
    if raw.is_empty() || raw.len() > 20 || !raw.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(ToolError::new("invalid-node-id", "节点标识格式无效。"));
    }
    let id = raw
        .parse::<u64>()
        .map_err(|_| ToolError::new("invalid-node-id", "节点标识格式无效。"))?;
    if id == 0 || id.to_string() != raw {
        return Err(ToolError::new("invalid-node-id", "节点标识不规范。"));
    }
    Ok(id)
}

fn strip_verbatim(path: &Path) -> &Path {
    path.to_str()
        .and_then(|text| text.strip_prefix(r"\\?\"))
        .map(Path::new)
        .unwrap_or(path)
}

fn paths_equal_windows(left: &Path, right: &Path) -> bool {
    let left_c: Vec<_> = strip_verbatim(left).components().collect();
    let right_c: Vec<_> = strip_verbatim(right).components().collect();
    left_c.len() == right_c.len()
        && left_c
            .iter()
            .zip(right_c.iter())
            .all(|(a, b)| component_eq_windows(*a, *b))
}

fn path_starts_with_windows(candidate: &Path, base: &Path) -> bool {
    let cand_c: Vec<_> = strip_verbatim(candidate).components().collect();
    let base_c: Vec<_> = strip_verbatim(base).components().collect();
    if base_c.is_empty() || cand_c.len() < base_c.len() {
        return false;
    }
    cand_c
        .iter()
        .zip(base_c.iter())
        .all(|(a, b)| component_eq_windows(*a, *b))
}

fn component_eq_windows(left: Component<'_>, right: Component<'_>) -> bool {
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

fn terminal_status_label(status: ScanTerminalStatus) -> &'static str {
    match status {
        ScanTerminalStatus::Completed => "completed",
        ScanTerminalStatus::Partial => "partial",
        ScanTerminalStatus::Cancelled => "cancelled",
        ScanTerminalStatus::Failed => "failed",
    }
}

fn scan_state_label(state: &ScanState) -> &'static str {
    match state {
        ScanState::Complete => "complete",
        ScanState::AccessDenied => "access-denied",
        ScanState::LinkNotFollowed => "link-not-followed",
        ScanState::Disappeared => "disappeared",
        ScanState::ChangedDuringScan => "changed-during-scan",
        ScanState::DescendantIncomplete => "descendant-incomplete",
        ScanState::Incomplete(_) => "metadata-unavailable",
    }
}

fn issue_kind_label(kind: ScanIssueKind) -> &'static str {
    match kind {
        ScanIssueKind::AccessDenied => "access-denied",
        ScanIssueKind::NotFound => "not-found",
        ScanIssueKind::ChangedDuringScan => "changed-during-scan",
        ScanIssueKind::ReparsePointNotFollowed => "reparse-point-not-followed",
        ScanIssueKind::InvalidMetadata | ScanIssueKind::InvalidChildName => "metadata-unavailable",
        ScanIssueKind::DirectoryReadFailed | ScanIssueKind::Platform | ScanIssueKind::Internal => {
            "platform-error"
        }
    }
}

fn system_time_ms(value: SystemTime) -> Option<String> {
    value
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|duration| u64::try_from(duration.as_millis()).ok())
        .map(|ms| ms.to_string())
}

fn current_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|duration| u64::try_from(duration.as_millis()).ok())
        .unwrap_or(0)
}
