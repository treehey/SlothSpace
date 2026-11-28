//! Run all three read-only semantic validation layers.

use std::process::ExitCode;

use ownership_engine::fixtures::{
    evaluate_validation_cases, validation_cases, virtual_fixture_root,
};
use ownership_engine::pipeline_fixtures::{
    evaluate_scan_tree_pipeline_cases, scan_tree_pipeline_cases,
};

#[cfg(windows)]
use semantic_validation::evaluate_real_scan_pipeline;

#[cfg(windows)]
fn main() -> ExitCode {
    let rules_only = evaluate_validation_cases(&validation_cases(&virtual_fixture_root()));
    let scan_tree_pipeline = evaluate_scan_tree_pipeline_cases(&scan_tree_pipeline_cases());
    let real_scan_pipeline = evaluate_real_scan_pipeline();
    print!("rules_only\n{}", rules_only.render_text());
    print!("{}", scan_tree_pipeline.render_text());
    print!("{}", real_scan_pipeline.render_text());
    if rules_only.passes() && scan_tree_pipeline.passes() && real_scan_pipeline.passes() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

#[cfg(not(windows))]
fn main() -> ExitCode {
    print!("real_scan_pipeline\nstatus=skipped-non-windows\n");
    ExitCode::SUCCESS
}
