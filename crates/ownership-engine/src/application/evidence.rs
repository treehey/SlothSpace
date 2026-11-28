//! 应用归属证据模型。
//!
//! 提供离散的证据强度（Strong/Moderate/Weak）和证据状态（Supporting/Conflicting/…）。
//! 不使用旧的 0–100 数值评分（`OwnershipEvidence.score` 是 M4A 遗留 API，本模块不依赖它）。
//!
//! ## 融合规则（摘自 §4.4）
//!
//! 1. Strong 只来自可验证的结构化身份或 reviewed exact rule
//! 2. 多个 Strong 指向不同主体 → `Conflicting`，不选分数最高者
//! 3. 关键 source 不完整时上限降为 Insufficient
//! 4. 未知 source 失败不等于"没有应用"

use std::collections::BTreeMap;
use std::fmt;

use super::identity::{ApplicationSubjectId, CatalogGeneration};

// ── EvidenceId ───────────────────────────────────────────────────────────────

/// 单条证据的不透明稳定标识符。
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd, Hash)]
pub struct EvidenceId(String);

impl EvidenceId {
    /// 从原始字符串创建证据 ID。
    pub fn new(raw: impl Into<String>) -> Self {
        Self(raw.into())
    }
    /// 返回证据 ID 的字符串表示。
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for EvidenceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

// ── RedactedPathRef ──────────────────────────────────────────────────────────

/// 对一个已扫描节点的仅展示路径引用（脱敏后的 basename / 相对路径片段）。
///
/// 不携带完整路径，不用于任何操作，不传递给前端作为可执行能力。
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd, Hash)]
pub struct RedactedPathRef(String);

impl RedactedPathRef {
    /// 从脱敏路径片段创建路径引用。
    pub fn new(segment: impl Into<String>) -> Self {
        Self(segment.into())
    }
    /// 返回路径片段的字符串表示。
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

// ── 证据强度 ─────────────────────────────────────────────────────────────────

/// 离散的证据强度等级。
///
/// 等级由来源种类和可验证性决定，不由数值分数计算。
/// 强度只能从来源类型推导，不能通过叠加 Weak 证据得到 Strong。
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Hash)]
pub enum EvidenceStrength {
    /// 弱证据：名称相似、单一展示信息、无结构化验证。
    Weak,
    /// 中等证据：多个独立信号一致，但无最高级结构化验证。
    Moderate,
    /// 强证据：可验证的结构化系统身份（MSIX PFN、MSI GUID）或 reviewed exact rule。
    Strong,
}

impl EvidenceStrength {
    /// 在两者中取较低强度（融合时保守）。
    pub fn min(self, other: Self) -> Self {
        if self <= other {
            self
        } else {
            other
        }
    }

    /// 在两者中取较高强度。
    pub fn max(self, other: Self) -> Self {
        if self >= other {
            self
        } else {
            other
        }
    }
}

// ── 证据状态 ─────────────────────────────────────────────────────────────────

/// 此条证据在当前 catalog generation 中的有效状态。
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Hash)]
pub enum ApplicationEvidenceStatus {
    /// 证据与当前 catalog 一致，支持归属结论。
    Supporting,
    /// 证据与另一条强证据冲突，两者指向不同主体。
    Conflicting,
    /// 证据来源不完整（如权限不足、采集超时），结论上限降级。
    Incomplete,
    /// 证据信息已过时（如应用已卸载，但 catalog 尚未刷新）。
    Stale,
    /// 此证据种类在当前配置或权限下不受支持。
    Unsupported,
}

// ── 证据种类 ─────────────────────────────────────────────────────────────────

/// 应用归属证据的来源种类。
///
/// 每种证据都有关联的最大可信强度（参见 `ApplicationEvidenceKind::max_strength()`）。
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Hash)]
pub enum ApplicationEvidenceKind {
    /// 注册表中的应用安装身份记录（HKLM/HKCU uninstall key）。
    RegistryIdentity,
    /// 已验证的安装目录路径（来自注册表 `InstallLocation`）。
    InstallLocation,
    /// 经验证的 executable 路径（来自签名/App Paths/进程）。
    ExecutablePath,
    /// Start Menu shortcut 目标路径与当前应用的关联。
    ShortcutTarget,
    /// App Paths 注册表中的 executable 引用。
    AppPath,
    /// 数字签名：验证的 signer + trust status（仅用于佐证，不单独产生 Strong）。
    DigitalSignature,
    /// MSIX package identity（PFN / package full name）。
    PackageIdentity,
    /// 正在运行的进程 executable 路径（动态证据，只影响 running state）。
    RunningProcess,
    /// 经审核的 reviewed rule（版本化 TOML ruleset 中的精确规则）。
    ReviewedRule,
    /// 工作流标记（pnpm/Cargo 等开发生态，来自 M4A collector）。
    WorkflowMarker,
    /// 父子路径关系（安装目录下的子路径）。
    ParentChildPath,
    /// 共享组件关联（多应用/工作流共同使用的运行时或组件）。
    SharedComponent,
}

