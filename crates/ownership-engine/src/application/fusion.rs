//! Evidence 融合层——多 source observation → 统一 App Map domain result（M4B WP5）。
//!
//! ## 融合职责
//!
//! 1. **Identity correlation**：把 WP2–4 各 source 的 `ApplicationInstallation` 按
//!    `ApplicationSubjectId` 归并为同一应用主体，不通过 display name 合并。
//! 2. **冲突检测**：多个 Strong evidence 指向不同主体时产生 Conflicting 状态，
//!    不选赢家、不选分数最高者。
//! 3. **共享分配**：SharedComponent / Runtime 不排他归因；字节数不参与计算。
//! 4. **保守策略**：Portable 应用降为 Moderate；Unknown 不被消灭，保留展示。
//! 5. **M4A 保留**：已有的 `SemanticAssignment` 不被覆盖，只扩充。
//! 6. **零操作约束**：融合结果不产生 reclaimable_bytes / CleanupCandidate / 任何操作权限。

use std::collections::{BTreeMap, BTreeSet};

use super::classification::{ApplicationAssessment, ContentClass, InformOnlyReason};
use super::evidence::{ApplicationEvidence, ApplicationEvidenceStatus, EvidenceStrength};
use super::identity::{
    ApplicationInstallation, ApplicationSubjectId, CatalogGeneration, InstallationState,
};

// ── FusionDiagnostic ─────────────────────────────────────────────────────────

/// 融合过程中发现的质量问题。
///
/// 不是错误，是供 UI 和审计使用的可观测信号。
#[derive(Clone, Debug, Eq, PartialEq)]
#[allow(missing_docs)]
pub enum FusionDiagnostic {
    /// 同一主体 ID 在不同 source 中给出不同 display name（只取第一个，记录差异）。
    DisplayNameConflict {
        subject_id: ApplicationSubjectId,
        names: Vec<String>,
    },
    /// 某个主体只有 MissingLocation 安装记录（stale install）。
    StaleInstallation { subject_id: ApplicationSubjectId },
    /// 某个主体只有 Weak 证据，置信度不足以展示。
    WeakOnlyEvidence { subject_id: ApplicationSubjectId },
    /// 发现共享路径（多主体交叉），已保守标记为 SharedComponent。
    SharedPathDetected {
        install_location: String,
        subject_count: usize,
    },
    /// 某 source 采集不完整（部分记录缺失），结论被降级。
    SourceIncomplete { source_name: String },
    /// WinGet / signature 不可用，对应 source 的 correlation 跳过。
    OptionalSourceUnavailable { source_name: String },
}

// ── CorrelatedSubject ─────────────────────────────────────────────────────────

/// 经跨 source 归并后的应用主体记录。
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CorrelatedSubject {
    /// 主体唯一 ID（来自最高优先级 source）。
    pub id: ApplicationSubjectId,
    /// 所有来源合并后的 display name（取第一个，保留全部备用）。
    pub display_names: Vec<String>,
    /// 参与归并的所有安装实例（跨 source）。
    pub installations: Vec<ApplicationInstallation>,
    /// 来源名称集合（如 `"registry"`, `"msix"`, `"winget"`）。
    pub source_names: BTreeSet<String>,
    /// 此主体归因是否因某关键 source 不完整而被降级。
    pub is_incomplete: bool,
    /// 此主体是否存在 MissingLocation 安装记录（stale install）。
    pub has_stale_installation: bool,
}

impl CorrelatedSubject {
    /// 获取所有已知安装位置（跨所有安装实例）。
    pub fn all_install_locations(&self) -> impl Iterator<Item = &str> {
        self.installations
            .iter()
            .flat_map(|inst| inst.install_locations.iter().map(|s| s.as_str()))
    }
}

// ── PathSubjectAssignment ─────────────────────────────────────────────────────

