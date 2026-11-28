# SlothSpace M4A Storage Explanation 报告

> 状态：**M4A 技术实现与受测原生 QA 已完成，保持 Experimental；M4 仍在进行。**
>
> 关闭提交：`ae974400daed64627f612caab752c1e238206e35`（`feat: close M4A storage explanation slice`）。此报告不是完整 M4 验收、公开发布或用户价值验证结论。

## 1. 目标与范围

M4A 是 M4 的第一个垂直切片。它验证“已完成的真实扫描结果能否被保守地解释为工作流存储语义，并以安全、
可审查的方式显示在 App Map”这条只读链路。首批覆盖 pnpm 与 Rust/Cargo，不将该范围收缩为产品的长期受众：
SlothSpace 仍面向所有 Windows 用户。

M4A 不等于完整 M4：它不建立 Windows 已安装/便携应用身份，不读取注册表、App Paths、快捷方式、进程或签名，
不执行官方卸载，也不提供缓存、设置或用户数据的操作入口。M4B 和 M4C 必须分别完成后，M4 才能关闭。

## 2. 已实现链路

1. `ownership-engine` 定义工作流主体、非独占语义 assignment、关系、数据类型、后果、证据、冲突、shared、
   user-data 与 Unknown；术语见 [CONTEXT.md](../CONTEXT.md)。
2. pnpm/Cargo `ScanTreeSemanticCollector` 只从当前扫描树和调用方明确提供的 known-root hint 收集事实；规则不读取
   用户 manifest、环境变量、注册表、链接目标或文件内容。
3. sidecar 仅在扫描 `Completed` 后以独立 `spawn_blocking` 工作；`Cancelled`、`Partial` 与 `Failed` 产生
   `Unavailable`，不产生可消费 assignment。任务 ID 与 stale 结果 fail-closed，第二次扫描不能显示第一次结果。
4. Rust V1 mapper 输出版本化、默认脱敏的 DTO，固定为 `experimental / inform_only / redacted`。原始路径、节点 ID、
   内部规则权重和可执行能力均不越过该边界。
5. feature `experimental-storage-explanation` 才注册 Summary 与按 subject 分页的 Details IPC；它们只读取一个已完成
   扫描的语义快照，不重新扫描、不读注册表/SQLite，也不接受路径、规则或动作参数。
6. `storageExplanationClient.ts` 对 IPC envelope、状态、ID 和分页数据作运行时校验；`AppMapView.tsx` 只消费校验后的
   只读结果，并始终显示 Experimental、Informational only、Redacted 和“关联大小不是可释放空间”。

完整协议、错误与脱敏规则见 [EXPERIMENTAL_SEMANTIC_IPC_V1.md](./EXPERIMENTAL_SEMANTIC_IPC_V1.md)，规则/夹具/
真实受控扫描边界见 [SEMANTIC_VALIDATION.md](./SEMANTIC_VALIDATION.md)。

## 3. 与 M3 Cleanup Basket 的隔离

M4A 没有从语义 assignment 到 `CleanupCandidate`、`CleanupPlan`、`ValidatedRecycleOperation`、SQLite 操作记录、
Recycle Bin 或卸载适配器的转换。查询 Summary、加载 Details、切换 App Map 或语义失败都不会改变候选项、草稿、
预演、确认、执行或复扫。该隔离是类型、Rust command surface、前端 runtime validation 和自动测试共同保证的，
不是仅靠 UI 隐藏按钮。

## 4. 自动化与协议证据

- 纯规则与 pipeline fixtures 覆盖 pnpm、Cargo、mixed、shared、user data、conflicting、incomplete、Unknown 与
  Unsupported 情况；M4A IPC golden 位于 `fixtures/ipc/semantic/v1/`。
- Rust mapper/sidecar/command 测试覆盖 Completed-only、task/subject 隔离、stale/not-found/active fail-closed、
  路径脱敏、十进制 `u64`、分页、缺失/未来字段和 InformOnly 不变量。
- TypeScript runtime/client 与组件测试拒绝非法协议数据，并验证语义查询不会改变 Cleanup Basket。
- 默认 Release feature 不注册 `debug_get_experimental_semantic_v1`；Storage Explanation 也保持 opt-in feature，
  不是稳定 API 或默认产品承诺。

## 5. 原生 QA 证据

受控原生窗口使用仓库拥有的 fixture，未执行 Cleanup Basket 最终动作、回收站操作、移动、删除、卸载或注册表修改。
本 checkpoint 保留下列经过命名、来源和视觉内容复核的截图：

| 覆盖                 | 证据                                                                                            |
| -------------------- | ----------------------------------------------------------------------------------------------- |
| 完成态 Space Map     | `output/storage-explanation-native-qa/20260729/01-scan-completed-space-map.png`                 |
| Cargo Details        | `output/storage-explanation-native-qa/20260729/02-storage-explanation-cargo-details.png`        |
| pnpm Details         | `output/storage-explanation-native-qa/20260729/03-storage-explanation-pnpm-details.png`         |
| Unknown              | `output/storage-explanation-native-qa/20260729/04-storage-explanation-unknown.png`              |
| 第二次扫描 Space Map | `output/storage-explanation-native-qa/20260729/05-second-scan-completed-space-map.png`          |
| 第二次扫描隔离       | `output/storage-explanation-native-qa/20260729/06-second-scan-storage-explanation-isolated.png` |
| 扫描中取消入口       | `output/storage-explanation-native-qa/20260729/07-cancel-scan-in-progress.png`                  |

