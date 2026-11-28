# M4B WP6 规则验证修复记录

本轮从 [规则边界停止记录](./M4B_WP6_RULE_BOUNDARY_AUDIT.md) 的 `4fba06b` 检查点恢复，
修复其中可复现的词法校验缺口。**WP6 和完整 M4B 安全审查仍为 FAIL**；本记录不是规则
内容审核或产品验收。

## 改动

- 每条 include/exclude 必须以单个已允许 token 为根并包含下级组件。拒绝空组件、
  `.`/`..`、Windows 非法字符、ADS、额外 token、部分正则形式、结尾空格/点和保留设备名；
  在 include 的任意层级拒绝已列出的用户项目组件。排除路径必须是 include 的组件级后代。
- 新增 Rust TOML 解析入口，拒绝缺失字段、未知字段与未知枚举，再调用同一领域验证器。
  清单测试现在读取实际 `manifest.toml` 和规则文件并验证名称、ID、重复项、文件集合和
  当前词法约束，不再对手工复制的规则内容宣称 parity。
- 规则仍是只读描述；本轮没有接入 App Map、文件系统、Cleanup Basket、命令或执行器。

## 验证与限制

- 实施前运行 `cargo test -p rule-engine rejects_unsafe -j 1`：2 项失败，分别因绝对路径和
  exclude 穿越路径被接受；失败为预期的修复前证据。
- 修复后 `cargo test -p rule-engine -j 1`：37 passed，0 failed；
  `cargo clippy -p rule-engine --all-targets --all-features -j 1 -- -D warnings`：通过；
  `rustfmt --check --edition 2021 --config skip_children=true` 对本轮三个 Rust 文件：通过。
  测试使用合成字符串与仓库 TOML，没有访问真实用户数据。
- `cargo fmt --all --check` 失败：`ownership-engine`、`windows-integration` 等本轮未修改文件
  存在格式差异；不能将局部格式检查视为全仓库通过。
- 本次是词法校验，**不是** known-folder 可信解析、Windows 全 Unicode 大小写比较、最终路径
  身份、重解析点或展开后边界证明；没有实现 matcher，不得把校验结果用于实际文件归属。
  未来匹配必须使用 Windows 路径和身份语义，确保 exclude 不会因大小写或别名被绕过。
- `rules/application/schema.json`、schema/Rust parity、独立规则内容与来源审核、每条规则的
  positive/deceptive/boundary/Unicode fixture、额外高风险审查和性能测量尚缺。现有
  `native_tested` 字段是待核实声明，不因解析通过而成为实测证据；现有规则的清理措辞也
  不能作为安全处理许可。不得将现有 manifest 视为已经审核通过的 ruleset。
- 本轮未运行原生 App Map UI、屏幕阅读器或完整设计和安全矩阵；完整 M4B 的只读隔离、
  隐私、准确率和 native 证明仍需按里程碑完成。
