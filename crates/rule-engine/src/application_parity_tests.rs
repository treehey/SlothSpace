//! Checks active manifest and lexical rule constraints, without asserting review or filesystem safety.

use crate::{
    application_v1::{check_rule_v1, compile_lexical_rule, verify_lexical_fixtures, FixtureCase},
    parse_ownership_manifest_toml, parse_ownership_rule_toml, OwnershipManifestError,
    ValidatedOwnershipManifest,
};
use std::{collections::BTreeSet, fs, path::PathBuf};

fn rules_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../rules/application")
}

fn manifest() -> ValidatedOwnershipManifest {
    let source = fs::read_to_string(rules_dir().join("manifest.toml")).unwrap();
    parse_ownership_manifest_toml(&source).expect("invalid manifest")
}

#[test]
fn actual_manifest_and_rule_files_have_exact_parity_and_parse() {
    let manifest = manifest();
    assert_eq!(manifest.inner().schema_version, 1);
    assert!(!manifest.inner().version.trim().is_empty());
    assert!(manifest.inner().rule_ids.len() <= 8);
    let listed: BTreeSet<_> = manifest.inner().rule_ids.iter().cloned().collect();
    assert_eq!(
        listed.len(),
        manifest.inner().rule_ids.len(),
        "duplicate manifest ID"
    );
    let mut files = BTreeSet::new();
    for entry in fs::read_dir(rules_dir()).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().and_then(|v| v.to_str()) != Some("toml")
            || path.file_name().and_then(|v| v.to_str()) == Some("manifest.toml")
        {
            continue;
        }
        let id = path.file_stem().unwrap().to_str().unwrap().to_owned();
        let source = fs::read_to_string(&path).unwrap();
        let rule = check_rule_v1(&source, &manifest).expect("invalid actual rule constraints");
        assert_eq!(rule.rule_id, id, "file name and rule ID differ");
        assert_eq!(rule.schema_version, manifest.inner().schema_version);
        assert_eq!(rule.ruleset_version, manifest.inner().version);
        let fixture_path = rules_dir().join("cases").join(format!("{id}.json"));
        let fixture_source = fs::read_to_string(fixture_path).expect("missing rule fixtures");
        let cases: Vec<FixtureCase> =
            serde_json::from_str(&fixture_source).expect("invalid rule fixtures");
        let compiled = compile_lexical_rule(&source, &manifest).expect("invalid rule");
        verify_lexical_fixtures(&compiled, &cases).expect("rule fixtures failed");
        assert!(files.insert(id));
    }
    assert_eq!(listed, files, "manifest and actual rule files differ");
}

#[test]
fn parser_rejects_actual_rule_with_missing_unknown_or_unsafe_fields() {
    let source = fs::read_to_string(rules_dir().join("deferred/chrome-user-cache.toml")).unwrap();
    assert!(parse_ownership_rule_toml(&source).is_ok());
    let missing = source.replace("user_data_handling = \"NoUserData\"", "");
    assert!(parse_ownership_rule_toml(&missing).is_err());
    let unknown = source.replacen("id = ", "unexpected_authority = true\nid = ", 1);
    assert!(parse_ownership_rule_toml(&unknown).is_err());
    let traversal = source.replace(
        "%LOCALAPPDATA%/Google/Chrome/User Data/Default/Cache",
        "%LOCALAPPDATA%/Google/../../Documents/fixture",
    );
    assert!(parse_ownership_rule_toml(&traversal).is_err());
}

#[test]
fn deferred_legacy_rules_are_not_in_the_active_manifest() {
    let manifest = manifest();
    let deferred = rules_dir().join("deferred");
    for id in ["chrome-user-cache", "vscode-extensions-cache"] {
        assert!(deferred.join(format!("{id}.toml")).is_file());
        assert!(!manifest.inner().rule_ids.iter().any(|listed| listed == id));
        assert!(!rules_dir().join(format!("{id}.toml")).exists());
    }
}

#[test]
fn manifest_parser_rejects_untrusted_metadata() {
    let make = |version: &str, schema: u32, ids: &str| {
        format!("schema_version = {schema}\nversion = \"{version}\"\nrule_ids = [{ids}]\n")
    };
    assert!(parse_ownership_manifest_toml(&make("0.1.0", 1, "")).is_ok());
    assert!(parse_ownership_manifest_toml(&make("0.1.0", 1, "\"org.example.rule-one\"")).is_ok());
    assert_eq!(
        parse_ownership_manifest_toml(&make("0.1.0", 2, "")),
        Err(OwnershipManifestError::UnsupportedSchema)
    );
    for version in ["1.2", "01.2.3", "1.2.3-alpha", "18446744073709551616.0.0"] {
        assert_eq!(
            parse_ownership_manifest_toml(&make(version, 1, "")),
            Err(OwnershipManifestError::InvalidVersion)
        );
    }
    for ids in [
        "\"../escape\"",
        "\"-bad\"",
        "\"a--b\"",
        "\"org.example.a\", \"org.example.a\"",
    ] {
        assert_eq!(
            parse_ownership_manifest_toml(&make("0.1.0", 1, ids)),
            Err(OwnershipManifestError::InvalidRuleIds)
        );
    }
    let nine = (0..9)
        .map(|i| format!("\"rule-{i}\""))
        .collect::<Vec<_>>()
        .join(",");
    assert_eq!(
        parse_ownership_manifest_toml(&make("0.1.0", 1, &nine)),
        Err(OwnershipManifestError::TooManyRules)
    );
    assert_eq!(
        parse_ownership_manifest_toml(&"x".repeat(32 * 1024 + 1)),
        Err(OwnershipManifestError::InputTooLarge)
    );
    assert_eq!(
        parse_ownership_manifest_toml(&(make("0.1.0", 1, "") + "extra = true\n")),
        Err(OwnershipManifestError::InvalidToml)
    );
}
