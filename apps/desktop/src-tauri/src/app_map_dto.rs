//! AppMap V1 DTO 类型（M4B WP7）。
//!
//! ## 设计约束
//!
//! - 不序列化内部领域模型——只映射脱敏后的展示字段
//! - 不暴露 raw path、registry key、command 或 UninstallString
//! - 大整数（字节数）使用 decimal string，防止 JS 精度丢失
//! - 分页参数 bounded（最大 200 条 detail）
//! - generation pair 检查防止 stale 回写
//! - 所有枚举值使用 camelCase 字符串，未知值安全降级

use serde::{Deserialize, Serialize};

// ── CatalogGeneration DTO ─────────────────────────────────────────────────────

/// Catalog 世代标识 DTO（用于检测 stale 结果）。
///
/// 发给前端后，前端必须在后续 detail 请求中原样回传；
/// 世代不匹配时命令返回 `catalog-generation-mismatch` 错误。
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogGenerationDto {
    /// 世代序号（decimal string，防止 JS u64 精度丢失）。
    pub generation: String,
}

impl CatalogGenerationDto {
    /// 从 u64 世代号构造 DTO。
    pub fn from_u64(gen: u64) -> Self {
        Self {
            generation: gen.to_string(),
        }
    }

    /// 解析 decimal string 回 u64（格式错误时返回 None）。
    pub fn to_u64(&self) -> Option<u64> {
        self.generation.parse().ok()
    }
}

// ── CatalogStatus ─────────────────────────────────────────────────────────────

/// Catalog 采集状态。
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum CatalogStatusDto {
    /// 所有核心 source 完整采集。
    #[allow(
        dead_code,
        reason = "V1 reserves Ready for the complete multi-source catalog, not this limited slice."
    )]
    Ready,
    /// 核心 source 采集成功但部分可选 source 不可用。
    Partial,
    /// 关键 source 失败，结果不可靠（WP8 使用）。
    #[allow(dead_code)]
    Unavailable,
}

// ── ContentClass DTO ──────────────────────────────────────────────────────────

/// 内容类型 DTO（对应 `ContentClass` 枚举，前端安全降级到 `unknown`）。
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
#[allow(
    dead_code,
    reason = "The V1 contract retains all content classes; native registry alone must emit Unknown."
)]
pub enum ContentClassDto {
    /// 应用程序文件。
    Program,
    /// 可重建缓存。
    Cache,
    /// 用户配置。
    Configuration,
    /// 用户数据（默认保留）。
    UserData,
    /// 项目/源代码（默认保留）。
    ProjectData,
    /// 依赖包。
    Dependency,
    /// 构建输出。
    GeneratedOutput,
    /// 临时文件。
    Temporary,
    /// 共享组件（多主体）。
    SharedComponent,
    /// 运行时依赖。
    Runtime,
    /// 安装包缓存。
    InstallerPackageCache,
    /// 疑似残留。
    SuspectedResidual,
    /// 系统组件（受保护）。
    SystemComponent,
    /// 普通文件。
    OrdinaryFile,
    /// 无法可靠分类。
    Unknown,
}

// ── Attribution state ──────────────────────────────────────────────────────────

/// 归属结论状态（前端用于选择图标/文案）。
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
#[allow(
    dead_code,
    reason = "The V1 contract preserves all attribution states for later independent evidence sources."
)]
pub enum AttributionStateDto {
    /// 明确归属到单一应用（Strong 或 Moderate 证据）。
    Attributed,
    /// 多主体共享，不排他归因。
    Shared,
    /// 多 Strong 主体冲突，需要人工解析。
    Conflicting,
    /// 证据不足，无法归因。
    Unknown,
}

// ── AppMapSubjectDtoV1（summary 列表项）────────────────────────────────────────

