//! 应用归属内容分类与只读归因结论。
//!
//! ## 设计原则
//!
//! - 所有归因结论均为 `InformOnly`，不产生清理权限
//! - 内容类型与归属结论是正交维度（§4.5）
//! - `Cache` 不等于"可安全删除"；`Unknown` 不等于"垃圾"
//! - user data / shared / system / Unknown 均是 M4C 的保护输入，不是候选生成器

use super::evidence::{
    detect_strong_conflict, ApplicationEvidence, ApplicationEvidenceStatus, EvidenceStrength,
};
use super::identity::ApplicationSubjectId;

// ── 内容分类 ─────────────────────────────────────────────────────────────────

/// 文件系统节点的内容语义类型（§4.5 定义的 14 类 + Unknown）。
///
/// 内容类型与归属结论正交：同一路径可以"归属于应用 A"且"内容类型为 Cache"。
/// 内容类型本身不授权任何清理操作。
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Hash)]
pub enum ContentClass {
    /// 应用运行所必需的程序文件。
    Program,
    /// 可能重建/重下载的缓存文件（不保证安全删除）。
    Cache,
    /// 用户偏好或配置（重置偏好或配置）。
    Configuration,
    /// 用户数据（可能含账户内容、创作结果；默认保留）。
    UserData,
    /// 用户创作或源代码（项目数据；默认保留）。
    ProjectData,
    /// 工作流或包管理器的依赖（可能需要重新获取）。
    Dependency,
    /// 构建生成的输出（可重建，但成本未知）。
    GeneratedOutput,
    /// 临时文件（可能仍被使用）。
    Temporary,
    /// 多应用共享的组件（不得排他归因）。
    SharedComponent,
    /// 应用或工作流的运行时依赖。
    Runtime,
    /// Windows/MSI/MSIX 的安装包缓存（可能影响修复、升级、卸载；不与普通 Cache 合并）。
    InstallerPackageCache,
    /// 疑似残留（stale instance + 多个独立证据；仍可能有用）。
    SuspectedResidual,
    /// Windows 或共享系统能力（受保护，不得自动操作）。
    SystemComponent,
    /// 普通文件（无应用语义，M4B 不改变 M3 行为）。
    OrdinaryFile,
    /// 内容无法可靠解释（缺失/冲突/不支持；不得视为垃圾）。
    Unknown,
}

impl ContentClass {
    /// 此内容类型是否在 M4B/M4C 中默认需要显式用户确认才能处理。
    ///
    /// `true` 表示此类内容是 M4C 的保护输入，不能自动推入清理候选。
    pub const fn requires_explicit_confirmation(self) -> bool {
        matches!(
            self,
            Self::UserData
                | Self::ProjectData
                | Self::SharedComponent
                | Self::Runtime
                | Self::SystemComponent
                | Self::Unknown
        )
    }

    /// 此内容类型是否可能影响系统稳定性或数据安全（用于 UI 提示）。
    pub const fn is_safety_sensitive(self) -> bool {
        matches!(
            self,
            Self::UserData
                | Self::ProjectData
                | Self::SharedComponent
                | Self::Runtime
                | Self::InstallerPackageCache
                | Self::SystemComponent
        )
    }
}

// ── InformOnly 结论 ──────────────────────────────────────────────────────────

/// 归因结论中"仅供参考"的限制原因。
///
/// 用于向用户/审计说明为何结论不能直接转换为操作。
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Hash)]
pub enum InformOnlyReason {
    /// M4B 阶段性约束：应用归属结论不可转换为 Cleanup Basket 候选。
    M4BPhaseConstraint,
    /// 内容类型属于用户数据，默认保留，需独立确认。
    UserDataDefaultKeep,
    /// 共享组件，多主体依赖，不能排他操作。
    SharedByMultipleSubjects,
    /// 系统组件或受保护路径，任何操作均需额外验证。
    SystemOrProtectedPath,
    /// 证据不足，结论可信度不满足操作门槛。
    InsufficientEvidence,
    /// 归因冲突，多个强主体竞争，需要人工解析。
    ConflictingAttribution,
    /// Unknown 内容，无法可靠解释，不得视为垃圾。
    UnknownContent,
}

// ── ApplicationAssessment ────────────────────────────────────────────────────

