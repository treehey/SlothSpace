//! Registry 已安装应用 catalog adapter。
//!
//! 只读采集 HKLM/HKCU 32/64 Uninstall 注册表视图，输出带来源和 completeness 的
//! 原始 observation。不解析可执行命令，不写注册表，不运行卸载。
//!
//! ## 架构说明
//!
//! - `RegistryUninstallReader` trait 是与真实注册表的唯一接口，测试用 fixture 实现替代
//! - 真实 Windows 实现通过 `cfg(windows)` 隔离，非 Windows 编译仅有抽象层
//! - 四个视图（HKLM 32/64、HKCU 32/64）独立采集，各自携带来源标记
//! - `UninstallString`/`QuietUninstallString` **不进任何 DTO 或日志**
//! - `EstimatedSize` 不参与扫描大小计算，只作"系统报告估算"展示

use std::collections::BTreeMap;

use ownership_engine::{
    ApplicationInstallation, ApplicationInstallationId, ApplicationInstallationScope,
    ApplicationSubjectId, CatalogGeneration, StableIdSource,
};

// ── 注册表视图和 Hive ────────────────────────────────────────────────────────

/// 注册表 Hive（主键根）。
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Hash)]
pub enum RegistryHive {
    /// HKEY_LOCAL_MACHINE（所有用户安装）。
    LocalMachine,
    /// HKEY_CURRENT_USER（当前用户安装）。
    CurrentUser,
}

impl RegistryHive {
    /// 对应的 `ApplicationInstallationScope`。
    pub fn to_scope(self) -> ApplicationInstallationScope {
        match self {
            Self::LocalMachine => ApplicationInstallationScope::AllUsers,
            Self::CurrentUser => ApplicationInstallationScope::CurrentUser,
        }
    }

    /// 简短标签，用于 provenance 和日志。
    pub const fn label(self) -> &'static str {
        match self {
            Self::LocalMachine => "HKLM",
            Self::CurrentUser => "HKCU",
        }
    }
}

/// 注册表位数视图（按计划必须分别通过 alternate-view flag 读取，禁止直接拼 Wow6432Node）。
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Hash)]
pub enum RegistryBitnessView {
    /// 64 位注册表视图（KEY_WOW64_64KEY）。
    View64,
    /// 32 位注册表视图（KEY_WOW64_32KEY）。
    View32,
}

impl RegistryBitnessView {
    /// 简短标签，用于 provenance。
    pub const fn label(self) -> &'static str {
        match self {
            Self::View64 => "64",
            Self::View32 => "32",
        }
    }
}

/// 四视图组合，用于遍历。
pub const ALL_VIEWS: [(RegistryHive, RegistryBitnessView); 4] = [
    (RegistryHive::LocalMachine, RegistryBitnessView::View64),
    (RegistryHive::LocalMachine, RegistryBitnessView::View32),
    (RegistryHive::CurrentUser, RegistryBitnessView::View64),
    (RegistryHive::CurrentUser, RegistryBitnessView::View32),
];

// ── 原始注册表记录（来自 adapter，未经解析）────────────────────────────────

/// 来自注册表的一条原始字段集合（按计划的字段信任表）。
///
/// 字段名对应标准 ARP（Add/Remove Programs）注册表属性。
/// UninstallString 不包含在内；存在与否只作 fingerprint。
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct RawRegistryRecord {
    /// 子键名（通常是 GUID 或应用名），用于构造 installation ID。
    pub key_name: String,
    /// `DisplayName`（弱佐证，不作身份）。
    pub display_name: Option<String>,
    /// `DisplayVersion`（展示用）。
    pub display_version: Option<String>,
    /// `Publisher`（弱佐证，不作身份）。
    pub publisher: Option<String>,
    /// `InstallLocation`（路径证据，必须验证存在性和边界）。
    pub install_location: Option<String>,
    /// `DisplayIcon`（弱佐证，executable/file hint）。
    pub display_icon_path: Option<String>,
    /// `WindowsInstaller` 标志（1 = MSI，用于 ProductCode 提示）。
    pub windows_installer: Option<u32>,
    /// `SystemComponent`（1 = 系统组件，不视为普通可卸载应用）。
    pub system_component: Option<u32>,
    /// `ReleaseType`（"Update"/"Hotfix" 等，影响分类）。
    pub release_type: Option<String>,
    /// `ParentKeyName`（父安装项引用）。
    pub parent_key_name: Option<String>,
    /// `EstimatedSize`（KiB，仅供"系统报告估算"展示，不参与扫描大小）。
    pub estimated_size_kib: Option<u32>,
    /// UninstallString 是否存在（不记录原文）。
    pub has_uninstall_string: bool,
    /// QuietUninstallString 是否存在（不记录原文）。
    pub has_quiet_uninstall_string: bool,
}

impl RawRegistryRecord {
    /// 判断此记录是否看起来是 MSI 安装的应用。
    ///
    /// 条件：`WindowsInstaller == 1` 且 `key_name` 符合 GUID 格式（简单启发式）。
    pub fn looks_like_msi(&self) -> bool {
        self.windows_installer == Some(1) && looks_like_guid(&self.key_name)
    }

    /// 判断此记录是否是系统组件（不应视为普通可卸载应用）。
    pub fn is_system_component(&self) -> bool {
        self.system_component == Some(1)
    }

    /// 判断此记录是否是系统更新/修补（release_type 含 "Update"/"Hotfix"）。
    pub fn is_update_or_hotfix(&self) -> bool {
        self.release_type
            .as_deref()
            .map(|rt| {
                let lower = rt.to_lowercase();
                lower.contains("update") || lower.contains("hotfix") || lower.contains("patch")
            })
            .unwrap_or(false)
    }
}

// ── 采集问题 ─────────────────────────────────────────────────────────────────

/// 单视图采集过程中遇到的结构化问题。
#[derive(Clone, Debug, Eq, PartialEq)]
#[allow(missing_docs)]
pub enum RegistrySourceIssue {
    /// 访问被拒绝（权限不足）。
    AccessDenied {
        hive: RegistryHive,
        view: RegistryBitnessView,
    },
    /// 特定子键读取失败（其他子键仍继续）。
    KeyReadError {
        hive: RegistryHive,
        view: RegistryBitnessView,
        key_name: String,
    },
    /// 字段值类型或长度不合预期（截断或忽略）。
    InvalidFieldValue {
        key_name: String,
        field: &'static str,
    },
    /// 字段查询失败；只保留系统状态码，不保留字段值。
    FieldReadError {
        key_name: String,
        field: &'static str,
        status: u32,
    },
    /// 字段值超出长度限制（已截断）。
    FieldTruncated {
        key_name: String,
        field: &'static str,
        max_len: usize,
    },
    /// 视图在此平台上不受支持（如 32 位视图在非 WOW64 环境）。
    ViewUnsupported {
        hive: RegistryHive,
        view: RegistryBitnessView,
    },
    /// 读取器返回的视图与请求不一致。
    ViewMismatch {
        hive: RegistryHive,
        view: RegistryBitnessView,
    },
    /// 单个视图中重复枚举了同一个键。
    DuplicateKey {
        hive: RegistryHive,
        view: RegistryBitnessView,
    },
    /// 枚举被取消。
    Cancelled,
}

/// 单视图的采集完整性状态。
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RegistrySourceCompleteness {
    /// 完整枚举，无权限问题。
    Complete,
    /// 部分枚举（部分子键读取失败，其他成功）。
    Partial,
    /// 整个视图不可访问（权限不足或视图不支持）。
    Unavailable,
    /// 枚举被取消。
    Cancelled,
}

// ── 单视图观察结果 ───────────────────────────────────────────────────────────

/// 一个注册表视图（hive + bitness）的完整观察结果。
#[derive(Clone, Debug)]
pub struct RegistryViewObservation {
    /// Hive。
    pub hive: RegistryHive,
    /// 位数视图。
    pub view: RegistryBitnessView,
    /// 采集到的原始记录列表。
    pub records: Vec<RawRegistryRecord>,
    /// 采集过程中遇到的问题列表。
    pub issues: Vec<RegistrySourceIssue>,
    /// 此视图的完整性状态。
    pub completeness: RegistrySourceCompleteness,
}

