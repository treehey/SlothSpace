//! 应用归属规则（Application Ownership Rule）模型与验证（M4B WP6）。
//!
//! ## 设计原则
//!
//! - `ApplicationOwnershipRule` 与 `CleanupRule` **类型不互换**，不共享验证逻辑
//! - 规则只表达"某路径归属于某应用"，不表达"如何清理"
//! - 规则无 action authority：不产生 CleanupPlan、不调用 uninstall、不进 Cleanup Basket
//! - 每条规则必须声明 `user_data_handling`，缺失时 fail-closed
//! - 路径模式严格受限：只允许已审核的变量 token，不允许宽泛通配符
//! - 规则通过 TOML 版本化 ruleset 交付，不硬编码进二进制

use serde::Deserialize;
use std::collections::BTreeSet;

// ── 规则来源类型 ─────────────────────────────────────────────────────────────

/// 规则的归属来源类型。
///
/// 决定此规则如何作为证据贡献到 WP5 融合，不决定规则是否被应用。
#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Hash)]
pub enum OwnershipEvidenceClass {
    /// 路径明确由 registry 安装记录所在应用所有（窄路径）。
    RegistryInstalledPath,
    /// 路径由可识别的 portable 应用布局所有（无 registry 安装记录）。
    PortableLayout,
    /// 路径是开发工具的已知缓存（高置信度，可重建）。
    DeveloperCache,
    /// 路径是应用生成的临时文件（已知可丢弃）。
    TemporaryArtifact,
}

// ── 用户数据处理声明 ─────────────────────────────────────────────────────────

/// 规则覆盖路径对用户数据的处理声明（必填，缺失即拒绝）。
///
/// WP6 规定每条规则必须显式声明用户数据策略，
/// 防止作者遗忘或低估数据风险。
#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Hash)]
pub enum UserDataHandling {
    /// 路径明确不含用户数据（纯缓存/临时文件）。
    NoUserData,
    /// 路径可能含用户自定义配置（默认 keep，需独立确认）。
    MayContainUserSettings,
    /// 路径含用户创作内容（默认 keep，M4C 后才可操作）。
    ContainsUserContent,
}

// ── 审核元数据 ───────────────────────────────────────────────────────────────

/// 规则的审核元数据（来自 TOML `[review]` 块）。
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct OwnershipRuleReview {
    /// 审核者标识（邮箱或 GitHub handle）。
    pub reviewer: String,
    /// 审核日期（YYYY-MM-DD 格式字符串）。
    pub reviewed_date: String,
    /// 审核记录说明（用于解释审核依据或额外限制）。
    pub notes: String,
    /// 此规则是否经过 Windows 原生环境实测。
    pub native_tested: bool,
}

// ── 路径模式约束 ─────────────────────────────────────────────────────────────

/// 允许在路径模式中使用的变量 token 白名单。
///
/// 所有变量均为 Windows 标准环境变量，由 windows-integration adapter 解析；
/// rule-engine 只验证 token 名，不展开路径。
pub const ALLOWED_OWNERSHIP_TOKENS: &[&str] = &[
    "APPDATA",
    "LOCALAPPDATA",
    "PROGRAMDATA",
    "PROGRAMFILES",
    "PROGRAMFILES(X86)",
    "USERPROFILE",
];

// ── 规则主体 ─────────────────────────────────────────────────────────────────

/// 一条已解析的应用归属规则（来自 TOML ruleset）。
///
/// 此类型只表达"路径归属"，不表达"清理指令"。
/// 不得从 `CleanupRule` 转换，也不得转换为 `CleanupRule`。
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ApplicationOwnershipRule {
    /// 稳定 kebab-case 规则 ID（全局唯一）。
    pub id: String,
    /// 规则名称（展示用，不作身份）。
    pub name: String,
    /// 归属的应用名称（展示用）。
    pub application_name: String,
    /// 归属证据类型。
    pub evidence_class: OwnershipEvidenceClass,
    /// 路径 include 模式列表（窄路径，使用白名单 token）。
    pub include_paths: Vec<String>,
    /// 路径 exclude 模式列表（必须嵌套在某个 include 路径下）。
    pub exclude_paths: Vec<String>,
    /// 用户数据处理声明（必填）。
    pub user_data_handling: UserDataHandling,
    /// 审核元数据。
    pub review: OwnershipRuleReview,
    /// 简体中文说明（展示用，解释为何此路径属于该应用）。
    pub explanation_zh_cn: String,
    /// 英文说明。
    pub explanation_en_us: String,
}