impl ApplicationEvidenceKind {
    /// 此证据种类能产生的最大强度。
    ///
    /// 即使来源产生此种类，若验证失败则实际强度更低。
    pub const fn max_strength(self) -> EvidenceStrength {
        match self {
            // Strong 来源：结构化系统身份 + reviewed exact rule
            Self::RegistryIdentity   // 仅 MSI GUID 场景
            | Self::PackageIdentity  // MSIX PFN / full name
            | Self::ReviewedRule     // exact reviewed rule
            => EvidenceStrength::Strong,

            // Moderate 来源：有结构但非唯一可验证
            Self::InstallLocation
            | Self::ExecutablePath
            | Self::ShortcutTarget
            | Self::AppPath
            | Self::WorkflowMarker
            | Self::ParentChildPath
            | Self::SharedComponent
            => EvidenceStrength::Moderate,

            // Weak 来源：辅助信号，不能单独归因
            Self::DigitalSignature  // 仅佐证，publisher ≠ 产品 ID
            | Self::RunningProcess  // 只是运行状态，不提升身份强度
            => EvidenceStrength::Weak,
        }
    }
}

// ── ExplanationCode ──────────────────────────────────────────────────────────

/// 可解释的归因原因代码（不含私人路径或注册表原文）。
///
/// 用于前端展示和审计日志；bounded_args 只含预先核准的片段（如版本号、范围标记）。
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd, Hash)]
pub struct ExplanationCode {
    /// 稳定的原因代码，如 `"msix-identity-match"`, `"msi-upgrade-code"`, `"reviewed-rule"`。
    pub code: &'static str,
    /// 允许的有界参数（不含原始路径、命令或注册表值）。
    pub bounded_args: Vec<String>,
}

impl ExplanationCode {
    /// 从稳定原因代码创建 ExplanationCode。
    pub fn new(code: &'static str) -> Self {
        Self {
            code,
            bounded_args: Vec::new(),
        }
    }
    /// 追加一个有界参数（不含原始路径、命令或注册表值）。
    pub fn with_arg(mut self, arg: impl Into<String>) -> Self {
        self.bounded_args.push(arg.into());
        self
    }
}

// ── ApplicationEvidence ──────────────────────────────────────────────────────

/// 单条应用归属证据，连接一个文件系统节点与一个应用主体。
///
/// ## 不变量
/// - 不含原始路径、注册表值或命令行
/// - 强度 ≤ `kind.max_strength()`
/// - `node_id` 或 `redacted_path_ref` 至少有一个存在
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ApplicationEvidence {
    /// 证据的唯一 ID。
    pub id: EvidenceId,
    /// 证据种类。
    pub kind: ApplicationEvidenceKind,
    /// 采集来源标签（如 `"hklm-64"`, `"hkcu-32"`, `"msix-current-user"`）。
    pub source_kind: String,
    /// 来源记录 ID（脱敏后的 catalog record 引用）。
    pub source_record_id: String,
    /// 产生此证据的 catalog 世代。
    pub catalog_generation: CatalogGeneration,
    /// 关联的应用主体 ID。
    pub subject_id: ApplicationSubjectId,
    /// 关联的扫描节点 ID（若已映射到扫描树）。
    pub node_id: Option<u64>,
    /// 仅用于展示的路径摘要（不用于操作）。
    pub redacted_path_ref: Option<RedactedPathRef>,
    /// 此证据的实际强度（≤ `kind.max_strength()`）。
    pub strength: EvidenceStrength,
    /// 此证据在当前 catalog 中的有效状态。
    pub status: ApplicationEvidenceStatus,
    /// 可解释原因代码（不含私人数据）。
    pub explanation: ExplanationCode,
    /// 来源 provenance token（脱敏后）。
    pub provenance: String,
    /// schema 版本（用于前向兼容）。
    pub schema_version: u32,
    /// 若来自 reviewed rule，记录 ruleset 版本。
    pub ruleset_version: Option<String>,
}

