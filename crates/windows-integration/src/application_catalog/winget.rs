//! WinGet 包列表可选 correlation adapter（M4B WP4）。
//!
//! 通过 `winget export --output -` 采集已安装包的 JSON 导出，
//! 只用于与其他 source 进行 package ID correlation，不作独立归属证据。
//!
//! ## 约束
//!
//! - 固定 executable 路径和参数，不接受外部输入
//! - 设置执行超时，超时返回 Unavailable（不阻塞 core summary）
//! - 不联网更新 WinGet source
//! - schema mismatch 返回 SchemaError（不解析为空）
//! - 此 source 失败不影响 MSIX/registry/process 等其他 source

use std::sync::atomic::{AtomicBool, Ordering};

// ── WinGet 包记录 ────────────────────────────────────────────────────────────

/// 一条 WinGet 导出记录（来自 `winget export` JSON）。
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WinGetPackageRecord {
    /// WinGet package identifier（如 `"Google.Chrome"`）。
    pub package_id: String,
    /// 包版本（可选，只供展示）。
    pub version: Option<String>,
    /// 来源名称（如 `"winget"`, `"msstore"`）。
    pub source_name: Option<String>,
}

// ── 采集问题 ─────────────────────────────────────────────────────────────────

/// WinGet 采集过程中的结构化问题。
#[derive(Clone, Debug, Eq, PartialEq)]
#[allow(missing_docs)]
pub enum WinGetIssue {
    /// WinGet executable 不存在或版本太旧。
    ExecutableNotFound,
    /// 执行超时（受控超时，不是永久阻塞）。
    Timeout,
    /// WinGet 退出码非零（执行失败，非 schema 问题）。
    NonZeroExit { exit_code: i32 },
    /// 输出 JSON 解析失败（schema 版本不匹配或格式错误）。
    SchemaError,
    /// 枚举被取消。
    Cancelled,
}

/// WinGet 采集完整性状态。
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WinGetCompleteness {
    /// 完整采集，schema 符合预期。
    Complete,
    /// 采集成功但部分记录解析失败。
    Partial,
    /// WinGet 不可用（未安装或版本不支持）。
    Unavailable,
    /// 枚举被取消。
    Cancelled,
}

/// WinGet 导出完整观察结果。
#[derive(Clone, Debug)]
pub struct WinGetObservation {
    /// 采集到的包记录列表。
    pub records: Vec<WinGetPackageRecord>,
    /// 采集过程中的问题列表。
    pub issues: Vec<WinGetIssue>,
    /// 采集完整性状态。
    pub completeness: WinGetCompleteness,
}

impl WinGetObservation {
    /// 查找与给定 package ID 匹配的记录（精确匹配，大小写不敏感）。
    pub fn find_by_id(&self, package_id: &str) -> Option<&WinGetPackageRecord> {
        let lower = package_id.to_lowercase();
        self.records
            .iter()
            .find(|r| r.package_id.to_lowercase() == lower)
    }
}

// ── 抽象 Reader trait ────────────────────────────────────────────────────────

/// WinGet 包列表采集抽象接口（生产 vs fixture 测试替代）。
///
/// 生产实现固定 executable 和参数，不接受外部命令注入。
pub trait WinGetReader: Send + Sync {
    /// 采集 WinGet 导出的包列表。
    ///
    /// 实现必须：
    /// - 使用固定的 `winget export` 命令，不允许外部参数注入
    /// - 设置执行超时（推荐 30 秒），超时返回 `Timeout` 问题
    /// - 不使用 `--source` 参数（避免触发网络更新）
    /// - schema 不匹配时返回 `SchemaError` 而不是空列表
    fn read_packages(&self, cancelled: &AtomicBool) -> WinGetObservation;
}

// ── Fixture reader（测试用）──────────────────────────────────────────────────

/// 确定性 WinGet fixture reader（不执行真实 winget 命令）。
pub struct FixtureWinGetReader {
    records: Vec<WinGetPackageRecord>,
    issues: Vec<WinGetIssue>,
    completeness: WinGetCompleteness,
}

impl FixtureWinGetReader {
    /// 创建空的 fixture reader（WinGet 可用，返回空列表）。
    pub fn empty() -> Self {
        Self {
            records: Vec::new(),
            issues: Vec::new(),
            completeness: WinGetCompleteness::Complete,
        }
    }

    /// 模拟 WinGet 不可用（executable 未找到）。
    pub fn unavailable() -> Self {
        Self {
            records: Vec::new(),
            issues: vec![WinGetIssue::ExecutableNotFound],
            completeness: WinGetCompleteness::Unavailable,
        }
    }

    /// 模拟执行超时。
    pub fn timed_out() -> Self {
        Self {
            records: Vec::new(),
            issues: vec![WinGetIssue::Timeout],
            completeness: WinGetCompleteness::Unavailable,
        }
    }

    /// 模拟 schema 错误。
    pub fn schema_error() -> Self {
        Self {
            records: Vec::new(),
            issues: vec![WinGetIssue::SchemaError],
            completeness: WinGetCompleteness::Unavailable,
        }
    }

    /// 添加包记录。
    pub fn with_record(mut self, record: WinGetPackageRecord) -> Self {
        self.records.push(record);
        self
    }