impl RegistryViewObservation {
    /// 产生一个表示访问被拒绝的空观察结果。
    pub fn access_denied(hive: RegistryHive, view: RegistryBitnessView) -> Self {
        Self {
            hive,
            view,
            records: Vec::new(),
            issues: vec![RegistrySourceIssue::AccessDenied { hive, view }],
            completeness: RegistrySourceCompleteness::Unavailable,
        }
    }

    /// 产生一个表示视图不受支持的空观察结果。
    pub fn unsupported(hive: RegistryHive, view: RegistryBitnessView) -> Self {
        Self {
            hive,
            view,
            records: Vec::new(),
            issues: vec![RegistrySourceIssue::ViewUnsupported { hive, view }],
            completeness: RegistrySourceCompleteness::Unavailable,
        }
    }

    /// 产生一个表示被取消的空观察结果。
    pub fn cancelled(hive: RegistryHive, view: RegistryBitnessView) -> Self {
        Self {
            hive,
            view,
            records: Vec::new(),
            issues: vec![RegistrySourceIssue::Cancelled],
            completeness: RegistrySourceCompleteness::Cancelled,
        }
    }

    /// 来源 provenance 标签（如 `"HKLM-64"`）。
    pub fn provenance_label(&self) -> String {
        format!("{}-{}", self.hive.label(), self.view.label())
    }
}

// ── RegistryUninstallReader trait（抽象接口）─────────────────────────────────

/// 注册表 Uninstall 键的抽象读取接口。
///
/// 生产代码使用 Windows 实现（`cfg(windows)`），测试使用 `FixtureRegistryReader`。
/// 接口故意设计得很窄：只暴露逐视图枚举，不提供写能力或 raw handle。
pub trait RegistryUninstallReader: Send + Sync {
    /// 枚举指定视图的所有 Uninstall 子键。
    ///
    /// 实现必须：
    /// - 每个子键检查 cancellation token
    /// - 不记录 UninstallString / QuietUninstallString 的原文
    /// - 字段值超出 `MAX_STRING_FIELD_LEN` 时截断并报 `FieldTruncated` issue
    /// - 权限不足时返回 `ViewObservation::access_denied()`，不 panic
    fn read_view(
        &self,
        hive: RegistryHive,
        view: RegistryBitnessView,
        cancelled: &std::sync::atomic::AtomicBool,
    ) -> RegistryViewObservation;
}

/// 普通用户权限的 Windows 原生只读读取器；不读取卸载命令正文。
#[derive(Clone, Copy, Debug, Default)]
pub struct WindowsRegistryUninstallReader;

impl RegistryUninstallReader for WindowsRegistryUninstallReader {
    fn read_view(
        &self,
        hive: RegistryHive,
        view: RegistryBitnessView,
        cancelled: &std::sync::atomic::AtomicBool,
    ) -> RegistryViewObservation {
        #[cfg(windows)]
        {
            crate::raw::read_uninstall_view(hive, view, cancelled)
        }
        #[cfg(not(windows))]
        {
            let _ = cancelled;
            RegistryViewObservation::unsupported(hive, view)
        }
    }
}

/// 注册表字段值的最大允许字符串长度（超出则截断）。
pub const MAX_STRING_FIELD_LEN: usize = 512;

/// 每个视图最多检查的子键数，防止本地不可信注册表导致无界工作。
pub const MAX_REGISTRY_KEYS_PER_VIEW: u32 = 4_096;

/// 每个视图最多保留的诊断数；达到上限后完整性仍保持 Partial。
pub const MAX_REGISTRY_ISSUES_PER_VIEW: usize = 64;

/// 根位置来自 Windows Known Folder API；读取失败时不进行路径归属。
pub struct InstallationMappingPolicy {
    windows_root: String,
    broad_roots: Vec<String>,
}

impl InstallationMappingPolicy {
    /// 发现应禁止整根匹配的系统、用户和共享数据位置。
    pub fn discover() -> std::io::Result<Self> {
        #[cfg(windows)]
        {
            let (windows_root, broad_roots) = crate::raw::catalog_mapping_roots()?;
            Ok(Self {
                windows_root,
                broad_roots,
            })
        }
        #[cfg(not(windows))]
        {
            Err(std::io::Error::new(
                std::io::ErrorKind::Unsupported,
                "Windows mapping policy unavailable",
            ))
        }
    }

    /// 只接受窄的本地绝对目录；不展开环境变量、不匹配系统树或 Known Folder 整根。
    pub fn accepts(&self, value: &str) -> bool {
        if value.starts_with(r"\\") || value.contains('%') {
            return false;
        }
        let Some(key) = local_path_comparison_key(value) else {
            return false;
        };
        let Some(windows) = local_path_comparison_key(&self.windows_root) else {
            return false;
        };
        if key == windows || key.starts_with(&format!("{windows}\\")) {
            return false;
        }
        !self.broad_roots.iter().any(|root| {
            local_path_comparison_key(root).is_some_and(|blocked| {
                key == blocked
                    || ["packages", "windowsapps", "modifiablewindowsapps"]
                        .iter()
                        .any(|name| key == format!("{blocked}\\{name}"))
            })
        })
    }
}

/// 比较已观察的本地 DOS 路径；此键从不作为操作路径。
pub fn local_path_comparison_key(value: &str) -> Option<String> {
    let value = value.strip_prefix(r"\\?\").unwrap_or(value);
    let value = value.replace('/', "\\");
    let bytes = value.as_bytes();
    if bytes.len() < 4 || !bytes[0].is_ascii_alphabetic() || bytes[1] != b':' || bytes[2] != b'\\' {
        return None;
    }
    let segments: Vec<&str> = value[3..].trim_end_matches('\\').split('\\').collect();
    if segments.iter().any(|part| {
        part.is_empty()
            || *part == "."
            || *part == ".."
            || part.ends_with(['.', ' '])
            || part.chars().any(|c| {
                c.is_control() || matches!(c, ':' | '*' | '?' | '%' | '"' | '<' | '>' | '|')
            })
    }) {
        return None;
    }
    Some(format!("{}\\{}", &value[..2], segments.join("\\")).to_lowercase())
}

/// Uninstall 键的标准注册表路径。
pub const UNINSTALL_KEY_PATH: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall";

// ── fixture reader（用于测试）─────────────────────────────────────────────────

/// 确定性 fixture 注册表读取器（用于单元测试，不触碰真实注册表）。
///
/// 以 `BTreeMap<(RegistryHive, RegistryBitnessView), Vec<RawRegistryRecord>>` 为数据源。
pub struct FixtureRegistryReader {
    data: BTreeMap<(RegistryHive, RegistryBitnessView), Vec<RawRegistryRecord>>,
    /// 哪些视图模拟访问被拒绝。
    access_denied: Vec<(RegistryHive, RegistryBitnessView)>,
    /// 哪些视图模拟不受支持。
    unsupported: Vec<(RegistryHive, RegistryBitnessView)>,
}

impl FixtureRegistryReader {
    /// 创建一个空的 fixture reader（所有视图返回空记录列表）。
    pub fn empty() -> Self {
        Self {
            data: BTreeMap::new(),
            access_denied: Vec::new(),
            unsupported: Vec::new(),
        }
    }

    /// 向指定视图添加记录。
    pub fn with_records(
        mut self,
        hive: RegistryHive,
        view: RegistryBitnessView,
        records: Vec<RawRegistryRecord>,
    ) -> Self {
        self.data.insert((hive, view), records);
        self
    }

    /// 将指定视图标记为访问被拒绝。
    pub fn with_access_denied(mut self, hive: RegistryHive, view: RegistryBitnessView) -> Self {
        self.access_denied.push((hive, view));
        self
    }

    /// 将指定视图标记为不受支持。
    pub fn with_unsupported(mut self, hive: RegistryHive, view: RegistryBitnessView) -> Self {
        self.unsupported.push((hive, view));
        self
    }
}

impl RegistryUninstallReader for FixtureRegistryReader {
    fn read_view(
        &self,
        hive: RegistryHive,
        view: RegistryBitnessView,
        cancelled: &std::sync::atomic::AtomicBool,
    ) -> RegistryViewObservation {
        // 检查取消
        if cancelled.load(std::sync::atomic::Ordering::Relaxed) {
            return RegistryViewObservation::cancelled(hive, view);
        }
        // 检查模拟拒绝
        if self.access_denied.contains(&(hive, view)) {
            return RegistryViewObservation::access_denied(hive, view);
        }
        // 检查不受支持
        if self.unsupported.contains(&(hive, view)) {
            return RegistryViewObservation::unsupported(hive, view);
        }
        // 正常返回 fixture 数据
        let records = self.data.get(&(hive, view)).cloned().unwrap_or_default();
        RegistryViewObservation {
            hive,
            view,
            records,
            issues: Vec::new(),
            completeness: RegistrySourceCompleteness::Complete,
        }
    }
}

// ── catalog 采集器 ───────────────────────────────────────────────────────────

/// 四视图完整 catalog 采集结果。
#[derive(Clone, Debug)]
pub struct RegistryCatalogObservation {
    /// Catalog 世代（每次完整刷新递增）。
    pub generation: CatalogGeneration,
    /// 各视图的观察结果。取消时仅保留已到达视图的取消状态。
    pub views: Vec<RegistryViewObservation>,
}

/// Result of a caller-scoped, read-only location observation at a point in time.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RegistryLocationProbe {
    /// The location was observed; this alone does not establish ownership or identity.
    Present,
    /// The underlying read returned a definite not-found result.
    NotFound,
    /// Access failed or absence could not be established.
    Indeterminate,
}