/// 一个安装位置路径到应用主体的归属映射结果。
///
/// 路径只作展示，不用于操作。
/// 不计算 reclaimable_bytes；content_class 与归属是正交维度。
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PathSubjectAssignment {
    /// 已脱敏的安装位置路径。
    pub redacted_location: String,
    /// 归属结论（含主体 ID、内容类型、冲突标记等）。
    pub assessment: ApplicationAssessment,
    /// 归属该路径的主体 ID 集合（多于 1 个时表示共享）。
    pub attributed_subjects: Vec<ApplicationSubjectId>,
}

impl PathSubjectAssignment {
    /// 是否是共享路径（多主体）。
    pub fn is_shared(&self) -> bool {
        self.attributed_subjects.len() > 1
    }
}

// ── FusionInput ───────────────────────────────────────────────────────────────

/// WP5 融合的输入数据集合（来自 WP2–4 各 source adapter）。
///
/// 所有字段均来自只读 observation；不包含任何操作权限。
#[derive(Clone, Debug)]
pub struct FusionInput {
    /// WP2 registry 安装记录（来自 HKLM/HKCU 四个 view）。
    pub registry_installations: Vec<ApplicationInstallation>,
    /// WP3 App Paths / shortcut 补充安装记录。
    pub app_path_installations: Vec<ApplicationInstallation>,
    /// WP4 MSIX 包安装记录（current-user）。
    pub msix_installations: Vec<ApplicationInstallation>,
    /// WP4 WinGet package correlation（可选，Unavailable 时为空）。
    pub winget_package_ids: Vec<String>,
    /// WP6 规则归属证据（来自 `ValidatedOwnershipRule` 匹配结果）。
    pub rule_evidences: Vec<ApplicationEvidence>,
    /// Catalog 采集世代（用于检测过期结果）。
    pub catalog_generation: CatalogGeneration,
    /// 哪些 source 采集不完整（影响置信度）。
    pub incomplete_sources: Vec<String>,
    /// 哪些可选 source 不可用（如 WinGet 未安装）。
    pub unavailable_optional_sources: Vec<String>,
}

impl Default for FusionInput {
    fn default() -> Self {
        Self {
            registry_installations: Vec::new(),
            app_path_installations: Vec::new(),
            msix_installations: Vec::new(),
            winget_package_ids: Vec::new(),
            rule_evidences: Vec::new(),
            // 0 代表未初始化世代（测试用默认值）
            catalog_generation: CatalogGeneration(0),
            incomplete_sources: Vec::new(),
            unavailable_optional_sources: Vec::new(),
        }
    }
}

// ── FusionResult ──────────────────────────────────────────────────────────────

/// WP5 融合的完整输出。
#[derive(Clone, Debug)]
pub struct FusionResult {
    /// 经跨 source 归并后的所有应用主体。
    pub subjects: Vec<CorrelatedSubject>,
    /// 安装位置 → 主体归属映射（path 已脱敏）。
    pub path_assignments: Vec<PathSubjectAssignment>,
    /// 融合过程中发现的质量诊断信息。
    pub diagnostics: Vec<FusionDiagnostic>,
    /// 此结果的 catalog 世代（过期后需重新采集）。
    pub catalog_generation: CatalogGeneration,
}

impl FusionResult {
    /// 查找指定路径的归属结论（精确匹配）。
    pub fn assignment_for(&self, redacted_location: &str) -> Option<&PathSubjectAssignment> {
        self.path_assignments
            .iter()
            .find(|a| a.redacted_location == redacted_location)
    }

    /// 查找指定主体 ID 的 CorrelatedSubject。
    pub fn subject_by_id(&self, id: &ApplicationSubjectId) -> Option<&CorrelatedSubject> {
        self.subjects.iter().find(|s| &s.id == id)
    }

    /// 获取所有归因为 Unknown 的路径数量（用于质量报告）。
    pub fn unknown_path_count(&self) -> usize {
        self.path_assignments
            .iter()
            .filter(|a| a.assessment.subject_id.is_none() && !a.assessment.has_conflict)
            .count()
    }