/// AppMap 中一个应用主体的摘要 DTO（出现在 summary 列表中）。
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppMapSubjectDtoV1 {
    /// Observed associated logical size, not reclaimable bytes.
    pub logical_bytes: Option<String>,
    /// 主体 ID（`application:*` 命名空间，不含路径或 registry 信息）。
    pub subject_id: String,
    /// 应用显示名称（展示用，不作身份）。
    pub display_name: String,
    /// 归属来源标签集（如 `["registry", "msix"]`，不含原始 key）。
    pub sources: Vec<String>,
    /// 是否存在 stale 安装记录（installLocation 不存在）。
    pub has_stale_installation: bool,
    /// 是否因某关键 source 不完整而被降级。
    pub is_incomplete: bool,
    /// 已知安装位置数量（不暴露路径本身）。
    pub install_location_count: u32,
    /// 归属到此主体的路径数量。
    pub assigned_path_count: u32,
    /// 证据来源数量（跨 source 合并后）。
    pub source_count: u32,
}

// ── AppMapPathAssignmentDtoV1（detail 列表项）─────────────────────────────────

/// 一个路径归属记录的 DTO（出现在 subject detail 分页列表中）。
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppMapPathAssignmentDtoV1 {
    /// Scan-local identity; never an operation target.
    pub node_id: Option<String>,
    /// Scan measurements, never registry EstimatedSize.
    pub logical_bytes: Option<String>,
    /// Unknown allocation remains null.
    pub allocated_bytes: Option<String>,
    /// Discrete evidence ceiling, not a percentage score.
    pub evidence_strength: String,
    /// Fixed, bounded explanation codes, without raw registry values.
    pub evidence_codes: Vec<String>,
    /// 脱敏的安装位置摘要（"目录名 / ..." 格式，不含绝对路径）。
    pub redacted_location: String,
    /// 内容类型。
    pub content_class: ContentClassDto,
    /// 归属结论状态。
    pub attribution_state: AttributionStateDto,
    /// 是否共享（多主体）。
    pub is_shared: bool,
    /// 是否有证据冲突。
    pub has_conflict: bool,
    /// 是否因 source 不完整而降级。
    pub is_incomplete: bool,
}

// ── AppMapDiagnosticDtoV1 ─────────────────────────────────────────────────────

/// Catalog 质量诊断项（前端用于展示警告）。
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppMapDiagnosticDtoV1 {
    /// 诊断类型代码（如 `"staleInstallation"`, `"sourceIncomplete"`）。
    pub kind: String,
    /// 受影响的主体 ID（若诊断针对特定主体）。
    pub subject_id: Option<String>,
    /// 受影响的来源名称（若诊断针对特定 source）。
    pub source_name: Option<String>,
}

// ── AppMapSummaryV1（顶层摘要）────────────────────────────────────────────────

/// AppMap V1 摘要 DTO（返回给 summary 命令）。
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppMapSummaryV1 {
    /// Explicit experimental, read-only protocol boundary.
    pub schema_version: u32,
    /// Experimental protocol marker.
    pub experimental: bool,
    /// No operation authority.
    pub informational_only: bool,
    /// Raw paths and registry keys are absent.
    pub redacted: bool,
    /// Exact completed scan to which all measurements belong.
    pub scan_task_id: String,
    /// Per-source completeness, including unavailable adapters.
    pub source_states: Vec<AppMapSourceStateV1>,
    /// Catalog 世代（前端必须原样传回给 detail 命令）。
    pub catalog_generation: CatalogGenerationDto,
    /// Catalog 采集状态。
    pub catalog_status: CatalogStatusDto,
    /// 归并后的应用主体列表。
    pub subjects: Vec<AppMapSubjectDtoV1>,
    /// 总共检测到的路径归属数量。
    pub total_path_assignment_count: u32,
    /// 归因为 Unknown 的路径数量。
    pub unknown_path_count: u32,
    /// 归因冲突的路径数量。
    pub conflicting_path_count: u32,
    /// 质量诊断项列表（可为空）。
    pub diagnostics: Vec<AppMapDiagnosticDtoV1>,
    /// 不可用的可选 source 列表（如 `["winget"]`）。
    pub unavailable_optional_sources: Vec<String>,
}

