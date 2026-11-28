# M4B WP6 规则词法检查

基于 [结构草案](./M4B_WP6_SCHEMA_DRAFT.md) 增加 `check_rule_v1`：它有界解析 TOML，要求规则
在已验证清单中且版本一致，检查 ID、列表数量、声明的 token 根、Windows 路径组件、include 和
exclude 的组件边界，并拒绝若干用户数据、共享组件与风险声明之间的明显矛盾。对外错误只返回
分类，不包含输入路径或完整规则。实际规则集一致性测试现调用同一检查入口；当前清单为空，
该测试没有实际规则的非空覆盖。

合成负例覆盖绝对路径、网络路径、宽根、路径穿越、项目目录、ADS、正则形式、重复根、排除前缀
欺骗、无效日期、缺少 fixture ID、过大输入与版本不匹配；另有 Unicode 路径的词法正例。
四个 fixture ID 的存在与不同，只是元数据检查，**不证明**这些 fixture 存在或满足 positive、
deceptive negative、boundary、Unicode 的要求；审核人和证据引用同样没有得到独立验证。

本检查不展开根，不读取文件系统，不比较最终 Windows 文件身份，不处理重解析点或 Windows 全
Unicode 大小写规则，不证明内容分类正确，也不将规则接入 App Map。`%INSTALLROOT%`、
`%PACKAGEROOT%`、`%PORTABLEROOT%` 和 `%SCANROOT%` 仅是受限语法，未来使用时必须绑定经验证
的当前 capability 并检查展开后的边界。任何词法通过都不构成 reviewed、匹配或清理许可。
自由文本的隐私与事实审查也仍未完成。WP6、M4B 设计及安全验收继续为 FAIL。

Windows PowerShell 上 `cargo test -p rule-engine -j 1` 为 43 passed，0 failed；
`cargo clippy -p rule-engine --all-targets --all-features -j 1 -- -D warnings` 与本轮修改的
Rust 文件 `rustfmt --check --edition 2021 --config skip_children=true` 均通过。测试没有访问
真实用户文件或执行状态变更。
