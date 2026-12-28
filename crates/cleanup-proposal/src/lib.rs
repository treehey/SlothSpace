//! 声明式、不可执行的 Draft-only 清理草案契约与本地有界 Draft Inbox（ADR-009）。
//!
//! 本 crate 故意不包含任何删除、回收站、卸载、Shell 或确认执行代码。
//! 外部本地 MCP Server 仅能通过本契约向当前用户的本地 Draft Inbox 写入待审草案；
//! SlothSpace 桌面端读取时将其视为完全不可信输入，必须重新绑定真实 `ScanTree`、
//! 核验 `FileIdentity`、通过 `Space Guard` 与人类二次确认后才能进入回收站流程。

use std::collections::BTreeSet;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use fs_model::FileIdentity;
use serde::{Deserialize, Serialize};

/// 草案协议版本。
pub const DRAFT_PROPOSAL_SCHEMA_VERSION: u8 = 1;
/// 单份外部草案最多允许包含的候选项目数。
pub const MAX_PROPOSAL_ITEMS: usize = 64;
/// 本地 Draft Inbox 允许同时存在的待审（`pending-user-review`）草案上限。
pub const MAX_PENDING_INBOX_DRAFTS: usize = 16;
/// 本地 Draft Inbox 保留的历史文件总数上限（超出时自动清理最旧的终态记录）。
pub const MAX_TOTAL_INBOX_FILES: usize = 32;
/// 单份草案序列化后的最大字节数（64 KiB）。
pub const MAX_PROPOSAL_FILE_BYTES: usize = 65_536;
/// 草案标题最大字符数。
pub const MAX_TITLE_CHARS: usize = 120;
/// 草案摘要最大字符数。
pub const MAX_SUMMARY_CHARS: usize = 500;
/// 单项理由最大字符数。
pub const MAX_REASON_CHARS: usize = 500;
/// 单项证据标签最大数量。
pub const MAX_EVIDENCE_TAGS: usize = 8;
/// 单个证据标签最大字符数。
pub const MAX_TAG_CHARS: usize = 48;
/// 来源 Agent 标识最大字符数。
pub const MAX_SOURCE_AGENT_CHARS: usize = 64;
/// 展示路径最大字符数。
pub const MAX_PATH_CHARS: usize = 4_096;

/// 外部草案的审阅生命周期状态（不包含任何“自动执行”状态）。
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CleanupDraftProposalStatus {
    /// 等待用户在 SlothSpace 桌面端审阅。
    PendingUserReview,
    /// 用户已在桌面端将其导入 Cleanup Basket 预演。
    Imported,
    /// 用户已在桌面端忽略/驳回。
    Dismissed,
    /// 因原扫描范围失效或超时而过期。
    Expired,
}

/// 草案允许声明的唯一动作类型：仅限提请人类在桌面端预演回收站移除。
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProposedActionKind {
    /// 提请桌面端人工审核并决定是否走 Windows 回收站。
    ReviewForRecycle,
}

/// 跨进程无损序列化用的文件身份 DTO（十进制字符串避免 JSON 浮点精度截断）。
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FileIdentityDto {
    /// 卷序列号十进制字符串。
    pub volume_serial: String,
    /// 文件索引号十进制字符串（支持 128 位 NTFS 文件 ID）。
    pub file_index: String,
}

impl FileIdentityDto {
    /// 将十进制字符串严格解析回领域 [`FileIdentity`]。
    pub fn to_file_identity(&self) -> Option<FileIdentity> {
        let volume_serial = self.volume_serial.parse::<u64>().ok()?;
        let file_index = self.file_index.parse::<u128>().ok()?;
        if volume_serial.to_string() != self.volume_serial
            || file_index.to_string() != self.file_index
        {
            return None;
        }
        Some(FileIdentity {
            volume_serial,
            file_index,
        })
    }
}

impl From<FileIdentity> for FileIdentityDto {
    fn from(value: FileIdentity) -> Self {
        Self {
            volume_serial: value.volume_serial.to_string(),
            file_index: value.file_index.to_string(),
        }
    }
}