    /// 添加采集问题（将 completeness 降为 Partial）。
    pub fn with_issue(mut self, issue: WinGetIssue) -> Self {
        if self.completeness == WinGetCompleteness::Complete {
            self.completeness = WinGetCompleteness::Partial;
        }
        self.issues.push(issue);
        self
    }
}

impl WinGetReader for FixtureWinGetReader {
    fn read_packages(&self, cancelled: &AtomicBool) -> WinGetObservation {
        if cancelled.load(Ordering::Relaxed) {
            return WinGetObservation {
                records: Vec::new(),
                issues: vec![WinGetIssue::Cancelled],
                completeness: WinGetCompleteness::Cancelled,
            };
        }
        WinGetObservation {
            records: self.records.clone(),
            issues: self.issues.clone(),
            completeness: self.completeness,
        }
    }
}

// ── 测试 ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    fn make_record(id: &str) -> WinGetPackageRecord {
        WinGetPackageRecord {
            package_id: id.to_string(),
            version: Some("1.0.0".to_string()),
            source_name: Some("winget".to_string()),
        }
    }

    fn not_cancelled() -> AtomicBool {
        AtomicBool::new(false)
    }

    // ── 基本功能 ──────────────────────────────────────────────────────────────

    #[test]
    fn empty_reader_returns_no_records() {
        let reader = FixtureWinGetReader::empty();
        let result = reader.read_packages(&not_cancelled());
        assert!(result.records.is_empty());
        assert_eq!(result.completeness, WinGetCompleteness::Complete);
    }

    #[test]
    fn records_are_returned() {
        let reader = FixtureWinGetReader::empty()
            .with_record(make_record("Google.Chrome"))
            .with_record(make_record("Microsoft.VisualStudioCode"));
        let result = reader.read_packages(&not_cancelled());
        assert_eq!(result.records.len(), 2);
    }

    // ── find_by_id 大小写不敏感查找 ───────────────────────────────────────────

    #[test]
    fn find_by_id_is_case_insensitive() {
        let reader = FixtureWinGetReader::empty().with_record(make_record("Google.Chrome"));
        let result = reader.read_packages(&not_cancelled());
        assert!(result.find_by_id("google.chrome").is_some());
        assert!(result.find_by_id("GOOGLE.CHROME").is_some());
    }

    #[test]
    fn find_by_id_returns_none_for_missing() {
        let reader = FixtureWinGetReader::empty();
        let result = reader.read_packages(&not_cancelled());
        assert!(result.find_by_id("NonExistent.App").is_none());
    }

    // ── 不可用场景 ────────────────────────────────────────────────────────────

    #[test]
    fn unavailable_returns_no_records_and_issue() {
        let reader = FixtureWinGetReader::unavailable();
        let result = reader.read_packages(&not_cancelled());
        assert!(result.records.is_empty());
        assert_eq!(result.completeness, WinGetCompleteness::Unavailable);
        assert!(result
            .issues
            .iter()
            .any(|i| matches!(i, WinGetIssue::ExecutableNotFound)));
    }

    #[test]
    fn timeout_returns_unavailable() {
        let reader = FixtureWinGetReader::timed_out();
        let result = reader.read_packages(&not_cancelled());
        assert_eq!(result.completeness, WinGetCompleteness::Unavailable);
        assert!(result
            .issues
            .iter()
            .any(|i| matches!(i, WinGetIssue::Timeout)));
    }

    #[test]
    fn schema_error_returns_unavailable_not_empty() {
        // schema 错误必须是 Unavailable，不能伪装成"没有安装的包"
        let reader = FixtureWinGetReader::schema_error();
        let result = reader.read_packages(&not_cancelled());
        assert_eq!(result.completeness, WinGetCompleteness::Unavailable);
        assert!(result
            .issues
            .iter()
            .any(|i| matches!(i, WinGetIssue::SchemaError)));
    }

    // ── 取消 ──────────────────────────────────────────────────────────────────

    #[test]
    fn cancelled_returns_cancelled_state() {
        let reader = FixtureWinGetReader::empty().with_record(make_record("Google.Chrome"));
        let cancelled = AtomicBool::new(true);
        let result = reader.read_packages(&cancelled);
        assert!(result.records.is_empty());
        assert_eq!(result.completeness, WinGetCompleteness::Cancelled);
    }

    // ── 可选 source 失败不影响其他 source ─────────────────────────────────────

    #[test]
    fn winget_unavailable_does_not_block_other_sources() {
        // 这个测试验证 WinGet 不可用时返回的是结构化状态，不是 panic 或 unwrap 失败
        // 调用方（WP5 融合）应该优雅处理 Unavailable 状态
        let reader = FixtureWinGetReader::unavailable();
        let result = reader.read_packages(&not_cancelled());
        // 调用方可以检查 completeness 并跳过
        assert_eq!(result.completeness, WinGetCompleteness::Unavailable);
        // 不 panic，不 unwrap，结构完整
        let _ = result.find_by_id("Any.App");
    }

    // ── 部分失败 ─────────────────────────────────────────────────────────────

    #[test]
    fn partial_failure_keeps_successful_records() {
        let reader = FixtureWinGetReader::empty()
            .with_record(make_record("Good.App"))
            .with_issue(WinGetIssue::NonZeroExit { exit_code: 1 });
        let result = reader.read_packages(&not_cancelled());
        assert_eq!(result.records.len(), 1);
        assert_eq!(result.completeness, WinGetCompleteness::Partial);
    }
}