/// A source-local location observation, with a private snapshot used to reject stale bindings.
#[derive(Clone, Eq, PartialEq)]
pub struct RegistryLocationObservation {
    /// Index of the view in the associated catalog generation.
    view_index: usize,
    /// Index of the record in that view.
    record_index: usize,
    /// `None` means no permitted location was checked.
    result: Option<RegistryLocationProbe>,
    hive: RegistryHive,
    view: RegistryBitnessView,
    record: RawRegistryRecord,
}

impl std::fmt::Debug for RegistryLocationObservation {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("RegistryLocationObservation")
            .field("view_index", &self.view_index)
            .field("record_index", &self.record_index)
            .field("result", &self.result)
            .field("record", &"[redacted]")
            .finish()
    }
}

/// Location results tied to the catalog generation that produced their indexes.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RegistryLocationBatch {
    /// Generation of the retained source catalog.
    generation: CatalogGeneration,
    /// Source-local observations, including not-found issues and unverified records.
    observations: Vec<RegistryLocationObservation>,
}

impl RegistryLocationBatch {
    /// Resolve an observation only against the exact generation, source and record snapshot.
    /// Returns `None` if the catalog or record changed; no paths are emitted by this method.
    pub fn result_for(
        &self,
        catalog: &RegistryCatalogObservation,
        index: usize,
    ) -> Option<(usize, usize, Option<RegistryLocationProbe>)> {
        if catalog.generation != self.generation
            || catalog.views.len() > ALL_VIEWS.len()
            || catalog.views.iter().enumerate().any(|(i, view)| {
                catalog.views[..i]
                    .iter()
                    .any(|prior| prior.hive == view.hive && prior.view == view.view)
            })
            || catalog
                .views
                .iter()
                .any(|v| v.completeness == RegistrySourceCompleteness::Cancelled)
        {
            return None;
        }
        let observation = self.observations.get(index)?;
        let view = catalog.views.get(observation.view_index)?;
        if view.hive != observation.hive
            || view.view != observation.view
            || view.completeness == RegistrySourceCompleteness::Unavailable
            || view.records.get(observation.record_index) != Some(&observation.record)
        {
            return None;
        }
        Some((
            observation.view_index,
            observation.record_index,
            observation.result,
        ))
    }

    /// Number of observed records, including unchecked locations.
    pub fn len(&self) -> usize {
        self.observations.len()
    }

    /// Whether there are no observed records.
    pub fn is_empty(&self) -> bool {
        self.observations.is_empty()
    }
}

/// Inspect a caller-approved local location without following its final component.
///
/// A successful probe is not an ownership or identity check. Only a definite OS not-found
/// result is classified as absent; permission errors and other failures remain indeterminate.
pub fn probe_registry_location(path: &str) -> RegistryLocationProbe {
    match crate::filesystem::inspect_path(std::path::Path::new(path)) {
        Ok(_) => RegistryLocationProbe::Present,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            RegistryLocationProbe::NotFound
        }
        Err(_) => RegistryLocationProbe::Indeterminate,
    }
}

/// Probe only caller-approved paths, preserving a result for each available source record.
///
/// Observations are transient and must remain bound to this exact catalog generation and record
/// ordering. A not-found result is an issue, not an assignment or permission to remove anything.
/// The caller supplies the read-only probe and must bound its own I/O and scope. Cancellation
/// discards the entire batch, including results produced before cancellation.
pub fn observe_registry_locations(
    catalog: &RegistryCatalogObservation,
    cancelled: &std::sync::atomic::AtomicBool,
    accepts: impl Fn(&str) -> bool,
    mut probe: impl FnMut(&str) -> RegistryLocationProbe,
) -> Option<RegistryLocationBatch> {
    use std::sync::atomic::Ordering;
    if cancelled.load(Ordering::Relaxed)
        || catalog.views.len() > ALL_VIEWS.len()
        || catalog.views.iter().enumerate().any(|(i, view)| {
            catalog.views[..i]
                .iter()
                .any(|prior| prior.hive == view.hive && prior.view == view.view)
        })
        || catalog
            .views
            .iter()
            .any(|view| view.records.len() > MAX_REGISTRY_KEYS_PER_VIEW as usize)
        || catalog
            .views
            .iter()
            .any(|view| view.completeness == RegistrySourceCompleteness::Cancelled)
    {
        return None;
    }
    let mut observations = Vec::new();
    for (view_index, view) in catalog.views.iter().enumerate() {
        if view.completeness == RegistrySourceCompleteness::Unavailable {
            continue;
        }
        for (record_index, record) in view.records.iter().enumerate() {
            if cancelled.load(Ordering::Relaxed) {
                return None;
            }
            let result = record
                .install_location
                .as_deref()
                .filter(|path| local_path_comparison_key(path).is_some() && accepts(path))
                .map(&mut probe);
            if cancelled.load(Ordering::Relaxed) {
                return None;
            }
            observations.push(RegistryLocationObservation {
                view_index,
                record_index,
                result,
                hive: view.hive,
                view: view.view,
                record: record.clone(),
            });
        }
    }
    (!cancelled.load(Ordering::Relaxed)).then_some(RegistryLocationBatch {
        generation: catalog.generation,
        observations,
    })
}

impl RegistryCatalogObservation {
    /// 所有视图的记录总数。
    pub fn total_records(&self) -> usize {
        self.views.iter().map(|v| v.records.len()).sum()
    }

    /// 所有视图中的问题总数。
    pub fn total_issues(&self) -> usize {
        self.views.iter().map(|v| v.issues.len()).sum()
    }

    /// 是否四个不同的固定视图均完整。
    pub fn is_fully_complete(&self) -> bool {
        self.views.len() == ALL_VIEWS.len()
            && ALL_VIEWS.iter().all(|&(hive, view)| {
                self.views.iter().any(|observation| {
                    observation.hive == hive
                        && observation.view == view
                        && observation.completeness == RegistrySourceCompleteness::Complete
                })
            })
    }

