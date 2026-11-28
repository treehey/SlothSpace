//! 应用主体与安装实例的稳定身份模型。
//!
//! ## 设计原则
//!
//! - **应用主体**（`ApplicationSubject`）代表产品身份，跨安装实例稳定。
//! - **安装实例**（`ApplicationInstallation`）代表特定的安装记录，含范围、路径和来源。
//! - **同名不合并**：display name 不是身份，不得通过名称跨命名空间合并主体。
//! - **无稳定 ID 时**：创建 `LocationBound` 主体并标注限制，不猜测跨升级连续性。

use std::collections::BTreeSet;
use std::fmt;

// ── Catalog 世代标识 ────────────────────────────────────────────────────────

/// Catalog 采集世代，用于检测过期结果。
///
/// 每次完整的 catalog 刷新产生一个新世代；世代变化使旧的 mapping 失效。
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Hash)]
pub struct CatalogGeneration(pub u64);

impl fmt::Display for CatalogGeneration {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "gen:{}", self.0)
    }
}

// ── 稳定身份来源优先级 ───────────────────────────────────────────────────────

/// 稳定 ID 的来源，决定最大可信强度（按计划 §4.1 优先级表）。
///
/// 枚举顺序从高到低对应优先级；两个来源指向同一主体时，以更高优先级为准。
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Hash)]
pub enum StableIdSource {
    /// MSIX：normalized package family name（PFN），跨版本稳定。
    Msix,
    /// MSI：UpgradeCode（可安全查询时），表示产品线。
    MsiUpgradeCode,
    /// MSI：ProductCode（仅有 ProductCode 时），major upgrade 可变化。
    MsiProductCode,
    /// 经审核的版本化 manifest，适合 reviewed portable/已知应用。
    ReviewedManifest,
    /// WinGet package identifier，仅作独立匹配后的 subject correlation。
    WinGet,
    /// Registry 记录（hive + view + canonical key），稳定记录 ID，不保证产品稳定。
    Registry,
    /// 受控复合 ID（normalized publisher + product + verified install root），只得 Moderate/Weak。
    ControlledComposite,
    /// Portable fingerprint（volume/file identity + PE metadata），移动后可能变化。
    PortableFingerprint,
}

impl StableIdSource {
    /// 此来源是否可以产生 Strong 证据强度。
    pub const fn can_be_strong(self) -> bool {
        matches!(
            self,
            Self::Msix | Self::MsiUpgradeCode | Self::MsiProductCode | Self::ReviewedManifest
        )
    }

    /// 此来源的优先级数字（越小越高）。
    pub const fn priority(self) -> u8 {
        match self {
            Self::Msix => 1,
            Self::MsiUpgradeCode => 2,
            Self::MsiProductCode => 3,
            Self::ReviewedManifest => 4,
            Self::WinGet => 5,
            Self::Registry => 6,
            Self::ControlledComposite => 7,
            Self::PortableFingerprint => 8,
        }
    }
}

// ── 应用技术类型 ─────────────────────────────────────────────────────────────

/// Windows 应用的安装/打包技术。一个应用可以有多个技术标记（如 Msi + Win32）。
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Hash)]
pub enum ApplicationTechnology {
    /// 传统 Win32 原生应用。
    Win32,
    /// Windows Installer（MSI）打包应用。
    Msi,
    /// MSIX/APPX 打包应用（Store 或 sideloaded）。
    Msix,
    /// 便携应用，无官方安装程序。
    Portable,
    /// 技术类型无法确定。
    Unknown,
}

// ── 跨升级身份稳定性 ─────────────────────────────────────────────────────────

/// 应用主体 ID 在升级时的稳定性预期。
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Hash)]
pub enum IdentityStability {
    /// ID 预期在版本升级后保持稳定（如 MSIX PFN、MSI UpgradeCode）。
    StableAcrossUpgrade,
    /// ID 绑定到当前安装实例，major upgrade 后可能变化（如 MSI ProductCode）。
    InstallationBound,
    /// ID 绑定到安装位置，移动后失效（如 portable fingerprint）。
    LocationBound,
}

// ── ApplicationSubjectId ─────────────────────────────────────────────────────

