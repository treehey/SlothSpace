//! Run the deterministic pnpm and Cargo semantic validation quality gate.

use std::process::ExitCode;

use ownership_engine::fixtures::{
    evaluate_validation_cases, validation_cases, virtual_fixture_root,
};
use ownership_engine::pipeline_fixtures::{
    evaluate_scan_tree_pipeline_cases, scan_tree_pipeline_cases,
};

fn main() -> ExitCode {
    let cases = validation_cases(&virtual_fixture_root());
    let rules_only = evaluate_validation_cases(&cases);
    let scan_tree_pipeline = evaluate_scan_tree_pipeline_cases(&scan_tree_pipeline_cases());
    print!("rules_only\n{}", rules_only.render_text());
    print!("{}", scan_tree_pipeline.render_text());
    if rules_only.passes() && scan_tree_pipeline.passes() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
