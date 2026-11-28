# M4B WP6 精确路径范围与候选研究

应用规则草案的 `include_scope` 现为必填：`Exact` 只接受组件数相同的字面路径，`Subtree`
沿用包含后代的行为；exclude 仍按组件边界排除自身及后代。缺失或未知值在 Rust 和 JSON Schema
中均拒绝，不再为新规则隐式选择范围。当前 manifest 为空，两个合成 fixture 已显式设置
`Subtree`；schema 由 Rust 类型重新生成。该草案尚未冻结或连接生产匹配。

对于已落入 include 的候选，若其组件包含当前保护列表中的 `Documents`、`Desktop`、`Pictures`、
`Videos`、`Projects` 或 `Downloads`，词法筛选在既有排除检查后返回 `Indeterminate`，不返回
`Potential`。这只是明确列举名称的保守保护，不能识别所有项目目录、语言或别名；`Excluded` 也
不是可删除的判断。非 ASCII 比较仍保持既有不确定性处理。

2026-11-04 复核发现，草案允许空 `exclude` 列表，与 M4 计划“禁止空 exclude”不一致。Rust 校验器现在对 Exact 和 Subtree 均拒绝空列表，生成的 JSON Schema 同样要求 1–64 项；回归测试先在旧行为上失败，再通过修复。现有排除规则还要求排除路径是 include 的后代：对真正的精确普通文件，这种排除不提供有意义的保护。合成测试中的文件后代仅用于验证词法机制，不是可审核的真实规则。精确文件规则的可表达性仍需解决，不能通过虚构占位排除项准入。

本次 `cargo test -p rule-engine -j 1 --quiet`：49 通过；`pnpm.cmd --filter @slothspace/rules test -- --maxWorkers=2`：3 通过；`cargo clippy -p rule-engine --all-targets --all-features -j 1 -- -D warnings`：通过。定向检查调用方显示该草案只由词法匹配、测试与基准消费，尚无桌面应用生产调用，也不提供清理或文件写入能力。规则审核、端到端设计和完整安全门槛仍未通过。

后续已解决上述词法表达缺口：Subtree 规则的排除项必须在包含目录下；Exact 规则的排除项必须处于至少一个精确目标的同一父目录下，且不得等于、包含或位于任何精确目标之下。匹配仍只接受精确目标；显式排除的相邻子树显示为 Excluded，不会由此扩大 include。此规则允许用真实的 profile 子目录表达排除，而不是虚构文件后代。该契约仅为词法筛选：类型、no-follow 根与节点身份、应用身份、评审和生产接线仍未验证；候选不进入 manifest。

Windows 11 x64：`cargo test -p rule-engine -j 1 --quiet` 50 通过，`pnpm.cmd --filter @slothspace/rules test -- --maxWorkers=2` 3 通过，规则包 all-features Clippy 通过。定向安全检查覆盖空排除、组件边界、目标与排除重叠及多个 include；没有新增文件操作或清理授权。完整 M4B 安全与设计审查仍未完成。

夹具覆盖检查现在拒绝用仅有 ASCII 大小写或分隔符差异的同一路径冒充不同覆盖类别；同类别中仍可保留大小写或分隔符变体。回归先在旧实现上失败，再验证修复；`cargo test -p rule-engine -j 1 --quiet` 51 通过，规则包 all-features Clippy 通过。此检查只能防止重复样本虚增类别，不能代替人工审核、真实应用身份验证或准确率评估。

对照 [VS Code 官方设置文档](https://code.visualstudio.com/docs/configure/settings)，整理了
[默认设置文件研究候选](../rules/application/candidates/vscode-default-settings.md)。内存合成测试
覆盖该路径形状、大小写、后代、同名前缀、Insiders、profile、Unicode 和穿越。它不是已选择的
规则；没有读取真实用户设置。精确文件规则与计划中 exclude 要求的关系、普通文件类型、身份和
审查证据仍需在准入前落实。

后续新增了尚未接入产品的 Windows 扫描节点身份复核基础，见
[扫描节点绑定说明](./M4B_SCAN_NODE_BINDING.md)。它不证明规则根来源或扫描世代，不能代替
规则审核、生产接线与 WP6 验收。

Windows PowerShell 验证：

- `cargo test -p rule-engine -j 1`：48 passed；包括缺失／未知 scope 拒绝、精确与子树边界、
  项目目录不确定、Unicode、生成 schema 一致性及合成候选。正式规则清单为空，相关实规则检查
  仍为空集。
- `cargo clippy -p rule-engine --all-targets --all-features -j 1 -- -D warnings`：通过。
- `pnpm.cmd --filter @slothspace/rules test -- --maxWorkers=2`：3 passed；包含结构 schema 测试。
- 首次新增精确范围测试因尚未实现字段而编译失败；补充类型与匹配后通过。schema 生成后的首次
  Prettier 检查失败，格式化生成的 JSON 后复查。

## 合成测量

`cargo run -p rule-engine -j 1 --quiet --example lexical_rule_benchmark`，Windows 11 build 26200 x64、
AMD Ryzen 9 7940HX、Rust 1.98.1、debug，两个范围各对 8／100／1,000 条合成规则连续测 5 次。
超过 8 条的合成规模按每清单最多 8 条分批，不表示正式规则集可以超过 8 条。编译包含 TOML 解析
和词法检查；匹配每条规则仅调用一次。Exact 使用目标本身，Subtree 使用一个子路径，两组输入
不同，不能直接归因比较。数字为微秒，中位数与最大值；5 个样本的 nearest-rank p95 等于最大值。

| 范围    | 规则数 | 编译中位数 / 最大值 | 匹配中位数 / 最大值 |
| ------- | -----: | ------------------: | ------------------: |
| Subtree |      8 |       4,602 / 5,089 |           126 / 138 |
| Subtree |    100 |     57,060 / 61,525 |       1,543 / 1,553 |
| Subtree |  1,000 |   563,579 / 566,305 |     15,502 / 15,773 |
| Exact   |      8 |       5,034 / 6,307 |           109 / 186 |
| Exact   |    100 |     56,404 / 59,011 |       1,409 / 1,465 |
| Exact   |  1,000 |   561,893 / 563,670 |     13,832 / 13,946 |

[原始数据](../benchmarks/results/m4b/2026-10-31/lexical-scope.jsonl)仅覆盖纯字符串操作，未测
真实文件、独立冷启动、其他设备或端到端性能，不构成产品速度承诺。

按 `slothspace-safety-audit` 做局部检查：修改只涉及未接入生产的纯规则草案、合成测试及文档，
没有新增文件系统、注册表、进程或清理操作。词法筛选不证明审核真实性、应用身份、文件类型、
根目录身份、重解析点边界或 Windows 全部 Unicode 等价关系。独立规则审核、真实 fixture、
准入与 UI／原生设计和安全门禁均未完成；WP6 与 M4B 仍未通过。