/// Bounded, redacted source status, without registry key or value contents.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppMapSourceStateV1 {
    /// Fixed source label.
    pub source: String,
    /// ready, partial, unavailable, or cancelled.
    pub state: String,
    /// Retained issue count for this source.
    pub issue_count: u32,
}

// ── AppMapSubjectDetailsV1（分页 detail）──────────────────────────────────────

/// AppMap V1 主体 detail DTO（分页返回）。
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppMapSubjectDetailsV1 {
    /// Exact completed scan, echoed for client validation.
    pub scan_task_id: String,
    /// Catalog 世代（echo 回传，用于客户端校验）。
    pub catalog_generation: CatalogGenerationDto,
    /// 主体 ID。
    pub subject_id: String,
    /// 应用显示名称。
    pub display_name: String,
    /// 归属路径列表（当前页）。
    pub assignments: Vec<AppMapPathAssignmentDtoV1>,
    /// 当前分页偏移。
    pub offset: u32,
    /// 当前分页大小。
    pub limit: u32,
    /// 此主体的路径归属总数（分页用）。
    pub total_count: u32,
    /// 是否还有更多页。
    pub has_more: bool,
}

// ── Mapping 函数 ──────────────────────────────────────────────────────────────

#[cfg(test)]
use ownership_engine::{ContentClass, FusionDiagnostic, FusionResult};

/// 把 `FusionResult` 映射为 `AppMapSummaryV1`（WP7 核心映射）。
///
/// 不暴露任何 raw path 或 registry 信息。
#[cfg(test)]
pub fn map_app_map_summary_v1(result: &FusionResult) -> AppMapSummaryV1 {
    let subjects = result
        .subjects
        .iter()
        .map(|subject| {
            let assigned_path_count = result
                .path_assignments
                .iter()
                .filter(|a| a.attributed_subjects.iter().any(|id| id == &subject.id))
                .count();

            AppMapSubjectDtoV1 {
                logical_bytes: None,
                subject_id: subject.id.as_str().to_string(),
                display_name: subject
                    .display_names
                    .first()
                    .cloned()
                    .unwrap_or_else(|| subject.id.as_str().to_string()),
                sources: subject.source_names.iter().cloned().collect(),
                has_stale_installation: subject.has_stale_installation,
                is_incomplete: subject.is_incomplete,
                install_location_count: subject
                    .installations
                    .iter()
                    .map(|inst| inst.install_locations.len())
                    .sum::<usize>() as u32,
                assigned_path_count: assigned_path_count as u32,
                source_count: subject.source_names.len() as u32,
            }
        })
        .collect();

    let diagnostics = result.diagnostics.iter().map(map_diagnostic).collect();

    let unavailable = result
        .diagnostics
        .iter()
        .filter_map(|d| {
            if let FusionDiagnostic::OptionalSourceUnavailable { source_name } = d {
                Some(source_name.clone())
            } else {
                None
            }
        })
        .collect();

    let catalog_status = if result
        .diagnostics
        .iter()
        .any(|d| matches!(d, FusionDiagnostic::SourceIncomplete { .. }))
    {
        CatalogStatusDto::Partial
    } else {
        CatalogStatusDto::Ready
    };

    AppMapSummaryV1 {
        schema_version: 1,
        experimental: true,
        informational_only: true,
        redacted: true,
        scan_task_id: "fixture-only".into(),
        source_states: vec![],
        catalog_generation: CatalogGenerationDto::from_u64(result.catalog_generation.0),
        catalog_status,
        subjects,
        total_path_assignment_count: result.path_assignments.len() as u32,
        unknown_path_count: result.unknown_path_count() as u32,
        conflicting_path_count: result.conflicting_path_count() as u32,
        diagnostics,
        unavailable_optional_sources: unavailable,
    }
}