先前的 `08-cancelled-storage-explanation-unavailable.png` 被 Cleanup Basket 遮挡，不能清楚证明 App Map 的
Unavailable 状态，未选为正式视觉证据。该状态仍由自动测试和既有 M3 原生取消证据覆盖；这是可接受的视觉
缺口，不得伪装成已取得的 M4A App Map Cancelled 截图。

`output/` 现在默认被 Git、Prettier 和 ESLint 忽略。上述七张截图是唯一以显式路径加入 checkpoint 的 M4A
输出；可再生成的扫描根、失败前诊断日志、SQLite smoke 数据库和重复/遮挡截图都不进入版本库。

M4A 的设计 QA 复核应覆盖 App Map 的真实 Ready/Unavailable/Failed 边界、深浅主题、减少动画、键盘、窗口
缩放、焦点、文本截断、脱敏路径与“无动作”表达。受测截图只证明记录中的 Windows、构建、fixture 和 viewport，
不代表 Windows 10、所有 DPI、读屏器或发布级支持矩阵。

## 6. 性能记录与限制

M4A 不声称扫描吞吐、完整峰值内存、UI 帧率或全部开发生态的性能。本 checkpoint 在 Windows 11 Home China
10.0.26200 x64、AMD Ryzen 9 7940HX（32 logical processors）、15.22 GiB 可见内存上，以 debug test build、
普通无 marker 文件和内存输入重新执行测量：

| completed nodes | collector |  rules | temporary node-clone struct lower bound |
| --------------: | --------: | -----: | --------------------------------------: |
|          10,000 |    214 ms |  48 ms |                                 2.88 MB |
|         100,000 |  2,165 ms | 421 ms |                                 28.8 MB |

复现命令：

```powershell
cargo test -p slothspace-desktop semantic_sidecar::tests::records_10k_and_100k_completed_scan_sidecar_costs -- --ignored --nocapture
```

同一环境重跑完整诊断 DTO 的受控 10,001-item mapping 为 registry lookup `0 ms`、outcome clone `20 ms`、
mapper `161 ms`、JSON serialization `378 ms`、JSON `9,181,870 bytes`。产品 UI 因此使用 Summary 加按 subject
分页 Details，而不是传输完整诊断结果。这些数字仅是指定 debug/build/fixture 条件下的局部成本，不能外推。

## 7. 当前范围、未证明价值与剩余风险

- 当前只支持受控 pnpm/Cargo 布局和明确 known-root hint；Docker、WSL、npm、Yarn、Python、Gradle 与自动发现
  不在范围内。
- Unknown、冲突和 shared 是保守结果，不是“垃圾”、独占归属或可释放空间。
- 尚未进行参与者任务测试；[USER_VALUE_TEST_PROTOCOL.md](./USER_VALUE_TEST_PROTOCOL.md) 仍为待招募材料，不能宣称
  用户价值已经验证。
- M4B Windows 应用归属和 M4C 官方卸载/内容处理均未开始；没有进入 M5 或 M6 的依据。
- Cancelled 的 App Map 视觉证据仍有上述缺口；Windows 10、125/150/200% DPI、读屏器与其他发布矩阵也未由
  M4A 覆盖。

## 8. 关闭门禁

本 checkpoint 需要同时满足：Rust format/test/clippy/release build、pnpm lint/typecheck/test/build/format、
feature build、V1 fixtures、默认 Release command surface、相对链接、文档一致性、`git diff --check` 和 staged
artifact 审查。具体命令与结果以本报告提交时的最终记录为准；任何未通过项都不能以“实验性”名义忽略。

| 门禁                                                                                      | 结果                                                                                                                                          |
| ----------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------- |
| `cargo fmt --all --check`                                                                 | PASS                                                                                                                                          |
| `cargo test --workspace --all-targets --no-fail-fast`                                     | PASS；显式隔离回收站集成测试保持 ignored，不以此冒充本次运行                                                                                  |
| `cargo clippy --workspace --all-targets --all-features -- -D warnings`                    | PASS                                                                                                                                          |
| `cargo build -p slothspace-desktop --release`                                             | PASS                                                                                                                                          |
| `cargo build -p slothspace-desktop --release --features experimental-storage-explanation` | PASS                                                                                                                                          |
| `cargo test -p slothspace-desktop --features experimental-storage-explanation`            | PASS，40 passed、2 explicit ignored helpers                                                                                                   |
| V1 golden mapper fixture test                                                             | PASS                                                                                                                                          |
| 默认 Release command surface                                                              | PASS：默认 feature source branch、默认 Release 构建和二进制字符串检查均未发现 debug semantic 或 Storage Explanation command                   |
| `pnpm lint` / `pnpm typecheck` / `pnpm test` / `pnpm build`                               | PASS；desktop Vitest 85 passed、1 explicit benchmark skipped                                                                                  |
| `pnpm format:check` / `git diff --check` / 相对链接                                       | PASS                                                                                                                                          |
| `slothspace-design-qa` 证据复核                                                           | PASS：复核真实原生 Cargo、pnpm、Unknown、second-scan 和 cancel-in-progress 截图；未覆盖的 DPI/读屏器/Cancelled App Map 视觉状态如实保留为限制 |

结论：**M4A 技术实现和受测原生 QA 可以关闭为 Experimental checkpoint；M4 保持进行中，下一步只能由 Sol 基于
本 checkpoint 规划 M4B/M4C。**
