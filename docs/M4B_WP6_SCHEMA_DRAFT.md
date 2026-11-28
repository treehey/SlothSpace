# M4B WP6 应用规则结构草案

本切片从 [M4_PLAN.md](./M4_PLAN.md) 第 4.6 节建立 `ApplicationRuleV1` 的结构形状：
规则及应用 ID、版本、根、include/exclude、证据、内容、关系、风险、用户数据、权限、
夹具和审核来源。类型不包含 action、命令或卸载字段；未知字段被拒绝。

`rules/application/schema.json` 从 Rust 类型生成，而不是人工维护第二份字段列表。
执行以下命令打印 schema；提交前把输出写入该文件，并运行 `cargo test -p rule-engine -j 1`：

```text
cargo run -p rule-engine --quiet --example export_application_schema --features application-schema
```

`schema_is_derived_from_the_rust_contract` 比较生成与提交的 JSON 值；规则包测试用 Ajv 对同一份
合成 TOML 验证必填字段、枚举和未知 action/command。清单 ID 也改为反向域名式，以符合计划；
选中规则为空，所以不存在需要迁移的正式规则。合成 fixture 不代表真实应用或审核结论。

**这是结构草案，不是完整验证器或通过的 WP6 契约。** JSON Schema 和反序列化本身可以接受
不安全路径、错误版本、空列表或虚构审核信息；不能把它们视为可匹配或已审核规则。尚须实现
有界 TOML 读取、版本和规则集一致性、根/token/include/exclude 语义验证、最终身份与重解析
点检查、四类 fixture 和独立审核后，才可讨论加载至 App Map。未新增该加载或匹配能力。

验证记录：`cargo test -p rule-engine -j 1` 41 passed；`pnpm.cmd --filter @slothspace/rules test -- --maxWorkers=2`
3 passed；`pnpm.cmd --filter @slothspace/rules typecheck` 通过。首次 Ajv 检查因未配置生成 schema
的 `uint32` 格式而失败，已添加有界格式验证；首次类型检查及 lint 暴露测试代码问题，已修复。
这些测试不覆盖真实 Windows 文件或最终设计、安全验收，M4B 仍未完成。