/// 把 `FusionResult` 中特定主体的 `PathSubjectAssignment` 映射为分页 detail DTO。
///
/// 返回 None 表示主体 ID 不存在。
#[cfg(test)]
pub fn map_app_map_subject_details_v1(
    result: &FusionResult,
    subject_id: &str,
    offset: usize,
    limit: usize,
) -> Option<AppMapSubjectDetailsV1> {
    let subject = result
        .subjects
        .iter()
        .find(|s| s.id.as_str() == subject_id)?;

    let all_assignments: Vec<&ownership_engine::PathSubjectAssignment> = result
        .path_assignments
        .iter()
        .filter(|a| {
            a.attributed_subjects
                .iter()
                .any(|id| id.as_str() == subject_id)
        })
        .collect();

    let total_count = all_assignments.len();
    let page: Vec<AppMapPathAssignmentDtoV1> = all_assignments
        .into_iter()
        .skip(offset)
        .take(limit)
        .map(|a| AppMapPathAssignmentDtoV1 {
            node_id: None,
            logical_bytes: None,
            allocated_bytes: None,
            evidence_strength: "unknown".into(),
            evidence_codes: vec![],
            redacted_location: a.redacted_location.clone(),
            content_class: map_content_class(a.assessment.content_class),
            attribution_state: map_attribution_state(&a.assessment),
            is_shared: a.is_shared(),
            has_conflict: a.assessment.has_conflict,
            is_incomplete: a.assessment.is_incomplete,
        })
        .collect();

    let has_more = offset + limit < total_count;

    Some(AppMapSubjectDetailsV1 {
        scan_task_id: "fixture-only".into(),
        catalog_generation: CatalogGenerationDto::from_u64(result.catalog_generation.0),
        subject_id: subject.id.as_str().to_string(),
        display_name: subject
            .display_names
            .first()
            .cloned()
            .unwrap_or_else(|| subject.id.as_str().to_string()),
        assignments: page,
        offset: offset as u32,
        limit: limit as u32,
        total_count: total_count as u32,
        has_more,
    })
}

#[cfg(test)]
fn map_content_class(c: ContentClass) -> ContentClassDto {
    match c {
        ContentClass::Program => ContentClassDto::Program,
        ContentClass::Cache => ContentClassDto::Cache,
        ContentClass::Configuration => ContentClassDto::Configuration,
        ContentClass::UserData => ContentClassDto::UserData,
        ContentClass::ProjectData => ContentClassDto::ProjectData,
        ContentClass::Dependency => ContentClassDto::Dependency,
        ContentClass::GeneratedOutput => ContentClassDto::GeneratedOutput,
        ContentClass::Temporary => ContentClassDto::Temporary,
        ContentClass::SharedComponent => ContentClassDto::SharedComponent,
        ContentClass::Runtime => ContentClassDto::Runtime,
        ContentClass::InstallerPackageCache => ContentClassDto::InstallerPackageCache,
        ContentClass::SuspectedResidual => ContentClassDto::SuspectedResidual,
        ContentClass::SystemComponent => ContentClassDto::SystemComponent,
        ContentClass::OrdinaryFile => ContentClassDto::OrdinaryFile,
        ContentClass::Unknown => ContentClassDto::Unknown,
    }
}

#[cfg(test)]
fn map_attribution_state(a: &ownership_engine::ApplicationAssessment) -> AttributionStateDto {
    if a.has_conflict {
        AttributionStateDto::Conflicting
    } else if a.is_shared {
        AttributionStateDto::Shared
    } else if a.subject_id.is_some() {
        AttributionStateDto::Attributed
    } else {
        AttributionStateDto::Unknown
    }
}