/// 草案中的单个候选建议项。
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DraftProposalItemV1 {
    /// 草案内部项标识（严格 ASCII token）。
    pub proposed_item_id: String,
    /// 外部扫描会话内的不透明节点 ID（仅作参考，不具授权效力）。
    pub node_id: Option<String>,
    /// 候选目标展示路径（仅作匹配线索，桌面端必须按真实 `ScanTree` 与 `FileIdentity` 重新绑定）。
    pub target_path: String,
    /// 观测到的物理文件身份（用于防路径替换/TOCTOU 核验）。
    pub expected_identity: Option<FileIdentityDto>,
    /// 外部 Agent 提供的纯文本理由（已清洗控制字符与双向文本覆盖字符）。
    pub reason: String,
    /// 结构化证据标签（如 `build-artifact`、`large-directory`）。
    pub evidence_tags: Vec<String>,
    /// 唯一允许的建议动作。
    pub suggested_action: ProposedActionKind,
}

/// ADR-009 Draft-only 清理草案信封 V1。
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CleanupDraftProposalV1 {
    /// 必须固定为 [`DRAFT_PROPOSAL_SCHEMA_VERSION`]。
    pub schema_version: u8,
    /// 全局不透明草案标识（严格 ASCII token，同时作为安全文件名）。
    pub draft_id: String,
    /// 提交草案的外部本地 Agent 名称。
    pub source_agent: String,
    /// 创建时间（Unix 毫秒）。
    pub created_at_unix_ms: u64,
    /// 扫描根展示标签。
    pub root_display_label: String,
    /// 扫描根身份锚点。
    pub root_identity: Option<FileIdentityDto>,
    /// 草案标题。
    pub title: String,
    /// 草案总体说明。
    pub summary: String,
    /// 当前审阅状态。
    pub status: CleanupDraftProposalStatus,
    /// 候选建议列表（1..=64 项）。
    pub items: Vec<DraftProposalItemV1>,
}

/// 草案校验或本地 Draft Inbox 操作的结构化错误。
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum DraftInboxError {
    /// 协议版本不匹配。
    UnsupportedSchemaVersion,
    /// 草案 ID 或项 ID 非法。
    InvalidIdentifier,
    /// 候选数量为空、超出上限或重复。
    InvalidItems,
    /// 文本或路径字段为空或非法。
    InvalidContent,
    /// 序列化体积超过安全上限。
    EnvelopeTooLarge,
    /// 待审队列已满（拒绝继续写入以防洪泛）。
    InboxFull,
    /// 目标草案不存在。
    NotFound,
    /// Inbox 目录自身存在重解析点等不安全状态。
    UnsafeInboxLocation,
    /// 本地文件系统 I/O 失败。
    Io(String),
}

impl std::fmt::Display for DraftInboxError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnsupportedSchemaVersion => formatter.write_str("不支持的清理草案协议版本。"),
            Self::InvalidIdentifier => formatter.write_str("清理草案或项目标识无效。"),
            Self::InvalidItems => {
                formatter.write_str("清理草案必须包含 1 到 64 个不重复的有效建议项。")
            }
            Self::InvalidContent => formatter.write_str("清理草案文本或路径内容无效。"),
            Self::EnvelopeTooLarge => formatter.write_str("清理草案体积超出安全上限（64 KiB）。"),
            Self::InboxFull => formatter.write_str(
                "桌面端待审草案队列已满（最多 16 份）；请先在 SlothSpace 中处理已有草案。",
            ),
            Self::NotFound => formatter.write_str("未找到指定的清理草案。"),
            Self::UnsafeInboxLocation => {
                formatter.write_str("本地草案目录不安全（检测到链接或异常位置）。")
            }
            Self::Io(detail) => write!(formatter, "本地草案队列读写失败：{detail}"),
        }
    }
}

impl std::error::Error for DraftInboxError {}

/// 清洗外部不可信纯文本：去除 NUL、控制字符与 Unicode 双向覆盖字符（防视觉欺骗/提示注入），并按字符数截断。
pub fn sanitize_untrusted_text(raw: &str, max_chars: usize) -> String {
    let mut cleaned = String::with_capacity(raw.len().min(max_chars.saturating_mul(4)));
    let mut count = 0_usize;
    let mut last_was_space = false;
    for ch in raw.chars() {
        if count >= max_chars {
            break;
        }
        if is_bidi_or_unsafe_control(ch) {
            continue;
        }
        if ch.is_control() || ch == '\t' || ch == '\r' || ch == '\n' {
            if !last_was_space && !cleaned.is_empty() {
                cleaned.push(' ');
                count += 1;
                last_was_space = true;
            }
            continue;
        }
        cleaned.push(ch);
        count += 1;
        last_was_space = ch == ' ';
    }
    cleaned.trim().to_string()
}

