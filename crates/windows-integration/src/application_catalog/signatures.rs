//! Authenticode 数字签名验证 adapter（M4B WP4）。
//!
//! 对指定 executable/library 调用 WinVerifyTrust，返回信任状态和签名者信息。
//! 签名只作弱佐证，不作应用唯一身份。
//!
//! ## 约束
//!
//! - 不触发 UI（WTD_UI_NONE）
//! - 生产验证还必须设置 WTD_CACHE_ONLY_URL_RETRIEVAL；WTD_REVOKE_NONE 本身不保证不联网
//! - 本文件目前只有 fixture reader；真实扫描绑定验证器见 `signature_probe`
//! - 签名者名称不作身份（publisher ≠ product）
//! - 只返回已知信任状态，不猜测未知签名

use std::sync::atomic::{AtomicBool, Ordering};

// ── 信任状态 ─────────────────────────────────────────────────────────────────

/// WinVerifyTrust 返回的签名信任状态。
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Hash)]
pub enum SignatureTrustStatus {
    /// 有效的 Authenticode 签名，链到受信任根。
    Trusted,
    /// 签名存在但已撤销（证书或链中某一级）。
    Revoked,
    /// 签名已过期（不含时间戳）。
    Expired,
    /// 签名存在但链中断（CA 不受信任或证书丢失）。
    UntrustedRoot,
    /// 文件已被修改（签名哈希不匹配）。
    Tampered,
    /// 文件没有 Authenticode 签名。
    Unsigned,
    /// 验证过程出错（权限不足、格式错误等）。
    Error,
}

impl SignatureTrustStatus {
    /// 此状态是否表示可信签名（用于 Moderate 级别佐证门槛）。
    pub const fn is_trusted(self) -> bool {
        matches!(self, Self::Trusted)
    }
}

// ── 签名观察记录 ─────────────────────────────────────────────────────────────

/// 单个文件的 Authenticode 签名验证结果。
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SignatureObservation {
    /// 被验证文件的脱敏路径摘要（"父目录名 / 文件名"）。
    pub redacted_path: String,
    /// 信任状态。
    pub trust_status: SignatureTrustStatus,
    /// 签名者主题名称（不作身份，只供展示；可能本地化）。
    pub signer_subject: Option<String>,
    /// 签名时间戳（RFC 3339 字符串，若有的话）。
    pub timestamp: Option<String>,
    /// 证书颁发机构（CA）主题名称（展示用）。
    pub ca_subject: Option<String>,
}

impl SignatureObservation {
    /// 来源 provenance 标签。
    pub fn provenance_label(&self) -> &'static str {
        "authenticode-signature"
    }
}

// ── 采集问题 ─────────────────────────────────────────────────────────────────

/// 签名验证采集问题。
#[derive(Clone, Debug, Eq, PartialEq)]
#[allow(missing_docs)]
pub enum SignatureIssue {
    /// WinVerifyTrust API 不可用（不支持的平台）。
    ApiUnavailable,
    /// 文件已被删除或无法访问。
    FileNotAccessible { redacted_path: String },
    /// 验证超时（受控超时，不是永久阻塞）。
    Timeout { redacted_path: String },
    /// 枚举被取消。
    Cancelled,
}

/// 一批文件签名验证的完整结果。
#[derive(Clone, Debug)]
pub struct SignatureBatchObservation {
    /// 每个文件的签名验证结果。
    pub observations: Vec<SignatureObservation>,
    /// 批次中遇到的问题列表。
    pub issues: Vec<SignatureIssue>,
    /// 是否完整（无超时/访问失败）。
    pub is_complete: bool,
}

impl SignatureBatchObservation {
    /// 只返回受信任的签名（用于 WP5 融合的 Moderate 证据）。
    pub fn trusted_observations(&self) -> impl Iterator<Item = &SignatureObservation> {
        self.observations
            .iter()
            .filter(|o| o.trust_status.is_trusted())
    }
}