/// 应用产品主体的稳定唯一标识符。
///
/// 格式为 `namespace:source:normalized_id`，例如：
/// - `"application:msix:Microsoft.WindowsTerminal_8wekyb3d8bbwe"`
/// - `"application:msi-upgrade:{XXXXXXXX-XXXX-XXXX-XXXX-XXXXXXXXXXXX}"`
/// - `"application:registry:HKLM/SOFTWARE/Microsoft/Windows/CurrentVersion/Uninstall/{...}"`
///
/// ## 不变量
/// - 大小写规范化（全小写），特殊字符替换为 `_`
/// - display name、文件夹名、图标路径不得单独成为此 ID 的全部来源
/// - `namespace` 固定为 `"application"`，区别于 `"workflow"` / `"component"`
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd, Hash)]
pub struct ApplicationSubjectId {
    raw: String,
}

impl ApplicationSubjectId {
    /// 从预规范化的原始 ID 字符串构造，仅由已知来源的 adapter 调用。
    ///
    /// # Panics
    /// debug 构建下，若 `raw` 不以 `"application:"` 开头则 panic。
    pub fn from_raw(raw: impl Into<String>) -> Self {
        let raw = raw.into();
        debug_assert!(
            raw.starts_with("application:"),
            "ApplicationSubjectId 必须以 'application:' 命名空间开头，得到: {raw:?}"
        );
        Self { raw }
    }

    /// 从 MSIX package family name 构造规范 ID。
    ///
    /// PFN 本身已是稳定 ID，只做小写规范化。
    pub fn from_msix_pfn(pfn: &str) -> Self {
        Self::from_raw(format!("application:msix:{}", pfn.to_lowercase()))
    }

    /// 从 MSI UpgradeCode（GUID）构造规范 ID。
    ///
    /// GUID 规范化为全小写、无花括号、以连字符分隔格式。
    pub fn from_msi_upgrade_code(guid: &str) -> Self {
        let normalized = normalize_guid(guid);
        Self::from_raw(format!("application:msi-upgrade:{normalized}"))
    }

    /// 从 MSI ProductCode（GUID）构造规范 ID（仅无 UpgradeCode 时使用）。
    pub fn from_msi_product_code(guid: &str) -> Self {
        let normalized = normalize_guid(guid);
        Self::from_raw(format!("application:msi-product:{normalized}"))
    }

    /// 从经审核的 manifest ID 构造规范 ID。
    pub fn from_reviewed_manifest(manifest_id: &str) -> Self {
        Self::from_raw(format!("application:manifest:{manifest_id}"))
    }

    /// 从 WinGet package identifier 构造 ID（只用于 correlation，不单独作为产品 ID）。
    pub fn from_winget(package_id: &str) -> Self {
        Self::from_raw(format!(
            "application:winget:{}",
            package_id.to_lowercase().replace(' ', "_")
        ))
    }

    /// 受控复合 ID（publisher + product + verified root hash），只得 Moderate/Weak。
    pub fn from_composite(publisher: &str, product: &str, root_hash: u64) -> Self {
        let p = sanitize_id_segment(publisher);
        let n = sanitize_id_segment(product);
        Self::from_raw(format!("application:composite:{p}/{n}/{root_hash:016x}"))
    }

    /// 便携 fingerprint ID（绑定位置）。
    pub fn from_portable_fingerprint(fingerprint: u64) -> Self {
        Self::from_raw(format!("application:portable:{fingerprint:016x}"))
    }

    /// 返回完整的原始 ID 字符串（用于日志和 DTO 序列化）。
    pub fn as_str(&self) -> &str {
        &self.raw
    }

    /// 推断此 ID 来自哪个来源。
    pub fn source(&self) -> Option<StableIdSource> {
        let after_ns = self.raw.strip_prefix("application:")?;
        let kind = after_ns.split(':').next()?;
        match kind {
            "msix" => Some(StableIdSource::Msix),
            "msi-upgrade" => Some(StableIdSource::MsiUpgradeCode),
            "msi-product" => Some(StableIdSource::MsiProductCode),
            "manifest" => Some(StableIdSource::ReviewedManifest),
            "winget" => Some(StableIdSource::WinGet),
            "registry" => Some(StableIdSource::Registry),
            "composite" => Some(StableIdSource::ControlledComposite),
            "portable" => Some(StableIdSource::PortableFingerprint),
            _ => None,
        }
    }
}

