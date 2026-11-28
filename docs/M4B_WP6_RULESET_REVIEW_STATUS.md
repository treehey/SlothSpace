# M4B WP6 规则集准入状态

基线：`fca88c8`；本轮修改后规则清单版本为 `0.1.1`。**WP6 与 M4B 保持未完成，安全审查
结论为 FAIL。**

`M4_PLAN.md` 第 4.6 节要求稳定应用 ID、内容分类、风险、路径根、夹具和审核等字段。
此前 `chrome-user-cache` 和 `vscode-extensions-cache` 使用的旧格式缺少多项要求；文件中声称
的审核与 Windows 测试没有本轮可核对的独立证据，也没有证明四类必需夹具。两条历史材料
已移至 `rules/application/deferred/`，不再列入正式清单。它们保留原文供后续审核，目录说明
明确否定将原文当成实测或可清理许可。清单为空是当前证据状态，不是删去门槛或 WP6 PASS。

新增清单解析检查：输入大小上限 32 KiB，schema 版本为 1，版本采用数字型
`major.minor.patch`，最多八个规则。后续契约切片已将 ID 格式调整为非重复的 ASCII 反向域名式
标识；本记录对应的旧版清单检查原先使用 kebab-case。清单解析只验证
结构，不读取文件、不激活规则、不证明内容审核。未来加载器仍须拒绝清单外文件、逐条验证
完整正式格式与审核状态，并在不可用时报告结构化状态。

本轮只改动纯规则模型、仓库 TOML 和文档，没有新增文件、注册表、进程或清理操作入口。
静态检索生产路径未发现规则解析器或清单验证器的调用，仅有 `rule-engine` 导出和
`ownership-engine` 的注释；此检索不是端到端安全证明。

验证（Windows PowerShell，合成字符串及仓库文件）：

- `cargo test -p rule-engine -j 1`：39 passed，0 failed；包括待审文件不在清单、重复/越界
  ID、超量、版本、输入大小和未知字段。清单为空时文件集合一致性测试自然没有逐规则内容
  覆盖，不能用它证明实际规则质量。
- `cargo clippy -p rule-engine --all-targets --all-features -j 1 -- -D warnings`：通过。
- `pnpm.cmd --filter @slothspace/rules test -- --maxWorkers=2`：2 passed；这两项是既有 cleanup
  示例测试，不覆盖新的 application schema。

后续必须按计划完成正式 schema 和 Rust 单一权威一致性、受控根解析与 Windows 路径身份
边界、候选规则的四类夹具与独立审核、规则匹配与质量测量、UI 解释和完整设计/安全门槛。
旧格式解析入口仅有词法约束，不能作为正式 schema 或完成审核的替代。
