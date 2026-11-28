//! MSIX / AppX 已安装包 catalog adapter（M4B WP4）。
//!
//! 只采集 current-user 的 MSIX/AppX 包，输出 package family name（PFN）、
//! full name、displayName、installLocation（已验证存在性）等。
//!
//! ## 约束
//!
//! - 不跨用户枚举（不使用 AllUsers 视图）
//! - 不运行或关闭任何包
//! - PFN 作为强稳定 ID；full name 作为安装实例 ID
//! - installLocation 脱敏后只作展示用路径，不用于操作

use std::sync::atomic::{AtomicBool, Ordering};

use ownership_engine::{
    ApplicationInstallation, ApplicationInstallationId, ApplicationInstallationScope,
    ApplicationSubjectId, CatalogGeneration, InstallationState,
};

// ── 原始包记录 ───────────────────────────────────────────────────────────────

/// 一个 MSIX / AppX 包的原始观察记录。
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RawPackageRecord {
    /// Package Family Name（PFN）—— 稳定的产品身份，跨版本不变。
    pub package_family_name: String,
    /// Package Full Name —— 含版本/架构/资源 ID，标识具体安装实例。
    pub package_full_name: String,
    /// 显示名称（可本地化，不作身份）。
    pub display_name: Option<String>,
    /// 发布商名称（不作身份）。
    pub publisher_display_name: Option<String>,
    /// 安装位置路径（脱敏后只作展示）。
    pub install_location_redacted: Option<String>,
    /// 安装位置是否已验证存在。
    pub install_location_exists: bool,
    /// 版本字符串（仅展示）。
    pub version: Option<String>,
    /// 是否是框架包（framework/resource bundle，通常不作用户应用）。
    pub is_framework: bool,
    /// 是否是资源包（resource-only，不包含可执行代码）。
    pub is_resource_package: bool,
}

impl RawPackageRecord {
    /// 此记录是否代表一个普通用户应用（非框架、非纯资源包）。
    pub fn is_user_app(&self) -> bool {
        !self.is_framework && !self.is_resource_package
    }
}

// ── 采集问题 ─────────────────────────────────────────────────────────────────

/// MSIX catalog 采集过程中的结构化问题。
#[derive(Clone, Debug, Eq, PartialEq)]
#[allow(missing_docs)]
pub enum PackageCatalogIssue {
    /// PackageManager API 不可用（非 Windows 10+ 或权限不足）。
    ApiUnavailable,
    /// 某个包的元数据读取失败（其他包继续）。
    PackageMetadataError { package_full_name: String },
    /// installLocation 声明的路径不存在（记录标记为 MissingLocation）。
    InstallLocationMissing { package_full_name: String },
    /// 枚举被取消。
    Cancelled,
}

/// MSIX catalog 采集完整性状态。
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PackageCatalogCompleteness {
    /// 完整枚举，无权限或 API 问题。
    Complete,
    /// 部分枚举（部分包元数据失败，其他成功）。
    Partial,
    /// API 完全不可用。
    Unavailable,
    /// 枚举被取消。
    Cancelled,
}

/// MSIX catalog 完整观察结果。
#[derive(Clone, Debug)]
pub struct PackageCatalogObservation {
    /// 采集到的原始包记录列表。
    pub records: Vec<RawPackageRecord>,
    /// 采集过程中的问题列表。
    pub issues: Vec<PackageCatalogIssue>,
    /// 采集完整性状态。
    pub completeness: PackageCatalogCompleteness,
}

impl PackageCatalogObservation {
    /// 只返回用户应用记录（过滤框架/资源包）。
    pub fn user_app_records(&self) -> impl Iterator<Item = &RawPackageRecord> {
        self.records.iter().filter(|r| r.is_user_app())
    }

    /// 将观察结果转换为 `ApplicationInstallation` 列表（WP5 融合输入）。
    pub fn to_installations(&self, generation: CatalogGeneration) -> Vec<ApplicationInstallation> {
        self.user_app_records()
            .map(|record| {
                let application_id =
                    ApplicationSubjectId::from_msix_pfn(&record.package_family_name);
                let installation_id =
                    ApplicationInstallationId::from_msix_full_name(&record.package_full_name);
                let observed_state = if record.install_location_exists
                    || record.install_location_redacted.is_none()
                {
                    InstallationState::Installed
                } else {
                    InstallationState::MissingLocation
                };

                ApplicationInstallation {
                    id: installation_id,
                    application_id,
                    scope: ApplicationInstallationScope::CurrentUser,
                    architecture: None, // 从 full name 可解析，暂缓 WP5
                    registry_view: None,
                    version: record.version.clone(),
                    install_locations: record.install_location_redacted.iter().cloned().collect(),
                    observed_state,
                    provenance: vec![format!("msix-current-user:gen-{}", generation.0)],
                }
            })
            .collect()
    }
}