impl ApplicationEvidence {
    /// 验证证据的不变量是否满足（用于调试和测试）。
    ///
    /// 返回描述违规的字符串；若满足则返回 `None`。
    pub fn validate(&self) -> Option<String> {
        // 强度不得超过种类的最大值
        if self.strength > self.kind.max_strength() {
            return Some(format!(
                "证据 {:?} 的强度 {:?} 超过种类 {:?} 的最大强度 {:?}",
                self.id,
                self.strength,
                self.kind,
                self.kind.max_strength()
            ));
        }
        // node_id 或 redacted_path_ref 至少一个存在
        if self.node_id.is_none() && self.redacted_path_ref.is_none() {
            return Some(format!(
                "证据 {:?} 缺少 node_id 和 redacted_path_ref",
                self.id
            ));
        }
        None
    }
}

// ── 融合辅助：冲突检测 ───────────────────────────────────────────────────────

/// 对一组证据按主体分组，检测是否存在 Strong 级别的主体冲突。
///
/// 若多个不同主体各有 Strong 证据，则返回 `Conflicting` 状态的所有相关 subject ID。
/// 冲突时不选"最高分"主体，全部标记为冲突。
///
/// ## 返回值
/// - `Ok(subject_id)` — 无冲突，单一最强主体
/// - `Err(conflicting_ids)` — 检测到 Strong 级别冲突
pub fn detect_strong_conflict(
    evidences: &[ApplicationEvidence],
) -> Result<Option<ApplicationSubjectId>, Vec<ApplicationSubjectId>> {
    // 按主体收集 Strong + Supporting 证据
    let mut strong_subjects: BTreeMap<&ApplicationSubjectId, usize> = BTreeMap::new();
    for ev in evidences {
        if ev.strength == EvidenceStrength::Strong
            && ev.status == ApplicationEvidenceStatus::Supporting
        {
            *strong_subjects.entry(&ev.subject_id).or_insert(0) += 1;
        }
    }

    match strong_subjects.len() {
        0 => Ok(None), // 没有 Strong 证据
        1 => Ok(Some(strong_subjects.into_keys().next().unwrap().clone())),
        _ => {
            // 多个主体各有 Strong 证据 → 全部冲突，不选最高分
            Err(strong_subjects.into_keys().cloned().collect())
        }
    }
}