// ── 抽象 Reader trait ────────────────────────────────────────────────────────

/// Authenticode 签名验证抽象接口（生产 vs fixture 测试替代）。
pub trait SignatureReader: Send + Sync {
    /// 验证一批文件的 Authenticode 签名。
    ///
    /// 实现必须：
    /// - 使用 WTD_UI_NONE 不触发 UI
    /// - 生产实现同时设置 cache-only retrieval；WTD_REVOKE_NONE 本身不保证不联网
    /// - 每个文件独立失败，不影响批次中其他文件
    /// - 检查 cancellation 令牌
    fn verify_signatures(
        &self,
        redacted_paths: &[String],
        cancelled: &AtomicBool,
    ) -> SignatureBatchObservation;
}

// ── Fixture reader（测试用）──────────────────────────────────────────────────

/// 确定性签名验证 fixture reader（不调用 WinVerifyTrust）。
pub struct FixtureSignatureReader {
    /// 按脱敏路径到信任状态的映射。
    results: std::collections::BTreeMap<String, SignatureObservation>,
    issues: Vec<SignatureIssue>,
}

impl FixtureSignatureReader {
    /// 创建空的 fixture reader（所有查询返回 Unsigned）。
    pub fn empty() -> Self {
        Self {
            results: std::collections::BTreeMap::new(),
            issues: Vec::new(),
        }
    }

    /// 注册一个文件的签名验证结果。
    pub fn with_result(mut self, obs: SignatureObservation) -> Self {
        self.results.insert(obs.redacted_path.clone(), obs);
        self
    }

    /// 添加批次级问题。
    pub fn with_issue(mut self, issue: SignatureIssue) -> Self {
        self.issues.push(issue);
        self
    }
}

impl SignatureReader for FixtureSignatureReader {
    fn verify_signatures(
        &self,
        redacted_paths: &[String],
        cancelled: &AtomicBool,
    ) -> SignatureBatchObservation {
        if cancelled.load(Ordering::Relaxed) {
            return SignatureBatchObservation {
                observations: Vec::new(),
                issues: vec![SignatureIssue::Cancelled],
                is_complete: false,
            };
        }

        let mut observations = Vec::new();
        let mut issues = self.issues.clone();
        let mut is_complete = true;

        for path in redacted_paths {
            if cancelled.load(Ordering::Relaxed) {
                issues.push(SignatureIssue::Cancelled);
                is_complete = false;
                break;
            }
            if let Some(obs) = self.results.get(path) {
                observations.push(obs.clone());
            } else {
                // 未注册的路径返回 Unsigned（fixture 默认值）
                observations.push(SignatureObservation {
                    redacted_path: path.clone(),
                    trust_status: SignatureTrustStatus::Unsigned,
                    signer_subject: None,
                    timestamp: None,
                    ca_subject: None,
                });
            }
        }

        SignatureBatchObservation {
            observations,
            issues,
            is_complete,
        }
    }
}

