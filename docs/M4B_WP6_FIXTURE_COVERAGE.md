# M4B WP6 规则夹具覆盖检查

本轮为词法筛选增加夹具核验。每条选中规则在自动测试中需要 `rules/application/cases/<rule_id>.json`，
文件中的 ID 集合必须与规则声明精确一致，不能重复，且至少覆盖 positive、deceptive negative、
boundary、Unicode 四类。测试会重放每个候选并比较预期词法结果；检查过程有数量和路径长度上限，
错误只返回类别，不返回候选路径。

[`lexical-rule.v1.toml`](../rules/application/fixtures/lexical-rule.v1.toml) 和
[`lexical-cases.v1.json`](../rules/application/fixtures/lexical-cases.v1.json) 是 8 项纯合成样例，
覆盖正常子路径、同前缀兄弟、排除、上级边界和 Unicode 不确定性；它们不在正式清单中，也不
代表真实应用规则或审核。测试还验证缺失、重复、未引用、误标与结果不符的夹具会失败。

当前正式清单仍为空，因此真实选中规则的覆盖检查是空集，**不构成规则集通过**。此机制只能
重放作者提供的预期，不能证明标签真实、负例充分、fixture 来源独立或应用内容可安全处理。
规则内容、隐私、证据链和高风险类别仍需独立审核；已扫描文件与根的身份、重解析点、最终路径
和 Windows 名称比较也没有接入。测试期间没有读取或修改真实用户文件。

Windows PowerShell 上：`cargo test -p rule-engine -j 1` 为 46 passed；
`cargo clippy -p rule-engine --all-targets --all-features -j 1 -- -D warnings` 通过；
`pnpm.cmd --filter @slothspace/rules test -- --maxWorkers=2` 为 3 passed。静态检索没有发现新核验
函数接入生产 App Map 或状态变更入口。完整 WP6 与 M4B 的设计、安全及原生验收仍未通过。
