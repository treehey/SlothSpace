//! Windows 应用归属领域模型。
//!
//! 本模块实现平台无关的应用主体、安装实例、证据和内容分类类型。
//! 不调用任何 Windows API，不依赖 Tauri 或 cleanup-engine。
//! 所有归属结论均为 `InformOnly`，不产生清理权限或自动建议。

pub mod classification;
pub mod evidence;
pub mod fusion;
pub mod identity;

pub use classification::{ApplicationAssessment, ContentClass, InformOnlyReason};
pub use evidence::{
    ApplicationEvidence, ApplicationEvidenceKind, ApplicationEvidenceStatus, EvidenceId,
    EvidenceStrength, ExplanationCode, RedactedPathRef,
};
pub use fusion::{
    fuse, CorrelatedSubject, FusionDiagnostic, FusionInput, FusionResult, PathSubjectAssignment,
};
pub use identity::{
    ApplicationInstallation, ApplicationInstallationId, ApplicationInstallationScope,
    ApplicationSubject, ApplicationSubjectId, ApplicationTechnology, CatalogGeneration,
    IdentityStability, InstallationState, StableIdSource,
};