fn is_bidi_or_unsafe_control(ch: char) -> bool {
    matches!(
        ch,
        '\u{0000}'
            | '\u{061C}'
            | '\u{200E}'
            | '\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2066}'..='\u{2069}'
            | '\u{FEFF}'
    )
}

/// 严格校验不透明草案/项标识符（仅允许 ASCII 字母数字与 `-` `_`，无路径分隔符）。
pub fn is_valid_draft_token(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 96
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

fn is_valid_optional_node_id(value: Option<&str>) -> bool {
    match value {
        None => true,
        Some(raw) => {
            !raw.is_empty()
                && raw.len() <= 20
                && raw.bytes().all(|byte| byte.is_ascii_digit())
                && raw
                    .parse::<u64>()
                    .ok()
                    .is_some_and(|n| n > 0 && n.to_string() == raw)
        }
    }
}

/// 对草案信封执行完整规范化、不可信文本清洗与边界校验。
pub fn validate_and_sanitize_proposal(
    mut proposal: CleanupDraftProposalV1,
) -> Result<CleanupDraftProposalV1, DraftInboxError> {
    if proposal.schema_version != DRAFT_PROPOSAL_SCHEMA_VERSION {
        return Err(DraftInboxError::UnsupportedSchemaVersion);
    }
    if !is_valid_draft_token(&proposal.draft_id) {
        return Err(DraftInboxError::InvalidIdentifier);
    }
    if proposal.items.is_empty() || proposal.items.len() > MAX_PROPOSAL_ITEMS {
        return Err(DraftInboxError::InvalidItems);
    }

    proposal.source_agent = sanitize_untrusted_text(&proposal.source_agent, MAX_SOURCE_AGENT_CHARS);
    if proposal.source_agent.is_empty() {
        proposal.source_agent = "local-mcp-agent".to_string();
    }
    proposal.root_display_label =
        sanitize_untrusted_text(&proposal.root_display_label, MAX_PATH_CHARS);
    proposal.title = sanitize_untrusted_text(&proposal.title, MAX_TITLE_CHARS);
    proposal.summary = sanitize_untrusted_text(&proposal.summary, MAX_SUMMARY_CHARS);
    if proposal.title.is_empty() {
        return Err(DraftInboxError::InvalidContent);
    }

    if let Some(ref root_id) = proposal.root_identity {
        if root_id.to_file_identity().is_none() {
            return Err(DraftInboxError::InvalidIdentifier);
        }
    }

    let mut seen_item_ids = BTreeSet::new();
    let mut seen_paths = BTreeSet::new();
    for item in &mut proposal.items {
        if !is_valid_draft_token(&item.proposed_item_id)
            || !seen_item_ids.insert(item.proposed_item_id.clone())
        {
            return Err(DraftInboxError::InvalidIdentifier);
        }
        if !is_valid_optional_node_id(item.node_id.as_deref()) {
            return Err(DraftInboxError::InvalidIdentifier);
        }
        if let Some(ref expected_id) = item.expected_identity {
            if expected_id.to_file_identity().is_none() {
                return Err(DraftInboxError::InvalidIdentifier);
            }
        }
        item.target_path = sanitize_untrusted_text(&item.target_path, MAX_PATH_CHARS);
        if item.target_path.is_empty() || !seen_paths.insert(item.target_path.to_lowercase()) {
            return Err(DraftInboxError::InvalidItems);
        }
        item.reason = sanitize_untrusted_text(&item.reason, MAX_REASON_CHARS);
        if item.reason.is_empty() {
            return Err(DraftInboxError::InvalidContent);
        }
        item.evidence_tags = item
            .evidence_tags
            .iter()
            .take(MAX_EVIDENCE_TAGS)
            .map(|tag| sanitize_untrusted_text(tag, MAX_TAG_CHARS))
            .filter(|tag| !tag.is_empty())
            .collect();
    }

    let serialized =
        serde_json::to_vec(&proposal).map_err(|error| DraftInboxError::Io(error.to_string()))?;
    if serialized.len() > MAX_PROPOSAL_FILE_BYTES {
        return Err(DraftInboxError::EnvelopeTooLarge);
    }
    Ok(proposal)
}

/// 有界本地 Draft Inbox 目录存储（当前用户作用域，零网络端口）。
#[derive(Clone, Debug)]
pub struct LocalDraftInbox {
    dir: PathBuf,
}

impl LocalDraftInbox {
    /// 绑定一个显式本地目录路径。
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    /// 返回当前用户本地默认的 SlothSpace Draft Inbox 目录（`%LOCALAPPDATA%\com.treehey.slothspace\draft-inbox`）。
    pub fn default_user_dir() -> Option<PathBuf> {
        std::env::var_os("LOCALAPPDATA")
            .filter(|value| !value.is_empty())
            .map(|base| {
                PathBuf::from(base)
                    .join("com.treehey.slothspace")
                    .join("draft-inbox")
            })
    }

    /// 返回绑定的 Inbox 路径。
    pub fn path(&self) -> &Path {
        &self.dir
    }

    /// 提交一份新的待审草案（始终强制状态为 `PendingUserReview`，校验上限并原子落盘）。
    pub fn submit(
        &self,
        mut proposal: CleanupDraftProposalV1,
    ) -> Result<CleanupDraftProposalV1, DraftInboxError> {
        proposal.status = CleanupDraftProposalStatus::PendingUserReview;
        let validated = validate_and_sanitize_proposal(proposal)?;
        self.ensure_safe_dir()?;

        let existing = self.list()?;
        let pending_count = existing
            .iter()
            .filter(|entry| entry.status == CleanupDraftProposalStatus::PendingUserReview)
            .count();
        if pending_count >= MAX_PENDING_INBOX_DRAFTS {
            return Err(DraftInboxError::InboxFull);
        }

        self.write_atomic(&validated)?;
        self.prune_overflow()?;
        Ok(validated)
    }

    /// 列出本地 Inbox 中所有合法草案（按创建时间降序；自动忽略损坏文件、链接与超大文件）。
    pub fn list(&self) -> Result<Vec<CleanupDraftProposalV1>, DraftInboxError> {
        if !self.dir.exists() {
            return Ok(Vec::new());
        }
        self.verify_existing_dir_is_not_link()?;
        let entries = fs::read_dir(&self.dir).map_err(map_io)?;
        let mut drafts = Vec::new();
        for entry in entries.flatten() {
            if drafts.len() >= MAX_TOTAL_INBOX_FILES.saturating_mul(2) {
                break;
            }
            let path = entry.path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
                continue;
            }
            let Ok(meta) = fs::symlink_metadata(&path) else {
                continue;
            };
            if !meta.file_type().is_file()
                || is_reparse_point(&meta)
                || meta.len() > MAX_PROPOSAL_FILE_BYTES as u64
            {
                continue;
            }
            let Ok(bytes) = read_bounded(&path, MAX_PROPOSAL_FILE_BYTES) else {
                continue;
            };
            let Ok(parsed) = serde_json::from_slice::<CleanupDraftProposalV1>(&bytes) else {
                continue;
            };
            if let Ok(validated) = validate_and_sanitize_proposal(parsed) {
                drafts.push(validated);
            }
        }
        drafts.sort_by(|left, right| {
            right
                .created_at_unix_ms
                .cmp(&left.created_at_unix_ms)
                .then_with(|| left.draft_id.cmp(&right.draft_id))
        });
        Ok(drafts)
    }

    /// 按不透明 `draft_id` 读取单份合法草案。
    pub fn get(&self, draft_id: &str) -> Result<CleanupDraftProposalV1, DraftInboxError> {
        if !is_valid_draft_token(draft_id) {
            return Err(DraftInboxError::InvalidIdentifier);
        }
        if !self.dir.exists() {
            return Err(DraftInboxError::NotFound);
        }
        self.verify_existing_dir_is_not_link()?;
        let file_path = self.draft_file_path(draft_id);
        let meta = fs::symlink_metadata(&file_path).map_err(|error| {
            if error.kind() == io::ErrorKind::NotFound {
                DraftInboxError::NotFound
            } else {
                map_io(error)
            }
        })?;
        if !meta.file_type().is_file() || is_reparse_point(&meta) {
            return Err(DraftInboxError::UnsafeInboxLocation);
        }
        if meta.len() > MAX_PROPOSAL_FILE_BYTES as u64 {
            return Err(DraftInboxError::EnvelopeTooLarge);
        }
        let bytes = read_bounded(&file_path, MAX_PROPOSAL_FILE_BYTES)?;
        let parsed: CleanupDraftProposalV1 =
            serde_json::from_slice(&bytes).map_err(|_| DraftInboxError::InvalidContent)?;
        let validated = validate_and_sanitize_proposal(parsed)?;
        if validated.draft_id != draft_id {
            return Err(DraftInboxError::InvalidIdentifier);
        }
        Ok(validated)
    }

    /// 更新草案审阅状态（如 `Imported` / `Dismissed` / `Expired`）。
    pub fn update_status(
        &self,
        draft_id: &str,
        status: CleanupDraftProposalStatus,
    ) -> Result<CleanupDraftProposalV1, DraftInboxError> {
        let mut proposal = self.get(draft_id)?;
        proposal.status = status;
        let validated = validate_and_sanitize_proposal(proposal)?;
        self.write_atomic(&validated)?;
        Ok(validated)
    }

    fn draft_file_path(&self, draft_id: &str) -> PathBuf {
        self.dir.join(format!("{draft_id}.json"))
    }

    fn ensure_safe_dir(&self) -> Result<(), DraftInboxError> {
        if self.dir.exists() {
            self.verify_existing_dir_is_not_link()?;
            return Ok(());
        }
        fs::create_dir_all(&self.dir).map_err(map_io)?;
        self.verify_existing_dir_is_not_link()
    }

    fn verify_existing_dir_is_not_link(&self) -> Result<(), DraftInboxError> {
        let meta = fs::symlink_metadata(&self.dir).map_err(map_io)?;
        if is_reparse_point(&meta) || !meta.file_type().is_dir() {
            return Err(DraftInboxError::UnsafeInboxLocation);
        }
        Ok(())
    }

    fn write_atomic(&self, proposal: &CleanupDraftProposalV1) -> Result<(), DraftInboxError> {
        self.verify_existing_dir_is_not_link()?;
        let payload = serde_json::to_vec_pretty(proposal)
            .map_err(|error| DraftInboxError::Io(error.to_string()))?;
        if payload.len() > MAX_PROPOSAL_FILE_BYTES {
            return Err(DraftInboxError::EnvelopeTooLarge);
        }
        let final_path = self.draft_file_path(&proposal.draft_id);
        let temp_path = self
            .dir
            .join(format!(".{}.{}.tmp", proposal.draft_id, std::process::id()));
        for candidate in [&final_path, &temp_path] {
            if let Ok(meta) = fs::symlink_metadata(candidate) {
                if !meta.file_type().is_file() || is_reparse_point(&meta) {
                    return Err(DraftInboxError::UnsafeInboxLocation);
                }
            }
        }
        fs::write(&temp_path, &payload).map_err(map_io)?;
        if final_path.exists() {
            let _ = fs::remove_file(&final_path);
        }
        fs::rename(&temp_path, &final_path).map_err(|error| {
            let _ = fs::remove_file(&temp_path);
            map_io(error)
        })
    }

    fn prune_overflow(&self) -> Result<(), DraftInboxError> {
        let drafts = self.list()?;
        if drafts.len() <= MAX_TOTAL_INBOX_FILES {
            return Ok(());
        }
        let mut removable: Vec<&CleanupDraftProposalV1> = drafts
            .iter()
            .filter(|draft| draft.status != CleanupDraftProposalStatus::PendingUserReview)
            .collect();
        removable.sort_by_key(|draft| draft.created_at_unix_ms);
        let excess = drafts.len().saturating_sub(MAX_TOTAL_INBOX_FILES);
        for draft in removable.into_iter().take(excess) {
            let _ = fs::remove_file(self.draft_file_path(&draft.draft_id));
        }
        Ok(())
    }
}