impl fmt::Display for ApplicationSubjectId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.raw)
    }
}

// ── ApplicationInstallationId ─────────────────────────────────────────────────

/// 特定安装实例的唯一标识符，格式为 `"install:source:instance_key"`。
///
/// 区别于 `ApplicationSubjectId`：同一产品在 HKLM/HKCU 下各有一个安装实例，
/// 或 32 位和 64 位视图下各有一个记录。
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd, Hash)]
pub struct ApplicationInstallationId {
    raw: String,
}

impl ApplicationInstallationId {
    /// 从预规范化字符串构造，仅由 adapter 调用。
    pub fn from_raw(raw: impl Into<String>) -> Self {
        let raw = raw.into();
        debug_assert!(
            raw.starts_with("install:"),
            "ApplicationInstallationId 必须以 'install:' 开头，得到: {raw:?}"
        );
        Self { raw }
    }

    /// 从 MSIX package full name + current-user scope 构造安装实例 ID。
    pub fn from_msix_full_name(full_name: &str) -> Self {
        Self::from_raw(format!("install:msix:{}", full_name.to_lowercase()))
    }

    /// 从 MSI ProductCode + install context（HKLM/HKCU）构造安装实例 ID。
    pub fn from_msi_product(product_code: &str, context: ApplicationInstallationScope) -> Self {
        let guid = normalize_guid(product_code);
        let scope = match context {
            ApplicationInstallationScope::CurrentUser => "user",
            ApplicationInstallationScope::AllUsers => "machine",
            ApplicationInstallationScope::Unknown => "unknown",
        };
        Self::from_raw(format!("install:msi:{guid}:{scope}"))
    }

    /// 从 registry hive + view + canonical key 构造安装实例 ID。
    pub fn from_registry_key(hive: &str, view: &str, key: &str) -> Self {
        let h = sanitize_id_segment(hive);
        let v = sanitize_id_segment(view);
        let k = sanitize_id_segment(key);
        Self::from_raw(format!("install:registry:{h}/{v}/{k}"))
    }

    /// 从 manifest ID + verified instance root hash 构造安装实例 ID。
    pub fn from_manifest_instance(manifest_id: &str, root_hash: u64) -> Self {
        Self::from_raw(format!("install:manifest:{manifest_id}:{root_hash:016x}"))
    }

    /// 返回完整的原始安装实例 ID 字符串（用于日志和 DTO 序列化）。
    pub fn as_str(&self) -> &str {
        &self.raw
    }
}

impl fmt::Display for ApplicationInstallationId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.raw)
    }
}

// ── 安装实例范围 ─────────────────────────────────────────────────────────────

/// 安装实例的用户范围。
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Hash)]
pub enum ApplicationInstallationScope {
    /// 仅当前用户（HKCU / current-user MSIX）。
    CurrentUser,
    /// 所有用户（HKLM / machine-wide MSI）。
    AllUsers,
    /// 无法确定范围。
    Unknown,
}

// ── 安装实例观察状态 ─────────────────────────────────────────────────────────

/// catalog 对安装实例当前状态的观察结论。
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Hash)]
pub enum InstallationState {
    /// 安装位置存在且内容符合预期。
    Installed,
    /// 注册表记录存在但安装目录不存在或为空。
    MissingLocation,
    /// 记录存在但包含与其他来源冲突的过时信息（如旧版本号）。
    Stale,
    /// 信息不完整（部分 source 失败），无法作出完整判断。
    Incomplete,
}

// ── ApplicationSubject ───────────────────────────────────────────────────────

/// Windows 应用产品主体。代表"产品"身份，跨安装实例稳定。
///
/// ## 不变量
/// - `display_name` 不用于身份匹配，仅供展示
/// - 同 publisher 不同 product 保持独立，不合并
/// - 应用身份永远不等同于目录
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ApplicationSubject {
    /// 产品主体的稳定 ID（命名空间 `application:*`）。
    pub id: ApplicationSubjectId,
    /// 应用的安装/打包技术（可多个，如 `[Win32, Msi]`）。
    pub technologies: BTreeSet<ApplicationTechnology>,
    /// 发布商名称（用于展示，不作身份）。
    pub publisher: Option<String>,
    /// 产品名称（用于展示，不作身份）。
    pub product_name: String,
    /// 此主体 ID 跨升级的稳定性预期。
    pub identity_stability: IdentityStability,
    /// 产生此主体所用的 ID 来源。
    pub id_source: StableIdSource,
}