// ── 经验证规则 ───────────────────────────────────────────────────────────────

/// 已通过全部验证的归属规则（只能通过 `validate_ownership_rule()` 获得）。
///
/// 此类型仅表示已通过当前词法校验；审核和路径展开后的身份、边界仍需单独验证。
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ValidatedOwnershipRule(ApplicationOwnershipRule);

impl ValidatedOwnershipRule {
    /// 访问经验证的规则内容。
    pub fn inner(&self) -> &ApplicationOwnershipRule {
        &self.0
    }

    /// 消费 wrapper 获取原始规则（仅用于测试）。
    #[cfg(test)]
    pub fn into_inner(self) -> ApplicationOwnershipRule {
        self.0
    }
}

// ── 验证错误 ─────────────────────────────────────────────────────────────────

/// 阻止规则进入 ruleset 的验证失败类型。
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum OwnershipRuleValidationError {
    /// 规则 ID 为空或不符合 kebab-case ASCII 格式。
    InvalidId,
    /// 规则名称为空。
    MissingName,
    /// 归属应用名称为空。
    MissingApplicationName,
    /// 没有任何 include 路径。
    MissingPath,
    /// 路径中使用了白名单以外的变量 token。
    DisallowedToken(String),
    /// 路径中有未闭合的 `%` 变量分隔符。
    MalformedToken(String),
    /// 路径中含有通配符（`*` 或 `?`）——WP6 不允许通配符匹配。
    WildcardNotAllowed(String),
    /// 路径直接覆盖了敏感根目录（如 `%APPDATA%` 本身）。
    SensitiveRootCovered(String),
    /// 路径覆盖了用户项目目录（如 `Documents`、`Desktop`）。
    UserProjectPath(String),
    /// exclude 路径不嵌套在任何 include 路径下。
    ExcludeOutsideInclude(String),
    /// 路径不符合受限 token 根和 Windows 组件语法。
    InvalidPathSyntax(String),
    /// 说明文字（zh_cn 或 en_us）为空。
    MissingExplanation,
    /// 审核者字段为空（未审核规则不能进入 ruleset）。
    MissingReviewer,
    /// 审核日期字段为空。
    MissingReviewDate,
}

/// TOML 解析失败或规则未通过领域验证。
#[derive(Debug)]
pub enum OwnershipRuleParseError {
    /// TOML 无效、字段缺失、未知字段或枚举不支持。
    InvalidToml(toml::de::Error),
    /// 规则语法或路径边界不符合当前校验要求。
    InvalidRule(Vec<OwnershipRuleValidationError>),
}

/// 解析并验证一条规则；不会读取文件、展开路径或授予操作权限。
pub fn parse_ownership_rule_toml(
    source: &str,
) -> Result<ValidatedOwnershipRule, OwnershipRuleParseError> {
    let rule = toml::from_str(source).map_err(OwnershipRuleParseError::InvalidToml)?;
    validate_ownership_rule(rule).map_err(OwnershipRuleParseError::InvalidRule)
}

// ── 验证函数 ─────────────────────────────────────────────────────────────────

