//! Evidence values accepted by the ownership scorer.

use std::path::PathBuf;

/// Explainable evidence kinds, ordered by neither strength nor preference.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum OwnershipEvidenceKind {
    /// The candidate install location exactly covers the artifact.
    ExactInstallLocation,
    /// The artifact is under a broader candidate install location.
    ParentInstallLocation,
    /// A trusted uninstall executable is within the candidate directory.
    UninstallerInsideDirectory,
    /// The application's display icon is within the candidate directory.
    DisplayIconInsideDirectory,
    /// A Windows App Paths executable points into the candidate directory.
    AppPathExecutable,
    /// A Start menu shortcut resolves into the candidate directory.
    StartMenuShortcut,
    /// A currently running executable is within the candidate directory.
    RunningProcessExecutable,
    /// A file signature publisher matches the installed application publisher.
    PublisherSignatureMatch,
    /// A package manager identifier is an exact match.
    WingetExactMatch,
    /// A reviewed rule identifies application cache.
    KnownCacheRule,
    /// A reviewed rule identifies application-owned user data.
    KnownUserDataRule,
    /// A reviewed rule identifies a system path and therefore argues against app ownership.
    KnownSystemRule,
    /// Only a weak name similarity is available.
    NameSimilarity,
}

impl OwnershipEvidenceKind {
    /// Suggested baseline weight from the public ownership model.
    pub const fn default_score(self) -> f32 {
        match self {
            Self::ExactInstallLocation => 100.0,
            Self::ParentInstallLocation => 75.0,
            Self::UninstallerInsideDirectory => 90.0,
            Self::DisplayIconInsideDirectory | Self::WingetExactMatch => 85.0,
            Self::AppPathExecutable | Self::RunningProcessExecutable => 80.0,
            Self::StartMenuShortcut => 70.0,
            Self::PublisherSignatureMatch | Self::KnownCacheRule | Self::KnownUserDataRule => 60.0,
            Self::KnownSystemRule => 0.0,
            Self::NameSimilarity => 20.0,
        }
    }
}

/// One auditable reason connecting an artifact path to an application candidate.
#[derive(Clone, Debug, PartialEq)]
pub struct OwnershipEvidence {
    /// Kind of observation.
    pub kind: OwnershipEvidenceKind,
    /// Stable application identifier supplied by the catalog adapter.
    pub app_id: String,
    /// Artifact path for which this evidence was collected.
    pub path: PathBuf,
    /// Weight in the inclusive range 0–100.
    pub score: f32,
    /// Localizable, user-readable reason; never inferred from the score alone.
    pub explanation: String,
}

impl OwnershipEvidence {
    /// Construct evidence using the reviewed baseline weight for its kind.
    pub fn with_default_score(
        kind: OwnershipEvidenceKind,
        app_id: impl Into<String>,
        path: impl Into<PathBuf>,
        explanation: impl Into<String>,
    ) -> Self {
        Self {
            kind,
            app_id: app_id.into(),
            path: path.into(),
            score: kind.default_score(),
            explanation: explanation.into(),
        }
    }
}
