//! Print the structural application rule schema derived from the Rust contract.

fn main() {
    let schema = schemars::schema_for!(rule_engine::application_v1::ApplicationRuleV1);
    println!("{}", serde_json::to_string_pretty(&schema).unwrap());
}