// ── 抽象 Reader trait ────────────────────────────────────────────────────────

/// MSIX/AppX 包枚举的抽象接口（生产 vs fixture 测试替代）。
pub trait PackageCatalogReader: Send + Sync {
    /// 采集 current-user MSIX/AppX 包列表。
    fn read_packages(&self, cancelled: &AtomicBool) -> PackageCatalogObservation;
}

// ── Fixture reader（测试用）──────────────────────────────────────────────────

/// 确定性 MSIX fixture reader（不触碰真实 PackageManager API）。
pub struct FixturePackageCatalogReader {
    records: Vec<RawPackageRecord>,
    issues: Vec<PackageCatalogIssue>,
    completeness: PackageCatalogCompleteness,
}

impl FixturePackageCatalogReader {
    /// 创建空的 fixture reader（API 可用，返回空列表）。
    pub fn empty() -> Self {
        Self {
            records: Vec::new(),
            issues: Vec::new(),
            completeness: PackageCatalogCompleteness::Complete,
        }
    }

    /// 模拟 API 不可用。
    pub fn unavailable() -> Self {
        Self {
            records: Vec::new(),
            issues: vec![PackageCatalogIssue::ApiUnavailable],
            completeness: PackageCatalogCompleteness::Unavailable,
        }
    }

    /// 添加包记录。
    pub fn with_record(mut self, record: RawPackageRecord) -> Self {
        self.records.push(record);
        self
    }

    /// 添加采集问题（将 completeness 降为 Partial）。
    pub fn with_issue(mut self, issue: PackageCatalogIssue) -> Self {
        if self.completeness == PackageCatalogCompleteness::Complete {
            self.completeness = PackageCatalogCompleteness::Partial;
        }
        self.issues.push(issue);
        self
    }
}

