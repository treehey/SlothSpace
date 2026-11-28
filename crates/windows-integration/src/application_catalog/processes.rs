//! 运行中进程动态证据 adapter（M4B WP4）。
//!
//! 枚举当前会话的进程，提取 executable path 与 PID，作为弱动态佐证。
//! 进程是动态快照，只反映当前状态，不用于构建应用身份。
//!
//! ## 约束
//!
//! - 不采集进程参数、环境变量、命令行
//! - 不终止任何进程
//! - 只作 Weak 强度证据
//! - executable path 脱敏为父目录名/文件名

use std::sync::atomic::{AtomicBool, Ordering};

// ── 原始进程记录 ─────────────────────────────────────────────────────────────

/// 一个运行中进程的轻量观察记录。
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RawProcessRecord {
    /// 进程 ID（只用于去重，不用于操作）。
    pub pid: u32,
    /// 进程 executable 文件名（仅 basename）。
    pub executable_name: String,
    /// executable 路径脱敏摘要（"父目录名 / 文件名"）。
    pub redacted_path: Option<String>,
    /// 进程是否已退出（在枚举结束前）。
    pub has_exited: bool,
}

impl RawProcessRecord {
    /// 来源 provenance 标签。
    pub fn provenance_label(&self) -> String {
        format!("running-process:{}", self.executable_name)
    }
}

// ── 采集问题 ─────────────────────────────────────────────────────────────────

/// 进程枚举采集问题。
#[derive(Clone, Debug, Eq, PartialEq)]
#[allow(missing_docs)]
pub enum ProcessEnumerationIssue {
    /// 无法打开进程快照（权限不足或系统错误）。
    SnapshotFailed,
    /// 某个进程的 executable path 读取失败（继续枚举其他进程）。
    ExecutablePathError { pid: u32 },
    /// 进程在读取前已退出。
    ProcessExited { pid: u32 },
    /// 枚举被取消。
    Cancelled,
}

/// 进程枚举完整性状态。
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProcessEnumerationCompleteness {
    /// 完整枚举，无系统错误。
    Complete,
    /// 部分枚举（部分进程路径读取失败）。
    Partial,
    /// 无法创建进程快照。
    Unavailable,
    /// 枚举被取消。
    Cancelled,
}

/// 进程动态证据完整观察结果。
#[derive(Clone, Debug)]
pub struct ProcessEnumerationObservation {
    /// 枚举到的进程记录（快照时刻，之后可能变化）。
    pub records: Vec<RawProcessRecord>,
    /// 采集过程中的问题列表。
    pub issues: Vec<ProcessEnumerationIssue>,
    /// 采集完整性状态。
    pub completeness: ProcessEnumerationCompleteness,
}

impl ProcessEnumerationObservation {
    /// 只返回有路径信息且未退出的进程（适合用于 evidence 融合）。
    pub fn active_with_path(&self) -> impl Iterator<Item = &RawProcessRecord> {
        self.records
            .iter()
            .filter(|r| !r.has_exited && r.redacted_path.is_some())
    }
}

// ── 抽象 Reader trait ────────────────────────────────────────────────────────

/// 进程枚举抽象接口（生产 vs fixture 测试替代）。
pub trait ProcessEnumerationReader: Send + Sync {
    /// 枚举当前会话的进程快照。
    fn read_processes(&self, cancelled: &AtomicBool) -> ProcessEnumerationObservation;
}

// ── Fixture reader（测试用）──────────────────────────────────────────────────

/// 确定性进程枚举 fixture reader（不触碰真实进程列表）。
pub struct FixtureProcessReader {
    records: Vec<RawProcessRecord>,
    issues: Vec<ProcessEnumerationIssue>,
    completeness: ProcessEnumerationCompleteness,
}

impl FixtureProcessReader {
    /// 创建空的 fixture reader。
    pub fn empty() -> Self {
        Self {
            records: Vec::new(),
            issues: Vec::new(),
            completeness: ProcessEnumerationCompleteness::Complete,
        }
    }

    /// 模拟快照创建失败。
    pub fn snapshot_failed() -> Self {
        Self {
            records: Vec::new(),
            issues: vec![ProcessEnumerationIssue::SnapshotFailed],
            completeness: ProcessEnumerationCompleteness::Unavailable,
        }
    }

    /// 添加进程记录。
    pub fn with_record(mut self, record: RawProcessRecord) -> Self {
        self.records.push(record);
        self
    }

    /// 添加采集问题（将 completeness 降为 Partial）。
    pub fn with_issue(mut self, issue: ProcessEnumerationIssue) -> Self {
        if self.completeness == ProcessEnumerationCompleteness::Complete {
            self.completeness = ProcessEnumerationCompleteness::Partial;
        }
        self.issues.push(issue);
        self
    }
}

