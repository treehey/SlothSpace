//! Shared cleanup risk vocabulary.

/// User-visible risk level. Color must never be the only representation.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum RiskLevel {
    /// Reviewed, regenerable data with reversible handling.
    Low,
    /// Some workflow impact or uncertain recovery.
    Medium,
    /// User data, privileged scope, or potentially irreversible impact.
    High,
    /// System/shared material that cannot be directly cleaned.
    Blocked,
}
