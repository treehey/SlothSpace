//! App Paths 与 Start Menu shortcut 观察 adapter（M4B WP3）。
//!
//! 提供可解释的 executable/shortcut 佐证，不产生应用唯一身份。
//!
//! ## 约束
//!
//! - App Paths 的 `Path` 扩展不注入 SlothSpace 环境，不递归扫描
//! - Shortcut 只用 `SLR_NO_UI | SLR_NOSEARCH | SLR_NOTRACK` 解析，无副作用
//! - 参数、工作目录、完整 icon 路径不出 redacted domain
//! - 这些 source 最多产生 `Moderate` 强度佐证，不单独产生 Strong 身份

use std::sync::atomic::AtomicBool;

// ── App Paths 观察 ───────────────────────────────────────────────────────────

/// 单条 App Paths 注册表记录的观察结果。
///
/// App Paths 注册表（HKLM/HKCU `SOFTWARE\Microsoft\Windows\App Paths\<exe>`）
/// 把 executable 名称映射到完整路径。`Path` 扩展只作关联 hint，不作应用根。
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AppPathObservation {
    /// executable 文件名（如 `"chrome.exe"`）。
    pub executable_name: String,
    /// 目标可执行文件路径（脱敏：仅保留父目录名/文件名）。
    pub redacted_target: String,
    /// Hive（HKLM / HKCU）。
    pub hive_label: String,
    /// 注册表视图（"64" / "32"）。
    pub view_label: String,
    /// 记录是否过时（目标路径不存在）。
    pub is_stale: bool,
}

impl AppPathObservation {
    /// 来源 provenance 标签。
    pub fn provenance_label(&self) -> String {
        format!(
            "app-paths-{}-{}",
            self.hive_label.to_lowercase(),
            self.view_label
        )
    }
}

/// App Paths source 的采集问题。
#[derive(Clone, Debug, Eq, PartialEq)]
#[allow(missing_docs)]
pub enum AppPathIssue {
    /// 访问被拒绝。
    AccessDenied {
        hive: &'static str,
        view: &'static str,
    },
    /// 视图在此平台上不受支持。
    ViewUnsupported {
        hive: &'static str,
        view: &'static str,
    },
    /// 取消。
    Cancelled,
}

/// App Paths 四视图完整观察结果。
#[derive(Clone, Debug)]
pub struct AppPathsCatalogObservation {
    /// 所有采集到的 App Paths 记录（跨视图合并，保留各自 provenance）。
    pub observations: Vec<AppPathObservation>,
    /// 采集过程中的问题列表。
    pub issues: Vec<AppPathIssue>,
    /// 是否完整（无视图权限问题）。
    pub is_complete: bool,
}

// ── Shortcut 观察 ────────────────────────────────────────────────────────────

/// Start Menu shortcut（`.lnk`）的观察结果。
///
/// 只记录目标 executable 的脱敏摘要，不记录完整参数或工作目录。
/// 解析使用 `SLR_NO_UI | SLR_NOSEARCH | SLR_NOTRACK`，无副作用。
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ShortcutObservation {
    /// Shortcut 文件名（不含路径）。
    pub shortcut_name: String,
    /// 目标路径脱敏摘要（"父目录名 / 文件名"）。
    pub redacted_target: Option<String>,
    /// AUMID（Application User Model ID），若有的话（用于佐证）。
    pub aumid: Option<String>,
    /// Shortcut 是否有效（目标存在且可解析）。
    pub is_valid: bool,
    /// 是否来自 Public（所有用户）Start Menu（vs. current-user）。
    pub is_public: bool,
}

impl ShortcutObservation {
    /// 来源 provenance 标签。
    pub fn provenance_label(&self) -> &'static str {
        if self.is_public {
            "start-menu-public"
        } else {
            "start-menu-user"
        }
    }
}

/// Shortcut 采集问题。
#[derive(Clone, Debug, Eq, PartialEq)]
#[allow(missing_docs)]
pub enum ShortcutIssue {
    /// 访问 Start Menu 文件夹被拒绝。
    AccessDenied { scope: &'static str },
    /// 单个 shortcut 解析失败（其他继续）。
    ParseError { shortcut_name: String },
    /// 取消。
    Cancelled,
}

/// Start Menu shortcut 完整观察结果。
#[derive(Clone, Debug)]
pub struct ShortcutCatalogObservation {
    /// 所有采集到的 shortcut 记录。
    pub observations: Vec<ShortcutObservation>,
    /// 采集过程中的问题列表。
    pub issues: Vec<ShortcutIssue>,
    /// 是否完整（无文件夹权限问题）。
    pub is_complete: bool,
}

// ── 抽象 Reader trait ────────────────────────────────────────────────────────

/// App Paths 抽象读取接口（生产 vs fixture 测试替代）。
pub trait AppPathsReader: Send + Sync {
    /// 采集四视图 App Paths 观察结果。
    fn read_app_paths(&self, cancelled: &AtomicBool) -> AppPathsCatalogObservation;
}

/// Start Menu shortcut 抽象读取接口。
pub trait ShortcutReader: Send + Sync {
    /// 采集 current-user 和 public Start Menu 的 shortcut 观察结果。
    fn read_shortcuts(&self, cancelled: &AtomicBool) -> ShortcutCatalogObservation;
}

// ── Fixture reader（测试用）──────────────────────────────────────────────────

/// 确定性 App Paths fixture reader（不触碰真实注册表）。
pub struct FixtureAppPathsReader {
    observations: Vec<AppPathObservation>,
    issues: Vec<AppPathIssue>,
    is_complete: bool,
}

impl FixtureAppPathsReader {
    /// 创建空的 fixture reader。
    pub fn empty() -> Self {
        Self {
            observations: Vec::new(),
            issues: Vec::new(),
            is_complete: true,
        }
    }