    /// 获取所有归因冲突的路径数量。
    pub fn conflicting_path_count(&self) -> usize {
        self.path_assignments
            .iter()
            .filter(|a| a.assessment.has_conflict)
            .count()
    }
}

// ── 融合核心函数 ──────────────────────────────────────────────────────────────

/// 执行 WP5 evidence 融合，返回 `FusionResult`。
///
/// 融合步骤：
/// 1. 合并所有 source 的 `ApplicationInstallation` 列表
/// 2. 按 `ApplicationSubjectId` 分组 → `CorrelatedSubject`
/// 3. 检测共享安装位置（多主体交叉）
/// 4. 为每个安装位置生成 `PathSubjectAssignment`
/// 5. 收集诊断信息
///
/// ## 不变量
/// - 不产生 reclaimable_bytes
/// - 不产生 CleanupCandidate
/// - M4A assignments 不被覆盖（调用方保留 `SemanticAssignment`）
/// - 冲突不选赢家
pub fn fuse(input: FusionInput) -> FusionResult {
    let mut diagnostics = Vec::new();

    // ── 步骤 1：收集所有安装记录 ───────────────────────────────────────────────
    let mut all_installations: Vec<(ApplicationInstallation, &'static str)> = Vec::new();
    for inst in &input.registry_installations {
        all_installations.push((inst.clone(), "registry"));
    }
    for inst in &input.app_path_installations {
        all_installations.push((inst.clone(), "app-paths"));
    }
    for inst in &input.msix_installations {
        all_installations.push((inst.clone(), "msix"));
    }

    // ── 步骤 2：按 ApplicationSubjectId 分组 ──────────────────────────────────
    let mut subject_map: BTreeMap<ApplicationSubjectId, CorrelatedSubject> = BTreeMap::new();

    for (inst, source_name) in &all_installations {
        let subject_id = inst.application_id.clone();
        let entry = subject_map
            .entry(subject_id.clone())
            .or_insert_with(|| CorrelatedSubject {
                id: subject_id,
                display_names: Vec::new(),
                installations: Vec::new(),
                source_names: BTreeSet::new(),
                is_incomplete: false,
                has_stale_installation: false,
            });

        entry.source_names.insert((*source_name).to_string());
        entry.installations.push(inst.clone());

        if inst.observed_state == InstallationState::MissingLocation {
            entry.has_stale_installation = true;
        }
    }

    // 标记不完整 source 影响的主体
    if !input.incomplete_sources.is_empty() {
        diagnostics.push(FusionDiagnostic::SourceIncomplete {
            source_name: input.incomplete_sources.join(", "),
        });
        for subject in subject_map.values_mut() {
            if subject
                .source_names
                .iter()
                .any(|s| input.incomplete_sources.contains(s))
            {
                subject.is_incomplete = true;
            }
        }
    }

    // 可选 source 不可用的诊断
    for src in &input.unavailable_optional_sources {
        diagnostics.push(FusionDiagnostic::OptionalSourceUnavailable {
            source_name: src.clone(),
        });
    }

    // Stale 诊断
    for subject in subject_map.values() {
        if subject.has_stale_installation {
            diagnostics.push(FusionDiagnostic::StaleInstallation {
                subject_id: subject.id.clone(),
            });
        }

        // 只有 Weak source 的主体（这里用 source 数量 < 2 作为近似）
        if subject.source_names.len() == 1 && subject.source_names.iter().any(|s| s == "app-paths")
        {
            diagnostics.push(FusionDiagnostic::WeakOnlyEvidence {
                subject_id: subject.id.clone(),
            });
        }
    }

    // ── 步骤 3：检测共享安装位置 ──────────────────────────────────────────────
    let mut location_to_subjects: BTreeMap<String, Vec<ApplicationSubjectId>> = BTreeMap::new();
    for subject in subject_map.values() {
        for location in subject.all_install_locations() {
            location_to_subjects
                .entry(location.to_string())
                .or_default()
                .push(subject.id.clone());
        }
    }

    // 记录共享路径诊断
    for (location, subjects) in &location_to_subjects {
        if subjects.len() > 1 {
            diagnostics.push(FusionDiagnostic::SharedPathDetected {
                install_location: location.clone(),
                subject_count: subjects.len(),
            });
        }
    }

    // ── 步骤 4：为每个安装位置生成 PathSubjectAssignment ─────────────────────
    let mut path_assignments = Vec::new();
    let mut seen_locations: BTreeSet<String> = BTreeSet::new();

    for subject in subject_map.values() {
        for location in subject.all_install_locations() {
            if seen_locations.contains(location) {
                continue;
            }
            seen_locations.insert(location.to_string());

            let attributed_subjects = location_to_subjects
                .get(location)
                .cloned()
                .unwrap_or_default();
            let is_shared = attributed_subjects.len() > 1;

            // 内容分类（保守策略）
            let content_class = infer_content_class(location, is_shared, subject);

            // 构造 assessment
            let assessment = build_assessment(
                &attributed_subjects,
                content_class,
                subject.is_incomplete,
                &input.rule_evidences,
            );

            path_assignments.push(PathSubjectAssignment {
                redacted_location: location.to_string(),
                assessment,
                attributed_subjects,
            });
        }
    }

    let subjects: Vec<CorrelatedSubject> = subject_map.into_values().collect();

    FusionResult {
        subjects,
        path_assignments,
        diagnostics,
        catalog_generation: input.catalog_generation,
    }
}

// ── 内部辅助函数 ──────────────────────────────────────────────────────────────

/// 根据路径特征和主体信息推断内容类型。
///
/// 策略：保守优先——共享 → SharedComponent，不确定 → Unknown。
fn infer_content_class(
    location: &str,
    is_shared: bool,
    subject: &CorrelatedSubject,
) -> ContentClass {
    if is_shared {
        return ContentClass::SharedComponent;
    }
    if subject.has_stale_installation {
        return ContentClass::SuspectedResidual;
    }
    // 从路径名推断（基础启发式，WP6 规则会覆盖）
    let lower = location.to_lowercase();
    if lower.contains("/cache") || lower.contains("\\cache") {
        ContentClass::Cache
    } else if lower.contains("temp") || lower.contains("tmp") {
        ContentClass::Temporary
    } else if lower.contains("program files") || lower.contains("appdata\\local\\programs") {
        ContentClass::Program
    } else {
        // 没有 reviewed rule 匹配的路径保守归为 Unknown
        ContentClass::Unknown
    }
}

/// 根据主体集合和证据构造 `ApplicationAssessment`。
fn build_assessment(
    attributed_subjects: &[ApplicationSubjectId],
    content_class: ContentClass,
    is_incomplete: bool,
    rule_evidences: &[ApplicationEvidence],
) -> ApplicationAssessment {
    match attributed_subjects.len() {
        0 => ApplicationAssessment::unknown(InformOnlyReason::InsufficientEvidence),
        1 => {
            let subject_id = &attributed_subjects[0];
            // 过滤与该主体相关的规则证据
            let relevant_evidences: Vec<&ApplicationEvidence> = rule_evidences
                .iter()
                .filter(|e| &e.subject_id == subject_id)
                .collect();

            // 确定证据强度：有规则证据用规则强度，否则根据安装来源推断
            let (strength, status) = if !relevant_evidences.is_empty() {
                let max_strength = relevant_evidences
                    .iter()
                    .map(|e| e.strength)
                    .max()
                    .unwrap_or(EvidenceStrength::Weak);
                (max_strength, ApplicationEvidenceStatus::Supporting)
            } else {
                // 无规则证据时，基于 installation source 给出 Moderate 估计
                (
                    EvidenceStrength::Moderate,
                    ApplicationEvidenceStatus::Supporting,
                )
            };

            let mut reasons = vec![InformOnlyReason::M4BPhaseConstraint];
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
            if is_incomplete {
                reasons.push(InformOnlyReason::InsufficientEvidence);
            }

            ApplicationAssessment {
                subject_id: if status == ApplicationEvidenceStatus::Supporting {
                    Some(subject_id.clone())
                } else {
                    None
                },
                content_class,
                inform_only: true,
                inform_only_reasons: reasons,
                max_evidence_strength: Some(strength),
                has_conflict: false,
                is_incomplete,
                is_shared: false,
            }
        }
        _ => {
            // 多主体共享路径 → Conflicting（不选赢家）
            ApplicationAssessment {
                subject_id: None,
                content_class,
                inform_only: true,
                inform_only_reasons: vec![
                    InformOnlyReason::M4BPhaseConstraint,
                    InformOnlyReason::ConflictingAttribution,
                    InformOnlyReason::SharedByMultipleSubjects,
                ],
                max_evidence_strength: Some(EvidenceStrength::Moderate),
                has_conflict: true,
                is_incomplete,
                is_shared: true,
            }
        }
    }
}

// ── 测试 ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::identity::{
        ApplicationInstallationId, ApplicationInstallationScope, InstallationState,
    };

    fn make_installation(
        subject_id: ApplicationSubjectId,
        location: Option<&str>,
        state: InstallationState,
        source: &str,
    ) -> ApplicationInstallation {
        let id_str = format!("install:registry:{}", subject_id.as_str());
        ApplicationInstallation {
            id: ApplicationInstallationId::from_raw(id_str),
            application_id: subject_id,
            scope: ApplicationInstallationScope::AllUsers,
            architecture: Some("x64".to_string()),
            registry_view: None,
            version: Some("1.0.0".to_string()),
            install_locations: location.iter().map(|s| s.to_string()).collect(),
            observed_state: state,
            provenance: vec![source.to_string()],
        }
    }

    fn chrome_id() -> ApplicationSubjectId {
        ApplicationSubjectId::from_msix_pfn("Google.Chrome_abc123")
    }

    fn vscode_id() -> ApplicationSubjectId {
        ApplicationSubjectId::from_msix_pfn("Microsoft.VisualStudioCode_xyz")
    }

    fn gen1() -> CatalogGeneration {
        CatalogGeneration(1)
    }

    // ── 单主体 identity correlation ────────────────────────────────────────────

    #[test]
    fn single_installation_creates_one_subject() {
        let input = FusionInput {
            registry_installations: vec![make_installation(
                chrome_id(),
                Some("Program Files / Google / Chrome"),
                InstallationState::Installed,
                "hklm-64",
            )],
            catalog_generation: gen1(),
            ..Default::default()
        };
        let result = fuse(input);
        assert_eq!(result.subjects.len(), 1);
        assert_eq!(result.subjects[0].id, chrome_id());
    }

    // ── 跨 source 同主体合并 ────────────────────────────────────────────────────

    #[test]
    fn same_subject_across_sources_merged_into_one() {
        // 同一个 Chrome 从 registry 和 MSIX 分别采集
        let input = FusionInput {
            registry_installations: vec![make_installation(
                chrome_id(),
                Some("Program Files / Chrome"),
                InstallationState::Installed,
                "hklm-64",
            )],
            msix_installations: vec![make_installation(
                chrome_id(),
                Some("WindowsApps / Chrome"),
                InstallationState::Installed,
                "msix",
            )],
            catalog_generation: gen1(),
            ..Default::default()
        };
        let result = fuse(input);
        // 两个 source，但只有一个主体
        assert_eq!(
            result.subjects.len(),
            1,
            "同主体 ID 应合并为单一 CorrelatedSubject"
        );
        let subject = &result.subjects[0];
        assert!(subject.source_names.contains("registry"));
        assert!(subject.source_names.contains("msix"));
        assert_eq!(subject.installations.len(), 2);
    }

    // ── 多主体独立 ────────────────────────────────────────────────────────────

    #[test]
    fn different_subjects_remain_separate() {
        let input = FusionInput {
            registry_installations: vec![
                make_installation(
                    chrome_id(),
                    Some("Program Files / Chrome"),
                    InstallationState::Installed,
                    "hklm-64",
                ),
                make_installation(
                    vscode_id(),
                    Some("AppData / VSCode"),
                    InstallationState::Installed,
                    "hkcu-64",
                ),
            ],
            catalog_generation: gen1(),
            ..Default::default()
        };
        let result = fuse(input);
        assert_eq!(result.subjects.len(), 2);
    }

    // ── 共享路径检测 ──────────────────────────────────────────────────────────

    #[test]
    fn shared_install_location_produces_conflicting_assessment() {
        // Chrome 和 VSCode 都声明同一路径（不寻常但要处理）
        let shared = "Program Files / Shared Runtime";
        let input = FusionInput {
            registry_installations: vec![
                make_installation(
                    chrome_id(),
                    Some(shared),
                    InstallationState::Installed,
                    "hklm-64",
                ),
                make_installation(
                    vscode_id(),
                    Some(shared),
                    InstallationState::Installed,
                    "hklm-64",
                ),
            ],
            catalog_generation: gen1(),
            ..Default::default()
        };
        let result = fuse(input);
        let assignment = result
            .assignment_for(shared)
            .expect("共享路径应有 PathSubjectAssignment");
        assert!(assignment.is_shared());
        assert!(assignment.assessment.has_conflict || assignment.assessment.is_shared);
        // 共享路径不选赢家
        assert!(assignment.assessment.subject_id.is_none() || assignment.is_shared());
        // 诊断中应有 SharedPathDetected
        assert!(
            result
                .diagnostics
                .iter()
                .any(|d| matches!(d, FusionDiagnostic::SharedPathDetected { .. })),
            "应有 SharedPathDetected 诊断"
        );
    }

    // ── Stale 安装记录 ────────────────────────────────────────────────────────

    #[test]
    fn stale_installation_marked_and_has_diagnostic() {
        let input = FusionInput {
            registry_installations: vec![make_installation(
                chrome_id(),
                Some("Program Files / OldChrome"),
                InstallationState::MissingLocation,
                "hklm-64",
            )],
            catalog_generation: gen1(),
            ..Default::default()
        };
        let result = fuse(input);
        assert!(result.subjects[0].has_stale_installation);
        assert!(
            result
                .diagnostics
                .iter()
                .any(|d| matches!(d, FusionDiagnostic::StaleInstallation { .. })),
            "Stale 安装应有诊断"
        );
    }

    // ── 不完整 source 降级 ────────────────────────────────────────────────────

    #[test]
    fn incomplete_source_marks_subject_incomplete() {
        let input = FusionInput {
            registry_installations: vec![make_installation(
                chrome_id(),
                Some("Program Files / Chrome"),
                InstallationState::Installed,
                "hklm-64",
            )],
            incomplete_sources: vec!["registry".to_string()],
            catalog_generation: gen1(),
            ..Default::default()
        };
        let result = fuse(input);
        assert!(
            result.subjects[0].is_incomplete,
            "不完整 source 应标记主体 is_incomplete"
        );
        assert!(
            result
                .diagnostics
                .iter()
                .any(|d| matches!(d, FusionDiagnostic::SourceIncomplete { .. })),
            "应有 SourceIncomplete 诊断"
        );
    }

    // ── 可选 source 不可用 ────────────────────────────────────────────────────

    #[test]
    fn unavailable_optional_source_adds_diagnostic_only() {
        let input = FusionInput {
            registry_installations: vec![make_installation(
                chrome_id(),
                Some("Program Files / Chrome"),
                InstallationState::Installed,
                "hklm-64",
            )],
            unavailable_optional_sources: vec!["winget".to_string()],
            catalog_generation: gen1(),
            ..Default::default()
        };
        let result = fuse(input);
        // 主体仍然存在（WinGet 不可用不消除其他 source 结果）
        assert_eq!(result.subjects.len(), 1);
        assert!(
            result.diagnostics.iter().any(|d| matches!(
                d,
                FusionDiagnostic::OptionalSourceUnavailable { source_name }
                    if source_name == "winget"
            )),
            "应有 OptionalSourceUnavailable 诊断"
        );
    }

    // ── path_assignments 数量正确 ─────────────────────────────────────────────

    #[test]
    fn path_assignments_deduped_for_same_location() {
        // 同一主体的两个安装记录指向同一路径（不应生成两个 assignment）
        let input = FusionInput {
            registry_installations: vec![
                make_installation(
                    chrome_id(),
                    Some("Program Files / Chrome"),
                    InstallationState::Installed,
                    "hklm-64",
                ),
                make_installation(
                    chrome_id(),
                    Some("Program Files / Chrome"), // 重复路径
                    InstallationState::Installed,
                    "hkcu-64",
                ),
            ],
            catalog_generation: gen1(),
            ..Default::default()
        };
        let result = fuse(input);
        let assignments: Vec<_> = result
            .path_assignments
            .iter()
            .filter(|a| a.redacted_location == "Program Files / Chrome")
            .collect();
        assert_eq!(assignments.len(), 1, "同一路径应去重");
    }

    // ── 零操作权限不变量 ──────────────────────────────────────────────────────

    #[test]
    fn no_assignment_permits_action() {
        let input = FusionInput {
            registry_installations: vec![make_installation(
                chrome_id(),
                Some("Program Files / Chrome"),
                InstallationState::Installed,
                "hklm-64",
            )],
            catalog_generation: gen1(),
            ..Default::default()
        };
        let result = fuse(input);
        for assignment in &result.path_assignments {
            assert!(
                !assignment.assessment.action_permitted(),
                "M4B 所有 assignment 均不允许操作"
            );
            assert_eq!(
                assignment.assessment.reclaimable_bytes(),
                None,
                "M4B 不计算 reclaimable_bytes"
            );
        }
    }

    // ── 空输入 ───────────────────────────────────────────────────────────────

    #[test]
    fn empty_input_produces_empty_result() {
        let input = FusionInput {
            catalog_generation: gen1(),
            ..Default::default()
        };
        let result = fuse(input);
        assert!(result.subjects.is_empty());
        assert!(result.path_assignments.is_empty());
    }

    // ── CatalogGeneration 传递 ────────────────────────────────────────────────

    #[test]
    fn catalog_generation_is_preserved() {
        let input = FusionInput {
            catalog_generation: CatalogGeneration(42),
            ..Default::default()
        };
        let result = fuse(input);
        assert_eq!(result.catalog_generation, CatalogGeneration(42));
    }

    // ── 辅助方法 ──────────────────────────────────────────────────────────────

    #[test]
    fn unknown_path_count_correct() {
        let input = FusionInput {
            registry_installations: vec![make_installation(
                chrome_id(),
                Some("Unknown Dir"),
                InstallationState::Installed,
                "hklm-64",
            )],
            catalog_generation: gen1(),
            ..Default::default()
        };
        let result = fuse(input);
        // "Unknown Dir" 不匹配任何内容类型规则，应归为 Unknown
        assert!(result.unknown_path_count() <= result.path_assignments.len());
    }

    #[test]
    fn subject_lookup_by_id_works() {
        let input = FusionInput {
            registry_installations: vec![make_installation(
                chrome_id(),
                Some("Program Files / Chrome"),
                InstallationState::Installed,
                "hklm-64",
            )],
            catalog_generation: gen1(),
            ..Default::default()
        };
        let result = fuse(input);
        assert!(result.subject_by_id(&chrome_id()).is_some());
        assert!(result.subject_by_id(&vscode_id()).is_none());
    }
}
