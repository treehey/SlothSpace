//! Conservative validation for community-contributed rules.

use crate::{CleanupRule, RiskLevel, RuleCategory};

const ALLOWED_VARIABLES: &[&str] = &[
    "APPDATA",
    "LOCALAPPDATA",
    "PROGRAMDATA",
    "PROGRAMFILES",
    "PROGRAMFILES(X86)",
    "TEMP",
    "USERPROFILE",
];

/// One review-blocking rule validation failure.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum RuleValidationError {
    /// Stable ID is empty or not lowercase kebab-case ASCII.
    InvalidId,
    /// Rule name is empty.
    MissingName,
    /// No included path is present.
    MissingPath,
    /// A path uses a variable outside the explicit whitelist.
    DisallowedVariable(String),
    /// A path contains an unmatched `%` variable delimiter.
    MalformedVariable(String),
    /// A wildcard is broad or recursive.
    BroadWildcard(String),
    /// The rule matches an entire sensitive root.
    SensitiveRoot(String),
    /// A known user-project location is included.
    UserProjectPath(String),
    /// One or more user-visible explanation fields are empty.
    MissingExplanation,
    /// An exclusion is not nested under any included path.
    ExcludeOutsideIncludedPath(String),
    /// Destructive cache handling does not use the Recycle Bin.
    CacheMustUseRecycleBin,
    /// User data is not marked high risk and retained by policy.
    UnsafeUserDataRule,
}