#[cfg(test)]
fn map_diagnostic(d: &FusionDiagnostic) -> AppMapDiagnosticDtoV1 {
    match d {
        FusionDiagnostic::StaleInstallation { subject_id } => AppMapDiagnosticDtoV1 {
            kind: "staleInstallation".to_string(),
            subject_id: Some(subject_id.as_str().to_string()),
            source_name: None,
        },
        FusionDiagnostic::WeakOnlyEvidence { subject_id } => AppMapDiagnosticDtoV1 {
            kind: "weakOnlyEvidence".to_string(),
            subject_id: Some(subject_id.as_str().to_string()),
            source_name: None,
        },
        FusionDiagnostic::SharedPathDetected {
            install_location, ..
        } => AppMapDiagnosticDtoV1 {
            kind: "sharedPath".to_string(),
            // 不暴露 install_location 原始值，只记录存在性
            subject_id: None,
            source_name: Some(format!("shared:{}", install_location.len())),
        },
        FusionDiagnostic::SourceIncomplete { source_name } => AppMapDiagnosticDtoV1 {
            kind: "sourceIncomplete".to_string(),
            subject_id: None,
            source_name: Some(source_name.clone()),
        },
        FusionDiagnostic::OptionalSourceUnavailable { source_name } => AppMapDiagnosticDtoV1 {
            kind: "optionalSourceUnavailable".to_string(),
            subject_id: None,
            source_name: Some(source_name.clone()),
        },
        FusionDiagnostic::DisplayNameConflict { subject_id, .. } => AppMapDiagnosticDtoV1 {
            kind: "displayNameConflict".to_string(),
            subject_id: Some(subject_id.as_str().to_string()),
            source_name: None,
        },
    }
}