/// 对一个文件系统节点或路径的应用归属评估结论。
///
/// ## 不变量
/// - `action_permitted` 始终为 `false`（M4B 零操作权限）
/// - `allows_automatic_suggestion` 始终为 `false`
/// - `reclaimable_bytes` 始终为 `None`
/// - 不存在到 `CleanupCandidate` 的转换类型
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ApplicationAssessment {
    /// 归属的应用主体 ID（None 表示 Unknown 或 Conflicting）。
    pub subject_id: Option<ApplicationSubjectId>,
    /// 内容类型。
    pub content_class: ContentClass,
    /// 此评估是否"仅供参考"（始终为 true）。
    pub inform_only: bool,
    /// 归因原因代码（用于 UI 解释）。
    pub inform_only_reasons: Vec<InformOnlyReason>,
    /// 归因的证据强度上限（None 表示无足够证据）。
    pub max_evidence_strength: Option<EvidenceStrength>,
    /// 是否存在主体冲突（多个 Strong 主体竞争）。
    pub has_conflict: bool,
    /// 是否因来源不完整而被降级。
    pub is_incomplete: bool,
    /// 此路径是否被多个主体共享。
    pub is_shared: bool,
}

impl ApplicationAssessment {
    /// Explain an identity-verified installation location without inferring content or action.
    ///
    /// Registry-derived locations alone never become Strong evidence. Multiple installation
    /// records for the same observed root remain unresolved rather than choosing one owner.
    pub fn verified_install_location(
        subject_id: ApplicationSubjectId,
        source_complete: bool,
        competing_records: bool,
    ) -> Self {
        let mut assessment = Self::unknown(if competing_records {
            InformOnlyReason::ConflictingAttribution
        } else {
            InformOnlyReason::UnknownContent
        });
        assessment.subject_id = (!competing_records).then_some(subject_id);
        assessment.is_incomplete = !source_complete;
        assessment.has_conflict = competing_records;
        assessment.max_evidence_strength = Some(if source_complete && !competing_records {
            EvidenceStrength::Moderate
        } else {
            EvidenceStrength::Weak
        });
        assessment
    }

    /// 创建一个 Unknown 归属的评估（无足够证据）。
    pub fn unknown(reason: InformOnlyReason) -> Self {
        Self {
            subject_id: None,
            content_class: ContentClass::Unknown,
            inform_only: true,
            inform_only_reasons: vec![InformOnlyReason::M4BPhaseConstraint, reason],
            max_evidence_strength: None,
            has_conflict: false,
            is_incomplete: false,
            is_shared: false,
        }
    }

    /// 创建一个冲突归属的评估（多个 Strong 主体竞争）。
    pub fn conflicting() -> Self {
        Self {
            subject_id: None,
            content_class: ContentClass::Unknown,
            inform_only: true,
            inform_only_reasons: vec![
                InformOnlyReason::M4BPhaseConstraint,
                InformOnlyReason::ConflictingAttribution,
            ],
            max_evidence_strength: Some(EvidenceStrength::Strong),
            has_conflict: true,
            is_incomplete: false,
            is_shared: false,
        }
    }

    /// 从证据列表创建归属评估（主要融合入口）。
    ///
    /// ## 融合规则（§4.4）
    /// 1. 多个 Strong 指向不同主体 → Conflicting
    /// 2. 无 Strong 时取最高的 Moderate/Weak 主体
    /// 3. 关键来源 Incomplete → 标记 `is_incomplete`
    pub fn from_evidences(evidences: &[ApplicationEvidence], content_class: ContentClass) -> Self {
        // M4B：始终 InformOnly
        let mut reasons = vec![InformOnlyReason::M4BPhaseConstraint];

        // 根据内容类型添加保护原因
        if content_class.requires_explicit_confirmation() {
            reasons.push(match content_class {
                ContentClass::UserData | ContentClass::ProjectData => {
                    InformOnlyReason::UserDataDefaultKeep
                }
                ContentClass::SharedComponent | ContentClass::Runtime => {
                    InformOnlyReason::SharedByMultipleSubjects
                }
                ContentClass::SystemComponent => InformOnlyReason::SystemOrProtectedPath,
                ContentClass::Unknown => InformOnlyReason::UnknownContent,
                _ => InformOnlyReason::M4BPhaseConstraint,
            });
        }

        // 检查 source 完整性
        let is_incomplete = evidences
            .iter()
            .any(|e| e.status == ApplicationEvidenceStatus::Incomplete);

        // 检查共享
        let is_shared = matches!(
            content_class,
            ContentClass::SharedComponent | ContentClass::Runtime
        );

        // 检查是否有足够证据
        if evidences.is_empty() {
            return Self {
                subject_id: None,
                content_class,
                inform_only: true,
                inform_only_reasons: {
                    reasons.push(InformOnlyReason::InsufficientEvidence);
                    reasons
                },
                max_evidence_strength: None,
                has_conflict: false,
                is_incomplete,
                is_shared,
            };
        }

        // 冲突检测
        match detect_strong_conflict(evidences) {
            Err(_conflicts) => {
                // 多个 Strong → Conflicting，不选最高分
                Self {
                    subject_id: None,
                    content_class,
                    inform_only: true,
                    inform_only_reasons: {
                        reasons.push(InformOnlyReason::ConflictingAttribution);
                        reasons
                    },
                    max_evidence_strength: Some(EvidenceStrength::Strong),
                    has_conflict: true,
                    is_incomplete,
                    is_shared,
                }
            }
            Ok(strong_subject) => {
                // 取最高强度 Supporting 证据的主体
                let max_strength = evidences
                    .iter()
                    .filter(|e| e.status == ApplicationEvidenceStatus::Supporting)
                    .map(|e| e.strength)
                    .max();

                let dominant_subject = strong_subject.or_else(|| {
                    // 无 Strong，取最高 Moderate/Weak 主体中的第一个（按主体 ID 排序）
                    evidences
                        .iter()
                        .filter(|e| e.status == ApplicationEvidenceStatus::Supporting)
                        .max_by_key(|e| e.strength)
                        .map(|e| e.subject_id.clone())
                });

                if dominant_subject.is_none() {
                    reasons.push(InformOnlyReason::InsufficientEvidence);
                }

                Self {
                    subject_id: dominant_subject,
                    content_class,
                    inform_only: true,
                    inform_only_reasons: reasons,
                    max_evidence_strength: max_strength,
                    has_conflict: false,
                    is_incomplete,
                    is_shared,
                }
            }
        }
    }