fn is_reparse_point(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
        meta.file_type().is_symlink()
            || (meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0
    }
    #[cfg(not(windows))]
    {
        meta.file_type().is_symlink()
    }
}

fn read_bounded(path: &Path, max_bytes: usize) -> Result<Vec<u8>, DraftInboxError> {
    let file = fs::File::open(path).map_err(map_io)?;
    let mut buffer = Vec::new();
    file.take(max_bytes.saturating_add(1) as u64)
        .read_to_end(&mut buffer)
        .map_err(map_io)?;
    if buffer.len() > max_bytes {
        return Err(DraftInboxError::EnvelopeTooLarge);
    }
    Ok(buffer)
}

fn map_io(error: io::Error) -> DraftInboxError {
    DraftInboxError::Io(error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_proposal(draft_id: &str) -> CleanupDraftProposalV1 {
        CleanupDraftProposalV1 {
            schema_version: DRAFT_PROPOSAL_SCHEMA_VERSION,
            draft_id: draft_id.to_string(),
            source_agent: "codex-local".to_string(),
            created_at_unix_ms: 1_766_000_000_000,
            root_display_label: r"D:\Fixture".to_string(),
            root_identity: Some(FileIdentityDto {
                volume_serial: "42".to_string(),
                file_index: "1".to_string(),
            }),
            title: "Clean Rust build artifacts".to_string(),
            summary: "Target folder can be rebuilt via cargo build.".to_string(),
            status: CleanupDraftProposalStatus::PendingUserReview,
            items: vec![DraftProposalItemV1 {
                proposed_item_id: "prop-0001".to_string(),
                node_id: Some("12".to_string()),
                target_path: r"D:\Fixture\target".to_string(),
                expected_identity: Some(FileIdentityDto {
                    volume_serial: "42".to_string(),
                    file_index: "120".to_string(),
                }),
                reason: "Cargo build cache".to_string(),
                evidence_tags: vec!["cargo-target".to_string()],
                suggested_action: ProposedActionKind::ReviewForRecycle,
            }],
        }
    }

    #[test]
    fn rejects_unknown_fields_invalid_ids_and_non_recycle_actions() {
        let bad_action = r#"{
            "schemaVersion": 1,
            "draftId": "draft-1",
            "sourceAgent": "agent",
            "createdAtUnixMs": 1,
            "rootDisplayLabel": "D:\\Fixture",
            "rootIdentity": null,
            "title": "Bad",
            "summary": "Bad",
            "status": "pending-user-review",
            "items": [{
                "proposedItemId": "p1",
                "nodeId": "2",
                "targetPath": "D:\\Fixture\\a",
                "expectedIdentity": null,
                "reason": "test",
                "evidenceTags": [],
                "suggestedAction": "permanent-delete"
            }]
        }"#;
        assert!(serde_json::from_str::<CleanupDraftProposalV1>(bad_action).is_err());

        let mut traversal = sample_proposal(r"..\escape");
        assert_eq!(
            validate_and_sanitize_proposal(traversal.clone()),
            Err(DraftInboxError::InvalidIdentifier)
        );
        traversal.draft_id = "ok-draft".to_string();
        traversal.items[0].node_id = Some("01".to_string());
        assert_eq!(
            validate_and_sanitize_proposal(traversal),
            Err(DraftInboxError::InvalidIdentifier)
        );
    }

    #[test]
    fn sanitizes_bidi_and_control_characters_against_prompt_and_display_spoofing() {
        let mut proposal = sample_proposal("draft-sanitize");
        proposal.title = "Review \u{202E}txt.exe\0\nnow".to_string();
        proposal.items[0].reason = "line1\r\n\t\u{2066}hidden".to_string();

        let sanitized = validate_and_sanitize_proposal(proposal).unwrap();
        assert!(!sanitized.title.contains('\u{202E}'));
        assert!(!sanitized.title.contains('\0'));
        assert!(!sanitized.title.contains('\n'));
        assert_eq!(sanitized.items[0].reason, "line1 hidden");
    }

    #[test]
    fn local_inbox_enforces_pending_cap_and_ignores_corrupt_files() {
        let temp = std::env::temp_dir().join(format!(
            "slothspace-draft-inbox-test-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&temp);
        let inbox = LocalDraftInbox::new(temp.clone());

        for idx in 0..MAX_PENDING_INBOX_DRAFTS {
            let mut proposal = sample_proposal(&format!("draft-{idx:02}"));
            proposal.created_at_unix_ms += idx as u64;
            inbox.submit(proposal).expect("within inbox limit");
        }
        assert_eq!(
            inbox.submit(sample_proposal("draft-overflow")),
            Err(DraftInboxError::InboxFull)
        );

        // 写入损坏文件与超大文件不应导致 list 失败，get 必须拒绝超大文件。
        fs::write(temp.join("corrupt.json"), b"{not-json").unwrap();
        fs::write(
            temp.join("oversize.json"),
            vec![b' '; MAX_PROPOSAL_FILE_BYTES + 128],
        )
        .unwrap();
        assert_eq!(
            inbox.get("oversize"),
            Err(DraftInboxError::EnvelopeTooLarge)
        );
        let listed = inbox.list().unwrap();
        assert_eq!(listed.len(), MAX_PENDING_INBOX_DRAFTS);

        // 标记一份已忽略后可再次提交新草案。
        inbox
            .update_status("draft-00", CleanupDraftProposalStatus::Dismissed)
            .unwrap();
        assert!(inbox.submit(sample_proposal("draft-after-dismiss")).is_ok());

        let _ = fs::remove_dir_all(&temp);
    }
}