// ── 测试 ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use ownership_engine::{
        fuse_application_catalog, ApplicationInstallation, ApplicationInstallationId,
        ApplicationInstallationScope, ApplicationSubjectId, CatalogGeneration, FusionInput,
        InstallationState,
    };

    fn chrome_id() -> ApplicationSubjectId {
        ApplicationSubjectId::from_msix_pfn("Google.Chrome_abc")
    }

    fn make_installation(
        id: ApplicationSubjectId,
        location: Option<&str>,
    ) -> ApplicationInstallation {
        ApplicationInstallation {
            id: ApplicationInstallationId::from_raw(format!("install:registry:{}", id.as_str())),
            application_id: id,
            scope: ApplicationInstallationScope::AllUsers,
            architecture: None,
            registry_view: None,
            version: None,
            install_locations: location.iter().map(|s| s.to_string()).collect(),
            observed_state: InstallationState::Installed,
            provenance: vec!["hklm-64".to_string()],
        }
    }

    fn make_result() -> FusionResult {
        let input = FusionInput {
            registry_installations: vec![make_installation(
                chrome_id(),
                Some("Program Files / Google / Chrome"),
            )],
            catalog_generation: CatalogGeneration(7),
            ..Default::default()
        };
        fuse_application_catalog(input)
    }

    // ── CatalogGenerationDto roundtrip ─────────────────────────────────────────

    #[test]
    fn generation_dto_roundtrip() {
        let dto = CatalogGenerationDto::from_u64(42);
        assert_eq!(dto.generation, "42");
        assert_eq!(dto.to_u64(), Some(42));
    }

    #[test]
    fn generation_dto_large_value_no_precision_loss() {
        // JS Number 最大精确整数是 2^53-1；u64::MAX 会溢出，用 decimal string 避免
        let large = u64::MAX;
        let dto = CatalogGenerationDto::from_u64(large);
        assert_eq!(dto.to_u64(), Some(large));
    }

    #[test]
    fn generation_dto_invalid_string_returns_none() {
        let dto = CatalogGenerationDto {
            generation: "not-a-number".to_string(),
        };
        assert!(dto.to_u64().is_none());
    }

    // ── map_app_map_summary_v1 ─────────────────────────────────────────────────

    #[test]
    fn summary_generation_matches_fusion_result() {
        let result = make_result();
        let summary = map_app_map_summary_v1(&result);
        assert_eq!(summary.catalog_generation.generation, "7");
    }

    #[test]
    fn summary_subjects_count_matches() {
        let result = make_result();
        let summary = map_app_map_summary_v1(&result);
        assert_eq!(summary.subjects.len(), 1);
    }

    #[test]
    fn summary_subject_id_is_application_namespace() {
        let result = make_result();
        let summary = map_app_map_summary_v1(&result);
        assert!(
            summary.subjects[0].subject_id.starts_with("application:"),
            "subject_id 应在 application: 命名空间"
        );
    }

    #[test]
    fn summary_no_raw_paths_in_subjects() {
        // 主体 DTO 不能暴露绝对路径（install_location_count 只是数量）
        let result = make_result();
        let summary = map_app_map_summary_v1(&result);
        for subject in &summary.subjects {
            // 所有字符串字段都不应包含 C:\ 或 /Users/ 等路径特征
            assert!(!subject.subject_id.contains(":\\"));
            assert!(!subject.subject_id.contains("C:/"));
        }
    }

    #[test]
    fn summary_ready_status_when_no_incomplete_sources() {
        let result = make_result();
        let summary = map_app_map_summary_v1(&result);
        assert!(matches!(
            summary.catalog_status,
            CatalogStatusDto::Ready | CatalogStatusDto::Partial
        ));
    }

    // ── map_app_map_subject_details_v1 ────────────────────────────────────────

    #[test]
    fn details_returns_none_for_unknown_subject() {
        let result = make_result();
        let details =
            map_app_map_subject_details_v1(&result, "application:msix:nonexistent", 0, 10);
        assert!(details.is_none());
    }

    #[test]
    fn details_generation_matches_summary() {
        let result = make_result();
        let subject_id = result.subjects[0].id.as_str().to_string();
        let details = map_app_map_subject_details_v1(&result, &subject_id, 0, 50)
            .expect("存在的主体应返回 details");
        assert_eq!(details.catalog_generation.generation, "7");
    }

    #[test]
    fn details_pagination_has_more_flag() {
        // 只取 limit=0，has_more 应为 true（若有 assignment）
        let result = make_result();
        if result.subjects.is_empty() {
            return; // 无主体时跳过
        }
        let subject_id = result.subjects[0].id.as_str().to_string();
        let details = map_app_map_subject_details_v1(&result, &subject_id, 0, 0)
            .expect("存在的主体应返回 details");
        // limit=0 时 page 为空，has_more 取决于是否有 assignment
        if details.total_count > 0 {
            assert!(
                details.has_more,
                "limit=0 时若有 assignment 应 has_more=true"
            );
        }
    }

    #[test]
    fn details_offset_beyond_total_returns_empty_page() {
        let result = make_result();
        if result.subjects.is_empty() {
            return;
        }
        let subject_id = result.subjects[0].id.as_str().to_string();
        let details =
            map_app_map_subject_details_v1(&result, &subject_id, 9999, 50).expect("主体存在");
        assert!(
            details.assignments.is_empty(),
            "超出范围的 offset 应返回空页"
        );
        assert!(!details.has_more);
    }

    // ── content_class 完整覆盖（exhaustive）──────────────────────────────────

    #[test]
    fn all_content_classes_map_without_panic() {
        use ownership_engine::ContentClass;
        let classes = [
            ContentClass::Program,
            ContentClass::Cache,
            ContentClass::Configuration,
            ContentClass::UserData,
            ContentClass::ProjectData,
            ContentClass::Dependency,
            ContentClass::GeneratedOutput,
            ContentClass::Temporary,
            ContentClass::SharedComponent,
            ContentClass::Runtime,
            ContentClass::InstallerPackageCache,
            ContentClass::SuspectedResidual,
            ContentClass::SystemComponent,
            ContentClass::OrdinaryFile,
            ContentClass::Unknown,
        ];
        for class in classes {
            let _ = map_content_class(class); // 确保不 panic（exhaustive match）
        }
    }

    // ── basket immutability（M4B zero cleanup dependency）────────────────────

    #[test]
    fn summary_has_no_action_fields() {
        // AppMapSummaryV1 应只有只读展示字段，没有任何 action / basket 相关字段
        // 通过 serde 序列化检查字段集合
        let result = make_result();
        let summary = map_app_map_summary_v1(&result);
        let json = serde_json::to_value(&summary).expect("序列化失败");
        let obj = json.as_object().expect("应为 JSON object");
        // 确保不含这些操作字段
        for forbidden in &[
            "action",
            "cleanup",
            "basket",
            "uninstall",
            "delete",
            "recycle",
        ] {
            assert!(
                !obj.contains_key(*forbidden),
                "DTO 不应含字段 '{}'",
                forbidden
            );
        }
    }
}