impl ApplicationSubject {
    /// 此主体是否来自可以产生 Strong 证据的来源。
    pub fn can_produce_strong_evidence(&self) -> bool {
        self.id_source.can_be_strong()
    }
}

// ── ApplicationInstallation ──────────────────────────────────────────────────

/// Windows 应用的一次具体安装实例记录。
///
/// 一个 `ApplicationSubject` 可以对应多个安装实例（如 HKLM + HKCU，或 32 + 64 位视图）。
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ApplicationInstallation {
    /// 安装实例的唯一 ID。
    pub id: ApplicationInstallationId,
    /// 所属产品主体 ID。
    pub application_id: ApplicationSubjectId,
    /// 安装范围（当前用户 / 所有用户 / 未知）。
    pub scope: ApplicationInstallationScope,
    /// 处理器架构（如 `"x64"`, `"x86"`），若未知则为 None。
    pub architecture: Option<String>,
    /// 注册表视图（如 `"64-bit"`, `"32-bit"`），若未知则为 None。
    pub registry_view: Option<String>,
    /// 显示版本字符串，仅供展示。
    pub version: Option<String>,
    /// 已记录的安装根路径列表（脱敏后的路径，不用于操作）。
    ///
    /// 路径只作为"曾经观察到"的证据；不为不存在的路径创建 assignment。
    pub install_locations: Vec<String>,
    /// catalog 对此安装实例的观察状态。
    pub observed_state: InstallationState,
    /// 来源标记列表（如 `"hklm-64"`, `"hkcu-32"`, `"msix-current-user"`）。
    pub provenance: Vec<String>,
}

// ── 内部工具函数 ─────────────────────────────────────────────────────────────

/// 规范化 GUID 字符串为全小写、无花括号、以连字符分隔格式。
///
/// 输入接受 `{XXXXXXXX-XXXX-XXXX-XXXX-XXXXXXXXXXXX}` 或无花括号格式。
/// 非法输入返回原字符串的小写形式，避免 panic。
fn normalize_guid(guid: &str) -> String {
    guid.trim_matches(|c| c == '{' || c == '}').to_lowercase()
}