// ── 测试 ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::identity::{ApplicationSubjectId, CatalogGeneration};

    fn make_evidence(
        subject_id: ApplicationSubjectId,
        kind: ApplicationEvidenceKind,
        strength: EvidenceStrength,
        status: ApplicationEvidenceStatus,
    ) -> ApplicationEvidence {
        ApplicationEvidence {
            id: EvidenceId::new(format!("ev-{}", subject_id.as_str())),
            kind,
            source_kind: "test".to_string(),
            source_record_id: "rec-0".to_string(),
            catalog_generation: CatalogGeneration(1),
            subject_id,
            node_id: Some(42),
            redacted_path_ref: None,
            strength,
            status,
            explanation: ExplanationCode::new("test-code"),
            provenance: "test".to_string(),
            schema_version: 1,
            ruleset_version: None,
        }
    }

    // ── 强度上限约束 ─────────────────────────────────────────────────────────

    #[test]
    fn digital_signature_max_strength_is_weak() {
        assert_eq!(
            ApplicationEvidenceKind::DigitalSignature.max_strength(),
            EvidenceStrength::Weak
        );
    }

    #[test]
    fn package_identity_max_strength_is_strong() {
        assert_eq!(
            ApplicationEvidenceKind::PackageIdentity.max_strength(),
            EvidenceStrength::Strong
        );
    }

    #[test]
    fn reviewed_rule_max_strength_is_strong() {
        assert_eq!(
            ApplicationEvidenceKind::ReviewedRule.max_strength(),
            EvidenceStrength::Strong
        );
    }

    // ── validate() 检测违规 ──────────────────────────────────────────────────

    #[test]
    fn evidence_with_strength_exceeding_max_fails_validation() {
        let subject = ApplicationSubjectId::from_winget("Foo.Bar");
        let mut ev = make_evidence(
            subject,
            ApplicationEvidenceKind::DigitalSignature, // max = Weak
            EvidenceStrength::Strong,                  // 超过上限
            ApplicationEvidenceStatus::Supporting,
        );
        ev.strength = EvidenceStrength::Strong;
        assert!(ev.validate().is_some(), "超过强度上限应报错");
    }

    #[test]
    fn evidence_missing_node_and_path_fails_validation() {
        let subject = ApplicationSubjectId::from_msix_pfn("foo_bar");
        let mut ev = make_evidence(
            subject,
            ApplicationEvidenceKind::PackageIdentity,
            EvidenceStrength::Strong,
            ApplicationEvidenceStatus::Supporting,
        );
        ev.node_id = None;
        ev.redacted_path_ref = None;
        assert!(ev.validate().is_some(), "缺少 node_id 和 path_ref 应报错");
    }

    #[test]
    fn valid_evidence_passes_validation() {
        let subject = ApplicationSubjectId::from_msix_pfn("foo_bar");
        let ev = make_evidence(
            subject,
            ApplicationEvidenceKind::PackageIdentity,
            EvidenceStrength::Strong,
            ApplicationEvidenceStatus::Supporting,
        );
        assert!(ev.validate().is_none(), "合法证据不应报错");
    }

    // ── 冲突检测 ─────────────────────────────────────────────────────────────

    #[test]
    fn single_strong_subject_is_ok() {
        let app = ApplicationSubjectId::from_msix_pfn("app_one");
        let evidences = vec![make_evidence(
            app.clone(),
            ApplicationEvidenceKind::PackageIdentity,
            EvidenceStrength::Strong,
            ApplicationEvidenceStatus::Supporting,
        )];
        assert_eq!(detect_strong_conflict(&evidences), Ok(Some(app)));
    }

    #[test]
    fn multiple_strong_subjects_produce_conflict() {
        let app_a = ApplicationSubjectId::from_msix_pfn("app_aaa");
        let app_b = ApplicationSubjectId::from_msix_pfn("app_bbb");
        let evidences = vec![
            make_evidence(
                app_a.clone(),
                ApplicationEvidenceKind::PackageIdentity,
                EvidenceStrength::Strong,
                ApplicationEvidenceStatus::Supporting,
            ),
            make_evidence(
                app_b.clone(),
                ApplicationEvidenceKind::ReviewedRule,
                EvidenceStrength::Strong,
                ApplicationEvidenceStatus::Supporting,
            ),
        ];
        let result = detect_strong_conflict(&evidences);
        let Err(conflicts) = result else {
            panic!("多个 Strong 主体应产生冲突，得到 Ok");
        };
        assert!(conflicts.contains(&app_a));
        assert!(conflicts.contains(&app_b));
    }

    #[test]
    fn conflicting_status_evidence_not_counted_as_strong() {
        // status = Conflicting 的证据不参与 strong 主体计数
        let app_a = ApplicationSubjectId::from_msix_pfn("app_aaa");
        let app_b = ApplicationSubjectId::from_msix_pfn("app_bbb");
        let evidences = vec![
            make_evidence(
                app_a.clone(),
                ApplicationEvidenceKind::PackageIdentity,
                EvidenceStrength::Strong,
                ApplicationEvidenceStatus::Supporting,
            ),
            make_evidence(
                app_b.clone(),
                ApplicationEvidenceKind::PackageIdentity,
                EvidenceStrength::Strong,
                ApplicationEvidenceStatus::Conflicting, // ← 不计入
            ),
        ];
        assert_eq!(detect_strong_conflict(&evidences), Ok(Some(app_a)));
    }

    #[test]
    fn no_strong_evidence_returns_none() {
        let app = ApplicationSubjectId::from_winget("Some.App");
        let evidences = vec![make_evidence(
            app,
            ApplicationEvidenceKind::ShortcutTarget, // max = Moderate
            EvidenceStrength::Moderate,
            ApplicationEvidenceStatus::Supporting,
        )];
        assert_eq!(detect_strong_conflict(&evidences), Ok(None));
    }

    // ── 强度 min/max ─────────────────────────────────────────────────────────

    #[test]
    fn strength_min_is_conservative() {
        assert_eq!(
            EvidenceStrength::Strong.min(EvidenceStrength::Weak),
            EvidenceStrength::Weak
        );
        assert_eq!(
            EvidenceStrength::Moderate.min(EvidenceStrength::Moderate),
            EvidenceStrength::Moderate
        );
    }

    #[test]
    fn strength_max_picks_higher() {
        assert_eq!(
            EvidenceStrength::Weak.max(EvidenceStrength::Strong),
            EvidenceStrength::Strong
        );
    }
}