impl PackageCatalogReader for FixturePackageCatalogReader {
    fn read_packages(&self, cancelled: &AtomicBool) -> PackageCatalogObservation {
        if cancelled.load(Ordering::Relaxed) {
            return PackageCatalogObservation {
                records: Vec::new(),
                issues: vec![PackageCatalogIssue::Cancelled],
                completeness: PackageCatalogCompleteness::Cancelled,
            };
        }
        PackageCatalogObservation {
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

    fn make_app_record(pfn: &str, full_name: &str) -> RawPackageRecord {
        RawPackageRecord {
            package_family_name: pfn.to_string(),
            package_full_name: full_name.to_string(),
            display_name: Some(format!("App {pfn}")),
            publisher_display_name: Some("Test Publisher".to_string()),
            install_location_redacted: Some(format!("Program Files / {pfn}")),
            install_location_exists: true,
            version: Some("1.0.0.0".to_string()),
            is_framework: false,
            is_resource_package: false,
        }
    }

    fn make_framework_record(pfn: &str) -> RawPackageRecord {
        RawPackageRecord {
            package_family_name: pfn.to_string(),
            package_full_name: format!("{pfn}_x64"),
            display_name: Some("VC++ Runtime".to_string()),
            publisher_display_name: Some("Microsoft Corporation".to_string()),
            install_location_redacted: None,
            install_location_exists: false,
            version: Some("14.0.0.0".to_string()),
            is_framework: true,
            is_resource_package: false,
        }
    }

    fn not_cancelled() -> AtomicBool {
        AtomicBool::new(false)
    }

    // ── 基本功能 ──────────────────────────────────────────────────────────────

    #[test]
    fn empty_reader_returns_no_records() {
        let reader = FixturePackageCatalogReader::empty();
        let result = reader.read_packages(&not_cancelled());
        assert!(result.records.is_empty());
        assert_eq!(result.completeness, PackageCatalogCompleteness::Complete);
    }

    #[test]
    fn records_are_returned_correctly() {
        let reader = FixturePackageCatalogReader::empty().with_record(make_app_record(
            "Microsoft.WindowsTerminal_8wekyb3d8bbwe",
            "Microsoft.WindowsTerminal_1.19.0_x64__8wekyb3d8bbwe",
        ));
        let result = reader.read_packages(&not_cancelled());
        assert_eq!(result.records.len(), 1);
    }

    // ── 框架/资源包过滤 ────────────────────────────────────────────────────────

    #[test]
    fn framework_packages_excluded_from_user_apps() {
        let reader = FixturePackageCatalogReader::empty()
            .with_record(make_app_record("MyApp_abc", "MyApp_1.0_x64__abc"))
            .with_record(make_framework_record("Microsoft.VCLibs.140_abc"));
        let result = reader.read_packages(&not_cancelled());
        let user_apps: Vec<_> = result.user_app_records().collect();
        assert_eq!(user_apps.len(), 1, "框架包不应出现在用户应用列表中");
        assert!(!user_apps[0].is_framework);
    }

    // ── to_installations 转换 ──────────────────────────────────────────────────

    #[test]
    fn msix_app_uses_pfn_as_subject_id() {
        let reader = FixturePackageCatalogReader::empty().with_record(make_app_record(
            "Microsoft.WindowsTerminal_8wekyb3d8bbwe",
            "Microsoft.WindowsTerminal_1.19.0_x64__8wekyb3d8bbwe",
        ));
        let result = reader.read_packages(&not_cancelled());
        let installs = result.to_installations(CatalogGeneration(1));
        assert_eq!(installs.len(), 1);
        assert!(
            installs[0]
                .application_id
                .as_str()
                .starts_with("application:msix:"),
            "MSIX 主体 ID 应以 application:msix: 开头，实际: {}",
            installs[0].application_id.as_str()
        );
    }

    #[test]
    fn missing_location_marks_installation_as_stale() {
        let mut record = make_app_record("OldApp_abc", "OldApp_1.0_x64__abc");
        record.install_location_exists = false;
        let reader = FixturePackageCatalogReader::empty().with_record(record);
        let result = reader.read_packages(&not_cancelled());
        let installs = result.to_installations(CatalogGeneration(1));
        assert_eq!(
            installs[0].observed_state,
            InstallationState::MissingLocation
        );
    }

    #[test]
    fn scope_is_always_current_user() {
        let reader = FixturePackageCatalogReader::empty()
            .with_record(make_app_record("MyApp_abc", "MyApp_1.0_x64__abc"));
        let result = reader.read_packages(&not_cancelled());
        let installs = result.to_installations(CatalogGeneration(1));
        assert_eq!(installs[0].scope, ApplicationInstallationScope::CurrentUser);
    }

    // ── API 不可用 ────────────────────────────────────────────────────────────

    #[test]
    fn unavailable_reader_returns_no_records_and_issue() {
        let reader = FixturePackageCatalogReader::unavailable();
        let result = reader.read_packages(&not_cancelled());
        assert!(result.records.is_empty());
        assert_eq!(result.completeness, PackageCatalogCompleteness::Unavailable);
        assert!(result
            .issues
            .iter()
            .any(|i| matches!(i, PackageCatalogIssue::ApiUnavailable)));
    }

    // ── 取消 ──────────────────────────────────────────────────────────────────

    #[test]
    fn cancelled_returns_cancelled_state() {
        let reader = FixturePackageCatalogReader::empty()
            .with_record(make_app_record("MyApp_abc", "MyApp_1.0_x64__abc"));
        let cancelled = AtomicBool::new(true);
        let result = reader.read_packages(&cancelled);
        assert!(result.records.is_empty());
        assert_eq!(result.completeness, PackageCatalogCompleteness::Cancelled);
    }

    // ── 部分失败 ─────────────────────────────────────────────────────────────

    #[test]
    fn partial_failure_does_not_stop_other_records() {
        let reader = FixturePackageCatalogReader::empty()
            .with_record(make_app_record("GoodApp_abc", "GoodApp_1.0_x64__abc"))
            .with_issue(PackageCatalogIssue::PackageMetadataError {
                package_full_name: "BadApp_1.0_x64__abc".to_string(),
            });
        let result = reader.read_packages(&not_cancelled());
        assert_eq!(result.records.len(), 1, "有效记录仍应返回");
        assert_eq!(result.completeness, PackageCatalogCompleteness::Partial);
    }

    // ── is_user_app 分类 ──────────────────────────────────────────────────────

    #[test]
    fn resource_package_is_not_user_app() {
        let mut record = make_app_record("SomeRes_abc", "SomeRes_1.0_x64__abc");
        record.is_resource_package = true;
        assert!(!record.is_user_app());
    }

    #[test]
    fn regular_app_is_user_app() {
        let record = make_app_record("MyApp_abc", "MyApp_1.0_x64__abc");
        assert!(record.is_user_app());
    }
}