/// 将字符串规范化为 ID 片段（小写，空格替换为 `_`，仅保留 ASCII 安全字符）。
fn sanitize_id_segment(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

// ── 测试 ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    // ── ID 规范化测试 ────────────────────────────────────────────────────────

    #[test]
    fn msix_pfn_is_lowercased() {
        let id = ApplicationSubjectId::from_msix_pfn("Microsoft.WindowsTerminal_8wekyb3d8bbwe");
        assert_eq!(
            id.as_str(),
            "application:msix:microsoft.windowsterminal_8wekyb3d8bbwe"
        );
    }

    #[test]
    fn msi_upgrade_code_strips_braces_and_lowercases() {
        let id =
            ApplicationSubjectId::from_msi_upgrade_code("{A1B2C3D4-0000-0000-0000-000000000001}");
        assert_eq!(
            id.as_str(),
            "application:msi-upgrade:a1b2c3d4-0000-0000-0000-000000000001"
        );
    }

    #[test]
    fn msi_product_code_without_braces() {
        let id =
            ApplicationSubjectId::from_msi_product_code("a1b2c3d4-0000-0000-0000-000000000002");
        assert_eq!(
            id.as_str(),
            "application:msi-product:a1b2c3d4-0000-0000-0000-000000000002"
        );
    }

    #[test]
    fn installation_id_from_msix_full_name() {
        let id = ApplicationInstallationId::from_msix_full_name(
            "Microsoft.WindowsTerminal_1.19.0_x64__8wekyb3d8bbwe",
        );
        assert!(id.as_str().starts_with("install:msix:"));
    }

    #[test]
    fn installation_id_from_msi_product_scopes() {
        let user_id = ApplicationInstallationId::from_msi_product(
            "{A1B2C3D4-0000-0000-0000-000000000001}",
            ApplicationInstallationScope::CurrentUser,
        );
        let machine_id = ApplicationInstallationId::from_msi_product(
            "{A1B2C3D4-0000-0000-0000-000000000001}",
            ApplicationInstallationScope::AllUsers,
        );
        // 同 ProductCode 不同范围 → 不同安装实例
        assert_ne!(user_id, machine_id);
        assert!(user_id.as_str().ends_with(":user"));
        assert!(machine_id.as_str().ends_with(":machine"));
    }

    // ── 同名不合并 ───────────────────────────────────────────────────────────

    #[test]
    fn same_display_name_different_sources_are_distinct() {
        // "Google Chrome" 可能同时有 HKLM/HKCU 记录，display name 相同不代表是同一实例
        let id_machine =
            ApplicationInstallationId::from_registry_key("HKLM", "64-bit", "Google Chrome");
        let id_user =
            ApplicationInstallationId::from_registry_key("HKCU", "64-bit", "Google Chrome");
        assert_ne!(
            id_machine, id_user,
            "HKLM 与 HKCU 的 Google Chrome 是不同安装实例"
        );
    }

    #[test]
    fn same_publisher_different_products_keep_separate() {
        // 同一 publisher 不同产品不合并
        let chrome = ApplicationSubjectId::from_composite("Google LLC", "Chrome", 0xaabb);
        let drive = ApplicationSubjectId::from_composite("Google LLC", "Drive", 0xaabb);
        assert_ne!(chrome, drive, "同 publisher 不同产品应保持独立 ID");
    }

    // ── source 推断 ──────────────────────────────────────────────────────────

    #[test]
    fn source_is_correctly_inferred() {
        assert_eq!(
            ApplicationSubjectId::from_msix_pfn("foo_bar").source(),
            Some(StableIdSource::Msix)
        );
        assert_eq!(
            ApplicationSubjectId::from_msi_upgrade_code("{1234}").source(),
            Some(StableIdSource::MsiUpgradeCode)
        );
        assert_eq!(
            ApplicationSubjectId::from_winget("Foo.Bar").source(),
            Some(StableIdSource::WinGet)
        );
    }

    // ── 优先级顺序测试 ───────────────────────────────────────────────────────

    #[test]
    fn stable_id_source_priority_order() {
        // Msix 优先级最高（数字最小），PortableFingerprint 最低
        assert!(StableIdSource::Msix.priority() < StableIdSource::MsiUpgradeCode.priority());
        assert!(
            StableIdSource::MsiUpgradeCode.priority() < StableIdSource::MsiProductCode.priority()
        );
        assert!(
            StableIdSource::MsiProductCode.priority() < StableIdSource::ReviewedManifest.priority()
        );
        assert!(StableIdSource::ReviewedManifest.priority() < StableIdSource::WinGet.priority());
        assert!(StableIdSource::WinGet.priority() < StableIdSource::Registry.priority());
        assert!(
            StableIdSource::Registry.priority() < StableIdSource::ControlledComposite.priority()
        );
        assert!(
            StableIdSource::ControlledComposite.priority()
                < StableIdSource::PortableFingerprint.priority()
        );
    }

    #[test]
    fn only_high_priority_sources_can_be_strong() {
        assert!(StableIdSource::Msix.can_be_strong());
        assert!(StableIdSource::MsiUpgradeCode.can_be_strong());
        assert!(StableIdSource::MsiProductCode.can_be_strong());
        assert!(StableIdSource::ReviewedManifest.can_be_strong());
        assert!(!StableIdSource::WinGet.can_be_strong());
        assert!(!StableIdSource::Registry.can_be_strong());
        assert!(!StableIdSource::ControlledComposite.can_be_strong());
        assert!(!StableIdSource::PortableFingerprint.can_be_strong());
    }

    // ── GUID 规范化 ──────────────────────────────────────────────────────────

    #[test]
    fn guid_normalized_consistently_with_or_without_braces() {
        let with_braces =
            ApplicationSubjectId::from_msi_upgrade_code("{AABBCCDD-0000-0000-0000-000000000000}");
        let without_braces =
            ApplicationSubjectId::from_msi_upgrade_code("AABBCCDD-0000-0000-0000-000000000000");
        assert_eq!(with_braces, without_braces, "花括号不影响规范化结果");
    }
}