    /// 将观察结果转换为 `ApplicationInstallation` 列表（WP5 融合输入）。
    ///
    /// 每条有效记录生成一个安装实例；重复的跨视图记录保留各自来源。
    pub fn to_installations(&self) -> Vec<ApplicationInstallation> {
        if self
            .views
            .iter()
            .any(|view| view.completeness == RegistrySourceCompleteness::Cancelled)
        {
            return Vec::new();
        }
        let mut result = Vec::new();
        for view_obs in &self.views {
            if view_obs.completeness == RegistrySourceCompleteness::Unavailable {
                continue;
            }
            for record in &view_obs.records {
                // 跳过系统组件和更新（不是普通可卸载应用）
                if record.is_system_component() || record.is_update_or_hotfix() {
                    continue;
                }
                // display_name 必须存在才生成安装实例
                let Some(display_name) = &record.display_name else {
                    continue;
                };
                if display_name.trim().is_empty() {
                    continue;
                }

                let scope = view_obs.hive.to_scope();
                let provenance_label = view_obs.provenance_label();

                // 构造应用主体 ID
                let application_id = if record.looks_like_msi() {
                    // MSI：key_name 就是 ProductCode GUID
                    ApplicationSubjectId::from_msi_product_code(&record.key_name)
                } else {
                    // 非 MSI：用 registry 来源的 composite ID
                    ApplicationSubjectId::from_raw(format!(
                        "application:registry:{}/{}",
                        provenance_label,
                        sanitize_key_name(&record.key_name)
                    ))
                };

                // 构造安装实例 ID
                let installation_id = ApplicationInstallationId::from_registry_key(
                    view_obs.hive.label(),
                    view_obs.view.label(),
                    &record.key_name,
                );

                let id_source = if record.looks_like_msi() {
                    StableIdSource::MsiProductCode
                } else {
                    StableIdSource::Registry
                };

                let install_locations: Vec<String> = record
                    .install_location
                    .iter()
                    .filter(|p| !p.trim().is_empty())
                    .map(|p| redact_path_for_display(p))
                    .collect();

                result.push(ApplicationInstallation {
                    id: installation_id,
                    application_id,
                    scope,
                    architecture: Some(format!("{}-bit", view_obs.view.label())),
                    registry_view: Some(format!("{}-bit", view_obs.view.label())),
                    version: record.display_version.clone(),
                    install_locations,
                    // Registry metadata alone cannot verify that the installation exists.
                    observed_state: ownership_engine::InstallationState::Incomplete,
                    provenance: vec![provenance_label],
                });

                let _ = id_source; // 供 WP5 融合时使用
            }
        }
        result
    }
}

/// 对所有四个注册表视图运行采集，返回完整的 catalog 观察结果。
///
/// - 每个视图独立失败，不影响其他视图
/// - 不记录 UninstallString 原文
/// - 在视图读取前后检查取消。收到取消后丢弃本次采集的所有记录，不再读取后续视图。
pub fn collect_registry_catalog(
    reader: &dyn RegistryUninstallReader,
    generation: CatalogGeneration,
    cancelled: &std::sync::atomic::AtomicBool,
) -> RegistryCatalogObservation {
    use std::sync::atomic::Ordering;

    let mut views = Vec::with_capacity(ALL_VIEWS.len());
    for (hive, view) in ALL_VIEWS {
        let mut observation = if cancelled.load(Ordering::Relaxed) {
            RegistryViewObservation::cancelled(hive, view)
        } else {
            reader.read_view(hive, view, cancelled)
        };
        let stopped = cancelled.load(Ordering::Relaxed)
            || observation.completeness == RegistrySourceCompleteness::Cancelled;
        if stopped {
            observation = RegistryViewObservation::cancelled(hive, view);
        } else if observation.hive != hive || observation.view != view {
            observation = RegistryViewObservation {
                hive,
                view,
                records: Vec::new(),
                issues: vec![RegistrySourceIssue::ViewMismatch { hive, view }],
                completeness: RegistrySourceCompleteness::Unavailable,
            };
        }
        views.push(observation);
        if stopped {
            for observed in &mut views {
                *observed = RegistryViewObservation::cancelled(observed.hive, observed.view);
            }
            break;
        }
    }
    RegistryCatalogObservation { generation, views }
}

// ── 内部工具 ─────────────────────────────────────────────────────────────────

/// 判断字符串是否符合 Windows GUID 格式（简单启发式，不完整验证）。
fn looks_like_guid(s: &str) -> bool {
    let s = s.trim_matches(|c| c == '{' || c == '}');
    // xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx = 8+4+4+4+12 + 4 连字符 = 36 字符
    if s.len() != 36 {
        return false;
    }
    let parts: Vec<&str> = s.split('-').collect();
    matches!(
        parts.as_slice(),
        [a, b, c, d, e]
        if a.len() == 8 && b.len() == 4 && c.len() == 4 && d.len() == 4 && e.len() == 12
        && parts.iter().all(|p| p.chars().all(|c| c.is_ascii_hexdigit()))
    )
}