/// 验证一条应用归属规则，返回已验证的 wrapper 或全部验证失败列表。
///
/// 所有检查均 fail-closed：任何歧义情况返回错误，不猜测意图。
pub fn validate_ownership_rule(
    rule: ApplicationOwnershipRule,
) -> Result<ValidatedOwnershipRule, Vec<OwnershipRuleValidationError>> {
    let mut errors = Vec::new();

    // ── ID 格式 ──────────────────────────────────────────────────────────────
    if rule.id.is_empty()
        || rule
            .id
            .chars()
            .any(|c| !(c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'))
    {
        errors.push(OwnershipRuleValidationError::InvalidId);
    }

    // ── 名称与应用名 ──────────────────────────────────────────────────────────
    if rule.name.trim().is_empty() {
        errors.push(OwnershipRuleValidationError::MissingName);
    }
    if rule.application_name.trim().is_empty() {
        errors.push(OwnershipRuleValidationError::MissingApplicationName);
    }

    // ── include 路径 ──────────────────────────────────────────────────────────
    if rule.include_paths.is_empty() {
        errors.push(OwnershipRuleValidationError::MissingPath);
    }

    for path in &rule.include_paths {
        validate_path_tokens(path, &mut errors);
        check_path_syntax(path, &mut errors);
        check_wildcards(path, &mut errors);
        check_sensitive_root(path, &mut errors);
        check_user_project(path, &mut errors);
    }

    // ── exclude 路径 ──────────────────────────────────────────────────────────
    let normalized_includes: Vec<String> = rule
        .include_paths
        .iter()
        .map(|p| normalize_path(p))
        .collect();

    for exc in &rule.exclude_paths {
        validate_path_tokens(exc, &mut errors);
        check_path_syntax(exc, &mut errors);
        check_wildcards(exc, &mut errors);
        let normalized_exc = normalize_path(exc);
        if !normalized_includes.iter().any(|inc| {
            normalized_exc
                .strip_prefix(inc.as_str())
                .is_some_and(|rem| rem.starts_with('/'))
        }) {
            errors.push(OwnershipRuleValidationError::ExcludeOutsideInclude(
                exc.clone(),
            ));
        }
    }

    // ── 说明文字 ──────────────────────────────────────────────────────────────
    if rule.explanation_zh_cn.trim().is_empty() || rule.explanation_en_us.trim().is_empty() {
        errors.push(OwnershipRuleValidationError::MissingExplanation);
    }

    // ── 审核元数据 ────────────────────────────────────────────────────────────
    if rule.review.reviewer.trim().is_empty() {
        errors.push(OwnershipRuleValidationError::MissingReviewer);
    }
    if rule.review.reviewed_date.trim().is_empty() {
        errors.push(OwnershipRuleValidationError::MissingReviewDate);
    }

    if errors.is_empty() {
        Ok(ValidatedOwnershipRule(rule))
    } else {
        Err(errors)
    }
}

// ── 内部工具函数 ──────────────────────────────────────────────────────────────

fn validate_path_tokens(path: &str, errors: &mut Vec<OwnershipRuleValidationError>) {
    match extract_tokens(path) {
        Some(tokens) => {
            for tok in tokens {
                if !ALLOWED_OWNERSHIP_TOKENS.contains(&tok.as_str()) {
                    errors.push(OwnershipRuleValidationError::DisallowedToken(tok));
                }
            }
        }
        None => errors.push(OwnershipRuleValidationError::MalformedToken(
            path.to_string(),
        )),
    }
}

fn check_wildcards(path: &str, errors: &mut Vec<OwnershipRuleValidationError>) {
    if path.contains('*') || path.contains('?') {
        errors.push(OwnershipRuleValidationError::WildcardNotAllowed(
            path.to_string(),
        ));
    }
}

fn check_sensitive_root(path: &str, errors: &mut Vec<OwnershipRuleValidationError>) {
    let n = normalize_path(path);
    if matches!(
        n.as_str(),
        "%APPDATA%"
            | "%LOCALAPPDATA%"
            | "%USERPROFILE%"
            | "%PROGRAMDATA%"
            | "%PROGRAMFILES%"
            | "%PROGRAMFILES(X86)%"
    ) {
        errors.push(OwnershipRuleValidationError::SensitiveRootCovered(
            path.to_string(),
        ));
    }
}

fn check_user_project(path: &str, errors: &mut Vec<OwnershipRuleValidationError>) {
    let n = normalize_path(path);
    if n.split('/').skip(1).any(is_project_component) {
        errors.push(OwnershipRuleValidationError::UserProjectPath(
            path.to_string(),
        ));
    }
}

pub(super) fn is_project_component(component: &str) -> bool {
    const PROTECTED: &[&str] = &[
        "DOCUMENTS",
        "DESKTOP",
        "PICTURES",
        "VIDEOS",
        "PROJECTS",
        "DOWNLOADS",
    ];
    PROTECTED.contains(&component.to_ascii_uppercase().as_str())
}

/// Only a single allowlisted root token followed by ordinary Windows components is accepted.
/// This is lexical validation, not filesystem identity or reparse-point containment.
fn check_path_syntax(path: &str, errors: &mut Vec<OwnershipRuleValidationError>) {
    let normalized = path.replace('\\', "/");
    let mut parts = normalized.split('/');
    let root = parts.next().unwrap_or_default();
    let root_upper = root.to_ascii_uppercase();
    let root_ok = root_upper
        .strip_prefix('%')
        .and_then(|s| s.strip_suffix('%'))
        .is_some_and(|token| ALLOWED_OWNERSHIP_TOKENS.contains(&token));
    let mut count = 0;
    let components_ok = parts.all(|part| {
        count += 1;
        valid_windows_component(part)
    });
    if !root_ok || count == 0 || !components_ok || normalized.encode_utf16().count() > 4096 {
        errors.push(OwnershipRuleValidationError::InvalidPathSyntax(
            path.to_string(),
        ));
    }
}

pub(super) fn valid_windows_component(part: &str) -> bool {
    if part.is_empty()
        || part.ends_with(['.', ' '])
        || part.encode_utf16().count() > 255
        || part
            .chars()
            .any(|c| c.is_control() || "<>:\"|?*%[]{}()+^$".contains(c))
    {
        return false;
    }
    let stem = part
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase();
    if stem.ends_with(' ') {
        return false;
    }
    if matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL") {
        return false;
    }
    for prefix in ["COM", "LPT"] {
        if let Some(suffix) = stem.strip_prefix(prefix) {
            if matches!(
                suffix,
                "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            ) {
                return false;
            }
        }
    }
    true
}

/// 提取路径中的 `%TOKEN%` 变量名（大写）。返回 None 表示格式错误。
fn extract_tokens(path: &str) -> Option<Vec<String>> {
    let mut tokens = Vec::new();
    let mut rest = path;
    while let Some(start) = rest.find('%') {
        rest = &rest[start + 1..];
        let end = rest.find('%')?;
        if end == 0 {
            return None; // `%%` 无效
        }
        tokens.push(rest[..end].to_uppercase());
        rest = &rest[end + 1..];
    }
    Some(tokens)
}

fn normalize_path(path: &str) -> String {
    path.replace('\\', "/")
        .trim_end_matches('/')
        .to_ascii_uppercase()
}

// ── Ruleset 清单 ─────────────────────────────────────────────────────────────

/// Ruleset 清单（来自 ruleset manifest TOML）。
///
/// 记录该 ruleset 的版本、schema 版本和包含的规则 ID 列表，
/// 确保规则 ID 与文件列表保持 parity。
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct OwnershipRulesetManifest {
    /// Ruleset 版本（SemVer 字符串）。
    pub version: String,
    /// Schema 版本（用于检测 TOML 解析与 Rust 类型的漂移）。
    pub schema_version: u32,
    /// 此 ruleset 包含的规则 ID 列表（有序）。
    pub rule_ids: Vec<String>,
}

/// 清单解析和验证错误，不包含清单原文或本地路径。
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OwnershipManifestError {
    /// 输入超过清单大小限制。
    InputTooLarge,
    /// TOML 语法错误、缺字段或含未知字段。
    InvalidToml,
    /// 不支持的 schema 版本。
    UnsupportedSchema,
    /// 版本不是支持的数字型 major.minor.patch。
    InvalidVersion,
    /// 超过已审核规则数量上限。
    TooManyRules,
    /// ID 格式无效或有重复。
    InvalidRuleIds,
}

/// 通过清单语法和数量检查的有序规则 ID；不表示规则本身已审核。
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ValidatedOwnershipManifest(OwnershipRulesetManifest);

impl ValidatedOwnershipManifest {
    /// 获取经过检查的清单；它不授予文件或清理权限。
    pub fn inner(&self) -> &OwnershipRulesetManifest {
        &self.0
    }
}

/// 解析并检查有界清单；不读取文件，也不自动启用规则。
pub fn parse_ownership_manifest_toml(
    source: &str,
) -> Result<ValidatedOwnershipManifest, OwnershipManifestError> {
    if source.len() > 32 * 1024 {
        return Err(OwnershipManifestError::InputTooLarge);
    }
    let manifest: OwnershipRulesetManifest =
        toml::from_str(source).map_err(|_| OwnershipManifestError::InvalidToml)?;
    if manifest.schema_version != 1 {
        return Err(OwnershipManifestError::UnsupportedSchema);
    }
    let parts: Vec<_> = manifest.version.split('.').collect();
    if parts.len() != 3
        || parts.iter().any(|part| {
            part.is_empty()
                || (part.len() > 1 && part.starts_with('0'))
                || !part.bytes().all(|byte| byte.is_ascii_digit())
                || part.parse::<u64>().is_err()
        })
    {
        return Err(OwnershipManifestError::InvalidVersion);
    }
    if manifest.rule_ids.len() > 8 {
        return Err(OwnershipManifestError::TooManyRules);
    }
    let mut unique = BTreeSet::new();
    for id in &manifest.rule_ids {
        if !is_reverse_domain_id(id) || !unique.insert(id) {
            return Err(OwnershipManifestError::InvalidRuleIds);
        }
    }
    Ok(ValidatedOwnershipManifest(manifest))
}

pub(super) fn is_reverse_domain_id(id: &str) -> bool {
    id.len() <= 128
        && id.contains('.')
        && !id.split('.').any(|segment| {
            segment.is_empty()
                || segment.split('-').any(|part| {
                    part.is_empty()
                        || !part
                            .bytes()
                            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
                })
        })
}

impl OwnershipRulesetManifest {
    /// 验证清单是否与提供的规则集合一致（parity 检查）。
    ///
    /// 返回在清单中列出但规则集合中缺失的 ID 列表。
    pub fn missing_rules<'a>(&'a self, available_ids: &BTreeSet<String>) -> Vec<&'a str> {
        self.rule_ids
            .iter()
            .filter(|id| !available_ids.contains(id.as_str()))
            .map(|s| s.as_str())
            .collect()
    }

    /// 验证规则集合中是否有清单未列出的 ID（孤立规则检查）。
    pub fn orphan_rules<'a>(&self, available_ids: impl Iterator<Item = &'a str>) -> Vec<&'a str> {
        let listed: BTreeSet<&str> = self.rule_ids.iter().map(|s| s.as_str()).collect();
        available_ids.filter(|id| !listed.contains(id)).collect()
    }
}

