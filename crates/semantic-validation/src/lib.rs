//! Cross-crate, read-only validation of real scan output and semantic interpretation.
//!
//! This crate exists to preserve the dependency boundary: `scan-core` and
//! `ownership-engine` remain independent, while this validation-only workspace package can feed
//! scan output into semantic collection. It is not part of the desktop product surface.

#[cfg(windows)]
mod real_scan;

#[cfg(windows)]
pub use real_scan::{
    evaluate_real_scan_pipeline, RealScanPipelineQualityReport, SemanticPipelineOutcome,
};