// ── 测试 ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    fn trusted_obs(path: &str, signer: &str) -> SignatureObservation {
        SignatureObservation {
            redacted_path: path.to_string(),
            trust_status: SignatureTrustStatus::Trusted,
            signer_subject: Some(signer.to_string()),
            timestamp: Some("2024-01-01T00:00:00Z".to_string()),
            ca_subject: Some("DigiCert".to_string()),
        }
    }

    fn not_cancelled() -> AtomicBool {
        AtomicBool::new(false)
    }

    // ── 基本功能 ──────────────────────────────────────────────────────────────

    #[test]
    fn empty_paths_returns_empty_result() {
        let reader = FixtureSignatureReader::empty();
        let result = reader.verify_signatures(&[], &not_cancelled());
        assert!(result.observations.is_empty());
        assert!(result.is_complete);
    }

    #[test]
    fn unregistered_path_returns_unsigned() {
        let reader = FixtureSignatureReader::empty();
        let result =
            reader.verify_signatures(&["Program Files / app.exe".to_string()], &not_cancelled());
        assert_eq!(result.observations.len(), 1);
        assert_eq!(
            result.observations[0].trust_status,
            SignatureTrustStatus::Unsigned
        );
    }

    #[test]
    fn registered_trusted_signature_is_returned() {
        let reader = FixtureSignatureReader::empty()
            .with_result(trusted_obs("Apps / chrome.exe", "Google LLC"));
        let result = reader.verify_signatures(&["Apps / chrome.exe".to_string()], &not_cancelled());
        assert_eq!(
            result.observations[0].trust_status,
            SignatureTrustStatus::Trusted
        );
        assert_eq!(
            result.observations[0].signer_subject.as_deref(),
            Some("Google LLC")
        );
    }

    // ── trusted_observations 过滤 ─────────────────────────────────────────────

    #[test]
    fn only_trusted_observations_are_returned_by_filter() {
        let reader = FixtureSignatureReader::empty()
            .with_result(trusted_obs("Apps / chrome.exe", "Google LLC"))
            .with_result(SignatureObservation {
                redacted_path: "Apps / malware.exe".to_string(),
                trust_status: SignatureTrustStatus::Tampered,
                signer_subject: None,
                timestamp: None,
                ca_subject: None,
            });
        let result = reader.verify_signatures(
            &[
                "Apps / chrome.exe".to_string(),
                "Apps / malware.exe".to_string(),
            ],
            &not_cancelled(),
        );
        let trusted: Vec<_> = result.trusted_observations().collect();
        assert_eq!(trusted.len(), 1);
        assert_eq!(trusted[0].redacted_path, "Apps / chrome.exe");
    }

    // ── 取消 ──────────────────────────────────────────────────────────────────

    #[test]
    fn cancelled_returns_no_observations() {
        let reader =
            FixtureSignatureReader::empty().with_result(trusted_obs("Apps / app.exe", "Publisher"));
        let cancelled = AtomicBool::new(true);
        let result = reader.verify_signatures(&["Apps / app.exe".to_string()], &cancelled);
        assert!(result.observations.is_empty());
        assert!(result
            .issues
            .iter()
            .any(|i| matches!(i, SignatureIssue::Cancelled)));
    }

    // ── 各信任状态 ────────────────────────────────────────────────────────────

    #[test]
    fn trusted_status_is_trusted() {
        assert!(SignatureTrustStatus::Trusted.is_trusted());
    }

    #[test]
    fn non_trusted_statuses_are_not_trusted() {
        assert!(!SignatureTrustStatus::Revoked.is_trusted());
        assert!(!SignatureTrustStatus::Expired.is_trusted());
        assert!(!SignatureTrustStatus::UntrustedRoot.is_trusted());
        assert!(!SignatureTrustStatus::Tampered.is_trusted());
        assert!(!SignatureTrustStatus::Unsigned.is_trusted());
        assert!(!SignatureTrustStatus::Error.is_trusted());
    }

    // ── 批次部分失败 ──────────────────────────────────────────────────────────

    #[test]
    fn batch_issue_does_not_stop_other_files() {
        let reader = FixtureSignatureReader::empty()
            .with_result(trusted_obs("Apps / good.exe", "Publisher"))
            .with_issue(SignatureIssue::FileNotAccessible {
                redacted_path: "Apps / locked.dll".to_string(),
            });
        let result = reader.verify_signatures(&["Apps / good.exe".to_string()], &not_cancelled());
        // good.exe 仍有结果
        assert_eq!(result.observations.len(), 1);
        // 批次级 issue 也存在
        assert!(!result.issues.is_empty());
    }

    // ── provenance 标签 ───────────────────────────────────────────────────────

    #[test]
    fn provenance_label_is_fixed() {
        let obs = trusted_obs("Apps / app.exe", "Publisher");
        assert_eq!(obs.provenance_label(), "authenticode-signature");
    }
}