// ── 测试 ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    fn valid_rule() -> ApplicationOwnershipRule {
        ApplicationOwnershipRule {
            id: "chrome-user-data".to_string(),
            name: "Google Chrome 用户数据".to_string(),
            application_name: "Google Chrome".to_string(),
            evidence_class: OwnershipEvidenceClass::RegistryInstalledPath,
            include_paths: vec!["%LOCALAPPDATA%/Google/Chrome/User Data".to_string()],
            exclude_paths: vec!["%LOCALAPPDATA%/Google/Chrome/User Data/Default/Cache".to_string()],
            user_data_handling: UserDataHandling::ContainsUserContent,
            review: OwnershipRuleReview {
                reviewer: "slothspace-team".to_string(),
                reviewed_date: "2026-10-01".to_string(),
                notes: "Chrome 用户数据目录包含书签、历史记录和已保存密码。".to_string(),
                native_tested: true,
            },
            explanation_zh_cn: "此目录归属于 Google Chrome，包含用户的浏览器数据。".to_string(),
            explanation_en_us:
                "This directory belongs to Google Chrome and contains browser user data."
                    .to_string(),
        }
    }

    fn cache_rule() -> ApplicationOwnershipRule {
        ApplicationOwnershipRule {
            id: "chrome-cache".to_string(),
            name: "Google Chrome 缓存".to_string(),
            application_name: "Google Chrome".to_string(),
            evidence_class: OwnershipEvidenceClass::RegistryInstalledPath,
            include_paths: vec!["%LOCALAPPDATA%/Google/Chrome/User Data/Default/Cache".to_string()],
            exclude_paths: vec![],
            user_data_handling: UserDataHandling::NoUserData,
            review: OwnershipRuleReview {
                reviewer: "slothspace-team".to_string(),
                reviewed_date: "2026-10-01".to_string(),
                notes: "Chrome 网页缓存，可安全清理。".to_string(),
                native_tested: true,
            },
            explanation_zh_cn: "Google Chrome 的网页缓存，浏览器可自动重建。".to_string(),
            explanation_en_us:
                "Google Chrome web cache, can be rebuilt automatically by the browser.".to_string(),
        }
    }

    #[test]
    fn rejects_unsafe_include_path_forms() {
        let paths = [
            "C:/fixture/private/file",
            "//server/share/file",
            "%LOCALAPPDATA%/Vendor/Cache/../../Documents/fixture",
            "%USERPROFILE%/Documents/Project/file",
            "%USERPROFILE%/dOcUmEnTs/Project/file",
            "%LOCALAPPDATA%/Vendor/Cache/file:stream",
            "%LOCALAPPDATA%/Vendor/Cache/[abc]",
            "%LOCALAPPDATA%/Vendor/Cache/%APPDATA%/nested",
            "%LOCALAPPDATA%/Vendor//Cache",
            "%LOCALAPPDATA%/Vendor/Cache/.. ",
            "%LOCALAPPDATA%/Vendor/Cache/CON.txt",
            "%LOCALAPPDATA%/Vendor/Cache/CON .txt",
            "%LOCALAPPDATA%/Vendor/Cache/COM¹.log",
            "%LOCALAPPDATA%/Vendor/Cache/invalid\nname",
            "%PROGRAMFILES%",
        ];
        for path in paths {
            let mut rule = cache_rule();
            rule.include_paths = vec![path.into()];
            assert!(validate_ownership_rule(rule).is_err(), "accepted {path}");
        }
    }

    #[test]
    fn rejects_unsafe_excludes_even_if_they_share_a_prefix() {
        for path in [
            "",
            "%LOCALAPPDATA%/Chrome/Cache/../../Documents/fixture",
            "%LOCALAPPDATA%/Chrome/Cache/file:stream",
            "%LOCALAPPDATA%/Chrome/Cache/[abc]",
            "%LOCALAPPDATA%/Chrome/Cache ",
        ] {
            let mut rule = cache_rule();
            rule.include_paths = vec!["%LOCALAPPDATA%/Chrome/Cache".into()];
            rule.exclude_paths = vec![path.into()];
            assert!(
                validate_ownership_rule(rule).is_err(),
                "accepted exclude {path}"
            );
        }
    }

    #[test]
    fn accepts_narrow_unicode_paths_and_case_insensitive_exclude_boundary() {
        let mut rule = cache_rule();
        rule.include_paths = vec!["%localappdata%/厂商/缓存".into()];
        rule.exclude_paths = vec!["%LOCALAPPDATA%/厂商/缓存/保留".into()];
        assert!(validate_ownership_rule(rule).is_ok());
    }

    // ── 基本通过 ──────────────────────────────────────────────────────────────

    #[test]
    fn valid_user_data_rule_passes() {
        assert!(validate_ownership_rule(valid_rule()).is_ok());
    }

    #[test]
    fn valid_cache_rule_passes() {
        assert!(validate_ownership_rule(cache_rule()).is_ok());
    }

    #[test]
    fn validated_rule_inner_matches_input() {
        let rule = cache_rule();
        let validated = validate_ownership_rule(rule.clone()).unwrap();
        assert_eq!(validated.into_inner(), rule);
    }

    // ── ID 格式 ───────────────────────────────────────────────────────────────

    #[test]
    fn rejects_empty_id() {
        let mut rule = cache_rule();
        rule.id = String::new();
        let errors = validate_ownership_rule(rule).unwrap_err();
        assert!(errors
            .iter()
            .any(|e| matches!(e, OwnershipRuleValidationError::InvalidId)));
    }

    #[test]
    fn rejects_uppercase_id() {
        let mut rule = cache_rule();
        rule.id = "Chrome-Cache".to_string();
        let errors = validate_ownership_rule(rule).unwrap_err();
        assert!(errors
            .iter()
            .any(|e| matches!(e, OwnershipRuleValidationError::InvalidId)));
    }

    #[test]
    fn rejects_id_with_spaces() {
        let mut rule = cache_rule();
        rule.id = "chrome cache".to_string();
        let errors = validate_ownership_rule(rule).unwrap_err();
        assert!(errors
            .iter()
            .any(|e| matches!(e, OwnershipRuleValidationError::InvalidId)));
    }

    // ── 空字段 ────────────────────────────────────────────────────────────────

    #[test]
    fn rejects_empty_name() {
        let mut rule = cache_rule();
        rule.name = String::new();
        let errors = validate_ownership_rule(rule).unwrap_err();
        assert!(errors
            .iter()
            .any(|e| matches!(e, OwnershipRuleValidationError::MissingName)));
    }

    #[test]
    fn rejects_empty_application_name() {
        let mut rule = cache_rule();
        rule.application_name = String::new();
        let errors = validate_ownership_rule(rule).unwrap_err();
        assert!(errors
            .iter()
            .any(|e| matches!(e, OwnershipRuleValidationError::MissingApplicationName)));
    }

    #[test]
    fn rejects_empty_include_paths() {
        let mut rule = cache_rule();
        rule.include_paths = vec![];
        let errors = validate_ownership_rule(rule).unwrap_err();
        assert!(errors
            .iter()
            .any(|e| matches!(e, OwnershipRuleValidationError::MissingPath)));
    }

    // ── Token 校验 ────────────────────────────────────────────────────────────

    #[test]
    fn rejects_disallowed_token() {
        let mut rule = cache_rule();
        rule.include_paths = vec!["%SYSTEMROOT%/Temp/Chrome".to_string()];
        let errors = validate_ownership_rule(rule).unwrap_err();
        assert!(errors
            .iter()
            .any(|e| matches!(e, OwnershipRuleValidationError::DisallowedToken(_))));
    }

    #[test]
    fn rejects_malformed_token_unclosed() {
        let mut rule = cache_rule();
        rule.include_paths = vec!["%LOCALAPPDATA/Chrome/Cache".to_string()];
        let errors = validate_ownership_rule(rule).unwrap_err();
        assert!(errors
            .iter()
            .any(|e| matches!(e, OwnershipRuleValidationError::MalformedToken(_))));
    }

    #[test]
    fn rejects_empty_token_percent_percent() {
        let mut rule = cache_rule();
        rule.include_paths = vec!["%%/Chrome/Cache".to_string()];
        let errors = validate_ownership_rule(rule).unwrap_err();
        assert!(errors
            .iter()
            .any(|e| matches!(e, OwnershipRuleValidationError::MalformedToken(_))));
    }

    // ── 通配符 ────────────────────────────────────────────────────────────────

    #[test]
    fn rejects_wildcard_star() {
        let mut rule = cache_rule();
        rule.include_paths = vec!["%LOCALAPPDATA%/Chrome/Cache/*".to_string()];
        let errors = validate_ownership_rule(rule).unwrap_err();
        assert!(errors
            .iter()
            .any(|e| matches!(e, OwnershipRuleValidationError::WildcardNotAllowed(_))));
    }

    #[test]
    fn rejects_wildcard_question_mark() {
        let mut rule = cache_rule();
        rule.include_paths = vec!["%LOCALAPPDATA%/Chrome/Cache?".to_string()];
        let errors = validate_ownership_rule(rule).unwrap_err();
        assert!(errors
            .iter()
            .any(|e| matches!(e, OwnershipRuleValidationError::WildcardNotAllowed(_))));
    }

    // ── 敏感根目录 ────────────────────────────────────────────────────────────

    #[test]
    fn rejects_entire_appdata_root() {
        let mut rule = cache_rule();
        rule.include_paths = vec!["%APPDATA%".to_string()];
        let errors = validate_ownership_rule(rule).unwrap_err();
        assert!(errors
            .iter()
            .any(|e| matches!(e, OwnershipRuleValidationError::SensitiveRootCovered(_))));
    }

    #[test]
    fn rejects_entire_localappdata_root() {
        let mut rule = cache_rule();
        rule.include_paths = vec!["%LOCALAPPDATA%".to_string()];
        let errors = validate_ownership_rule(rule).unwrap_err();
        assert!(errors
            .iter()
            .any(|e| matches!(e, OwnershipRuleValidationError::SensitiveRootCovered(_))));
    }

    // ── 用户项目路径 ──────────────────────────────────────────────────────────

    #[test]
    fn rejects_documents_path() {
        let mut rule = cache_rule();
        rule.include_paths = vec!["%USERPROFILE%/Documents".to_string()];
        let errors = validate_ownership_rule(rule).unwrap_err();
        assert!(errors
            .iter()
            .any(|e| matches!(e, OwnershipRuleValidationError::UserProjectPath(_))));
    }

    #[test]
    fn rejects_downloads_path() {
        let mut rule = cache_rule();
        rule.include_paths = vec!["%USERPROFILE%/Downloads".to_string()];
        let errors = validate_ownership_rule(rule).unwrap_err();
        assert!(errors
            .iter()
            .any(|e| matches!(e, OwnershipRuleValidationError::UserProjectPath(_))));
    }

    // ── Exclude 路径嵌套 ──────────────────────────────────────────────────────

    #[test]
    fn rejects_exclude_outside_include() {
        let mut rule = cache_rule();
        rule.exclude_paths = vec!["%USERPROFILE%/Documents".to_string()];
        let errors = validate_ownership_rule(rule).unwrap_err();
        assert!(errors
            .iter()
            .any(|e| matches!(e, OwnershipRuleValidationError::ExcludeOutsideInclude(_))));
    }

    #[test]
    fn accepts_exclude_nested_under_include() {
        // valid_rule() 包含一个嵌套 exclude
        let result = validate_ownership_rule(valid_rule());
        assert!(
            result.is_ok(),
            "嵌套 exclude 应通过验证: {:?}",
            result.err()
        );
    }

    // ── 说明文字 ──────────────────────────────────────────────────────────────

    #[test]
    fn rejects_empty_explanation() {
        let mut rule = cache_rule();
        rule.explanation_zh_cn = String::new();
        let errors = validate_ownership_rule(rule).unwrap_err();
        assert!(errors
            .iter()
            .any(|e| matches!(e, OwnershipRuleValidationError::MissingExplanation)));
    }

    // ── 审核元数据 ────────────────────────────────────────────────────────────

    #[test]
    fn rejects_missing_reviewer() {
        let mut rule = cache_rule();
        rule.review.reviewer = String::new();
        let errors = validate_ownership_rule(rule).unwrap_err();
        assert!(errors
            .iter()
            .any(|e| matches!(e, OwnershipRuleValidationError::MissingReviewer)));
    }

    #[test]
    fn rejects_missing_review_date() {
        let mut rule = cache_rule();
        rule.review.reviewed_date = String::new();
        let errors = validate_ownership_rule(rule).unwrap_err();
        assert!(errors
            .iter()
            .any(|e| matches!(e, OwnershipRuleValidationError::MissingReviewDate)));
    }

    // ── 多重错误 ──────────────────────────────────────────────────────────────

    #[test]
    fn multiple_errors_all_reported() {
        let mut rule = cache_rule();
        rule.id = String::new();
        rule.name = String::new();
        rule.explanation_en_us = String::new();
        let errors = validate_ownership_rule(rule).unwrap_err();
        assert!(
            errors.len() >= 3,
            "应报告至少 3 个错误，实际: {}",
            errors.len()
        );
    }

    // ── Unicode 路径 ──────────────────────────────────────────────────────────

    #[test]
    fn accepts_unicode_in_explanation() {
        let mut rule = cache_rule();
        rule.explanation_zh_cn = "这是包含中文和表情符号 🦥 的说明。".to_string();
        assert!(validate_ownership_rule(rule).is_ok());
    }

    // ── Ruleset 清单 parity ───────────────────────────────────────────────────

    #[test]
    fn manifest_detects_missing_rules() {
        let manifest = OwnershipRulesetManifest {
            version: "0.1.0".to_string(),
            schema_version: 1,
            rule_ids: vec!["chrome-cache".to_string(), "missing-rule".to_string()],
        };
        let available: BTreeSet<String> = ["chrome-cache".to_string()].into_iter().collect();
        let missing = manifest.missing_rules(&available);
        assert_eq!(missing, vec!["missing-rule"]);
    }

    #[test]
    fn manifest_detects_orphan_rules() {
        let manifest = OwnershipRulesetManifest {
            version: "0.1.0".to_string(),
            schema_version: 1,
            rule_ids: vec!["chrome-cache".to_string()],
        };
        let available_ids = ["chrome-cache", "unlisted-rule"];
        let orphans = manifest.orphan_rules(available_ids.iter().copied());
        assert_eq!(orphans, vec!["unlisted-rule"]);
    }

    #[test]
    fn manifest_parity_passes_when_all_match() {
        let manifest = OwnershipRulesetManifest {
            version: "0.1.0".to_string(),
            schema_version: 1,
            rule_ids: vec!["chrome-cache".to_string()],
        };
        let available: BTreeSet<String> = ["chrome-cache".to_string()].into_iter().collect();
        assert!(manifest.missing_rules(&available).is_empty());
        let available_ids = ["chrome-cache"];
        assert!(manifest
            .orphan_rules(available_ids.iter().copied())
            .is_empty());
    }
}