impl ProcessEnumerationReader for FixtureProcessReader {
    fn read_processes(&self, cancelled: &AtomicBool) -> ProcessEnumerationObservation {
        if cancelled.load(Ordering::Relaxed) {
            return ProcessEnumerationObservation {
                records: Vec::new(),
                issues: vec![ProcessEnumerationIssue::Cancelled],
                completeness: ProcessEnumerationCompleteness::Cancelled,
            };
        }
        ProcessEnumerationObservation {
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

    fn make_record(pid: u32, exe: &str, has_exited: bool) -> RawProcessRecord {
        RawProcessRecord {
            pid,
            executable_name: exe.to_string(),
            redacted_path: Some(format!("Programs / {exe}")),
            has_exited,
        }
    }

    fn not_cancelled() -> AtomicBool {
        AtomicBool::new(false)
    }

    // ── 基本功能 ──────────────────────────────────────────────────────────────

    #[test]
    fn empty_reader_returns_no_records() {
        let reader = FixtureProcessReader::empty();
        let result = reader.read_processes(&not_cancelled());
        assert!(result.records.is_empty());
        assert_eq!(
            result.completeness,
            ProcessEnumerationCompleteness::Complete
        );
    }

    #[test]
    fn records_are_returned() {
        let reader = FixtureProcessReader::empty()
            .with_record(make_record(1234, "chrome.exe", false))
            .with_record(make_record(5678, "code.exe", false));
        let result = reader.read_processes(&not_cancelled());
        assert_eq!(result.records.len(), 2);
    }

    // ── active_with_path 过滤 ─────────────────────────────────────────────────

    #[test]
    fn exited_processes_excluded_from_active() {
        let reader = FixtureProcessReader::empty()
            .with_record(make_record(1000, "alive.exe", false))
            .with_record(make_record(2000, "dead.exe", true));
        let result = reader.read_processes(&not_cancelled());
        let active: Vec<_> = result.active_with_path().collect();
        assert_eq!(active.len(), 1);
        assert_eq!(active[0].executable_name, "alive.exe");
    }

    #[test]
    fn process_without_path_excluded_from_active() {
        let mut no_path = make_record(3000, "system.exe", false);
        no_path.redacted_path = None;
        let reader = FixtureProcessReader::empty().with_record(no_path);
        let result = reader.read_processes(&not_cancelled());
        let active: Vec<_> = result.active_with_path().collect();
        assert!(active.is_empty(), "无路径的进程不应出现在 active_with_path");
    }

    // ── 取消 ──────────────────────────────────────────────────────────────────

    #[test]
    fn cancelled_returns_cancelled_state() {
        let reader =
            FixtureProcessReader::empty().with_record(make_record(1234, "chrome.exe", false));
        let cancelled = AtomicBool::new(true);
        let result = reader.read_processes(&cancelled);
        assert!(result.records.is_empty());
        assert_eq!(
            result.completeness,
            ProcessEnumerationCompleteness::Cancelled
        );
    }

    // ── 快照失败 ──────────────────────────────────────────────────────────────

    #[test]
    fn snapshot_failed_returns_unavailable() {
        let reader = FixtureProcessReader::snapshot_failed();
        let result = reader.read_processes(&not_cancelled());
        assert!(result.records.is_empty());
        assert_eq!(
            result.completeness,
            ProcessEnumerationCompleteness::Unavailable
        );
        assert!(result
            .issues
            .iter()
            .any(|i| matches!(i, ProcessEnumerationIssue::SnapshotFailed)));
    }

    // ── 部分失败 ──────────────────────────────────────────────────────────────

    #[test]
    fn partial_failure_returns_remaining_records() {
        let reader = FixtureProcessReader::empty()
            .with_record(make_record(1234, "chrome.exe", false))
            .with_issue(ProcessEnumerationIssue::ExecutablePathError { pid: 9999 });
        let result = reader.read_processes(&not_cancelled());
        assert_eq!(result.records.len(), 1);
        assert_eq!(result.completeness, ProcessEnumerationCompleteness::Partial);
    }

    // ── 已退出进程 ────────────────────────────────────────────────────────────

    #[test]
    fn exited_process_is_recorded_with_flag() {
        let reader =
            FixtureProcessReader::empty().with_record(make_record(7777, "closing.exe", true));
        let result = reader.read_processes(&not_cancelled());
        assert!(result.records[0].has_exited);
    }

    // ── provenance 标签 ───────────────────────────────────────────────────────

    #[test]
    fn provenance_label_includes_executable_name() {
        let record = make_record(1234, "chrome.exe", false);
        assert_eq!(record.provenance_label(), "running-process:chrome.exe");
    }
}