/// Validate a parsed rule without expanding paths or touching the host.
pub fn validate_rule(rule: &CleanupRule) -> Result<(), Vec<RuleValidationError>> {
    let mut errors = Vec::new();
    if rule.id.is_empty()
        || rule.id.chars().any(|character| {
            !(character.is_ascii_lowercase() || character.is_ascii_digit() || character == '-')
        })
    {
        errors.push(RuleValidationError::InvalidId);
    }
    if rule.name.trim().is_empty() {
        errors.push(RuleValidationError::MissingName);
    }
    if rule.matcher.paths.is_empty() {
        errors.push(RuleValidationError::MissingPath);
    }

    for path in &rule.matcher.paths {
        match extract_variables(path) {
            Some(variables) => {
                for variable in variables {
                    if !ALLOWED_VARIABLES.contains(&variable.as_str()) {
                        errors.push(RuleValidationError::DisallowedVariable(variable));
                    }
                }
            }
            None => errors.push(RuleValidationError::MalformedVariable(path.clone())),
        }
        if path.contains('*') || path.contains('?') {
            errors.push(RuleValidationError::BroadWildcard(path.clone()));
        }
        let normalized = path.replace('\\', "/").trim_end_matches('/').to_uppercase();
        if matches!(
            normalized.as_str(),
            "%APPDATA%" | "%LOCALAPPDATA%" | "%USERPROFILE%" | "%PROGRAMDATA%"
        ) {
            errors.push(RuleValidationError::SensitiveRoot(path.clone()));
        }
        if [
            "/DOCUMENTS",
            "/DESKTOP",
            "/PICTURES",
            "/VIDEOS",
            "/PROJECTS",
        ]
        .iter()
        .any(|suffix| normalized.ends_with(suffix))
        {
            errors.push(RuleValidationError::UserProjectPath(path.clone()));
        }
    }

    let normalized_includes = rule
        .matcher
        .paths
        .iter()
        .map(|path| normalize_pattern(path))
        .collect::<Vec<_>>();
    for exclude in &rule.matcher.exclude_paths {
        match extract_variables(exclude) {
            Some(variables) => {
                for variable in variables {
                    if !ALLOWED_VARIABLES.contains(&variable.as_str()) {
                        errors.push(RuleValidationError::DisallowedVariable(variable));
                    }
                }
            }
            None => errors.push(RuleValidationError::MalformedVariable(exclude.clone())),
        }
        if exclude.contains('*') || exclude.contains('?') {
            errors.push(RuleValidationError::BroadWildcard(exclude.clone()));
        }
        let normalized_exclude = normalize_pattern(exclude);
        if !normalized_includes.iter().any(|include| {
            normalized_exclude
                .strip_prefix(include)
                .is_some_and(|remainder| remainder.starts_with('/'))
        }) {
            errors.push(RuleValidationError::ExcludeOutsideIncludedPath(
                exclude.clone(),
            ));
        }
    }

    let explanation = &rule.explanation;
    if explanation.zh_cn.trim().is_empty()
        || explanation.en_us.trim().is_empty()
        || explanation.impact_zh_cn.trim().is_empty()
        || explanation.impact_en_us.trim().is_empty()
    {
        errors.push(RuleValidationError::MissingExplanation);
    }
    if rule.category == RuleCategory::RegenerableCache && !rule.cleanup.send_to_recycle_bin {
        errors.push(RuleValidationError::CacheMustUseRecycleBin);
    }
    if (rule.category == RuleCategory::UserData || rule.cleanup.contains_user_data)
        && rule.risk < RiskLevel::High
    {
        errors.push(RuleValidationError::UnsafeUserDataRule);
    }

    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

fn extract_variables(path: &str) -> Option<Vec<String>> {
    let mut variables = Vec::new();
    let mut remainder = path;
    while let Some(start) = remainder.find('%') {
        remainder = &remainder[start + 1..];
        let end = remainder.find('%')?;
        if end == 0 {
            return None;
        }
        variables.push(remainder[..end].to_uppercase());
        remainder = &remainder[end + 1..];
    }
    Some(variables)
}

fn normalize_pattern(path: &str) -> String {
    path.replace('\\', "/").trim_end_matches('/').to_uppercase()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CleanupDirective, LocalizedExplanation, RuleMatch};

    fn valid_rule() -> CleanupRule {
        CleanupRule {
            id: "example-cache".into(),
            name: "Example Cache".into(),
            category: RuleCategory::RegenerableCache,
            risk: RiskLevel::Low,
            matcher: RuleMatch {
                paths: vec!["%LOCALAPPDATA%/Example/Cache".into()],
                exclude_paths: vec!["%LOCALAPPDATA%/Example/Cache/Projects".into()],
            },
            cleanup: CleanupDirective {
                requires_app_closed: true,
                send_to_recycle_bin: true,
                contains_user_data: false,
                requires_admin: false,
            },
            explanation: LocalizedExplanation {
                zh_cn: "应用可重新生成缓存。".into(),
                en_us: "The application can regenerate this cache.".into(),
                impact_zh_cn: "首次打开可能较慢。".into(),
                impact_en_us: "The first launch may be slower.".into(),
            },
        }
    }

    #[test]
    fn accepts_a_narrow_explained_cache_rule() {
        assert_eq!(validate_rule(&valid_rule()), Ok(()));
    }

    #[test]
    fn rejects_entire_appdata_and_recursive_wildcards() {
        let mut rule = valid_rule();
        rule.matcher.paths = vec!["%APPDATA%".into(), "%LOCALAPPDATA%/**".into()];
        let errors = validate_rule(&rule).expect_err("unsafe rule must fail");

        assert!(errors
            .iter()
            .any(|error| matches!(error, RuleValidationError::SensitiveRoot(_))));
        assert!(errors
            .iter()
            .any(|error| matches!(error, RuleValidationError::BroadWildcard(_))));
    }

    #[test]
    fn rejects_unknown_and_unclosed_path_variables() {
        let mut rule = valid_rule();
        rule.matcher.paths = vec!["%SYSTEMROOT%/Temp".into(), "%LOCALAPPDATA/Cache".into()];
        let errors = validate_rule(&rule).expect_err("unsafe variables must fail");

        assert!(errors
            .iter()
            .any(|error| matches!(error, RuleValidationError::DisallowedVariable(_))));
        assert!(errors
            .iter()
            .any(|error| matches!(error, RuleValidationError::MalformedVariable(_))));
    }

    #[test]
    fn rejects_an_exclusion_that_does_not_narrow_an_included_path() {
        let mut rule = valid_rule();
        rule.matcher.exclude_paths = vec!["%USERPROFILE%/Documents".into()];
        let errors = validate_rule(&rule).expect_err("unrelated exclusion must fail");

        assert!(errors
            .iter()
            .any(|error| matches!(error, RuleValidationError::ExcludeOutsideIncludedPath(_))));
    }
}