    /// 此评估是否允许任何自动操作（始终 false）。
    ///
    /// M4B 零操作权限约束。
    pub const fn action_permitted(&self) -> bool {
        false
    }

    /// 此评估是否允许自动建议加入 Cleanup Basket（始终 false）。
    ///
    /// M4B 零操作权限约束；M4C 需要独立安全工作包引入。
    pub const fn allows_automatic_suggestion(&self) -> bool {
        false
    }

    /// 可释放字节数（始终 None）。
    ///
    /// M4B 不计算 reclaimable bytes；M4C 也需要独立预演和确认。
    pub const fn reclaimable_bytes(&self) -> Option<u64> {
        None
    }
}

// ── 测试 ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::evidence::{
        ApplicationEvidence, ApplicationEvidenceKind, ApplicationEvidenceStatus, EvidenceId,
        ExplanationCode,
    };
    use crate::application::identity::{ApplicationSubjectId, CatalogGeneration};

    fn make_ev(
        subject_id: ApplicationSubjectId,
        strength: EvidenceStrength,
        status: ApplicationEvidenceStatus,
    ) -> ApplicationEvidence {
        ApplicationEvidence {
            id: EvidenceId::new("ev-test"),
            kind: ApplicationEvidenceKind::PackageIdentity,
            source_kind: "msix".to_string(),
            source_record_id: "rec-0".to_string(),
            catalog_generation: CatalogGeneration(1),
            subject_id,
            node_id: Some(1),
            redacted_path_ref: None,
            strength,
            status,
            explanation: ExplanationCode::new("test"),
            provenance: "test".to_string(),
            schema_version: 1,
            ruleset_version: None,
        }
    }

    // ── InformOnly 不变量 ────────────────────────────────────────────────────

    #[test]
    fn verified_installation_locations_remain_unknown_content_and_never_strong_or_actionable() {
        for (complete, competing) in [(true, false), (false, false), (true, true)] {
            let result = ApplicationAssessment::verified_install_location(
                ApplicationSubjectId::from_raw("application:observed:1"),
                complete,
                competing,
            );
            assert_eq!(result.content_class, ContentClass::Unknown);
            assert_ne!(result.max_evidence_strength, Some(EvidenceStrength::Strong));
            assert!(!result.action_permitted());
            assert!(!result.allows_automatic_suggestion());
            assert_eq!(result.subject_id.is_none(), competing);
            assert_eq!(result.has_conflict, competing);
        }
    }

    #[test]
    fn assessment_is_always_inform_only() {
        let ev = make_ev(
            ApplicationSubjectId::from_msix_pfn("foo"),
            EvidenceStrength::Strong,
            ApplicationEvidenceStatus::Supporting,
        );
        let a = ApplicationAssessment::from_evidences(&[ev], ContentClass::Program);
        assert!(a.inform_only);
        assert!(!a.action_permitted());
        assert!(!a.allows_automatic_suggestion());
        assert_eq!(a.reclaimable_bytes(), None);
    }

    // ── 单主体 Strong → 正常归因 ─────────────────────────────────────────────

    #[test]
    fn single_strong_subject_attributed() {
        let app = ApplicationSubjectId::from_msix_pfn("my_app");
        let ev = make_ev(
            app.clone(),
            EvidenceStrength::Strong,
            ApplicationEvidenceStatus::Supporting,
        );
        let a = ApplicationAssessment::from_evidences(&[ev], ContentClass::Cache);
        assert_eq!(a.subject_id, Some(app));
        assert!(!a.has_conflict);
        assert_eq!(a.content_class, ContentClass::Cache);
    }

    // ── 多个 Strong 不同主体 → Conflicting ───────────────────────────────────

    #[test]
    fn two_strong_subjects_produce_conflicting_assessment() {
        let app_a = ApplicationSubjectId::from_msix_pfn("app_aaa");
        let app_b = ApplicationSubjectId::from_msix_pfn("app_bbb");
        let evidences = vec![
            make_ev(
                app_a,
                EvidenceStrength::Strong,
                ApplicationEvidenceStatus::Supporting,
            ),
            make_ev(
                app_b,
                EvidenceStrength::Strong,
                ApplicationEvidenceStatus::Supporting,
            ),
        ];
        let a = ApplicationAssessment::from_evidences(&evidences, ContentClass::Program);
        assert!(a.has_conflict);
        assert!(a.subject_id.is_none(), "冲突时 subject_id 应为 None");
        assert!(!a.action_permitted(), "冲突时也不允许操作");
    }

    // ── 无证据 → Unknown + InsufficientEvidence ───────────────────────────────

    #[test]
    fn empty_evidences_produce_unknown_insufficient() {
        let a = ApplicationAssessment::from_evidences(&[], ContentClass::Unknown);
        assert!(a.subject_id.is_none());
        assert!(a
            .inform_only_reasons
            .contains(&InformOnlyReason::InsufficientEvidence));
    }

    // ── user data 默认保留 ────────────────────────────────────────────────────

    #[test]
    fn user_data_class_adds_default_keep_reason() {
        let app = ApplicationSubjectId::from_msix_pfn("foo");
        let ev = make_ev(
            app,
            EvidenceStrength::Strong,
            ApplicationEvidenceStatus::Supporting,
        );
        let a = ApplicationAssessment::from_evidences(&[ev], ContentClass::UserData);
        assert!(
            a.inform_only_reasons
                .contains(&InformOnlyReason::UserDataDefaultKeep),
            "UserData 内容类型应包含 UserDataDefaultKeep 原因"
        );
    }

    // ── ContentClass 安全属性 ─────────────────────────────────────────────────

    #[test]
    fn cache_does_not_require_explicit_confirmation() {
        // Cache 是 InformOnly，但不在"默认保留"列表里，可以用于展示建议
        // （实际操作仍需 M4C）
        assert!(!ContentClass::Cache.requires_explicit_confirmation());
    }

    #[test]
    fn user_data_and_system_require_explicit_confirmation() {
        assert!(ContentClass::UserData.requires_explicit_confirmation());
        assert!(ContentClass::SystemComponent.requires_explicit_confirmation());
        assert!(ContentClass::SharedComponent.requires_explicit_confirmation());
        assert!(ContentClass::Unknown.requires_explicit_confirmation());
    }

    #[test]
    fn installer_package_cache_is_safety_sensitive_but_not_requires_confirmation() {
        // InstallerPackageCache 需要安全提示，但不在默认保留列表（属于展示建议范围）
        assert!(ContentClass::InstallerPackageCache.is_safety_sensitive());
        assert!(!ContentClass::InstallerPackageCache.requires_explicit_confirmation());
    }

    // ── Incomplete 标记 ──────────────────────────────────────────────────────

    #[test]
    fn incomplete_source_marks_assessment_incomplete() {
        let app = ApplicationSubjectId::from_msix_pfn("foo");
        let ev = make_ev(
            app,
            EvidenceStrength::Strong,
            ApplicationEvidenceStatus::Incomplete,
        );
        let a = ApplicationAssessment::from_evidences(&[ev], ContentClass::Program);
        assert!(
            a.is_incomplete,
            "含 Incomplete 证据的评估应被标记 incomplete"
        );
    }

    // ── Unknown 工厂函数 ──────────────────────────────────────────────────────

    #[test]
    fn unknown_factory_is_inform_only_and_no_action() {
        let a = ApplicationAssessment::unknown(InformOnlyReason::InsufficientEvidence);
        assert!(a.inform_only);
        assert!(!a.action_permitted());
        assert!(a.subject_id.is_none());
        assert_eq!(a.content_class, ContentClass::Unknown);
    }

    // ── Conflicting 工厂函数 ──────────────────────────────────────────────────

    #[test]
    fn conflicting_factory_has_correct_state() {
        let a = ApplicationAssessment::conflicting();
        assert!(a.has_conflict);
        assert!(a.subject_id.is_none());
        assert!(!a.action_permitted());
    }
}
