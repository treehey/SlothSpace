//! On-demand, scan-bound embedded Authenticode verification. No IPC or ownership policy.
//!
//! Results describe the local trust policy with network retrieval and revocation checking
//! disabled. They are neither malware judgments nor application identities.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime};

use fs_model::{FileIdentity, FileSystemNode, NodeType, ScanState};

use super::process_snapshot::process_image_path_key;

// Scan/final-handle paths may use the extended local-drive prefix. Other device/UNC
// forms still fail the literal executable-path validator after this exact prefix strip.
pub(crate) fn signature_path_key(path: &str) -> Option<String> {
    process_image_path_key(path.strip_prefix(r"\\?\").unwrap_or(path))
}

// A folded key locates/cache-indexes a candidate; it cannot prove that two differently cased
// directory entries are the same object on a per-directory case-sensitive Windows volume.
#[cfg(any(windows, test))]
pub(crate) fn same_signature_path(left: &std::path::Path, right: &std::path::Path) -> bool {
    let (Some(left), Some(right)) = (left.to_str(), right.to_str()) else {
        return false;
    };
    if signature_path_key(left).is_none() || signature_path_key(right).is_none() {
        return false;
    }
    let left = left
        .strip_prefix(r"\\?\")
        .unwrap_or(left)
        .replace('/', "\\");
    let right = right
        .strip_prefix(r"\\?\")
        .unwrap_or(right)
        .replace('/', "\\");
    left.as_bytes()[0].eq_ignore_ascii_case(&right.as_bytes()[0]) && left[1..] == right[1..]
}

/// Largest executable eligible for this initial on-demand verifier.
pub const MAX_SIGNATURE_FILE_BYTES: u64 = 64 * 1024 * 1024;
const MAX_REQUESTS: usize = 64;
const MAX_NATIVE_CALLS: usize = 8;
// Admission charge is the sum of candidate lengths, not measured provider disk I/O.
const MAX_HASH_BYTES: u64 = 128 * 1024 * 1024;
const CACHE_ENTRIES: usize = 4;
const CACHE_TTL: Duration = Duration::from_secs(30);
const ACTIVE_BUDGET: Duration = Duration::from_secs(3);
const POLICY_VERSION: u32 = 2;

/// Restricted certificate organization label, never an application/publisher identity.
/// Intentionally has no Debug/Serialize; IPC explicitly opts into the display string.
#[derive(Clone, Eq, PartialEq)]
pub struct SignerOrganization(String);
impl SignerOrganization {
    pub(crate) fn parse(value: &str) -> Option<Self> {
        if value.is_empty() || value.trim() != value || value.encode_utf16().count() > 128
            || value.chars().any(|c| c.is_control() || matches!(c,
                '\\' | '/' | ':' | '@' | '%' | '<' | '>' | '|' | '?' |
                '\u{061c}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}'))
        { return None; }
        Some(Self(value.into()))
    }
    /// Organization label copied from the accepted primary signer's leaf certificate.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// One atomic, file-version-bound observation. Organization is optional display metadata.
#[derive(Clone)]
pub struct SignatureProbeObservation {
    /// Result under the existing cache-only/no-revocation policy.
    pub status: EmbeddedSignatureStatus,
    /// Bounded organization attribute; absent for all non-accepted results.
    pub publisher_organization: Option<SignerOrganization>,
}

/// A local policy result for one embedded signature; not a safety or ownership verdict.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EmbeddedSignatureStatus {
    /// WinVerifyTrust returned exactly zero, without revocation/network retrieval.
    AcceptedLocalPolicy,
    /// No embedded signature was reported. Catalog signatures were not searched.
    NoEmbeddedSignature,
    /// The embedded digest did not match the file.
    DigestMismatch,
    /// Certificate time validation failed under local policy.
    Expired,
    /// Local trust chain/root validation failed.
    UntrustedChain,
    /// Local policy reported revocation or explicit distrust.
    Rejected,
    /// Other provider/policy failure, including offline or unsupported cases.
    Indeterminate,
}

/// Fixed failure categories. No paths, certificate strings or native error text.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SignatureProbeError {
    /// Incomplete, link, non-executable, missing identity/time or oversized scan node.
    Ineligible,
    /// File could not be opened read-only with stable sharing constraints.
    Unavailable,
    /// Final path, identity, size or timestamps differ from the scan/opened version.
    Changed,
    /// Explicit cancellation; no result/cache insertion is published.
    Cancelled,
    /// Fixed request, byte, call or cooperative active-time limit reached.
    Budget,
}

/// Rust-only target derived from a completed scan node, never a renderer-supplied path.
pub struct ScannedSignatureTarget {
    pub(crate) path: std::path::PathBuf,
    pub(crate) expected_final_path: std::path::PathBuf,
    pub(crate) path_key: String,
    pub(crate) identity: FileIdentity,
    pub(crate) size: u64,
    pub(crate) modified: SystemTime,
}

impl ScannedSignatureTarget {
    /// Validate a single completed regular executable observation before any file I/O.
    pub fn from_scan_node(node: &FileSystemNode) -> Result<Self, SignatureProbeError> {
        if node.node_type != NodeType::File
            || node.scan_state != ScanState::Complete
            || node.reparse_tag.is_some()
            || node.logical_size == 0
            || node.logical_size > MAX_SIGNATURE_FILE_BYTES
        {
            return Err(SignatureProbeError::Ineligible);
        }
        Ok(Self {
            path_key: node
                .path
                .to_str()
                .and_then(signature_path_key)
                .ok_or(SignatureProbeError::Ineligible)?,
            path: node.path.clone(),
            expected_final_path: node.path.clone(),
            identity: node.file_id.ok_or(SignatureProbeError::Ineligible)?,
            size: node.logical_size,
            modified: node.modified_at.ok_or(SignatureProbeError::Ineligible)?,
        })
    }

    /// Bind a scanned executable to the original handle-derived root of its current scan.
    ///
    /// The caller must establish that `node` and `anchor` belong to the same completed,
    /// current scan and must discard the target when its scan generation is retired.
    pub fn from_scan_node_with_root_anchor(
        node: &FileSystemNode,
        anchor: &crate::filesystem::ScanRootAnchor,
    ) -> Result<Self, SignatureProbeError> {
        let expected = anchor
            .expected_final_path(node)
            .ok_or(SignatureProbeError::Ineligible)?;
        if expected.to_str().and_then(signature_path_key).is_none() {
            return Err(SignatureProbeError::Ineligible);
        }
        let mut target = Self::from_scan_node(node)?;
        target.expected_final_path = expected;
        Ok(target)
    }
}

#[derive(Clone, Eq, PartialEq)]
pub(crate) struct SignatureFileVersion {
    pub(crate) identity: FileIdentity,
    pub(crate) size: u64,
    pub(crate) modified: SystemTime,
    pub(crate) change_ticks: i64,
}

struct CacheEntry {
    path_key: String,
    version: SignatureFileVersion,
    policy: u32,
    observed: Instant,
    observation: SignatureProbeObservation,
}

trait OpenedProbe {
    fn version(&self) -> &SignatureFileVersion;
    fn verify(&mut self) -> EmbeddedSignatureStatus;
    fn unchanged(&self) -> bool;
    fn organization(&self) -> Option<SignerOrganization> {
        None
    }
}

/// Bounded in-memory session for an application worker's on-demand signature requests.
///
/// Synchronous by design: callers must use their single bounded worker, retain it until
/// a native call returns, and never spawn replacement workers after cancellation.
/// The application service binds this session to one retained scan/catalog generation.
pub struct SignatureProbeSession {
    cache: VecDeque<CacheEntry>,
    requests: usize,
    native_calls: usize,
    hash_bytes: u64,
    spent: Duration,
}

impl Default for SignatureProbeSession {
    fn default() -> Self {
        Self {
            cache: VecDeque::new(),
            requests: 0,
            native_calls: 0,
            hash_bytes: 0,
            spent: Duration::ZERO,
        }
    }
}

impl SignatureProbeSession {
    /// Verify one eligible scan node using read-only no-follow handles and local policy.
    /// Cancellation/time limits are cooperative; an executing WinVerifyTrust is not interrupted.
    pub fn probe(
        &mut self,
        target: &ScannedSignatureTarget,
        cancelled: &AtomicBool,
    ) -> Result<EmbeddedSignatureStatus, SignatureProbeError> {
        self.probe_details(target, cancelled)
            .map(|observation| observation.status)
    }

    /// Verify and copy restricted signer metadata before the native trust state closes.
    pub fn probe_details(
        &mut self,
        target: &ScannedSignatureTarget,
        cancelled: &AtomicBool,
    ) -> Result<SignatureProbeObservation, SignatureProbeError> {
        #[cfg(windows)]
        {
            self.probe_observation_with(target, cancelled, || {
                crate::raw::OpenedSignatureFile::open(target)
            })
        }
        #[cfg(not(windows))]
        {
            let _ = target;
            if cancelled.load(Ordering::Relaxed) {
                Err(SignatureProbeError::Cancelled)
            } else {
                Err(SignatureProbeError::Unavailable)
            }
        }
    }

    #[cfg(test)]
    fn probe_with<P: OpenedProbe>(
        &mut self,
        target: &ScannedSignatureTarget,
        cancelled: &AtomicBool,
        open: impl FnOnce() -> Result<P, SignatureProbeError>,
    ) -> Result<EmbeddedSignatureStatus, SignatureProbeError> {
        self.probe_observation_with(target, cancelled, open)
            .map(|observation| observation.status)
    }

    fn probe_observation_with<P: OpenedProbe>(
        &mut self,
        target: &ScannedSignatureTarget,
        cancelled: &AtomicBool,
        open: impl FnOnce() -> Result<P, SignatureProbeError>,
    ) -> Result<SignatureProbeObservation, SignatureProbeError> {
        let started = Instant::now();
        let mut result = self.probe_inner(target, cancelled, started, open);
        self.spent = self.spent.saturating_add(started.elapsed());
        if let Err(error) = self.check(cancelled, Instant::now()) {
            result = Err(error);
        }
        if matches!(
            result,
            Err(SignatureProbeError::Cancelled | SignatureProbeError::Budget)
        ) {
            self.cache.clear();
        }
        result
    }

    fn check(&self, cancelled: &AtomicBool, started: Instant) -> Result<(), SignatureProbeError> {
        if cancelled.load(Ordering::Relaxed) {
            Err(SignatureProbeError::Cancelled)
        } else if self.spent.saturating_add(started.elapsed()) >= ACTIVE_BUDGET {
            Err(SignatureProbeError::Budget)
        } else {
            Ok(())
        }
    }

    fn probe_inner<P: OpenedProbe>(
        &mut self,
        target: &ScannedSignatureTarget,
        cancelled: &AtomicBool,
        started: Instant,
        open: impl FnOnce() -> Result<P, SignatureProbeError>,
    ) -> Result<SignatureProbeObservation, SignatureProbeError> {
        self.check(cancelled, started)?;
        if self.requests >= MAX_REQUESTS {
            return Err(SignatureProbeError::Budget);
        }
        self.requests += 1;
        let opened = open();
        self.check(cancelled, started)?;
        let mut opened = opened?;
        let version = opened.version().clone();
        if version.identity != target.identity
            || version.size != target.size
            || version.modified != target.modified
        {
            return Err(SignatureProbeError::Changed);
        }
        self.cache
            .retain(|entry| entry.observed.elapsed() < CACHE_TTL);
        if let Some(index) = self.cache.iter().position(|entry| {
            entry.path_key == target.path_key
                && entry.version == version
                && entry.policy == POLICY_VERSION
        }) {
            let entry = self.cache.remove(index).expect("index from cache");
            if !opened.unchanged() {
                return Err(SignatureProbeError::Changed);
            }
            self.check(cancelled, started)?;
            let observation = entry.observation.clone();
            self.cache.push_front(entry);
            return Ok(observation);
        }
        // Discard older versions of this path, including replacements that reuse its name.
        self.cache.retain(|entry| entry.path_key != target.path_key);
        if self.native_calls >= MAX_NATIVE_CALLS
            || self.hash_bytes.saturating_add(version.size) > MAX_HASH_BYTES
        {
            return Err(SignatureProbeError::Budget);
        }
        self.native_calls += 1;
        self.hash_bytes += version.size;
        let status = opened.verify();
        self.check(cancelled, started)?;
        let observation = SignatureProbeObservation {
            status,
            publisher_organization: if status == EmbeddedSignatureStatus::AcceptedLocalPolicy {
                opened.organization()
            } else {
                None
            },
        };
        if !opened.unchanged() {
            return Err(SignatureProbeError::Changed);
        }
        self.check(cancelled, started)?;
        // Errors/absence are results, but not cached: retry is still limited by call/byte budgets.
        if status == EmbeddedSignatureStatus::AcceptedLocalPolicy {
            self.cache.push_front(CacheEntry {
                path_key: target.path_key.clone(),
                version,
                policy: POLICY_VERSION,
                observed: Instant::now(),
                observation: observation.clone(),
            });
            self.cache.truncate(CACHE_ENTRIES);
        }
        Ok(observation)
    }
}

#[cfg(windows)]
impl OpenedProbe for crate::raw::OpenedSignatureFile {
    fn version(&self) -> &SignatureFileVersion {
        self.version()
    }
    fn verify(&mut self) -> EmbeddedSignatureStatus {
        self.verify()
    }
    fn unchanged(&self) -> bool {
        self.unchanged()
    }
    fn organization(&self) -> Option<SignerOrganization> {
        self.organization()
    }
}

#[cfg(test)]
mod tests;