    /// 添加观察记录。
    pub fn with_observation(mut self, obs: AppPathObservation) -> Self {
        self.observations.push(obs);
        self
    }

    /// 添加采集问题，并将 is_complete 设为 false。
    pub fn with_issue(mut self, issue: AppPathIssue) -> Self {
        self.is_complete = false;
        self.issues.push(issue);
        self
    }
}

impl AppPathsReader for FixtureAppPathsReader {
    fn read_app_paths(&self, cancelled: &AtomicBool) -> AppPathsCatalogObservation {
        if cancelled.load(std::sync::atomic::Ordering::Relaxed) {
            return AppPathsCatalogObservation {
                observations: Vec::new(),
                issues: vec![AppPathIssue::Cancelled],
                is_complete: false,
            };
        }
        AppPathsCatalogObservation {
            observations: self.observations.clone(),
            issues: self.issues.clone(),
            is_complete: self.is_complete,
        }
    }
}

/// 确定性 shortcut fixture reader（不触碰文件系统）。
pub struct FixtureShortcutReader {
    observations: Vec<ShortcutObservation>,
    issues: Vec<ShortcutIssue>,
    is_complete: bool,
}

impl FixtureShortcutReader {
    /// 创建空的 fixture reader。
    pub fn empty() -> Self {
        Self {
            observations: Vec::new(),
            issues: Vec::new(),
            is_complete: true,
        }
    }

    /// 添加 shortcut 观察记录。
    pub fn with_observation(mut self, obs: ShortcutObservation) -> Self {
        self.observations.push(obs);
        self
    }

    /// 添加采集问题，并将 is_complete 设为 false。
    pub fn with_issue(mut self, issue: ShortcutIssue) -> Self {
        self.is_complete = false;
        self.issues.push(issue);
        self
    }
}

impl ShortcutReader for FixtureShortcutReader {
    fn read_shortcuts(&self, cancelled: &AtomicBool) -> ShortcutCatalogObservation {
        if cancelled.load(std::sync::atomic::Ordering::Relaxed) {
            return ShortcutCatalogObservation {
                observations: Vec::new(),
                issues: vec![ShortcutIssue::Cancelled],
                is_complete: false,
            };
        }
        ShortcutCatalogObservation {
            observations: self.observations.clone(),
            issues: self.issues.clone(),
            is_complete: self.is_complete,
        }
    }
}

// ── 可信强度说明 ─────────────────────────────────────────────────────────────

/// App Paths / shortcut 证据的最大可信强度说明（供 WP5 融合时参考）。
///
/// 这些来源最多贡献 `Moderate` 证据，不能单独建立 Strong 归属。
/// WP5 融合时会把这些观察与 registry / MSIX identity 组合。
pub fn max_evidence_strength_note() -> &'static str {
    "App Paths 和 shortcut 最多贡献 Moderate 证据；\
     单独出现时不能建立 Strong 应用归属。"
}

/// 将路径字符串脱敏为"父目录名 / 文件名"格式。
pub fn redact_path(path: &str) -> String {
    let p = std::path::Path::new(path);
    let name = p.file_name().and_then(|s| s.to_str()).unwrap_or("?");
    let parent = p
        .parent()
        .and_then(|pp| pp.file_name())
        .and_then(|s| s.to_str())
        .unwrap_or("");
    if parent.is_empty() {
        name.to_string()
    } else {
        format!("{parent} / {name}")
    }
}

