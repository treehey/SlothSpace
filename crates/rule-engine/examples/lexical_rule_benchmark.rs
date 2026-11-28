//! Reproducible synthetic lexical throughput measurement; not a filesystem benchmark.

use rule_engine::application_v1::{compile_lexical_rule, LexicalCandidate};
use rule_engine::parse_ownership_manifest_toml;
use std::hint::black_box;
use std::time::Instant;

const TEMPLATE: &str = include_str!("../../../rules/application/fixtures/contract-only.toml");
fn main() {
    for scope in ["Subtree", "Exact"] {
        for count in [8, 100, 1000] {
            let batches: Vec<_> = (0..count).collect::<Vec<_>>().chunks(8).map(|indices| {
            let ids = indices.iter().map(|i| format!("\"org.example.fixture.rule-{i}\"")).collect::<Vec<_>>().join(",");
            let manifest = parse_ownership_manifest_toml(&format!("schema_version = 1\nversion = \"0.1.1\"\nrule_ids = [{ids}]\n")).unwrap();
            let sources = indices.iter().map(|i| TEMPLATE
                .replace("org.example.fixture.cache", &format!("org.example.fixture.rule-{i}"))
                .replace("include_scope = \"Subtree\"", &format!("include_scope = \"{scope}\""))
                .replace("fixture_ids = [\"contract-only\"]", "fixture_ids = [\"positive\", \"negative\", \"boundary\", \"unicode\"]"))
                .collect::<Vec<_>>();
            (manifest, sources)
        }).collect();
            for sample in 1..=5 {
                let started = Instant::now();
                let mut compiled = Vec::with_capacity(count);
                for (manifest, sources) in &batches {
                    for source in sources {
                        compiled.push(compile_lexical_rule(source, manifest).unwrap());
                    }
                }
                let compile_us = started.elapsed().as_micros();
                let candidate = if scope == "Exact" {
                    "%LOCALAPPDATA%/FixtureVendor/FixtureApp/Cache"
                } else {
                    "%LOCALAPPDATA%/FixtureVendor/FixtureApp/Cache/item"
                };
                assert_eq!(
                    compiled[0].classify_tokenized(candidate),
                    LexicalCandidate::Potential
                );
                let started = Instant::now();
                for rule in &compiled {
                    black_box(rule.classify_tokenized(black_box(candidate)));
                }
                let match_us = started.elapsed().as_micros();
                println!("{{\"scope\":\"{scope}\",\"rules\":{count},\"sample\":{sample},\"compile_us\":{compile_us},\"match_us\":{match_us}}}");
            }
        }
    }
}