/// 将 registry key 名称规范化为 ID 安全片段。
fn sanitize_key_name(name: &str) -> String {
    name.to_lowercase()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// 将路径字符串脱敏为仅展示摘要（"父目录名 / 目录名"格式）。
///
/// 不传递完整路径给上层，仅作 InstalledApplication 记录中的展示用字符串。
fn redact_path_for_display(path: &str) -> String {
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

    #[test]
    fn installation_policy_rejects_broad_roots_and_ambiguous_windows_paths() {
        let policy = InstallationMappingPolicy {
            windows_root: r"C:\Windows".into(),
            broad_roots: vec![
                r"C:\Program Files".into(),
                r"C:\Users\fixture\AppData\Local".into(),
            ],
        };
        assert!(policy.accepts(r"C:\Program Files\FixtureApp"));
        assert!(policy.accepts(r"D:\应用\测试"));
        for path in [
            r"C:\",
            r"C:\Windows\System32",
            r"C:\Program Files",
            r"C:\Program Files\WindowsApps",
            r"C:\Program Files\ModifiableWindowsApps",
            r"C:\Users\fixture\AppData\Local\Packages",
            r"C:\Program Files\..\Documents",
            r"C:\App.",
            r"C:\App ",
            r"C:\App:stream",
            r"\\server\share\App",
            r"%LOCALAPPDATA%\App",
        ] {
            assert!(!policy.accepts(path), "ambiguous or broad root accepted");
        }
        assert_eq!(
            local_path_comparison_key(r"\\?\C:\Program Files\FixtureApp"),
            local_path_comparison_key(r"c:\program files\FixtureApp")
        );
    }

    #[test]
    #[ignore = "explicit read-only native catalog smoke run; prints aggregate counts only"]
    fn native_registry_smoke_is_read_only_and_bounded() {
        let started = std::time::Instant::now();
        let observation = collect_registry_catalog(
            &WindowsRegistryUninstallReader,
            CatalogGeneration(1),
            &AtomicBool::new(false),
        );
        let elapsed_us = started.elapsed().as_micros();
        assert_eq!(observation.views.len(), 4);
        for (view, requested) in observation.views.iter().zip(ALL_VIEWS) {
            assert_eq!((view.hive, view.view), requested);
            println!(
                "view={} state={:?} records={} issues={}",
                view.provenance_label(),
                view.completeness,
                view.records.len(),
                view.issues.len(),
            );
            let mut kinds = std::collections::BTreeMap::new();
            for issue in &view.issues {
                let kind = match issue {
                    RegistrySourceIssue::AccessDenied { .. } => ("access_denied", ""),
                    RegistrySourceIssue::KeyReadError { .. } => ("key_read_error", ""),
                    RegistrySourceIssue::InvalidFieldValue { field, .. } => {
                        ("invalid_field", *field)
                    }
                    RegistrySourceIssue::FieldReadError { field, status, .. } => {
                        // System status and fixed field name only; never output registry values or keys.
                        println!(
                            "view={} field_read_error field={field} status={status}",
                            view.provenance_label()
                        );
                        ("field_read_error", *field)
                    }
                    RegistrySourceIssue::FieldTruncated { field, .. } => {
                        ("field_truncated", *field)
                    }
                    RegistrySourceIssue::ViewUnsupported { .. } => ("view_unsupported", ""),
                    RegistrySourceIssue::ViewMismatch { .. } => ("view_mismatch", ""),
                    RegistrySourceIssue::DuplicateKey { .. } => ("duplicate_key", ""),
                    RegistrySourceIssue::Cancelled => ("cancelled", ""),
                };
                *kinds.entry(kind).or_insert(0usize) += 1;
            }
            println!(
                "view={} issue_categories={kinds:?}",
                view.provenance_label()
            );
        }
        assert!(observation.views.iter().all(|view| view.records.len()
            <= MAX_REGISTRY_KEYS_PER_VIEW as usize
            && view.issues.len() <= MAX_REGISTRY_ISSUES_PER_VIEW));
        println!(
            "native registry smoke: views={}, records={}, issues={}, complete={}, elapsed_us={elapsed_us}",
            observation.views.len(),
            observation.total_records(),
            observation.total_issues(),
            observation.is_fully_complete()
        );
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "explicit synthetic catalog benchmark, no registry I/O"]
    fn registry_catalog_fixture_benchmark() {
        use std::sync::{atomic::Ordering, Mutex};
        use std::time::Instant;

        struct CancelAfterSecondView<'a> {
            reader: &'a FixtureRegistryReader,
            requested_at: Mutex<Option<Instant>>,
        }

        impl RegistryUninstallReader for CancelAfterSecondView<'_> {
            fn read_view(
                &self,
                hive: RegistryHive,
                view: RegistryBitnessView,
                cancelled: &AtomicBool,
            ) -> RegistryViewObservation {
                let observation = self.reader.read_view(hive, view, cancelled);
                if (hive, view) == ALL_VIEWS[1] {
                    *self.requested_at.lock().unwrap() = Some(Instant::now());
                    cancelled.store(true, Ordering::Relaxed);
                }
                observation
            }
        }

        const SAMPLES: usize = 20;
        for size in [10, 1_000, 10_000] {
            let mut reader = FixtureRegistryReader::empty();
            for (index, (hive, view)) in ALL_VIEWS.into_iter().enumerate() {
                let count = size / ALL_VIEWS.len() + usize::from(index < size % ALL_VIEWS.len());
                let records = (0..count)
                    .map(|key| {
                        let mut record = make_record(&format!("FixtureApp-{key}"), "Fixture App");
                        record.install_location = Some(format!(r"C:\Fixture\App-{key}"));
                        record
                    })
                    .collect();
                reader = reader.with_records(hive, view, records);
            }
            let cancelled = AtomicBool::new(false);
            let before = crate::current_process_memory().unwrap();
            for sample in 0..=SAMPLES {
                let started = Instant::now();
                let observation =
                    collect_registry_catalog(&reader, CatalogGeneration(1), &cancelled);
                let elapsed_ns = started.elapsed().as_nanos();
                assert_eq!(observation.total_records(), size);
                assert!(observation.is_fully_complete());
                let after = crate::current_process_memory().unwrap();
                println!(
                    "records={size} sample={sample} elapsed_ns={elapsed_ns} peak_before_bytes={} peak_after_bytes={}",
                    before.peak_working_set_bytes, after.peak_working_set_bytes,
                );
            }
            let cancelling_reader = CancelAfterSecondView {
                reader: &reader,
                requested_at: Mutex::new(None),
            };
            for sample in 0..=SAMPLES {
                cancelled.store(false, Ordering::Relaxed);
                let observation =
                    collect_registry_catalog(&cancelling_reader, CatalogGeneration(1), &cancelled);
                let returned_at = Instant::now();
                let requested_at = cancelling_reader
                    .requested_at
                    .lock()
                    .unwrap()
                    .take()
                    .unwrap();
                let cancel_ns = returned_at.duration_since(requested_at).as_nanos();
                assert_eq!(observation.views.len(), 2);
                assert_eq!(observation.total_records(), 0);
                println!("records={size} sample={sample} cancel_ns={cancel_ns}");
            }
        }
    }

    fn make_record(key_name: &str, display_name: &str) -> RawRegistryRecord {
        RawRegistryRecord {
            key_name: key_name.to_string(),
            display_name: Some(display_name.to_string()),
            ..Default::default()
        }
    }

    fn make_msi_record(product_code: &str, display_name: &str) -> RawRegistryRecord {
        RawRegistryRecord {
            key_name: product_code.to_string(),
            display_name: Some(display_name.to_string()),
            windows_installer: Some(1),
            ..Default::default()
        }
    }

    fn not_cancelled() -> AtomicBool {
        AtomicBool::new(false)
    }

    #[test]
    fn complete_catalog_requires_each_distinct_complete_view() {
        let mut result = collect_registry_catalog(
            &FixtureRegistryReader::empty(),
            CatalogGeneration(1),
            &not_cancelled(),
        );
        assert!(result.is_fully_complete());
        let original = result.views.clone();
        result.views[3] = result.views[0].clone();
        assert!(!result.is_fully_complete());
        result.views = original.clone();
        result.views.pop();
        assert!(!result.is_fully_complete());
        result.views.clear();
        assert!(!result.is_fully_complete());
        for state in [
            RegistrySourceCompleteness::Partial,
            RegistrySourceCompleteness::Unavailable,
            RegistrySourceCompleteness::Cancelled,
        ] {
            result.views = original.clone();
            result.views[2].completeness = state;
            assert!(!result.is_fully_complete());
        }
    }

    #[test]
    fn incorrect_view_identity_is_unavailable_without_retaining_records() {
        struct MismatchedReader(usize);
        impl RegistryUninstallReader for MismatchedReader {
            fn read_view(
                &self,
                hive: RegistryHive,
                view: RegistryBitnessView,
                _: &AtomicBool,
            ) -> RegistryViewObservation {
                let requested = ALL_VIEWS
                    .iter()
                    .position(|entry| *entry == (hive, view))
                    .unwrap();
                let (reported_hive, reported_view) = if requested == self.0 {
                    ALL_VIEWS[(requested + 1) % ALL_VIEWS.len()]
                } else {
                    (hive, view)
                };
                RegistryViewObservation {
                    hive: reported_hive,
                    view: reported_view,
                    records: vec![make_record("fixture", "Fixture")],
                    issues: vec![],
                    completeness: RegistrySourceCompleteness::Complete,
                }
            }
        }
        for index in 0..ALL_VIEWS.len() {
            let catalog = collect_registry_catalog(
                &MismatchedReader(index),
                CatalogGeneration(1),
                &not_cancelled(),
            );
            assert!(!catalog.is_fully_complete());
            assert_eq!(catalog.total_records(), 3);
            for (position, observation) in catalog.views.iter().enumerate() {
                assert_eq!((observation.hive, observation.view), ALL_VIEWS[position]);
                if position == index {
                    assert_eq!(
                        observation.completeness,
                        RegistrySourceCompleteness::Unavailable
                    );
                    assert!(observation.records.is_empty());
                    assert!(matches!(
                        observation.issues.as_slice(),
                        [RegistrySourceIssue::ViewMismatch { .. }]
                    ));
                }
            }
        }
    }

    #[test]
    fn cancelled_reader_with_wrong_view_cannot_relabel_or_retain_records() {
        struct CancelledReader;
        impl RegistryUninstallReader for CancelledReader {
            fn read_view(
                &self,
                _: RegistryHive,
                _: RegistryBitnessView,
                _: &AtomicBool,
            ) -> RegistryViewObservation {
                let (hive, view) = ALL_VIEWS[1];
                RegistryViewObservation {
                    hive,
                    view,
                    records: vec![make_record("fixture", "Fixture")],
                    issues: vec![],
                    completeness: RegistrySourceCompleteness::Cancelled,
                }
            }
        }
        let catalog =
            collect_registry_catalog(&CancelledReader, CatalogGeneration(1), &not_cancelled());
        assert_eq!(catalog.views.len(), 1);
        assert_eq!((catalog.views[0].hive, catalog.views[0].view), ALL_VIEWS[0]);
        assert_eq!(
            catalog.views[0].completeness,
            RegistrySourceCompleteness::Cancelled
        );
        assert!(catalog.views[0].records.is_empty());
    }

    #[test]
    fn installation_projection_ignores_unavailable_and_discards_cancelled_catalog() {
        let reader = FixtureRegistryReader::empty()
            .with_records(
                RegistryHive::LocalMachine,
                RegistryBitnessView::View64,
                vec![make_record("Unavailable", "Unavailable")],
            )
            .with_records(
                RegistryHive::LocalMachine,
                RegistryBitnessView::View32,
                vec![make_record("Partial", "Partial")],
            )
            .with_records(
                RegistryHive::CurrentUser,
                RegistryBitnessView::View64,
                vec![make_record("Complete", "Complete")],
            );
        let mut catalog = collect_registry_catalog(&reader, CatalogGeneration(1), &not_cancelled());
        catalog.views[0].completeness = RegistrySourceCompleteness::Unavailable;
        catalog.views[1].completeness = RegistrySourceCompleteness::Partial;
        let installations = catalog.to_installations();
        assert_eq!(installations.len(), 2);
        assert!(installations
            .iter()
            .all(|item| item.observed_state == ownership_engine::InstallationState::Incomplete));
        assert!(installations
            .iter()
            .all(|item| !item.id.as_str().contains("Unavailable")));
        catalog.views[3].completeness = RegistrySourceCompleteness::Cancelled;
        assert!(catalog.to_installations().is_empty());
    }

    // ── fixture reader 基本功能 ──────────────────────────────────────────────

    #[test]
    fn empty_reader_returns_no_records() {
        let reader = FixtureRegistryReader::empty();
        let cancelled = not_cancelled();
        let result = collect_registry_catalog(&reader, CatalogGeneration(1), &cancelled);
        assert_eq!(result.total_records(), 0);
        assert!(result.is_fully_complete());
    }

    #[test]
    fn records_are_returned_for_correct_view() {
        let record = make_record("SomeApp", "Some Application");
        let reader = FixtureRegistryReader::empty().with_records(
            RegistryHive::LocalMachine,
            RegistryBitnessView::View64,
            vec![record],
        );
        let cancelled = not_cancelled();
        let result = collect_registry_catalog(&reader, CatalogGeneration(1), &cancelled);
        assert_eq!(result.total_records(), 1);
    }

    // ── 四视图独立性 ─────────────────────────────────────────────────────────

    #[test]
    fn four_views_are_collected_independently() {
        let reader = FixtureRegistryReader::empty()
            .with_records(
                RegistryHive::LocalMachine,
                RegistryBitnessView::View64,
                vec![make_record("App64", "App 64-bit")],
            )
            .with_records(
                RegistryHive::CurrentUser,
                RegistryBitnessView::View32,
                vec![
                    make_record("AppUser1", "App User 1"),
                    make_record("AppUser2", "App User 2"),
                ],
            );
        let cancelled = not_cancelled();
        let result = collect_registry_catalog(&reader, CatalogGeneration(1), &cancelled);
        // 总计 3 条记录（HKLM-64: 1, 其余: 0, HKCU-32: 2）
        assert_eq!(result.total_records(), 3);
        assert_eq!(result.views.len(), 4);
    }

    // ── 访问被拒绝 ───────────────────────────────────────────────────────────

    #[test]
    fn access_denied_view_does_not_stop_other_views() {
        let reader = FixtureRegistryReader::empty()
            .with_records(
                RegistryHive::CurrentUser,
                RegistryBitnessView::View64,
                vec![make_record("UserApp", "User App")],
            )
            .with_access_denied(RegistryHive::LocalMachine, RegistryBitnessView::View64);
        let cancelled = not_cancelled();
        let result = collect_registry_catalog(&reader, CatalogGeneration(1), &cancelled);

        // HKLM-64 被拒绝，HKCU-64 的记录仍然可见
        assert_eq!(result.total_records(), 1);
        assert!(
            !result.is_fully_complete(),
            "部分视图被拒绝时不应报告完全完整"
        );

        let hklm64 = result
            .views
            .iter()
            .find(|v| v.hive == RegistryHive::LocalMachine && v.view == RegistryBitnessView::View64)
            .unwrap();
        assert_eq!(hklm64.completeness, RegistrySourceCompleteness::Unavailable);
        assert!(hklm64
            .issues
            .iter()
            .any(|i| matches!(i, RegistrySourceIssue::AccessDenied { .. })));
    }

    #[test]
    fn four_view_failure_matrix_preserves_other_records_and_provenance() {
        #[derive(Clone, Copy)]
        enum Failure {
            AccessDenied,
            Unsupported,
            InvalidField,
        }
        struct MatrixReader {
            failed: (RegistryHive, RegistryBitnessView),
            failure: Failure,
        }
        impl RegistryUninstallReader for MatrixReader {
            fn read_view(
                &self,
                hive: RegistryHive,
                view: RegistryBitnessView,
                _: &AtomicBool,
            ) -> RegistryViewObservation {
                if (hive, view) == self.failed {
                    match self.failure {
                        Failure::AccessDenied => {
                            return RegistryViewObservation::access_denied(hive, view)
                        }
                        Failure::Unsupported => {
                            return RegistryViewObservation::unsupported(hive, view)
                        }
                        Failure::InvalidField => {
                            return RegistryViewObservation {
                                hive,
                                view,
                                records: vec![make_record("shared-key", "Fixture")],
                                issues: vec![RegistrySourceIssue::InvalidFieldValue {
                                    key_name: "shared-key".into(),
                                    field: "InstallLocation",
                                }],
                                completeness: RegistrySourceCompleteness::Partial,
                            }
                        }
                    }
                }
                RegistryViewObservation {
                    hive,
                    view,
                    records: vec![make_record("shared-key", "Fixture")],
                    issues: vec![],
                    completeness: RegistrySourceCompleteness::Complete,
                }
            }
        }
        for failed in ALL_VIEWS {
            for failure in [
                Failure::AccessDenied,
                Failure::Unsupported,
                Failure::InvalidField,
            ] {
                let catalog = collect_registry_catalog(
                    &MatrixReader { failed, failure },
                    CatalogGeneration(7),
                    &not_cancelled(),
                );
                assert_eq!(catalog.views.len(), 4);
                assert!(!catalog.is_fully_complete());
                let mut expected_labels = std::collections::BTreeSet::new();
                for (observation, requested) in catalog.views.iter().zip(ALL_VIEWS) {
                    assert_eq!((observation.hive, observation.view), requested);
                    if requested == failed {
                        assert_eq!(observation.issues.len(), 1);
                        if matches!(failure, Failure::InvalidField) {
                            assert_eq!(
                                observation.completeness,
                                RegistrySourceCompleteness::Partial
                            );
                            assert_eq!(observation.records.len(), 1);
                            expected_labels.insert(observation.provenance_label());
                        } else {
                            assert_eq!(
                                observation.completeness,
                                RegistrySourceCompleteness::Unavailable
                            );
                            assert!(observation.records.is_empty());
                        }
                    } else {
                        assert_eq!(
                            observation.completeness,
                            RegistrySourceCompleteness::Complete
                        );
                        assert_eq!(observation.records.len(), 1);
                        assert!(observation.issues.is_empty());
                        expected_labels.insert(observation.provenance_label());
                    }
                }
                let installations = catalog.to_installations();
                let labels: std::collections::BTreeSet<_> = installations
                    .iter()
                    .flat_map(|item| item.provenance.iter().cloned())
                    .collect();
                let ids: std::collections::BTreeSet<_> =
                    installations.iter().map(|item| item.id.as_str()).collect();
                assert_eq!(labels, expected_labels);
                assert_eq!(ids.len(), installations.len());
                assert_eq!(installations.len(), expected_labels.len());
                assert!(installations
                    .iter()
                    .all(|item| item.observed_state
                        == ownership_engine::InstallationState::Incomplete));
            }
        }
    }

    // ── 取消 ─────────────────────────────────────────────────────────────────

    #[test]
    fn cancellation_before_any_view_returns_no_records() {
        let reader = FixtureRegistryReader::empty().with_records(
            RegistryHive::LocalMachine,
            RegistryBitnessView::View64,
            vec![make_record("App", "App")],
        );
        let cancelled = AtomicBool::new(true); // 预先取消
        let result = collect_registry_catalog(&reader, CatalogGeneration(1), &cancelled);
        // 第一个视图被取消后停止，不继续其余视图
        assert_eq!(result.views.len(), 1);
        assert_eq!(
            result.views[0].completeness,
            RegistrySourceCompleteness::Cancelled
        );
    }

    #[test]
    fn cancellation_during_second_view_discards_earlier_records_and_stops_reads() {
        struct InterruptingReader {
            signal_token: bool,
        }

        impl RegistryUninstallReader for InterruptingReader {
            fn read_view(
                &self,
                hive: RegistryHive,
                view: RegistryBitnessView,
                cancelled: &AtomicBool,
            ) -> RegistryViewObservation {
                assert_eq!(hive, RegistryHive::LocalMachine);
                if view == RegistryBitnessView::View32 {
                    if !self.signal_token {
                        return RegistryViewObservation::cancelled(hive, view);
                    }
                    cancelled.store(true, std::sync::atomic::Ordering::Relaxed);
                }
                RegistryViewObservation {
                    hive,
                    view,
                    records: vec![make_record("FixtureApp", "Fixture App")],
                    issues: vec![],
                    completeness: RegistrySourceCompleteness::Complete,
                }
            }
        }

        for signal_token in [true, false] {
            let reader = InterruptingReader { signal_token };
            let result =
                collect_registry_catalog(&reader, CatalogGeneration(1), &AtomicBool::new(false));
            assert_eq!(result.views.len(), 2);
            assert_eq!(result.total_records(), 0);
            assert!(result.to_installations().is_empty());
            assert!(result
                .views
                .iter()
                .all(|view| view.completeness == RegistrySourceCompleteness::Cancelled));
        }
    }

    #[test]
    fn cancellation_at_each_view_discards_all_records_and_stops_collection() {
        struct CancelAt {
            index: usize,
            via_token: bool,
            calls: std::sync::Mutex<Vec<(RegistryHive, RegistryBitnessView)>>,
        }
        impl RegistryUninstallReader for CancelAt {
            fn read_view(
                &self,
                hive: RegistryHive,
                view: RegistryBitnessView,
                cancelled: &AtomicBool,
            ) -> RegistryViewObservation {
                let mut calls = self.calls.lock().unwrap();
                calls.push((hive, view));
                if calls.len() - 1 == self.index {
                    if self.via_token {
                        cancelled.store(true, std::sync::atomic::Ordering::Relaxed);
                    } else {
                        return RegistryViewObservation::cancelled(hive, view);
                    }
                }
                RegistryViewObservation {
                    hive,
                    view,
                    records: vec![make_record("fixture", "Fixture")],
                    issues: vec![],
                    completeness: RegistrySourceCompleteness::Complete,
                }
            }
        }
        for index in 0..ALL_VIEWS.len() {
            for via_token in [true, false] {
                let reader = CancelAt {
                    index,
                    via_token,
                    calls: std::sync::Mutex::new(Vec::new()),
                };
                let catalog =
                    collect_registry_catalog(&reader, CatalogGeneration(1), &not_cancelled());
                assert_eq!(*reader.calls.lock().unwrap(), ALL_VIEWS[..=index]);
                assert_eq!(catalog.views.len(), index + 1);
                assert_eq!(catalog.total_records(), 0);
                assert!(catalog.to_installations().is_empty());
                assert!(catalog.views.iter().all(|view| view.completeness
                    == RegistrySourceCompleteness::Cancelled
                    && view.records.is_empty()));
            }
        }
    }

    // ── 系统组件和更新过滤 ───────────────────────────────────────────────────

    #[test]
    fn system_components_are_excluded_from_installations() {
        let mut record = make_record("WindowsDefender", "Windows Defender");
        record.system_component = Some(1);
        let reader = FixtureRegistryReader::empty().with_records(
            RegistryHive::LocalMachine,
            RegistryBitnessView::View64,
            vec![record],
        );
        let cancelled = not_cancelled();
        let result = collect_registry_catalog(&reader, CatalogGeneration(1), &cancelled);
        let installs = result.to_installations();
        assert!(installs.is_empty(), "系统组件不应转换为安装实例");
    }

    #[test]
    fn hotfixes_and_updates_are_excluded_from_installations() {
        let mut record = make_record("KB1234567", "Security Update KB1234567");
        record.release_type = Some("Update".to_string());
        let reader = FixtureRegistryReader::empty().with_records(
            RegistryHive::CurrentUser,
            RegistryBitnessView::View64,
            vec![record],
        );
        let cancelled = not_cancelled();
        let result = collect_registry_catalog(&reader, CatalogGeneration(1), &cancelled);
        let installs = result.to_installations();
        assert!(installs.is_empty(), "系统更新不应转换为安装实例");
    }

    // ── MSI 识别 ─────────────────────────────────────────────────────────────

    #[test]
    fn msi_record_uses_product_code_as_subject_id() {
        let product_code = "{A1B2C3D4-0000-0000-0000-000000000001}";
        let record = make_msi_record(product_code, "My MSI App");
        let reader = FixtureRegistryReader::empty().with_records(
            RegistryHive::LocalMachine,
            RegistryBitnessView::View64,
            vec![record],
        );
        let cancelled = not_cancelled();
        let result = collect_registry_catalog(&reader, CatalogGeneration(1), &cancelled);
        let installs = result.to_installations();
        assert_eq!(installs.len(), 1);
        assert!(
            installs[0]
                .application_id
                .as_str()
                .starts_with("application:msi-product:"),
            "MSI 应用主体 ID 应以 msi-product: 开头，实际: {}",
            installs[0].application_id.as_str()
        );
    }

    #[test]
    fn non_msi_record_uses_registry_source() {
        let record = make_record("SomePortableApp", "Portable App");
        let reader = FixtureRegistryReader::empty().with_records(
            RegistryHive::LocalMachine,
            RegistryBitnessView::View64,
            vec![record],
        );
        let cancelled = not_cancelled();
        let result = collect_registry_catalog(&reader, CatalogGeneration(1), &cancelled);
        let installs = result.to_installations();
        assert_eq!(installs.len(), 1);
        assert!(
            installs[0]
                .application_id
                .as_str()
                .starts_with("application:registry:"),
            "非 MSI 应用主体 ID 应以 registry: 开头，实际: {}",
            installs[0].application_id.as_str()
        );
    }

    // ── 同名不合并：HKLM/HKCU 同名应用保持独立 ───────────────────────────────

    #[test]
    fn same_display_name_in_hklm_and_hkcu_produces_two_installations() {
        let record_lm = make_record("Chrome", "Google Chrome");
        let record_cu = make_record("Chrome", "Google Chrome");
        let reader = FixtureRegistryReader::empty()
            .with_records(
                RegistryHive::LocalMachine,
                RegistryBitnessView::View64,
                vec![record_lm],
            )
            .with_records(
                RegistryHive::CurrentUser,
                RegistryBitnessView::View64,
                vec![record_cu],
            );
        let cancelled = not_cancelled();
        let result = collect_registry_catalog(&reader, CatalogGeneration(1), &cancelled);
        let installs = result.to_installations();
        assert_eq!(
            installs.len(),
            2,
            "HKLM 和 HKCU 的同名应用是两个独立安装实例"
        );
        assert_ne!(installs[0].id, installs[1].id, "安装实例 ID 不同");
        assert_ne!(installs[0].scope, installs[1].scope, "安装范围不同");
    }

    #[test]
    fn unverified_locations_remain_separate_in_catalog_without_claiming_stale() {
        let mut missing_location = make_record("NoLocation", "No location");
        missing_location.install_location = None;
        let mut unobserved = make_record("Unobserved", "Unobserved");
        unobserved.install_location = Some(r"C:\fixture\unobserved".into());
        let reader = FixtureRegistryReader::empty()
            .with_records(
                RegistryHive::LocalMachine,
                RegistryBitnessView::View64,
                vec![missing_location],
            )
            .with_records(
                RegistryHive::CurrentUser,
                RegistryBitnessView::View32,
                vec![unobserved],
            );
        let result = collect_registry_catalog(&reader, CatalogGeneration(1), &not_cancelled());
        assert_eq!(result.total_records(), 2);
        let installs = result.to_installations();
        assert_eq!(installs.len(), 2);
        assert_ne!(installs[0].id, installs[1].id);
        assert_eq!(installs[0].provenance, ["HKLM-64"]);
        assert_eq!(installs[1].provenance, ["HKCU-32"]);
        assert!(installs[0].install_locations.is_empty());
        assert_eq!(installs[1].install_locations.len(), 1);
        assert!(installs
            .iter()
            .all(|item| item.observed_state == ownership_engine::InstallationState::Incomplete));
    }

    #[test]
    fn location_observations_preserve_source_and_distinguish_missing_from_unknown() {
        let mut records = Vec::new();
        for path in [
            Some(r"C:\fixture\present"),
            Some(r"C:\fixture\missing"),
            Some(r"C:\fixture\denied"),
            None,
            Some(r"\\server\share"),
        ] {
            let mut record = make_record("fixture", "Fixture");
            record.install_location = path.map(str::to_owned);
            records.push(record);
        }
        let reader = FixtureRegistryReader::empty().with_records(
            RegistryHive::LocalMachine,
            RegistryBitnessView::View64,
            records,
        );
        let catalog = collect_registry_catalog(&reader, CatalogGeneration(7), &not_cancelled());
        let observed = observe_registry_locations(
            &catalog,
            &not_cancelled(),
            |path| path.starts_with(r"C:\fixture\"),
            |path| {
                if path.ends_with("present") {
                    RegistryLocationProbe::Present
                } else if path.ends_with("missing") {
                    RegistryLocationProbe::NotFound
                } else {
                    RegistryLocationProbe::Indeterminate
                }
            },
        )
        .unwrap();
        assert_eq!(observed.generation, CatalogGeneration(7));
        assert_eq!(
            observed
                .observations
                .iter()
                .map(|item| item.result)
                .collect::<Vec<_>>(),
            [
                Some(RegistryLocationProbe::Present),
                Some(RegistryLocationProbe::NotFound),
                Some(RegistryLocationProbe::Indeterminate),
                None,
                None
            ]
        );
        assert!(observed
            .observations
            .iter()
            .enumerate()
            .all(|(i, item)| item.view_index == 0 && item.record_index == i));
        assert_eq!(catalog.total_records(), 5);
        assert_eq!(catalog.to_installations().len(), 5);
    }

    #[test]
    fn location_batch_rejects_changed_generation_source_record_and_redacts_debug() {
        let mut first = make_record("private-key", "Fixture");
        first.install_location = Some(r"C:\fixture\private-path".into());
        let mut second = make_record("other-key", "Other");
        second.install_location = Some(r"C:\fixture\other".into());
        let reader = FixtureRegistryReader::empty().with_records(
            RegistryHive::LocalMachine,
            RegistryBitnessView::View64,
            vec![first, second],
        );
        let catalog = collect_registry_catalog(&reader, CatalogGeneration(3), &not_cancelled());
        let batch = observe_registry_locations(
            &catalog,
            &not_cancelled(),
            |_| true,
            |_| RegistryLocationProbe::NotFound,
        )
        .unwrap();
        assert_eq!(
            batch.result_for(&catalog, 0),
            Some((0, 0, Some(RegistryLocationProbe::NotFound)))
        );
        let debug = format!("{batch:?}");
        assert!(!debug.contains("private-key"));
        assert!(!debug.contains("private-path"));
        let mut changed = catalog.clone();
        changed.generation = CatalogGeneration(4);
        assert_eq!(batch.result_for(&changed, 0), None);
        changed = catalog.clone();
        changed.views[0].records.swap(0, 1);
        assert_eq!(batch.result_for(&changed, 0), None);
        changed = catalog.clone();
        changed.views[0].records[0].install_location = Some(r"C:\fixture\replacement".into());
        assert_eq!(batch.result_for(&changed, 0), None);
        changed = catalog.clone();
        changed.views[0].completeness = RegistrySourceCompleteness::Unavailable;
        assert_eq!(batch.result_for(&changed, 0), None);
        changed = catalog.clone();
        changed.views[1].completeness = RegistrySourceCompleteness::Cancelled;
        assert_eq!(batch.result_for(&changed, 0), None);
        changed = catalog.clone();
        changed.views[1] = changed.views[0].clone();
        assert_eq!(batch.result_for(&changed, 0), None);
        assert!(observe_registry_locations(
            &changed,
            &not_cancelled(),
            |_| true,
            |_| panic!("duplicate views must not be probed")
        )
        .is_none());
    }

    #[test]
    fn cancellation_discards_location_observations_and_stops_further_probes() {
        let mut record = make_record("fixture", "Fixture");
        record.install_location = Some(r"C:\fixture\app".into());
        let reader = FixtureRegistryReader::empty().with_records(
            RegistryHive::LocalMachine,
            RegistryBitnessView::View64,
            vec![record.clone(), record],
        );
        let catalog = collect_registry_catalog(&reader, CatalogGeneration(1), &not_cancelled());
        let cancelled = not_cancelled();
        let mut calls = 0;
        assert!(observe_registry_locations(
            &catalog,
            &cancelled,
            |_| true,
            |_| {
                calls += 1;
                cancelled.store(true, std::sync::atomic::Ordering::Relaxed);
                RegistryLocationProbe::NotFound
            }
        )
        .is_none());
        assert_eq!(calls, 1);
    }

    #[test]
    fn location_observations_reject_cancelled_or_oversized_catalog_and_skip_unavailable() {
        let mut record = make_record("fixture", "Fixture");
        record.install_location = Some(r"C:\fixture\app".into());
        let reader = FixtureRegistryReader::empty().with_records(
            RegistryHive::LocalMachine,
            RegistryBitnessView::View64,
            vec![record.clone()],
        );
        let mut catalog = collect_registry_catalog(&reader, CatalogGeneration(1), &not_cancelled());
        catalog.views[0].completeness = RegistrySourceCompleteness::Unavailable;
        let result = observe_registry_locations(
            &catalog,
            &not_cancelled(),
            |_| true,
            |_| panic!("unavailable source must not be probed"),
        )
        .unwrap();
        assert!(result.observations.is_empty());
        catalog.views[0].completeness = RegistrySourceCompleteness::Cancelled;
        assert!(observe_registry_locations(
            &catalog,
            &not_cancelled(),
            |_| true,
            |_| panic!("cancelled catalog must not be probed")
        )
        .is_none());
        catalog.views[0].completeness = RegistrySourceCompleteness::Complete;
        catalog.views[0].records = vec![record; MAX_REGISTRY_KEYS_PER_VIEW as usize + 1];
        assert!(observe_registry_locations(
            &catalog,
            &not_cancelled(),
            |_| true,
            |_| panic!("oversized catalog must not be probed")
        )
        .is_none());
    }

    #[cfg(windows)]
    #[test]
    fn native_location_probe_distinguishes_owned_present_and_missing_directories() {
        let unique = format!(
            "slothspace-registry-probe-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        let root = std::env::temp_dir().join(unique);
        std::fs::create_dir(&root).unwrap();
        let present = probe_registry_location(root.to_str().unwrap());
        let missing = probe_registry_location(root.join("missing").to_str().unwrap());
        std::fs::remove_dir(&root).unwrap();
        assert_eq!(present, RegistryLocationProbe::Present);
        assert_eq!(missing, RegistryLocationProbe::NotFound);
    }

    // ── GUID 检测 ────────────────────────────────────────────────────────────

    #[test]
    fn looks_like_guid_accepts_valid_guid() {
        assert!(looks_like_guid("{A1B2C3D4-0000-0000-0000-000000000001}"));
        assert!(looks_like_guid("a1b2c3d4-0000-0000-0000-000000000001"));
    }

    #[test]
    fn looks_like_guid_rejects_non_guid() {
        assert!(!looks_like_guid("Google Chrome"));
        assert!(!looks_like_guid("SomeApp"));
        assert!(!looks_like_guid(""));
        assert!(!looks_like_guid("1234-5678")); // 太短
    }

    // ── 路径脱敏 ─────────────────────────────────────────────────────────────

    #[test]
    fn path_redaction_shows_parent_and_name() {
        let redacted = redact_path_for_display(r"C:\Program Files\Google\Chrome");
        assert_eq!(redacted, "Google / Chrome");
    }

    #[test]
    fn path_redaction_handles_root_level() {
        let redacted = redact_path_for_display(r"C:\SomeApp");
        assert_eq!(redacted, "SomeApp");
    }

    // ── 记录字段边界 ─────────────────────────────────────────────────────────

    #[test]
    fn record_without_display_name_is_skipped_in_installations() {
        let record = RawRegistryRecord {
            key_name: "NoName".to_string(),
            display_name: None,
            ..Default::default()
        };
        let reader = FixtureRegistryReader::empty().with_records(
            RegistryHive::LocalMachine,
            RegistryBitnessView::View64,
            vec![record],
        );
        let cancelled = not_cancelled();
        let result = collect_registry_catalog(&reader, CatalogGeneration(1), &cancelled);
        assert!(
            result.to_installations().is_empty(),
            "无 DisplayName 的记录应跳过"
        );
    }

    // ── 世代标签传递 ─────────────────────────────────────────────────────────

    #[test]
    fn generation_is_preserved_in_observation() {
        let reader = FixtureRegistryReader::empty();
        let cancelled = not_cancelled();
        let result = collect_registry_catalog(&reader, CatalogGeneration(42), &cancelled);
        assert_eq!(result.generation, CatalogGeneration(42));
    }
}