// ── 测试 ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicBool;

    fn not_cancelled() -> AtomicBool {
        AtomicBool::new(false)
    }

    fn make_app_path_obs(exe: &str, stale: bool) -> AppPathObservation {
        AppPathObservation {
            executable_name: exe.to_string(),
            redacted_target: format!("Programs / {exe}"),
            hive_label: "HKLM".to_string(),
            view_label: "64".to_string(),
            is_stale: stale,
        }
    }

    fn make_shortcut(name: &str, valid: bool, public: bool) -> ShortcutObservation {
        ShortcutObservation {
            shortcut_name: name.to_string(),
            redacted_target: if valid {
                Some(format!("Programs / {name}"))
            } else {
                None
            },
            aumid: None,
            is_valid: valid,
            is_public: public,
        }
    }

    // ── App Paths fixture ────────────────────────────────────────────────────

    #[test]
    fn empty_app_paths_reader_returns_no_observations() {
        let reader = FixtureAppPathsReader::empty();
        let cancelled = not_cancelled();
        let result = reader.read_app_paths(&cancelled);
        assert!(result.observations.is_empty());
        assert!(result.is_complete);
    }

    #[test]
    fn app_paths_observations_are_returned() {
        let reader = FixtureAppPathsReader::empty()
            .with_observation(make_app_path_obs("chrome.exe", false))
            .with_observation(make_app_path_obs("code.exe", false));
        let cancelled = not_cancelled();
        let result = reader.read_app_paths(&cancelled);
        assert_eq!(result.observations.len(), 2);
        assert!(result.is_complete);
    }

    #[test]
    fn stale_app_path_is_returned_with_stale_flag() {
        let reader =
            FixtureAppPathsReader::empty().with_observation(make_app_path_obs("oldapp.exe", true));
        let cancelled = not_cancelled();
        let result = reader.read_app_paths(&cancelled);
        assert!(result.observations[0].is_stale);
    }

    #[test]
    fn access_denied_app_paths_marks_incomplete() {
        let reader = FixtureAppPathsReader::empty().with_issue(AppPathIssue::AccessDenied {
            hive: "HKLM",
            view: "64",
        });
        let cancelled = not_cancelled();
        let result = reader.read_app_paths(&cancelled);
        assert!(!result.is_complete);
        assert!(result
            .issues
            .iter()
            .any(|i| matches!(i, AppPathIssue::AccessDenied { .. })));
    }

    #[test]
    fn cancelled_app_paths_returns_cancelled_issue() {
        let reader =
            FixtureAppPathsReader::empty().with_observation(make_app_path_obs("chrome.exe", false));
        let cancelled = AtomicBool::new(true);
        let result = reader.read_app_paths(&cancelled);
        assert!(result.observations.is_empty());
        assert!(result
            .issues
            .iter()
            .any(|i| matches!(i, AppPathIssue::Cancelled)));
    }

    // ── Shortcut fixture ─────────────────────────────────────────────────────

    #[test]
    fn empty_shortcut_reader_returns_no_observations() {
        let reader = FixtureShortcutReader::empty();
        let cancelled = not_cancelled();
        let result = reader.read_shortcuts(&cancelled);
        assert!(result.observations.is_empty());
        assert!(result.is_complete);
    }

    #[test]
    fn valid_and_broken_shortcuts_are_both_returned() {
        let reader = FixtureShortcutReader::empty()
            .with_observation(make_shortcut("Chrome.lnk", true, true))
            .with_observation(make_shortcut("BrokenApp.lnk", false, false));
        let cancelled = not_cancelled();
        let result = reader.read_shortcuts(&cancelled);
        assert_eq!(result.observations.len(), 2);
        assert!(result.observations[0].is_valid);
        assert!(!result.observations[1].is_valid);
    }

    #[test]
    fn public_and_user_shortcuts_have_different_provenance() {
        let public = make_shortcut("App.lnk", true, true);
        let user = make_shortcut("App.lnk", true, false);
        assert_eq!(public.provenance_label(), "start-menu-public");
        assert_eq!(user.provenance_label(), "start-menu-user");
    }

    #[test]
    fn cancelled_shortcuts_returns_cancelled_issue() {
        let reader =
            FixtureShortcutReader::empty().with_observation(make_shortcut("App.lnk", true, true));
        let cancelled = AtomicBool::new(true);
        let result = reader.read_shortcuts(&cancelled);
        assert!(result.observations.is_empty());
        assert!(result
            .issues
            .iter()
            .any(|i| matches!(i, ShortcutIssue::Cancelled)));
    }

    #[test]
    fn broken_shortcut_issue_does_not_stop_others() {
        // 单个 shortcut 解析失败不应阻止其他 shortcut（由 reader 实现保证，fixture 模拟）
        let reader = FixtureShortcutReader::empty()
            .with_observation(make_shortcut("Good.lnk", true, true))
            .with_issue(ShortcutIssue::ParseError {
                shortcut_name: "Bad.lnk".to_string(),
            });
        let cancelled = not_cancelled();
        let result = reader.read_shortcuts(&cancelled);
        assert_eq!(result.observations.len(), 1, "有效 shortcut 仍应返回");
        assert!(!result.is_complete, "有 issue 时不应报告完全完整");
    }

    // ── 路径脱敏 ─────────────────────────────────────────────────────────────

    #[test]
    fn redact_path_shows_parent_and_name() {
        assert_eq!(
            redact_path(r"C:\Program Files\Google\Chrome\Application\chrome.exe"),
            "Application / chrome.exe"
        );
    }

    #[test]
    fn redact_path_handles_root_executable() {
        assert_eq!(redact_path(r"C:\myapp.exe"), "myapp.exe");
    }

    // ── provenance 标签 ──────────────────────────────────────────────────────

    #[test]
    fn app_path_provenance_label_includes_hive_and_view() {
        let obs = make_app_path_obs("foo.exe", false);
        assert_eq!(obs.provenance_label(), "app-paths-hklm-64");
    }
}
