# M4B 真实安装主体签名端到端验证（2026-10-28）

本轮补齐上一轮 [按需查询报告](./M4B_SIGNATURE_QUERY_REPORT.md) 中缺失的真实安装主体 UI→IPC→Windows 验证正例，
并修复一处过期查询影响提前取消标记的竞态。完整 WP4/M4B 仍未验收，M4C/M5/M6 未开始。

报告按客户端日期 2026-10-28 归档；截图及执行主机日志记录日期为 2026-10-27。环境为 Windows 11 家庭中文版
`10.0.26200` x64、debug，HEAD `73bb30b`，沿用既有未提交工作。未修改用户所有的 `fixtures/application-ownership/`，
没有提交、推送、发布、启动/终止真实应用或修改安装文件/注册表。

## 真实界面证据

原生 Computer Use 初始化及重置重试均报 `failed to write kernel assets: 系统找不到指定的路径`。
因此本轮在 SlothSpace 中点击真实“选择文件夹”，由用户手动选择已确认的 Chrome 注册安装目录，随后自动操作应用内流程。
这是实际用户选择与生产扫描，不是预置扫描状态或测试目录注入。

观察到完整扫描：285 个节点、0 个问题，界面显示扫描 21ms。该时间仅描述此样本的扫描阶段，不包括归属来源或签名查询。
生产 App Map 返回 1 个 Google Chrome 主体和 10 个可查询文件，保留注册安装位置、App Paths 和快捷方式佐证。
安装关联大小为 509.65MiB 逻辑/467.33MiB 实际占用，仍不代表可释放空间。

从应用详情的 `chrome.exe` 行聚焦按钮并按 Enter，实际前端 client 发起签名 IPC，Rust 从保留扫描中选出目标、
核验身份并调用 WinVerifyTrust，界面显示“本地策略接受（未检查吊销）”。对应：

| 字段                     | 观察值                                                     |
| ------------------------ | ---------------------------------------------------------- |
| scan task                | `scan-00000001`                                            |
| catalog generation       | `1`                                                        |
| 扫描 node                | `3`                                                        |
| 文件长度                 | 4,720,792 bytes                                            |
| 固定签名状态             | `acceptedLocalPolicy`                                      |
| 查询前后 summary/details | 完整 JSON 比较一致，归属、强度、来源、字节和内容分类未变化 |

全过程没有 Playwright route、mock、store 写入、transport 替换或生产测试后门。读取 store 仅用于确认真实完成态任务；
正例通过界面按钮启动，其他边界检查通过真实 client/IPC 发起。签名仍只说明这个文件在当时本地策略下的结果，
没有在线吊销检查，不证明整应用可信、独占归属或可安全删除。

真实 IPC 负例/并发检查也通过：

- 先发送精确取消，再发相同 request 的查询，返回 `app-signature-cancelled`。
- catalog generation 加 1 与扫描外节点分别被拒绝，没有返回签名成功结果。
- 同一文件的 8 个并发请求中，4 个返回本地策略接受、4 个返回 `app-signature-busy`；没有为 Busy 自动重试。
  这是单次时序观察，不是并发吞吐或固定比例保证，也没有注入不可中断 WinTrust 故障。

实际 Tauri/WebView2 检查覆盖 1440×900 深色、1100×700/900×500 浅色、普通/减少动画、键盘 Enter/Tab，CDP DPR 1.25。
中/窄窗口没有横向溢出，查询按钮键盘焦点约 1.6 CSS px；截图已人工查看。结束时恢复原深色主题。
本轮没有改 UI，先前夹具覆盖的取消等待/失败/空/forced-colors 状态不冒充本轮真实数据状态。
真实 OS DPI、Narrator/NVDA、第二 Windows 环境仍未覆盖。

证据位于 `output/playwright/m4b-signature-native-e2e/`：

- `chrome-accepted-dark-1440.png`
- `chrome-accepted-light-1100.png`
- `chrome-accepted-light-900.png`

复现脚本为临时目录 `.playwright-cli/m4b-signature-native-e2e.txt`，需要先通过真实文件夹选择器完成扫描。
截图在取消竞态修复前采集；该修复不改变正例界面或协议，修复后重新运行原生服务链和自动测试。
收尾检查时，本轮 Tauri 及 1420/9223 监听均已结束，没有留下签名夹具或新增持续任务。

## 原生服务链测试

新增显式 ignored 的 `native_installed_application_signature_service_chain`，使用真实注册表中的窄安装目录，
经生产 ScanEngine 和 `collect_scan_catalog` 建立关联，再调用生产签名服务的 scope/candidate/prepare/finish 边界与真实 adapter。
没有手造安装主体、文件身份或路径观察；该测试不替代上面的 Tauri IPC/界面证据。

首次原生样本：285 nodes、1 subject、10 listed candidates，接受签名、验证前取消、旧世代拒绝均通过；
扫描及来源/服务链共 1010ms，不含测试前置注册表采集与样本选择，不与界面 21ms 扫描读数混作比较。
竞态修复后最终复跑为 284 nodes、1 subject、10 candidates、920ms，同样通过；两次是实时目录的独立观察，
不当作同一个冻结数据集或性能对比。
测试只输出聚合计数；主机没有该样本或条件不满足时明确失败，不静默跳过。

## P2 取消竞态修复

`prepare_signature` 原来先按请求的 task/generation 裁剪取消标记，然后才检查当前 catalog 是否仍匹配。
如果某请求通过早先的 scope 查询后变旧，而新世代已收到提前取消，旧请求可能先删掉新标记再被拒绝，
导致后续本应已取消的查询获得 worker。界面不可能保证消除这一线程交错。

现将精确当前 catalog 检查放在锁内、所有状态修改之前。过期准备调用不能裁剪当前世代的取消标记、移动缓存或占用槽位。
回归测试 `stale_preparation_cannot_erase_current_generation_cancellation` 先在旧实现复现失败，修复后通过；
已有的单 worker、提前取消、迟到结果、scope 与隐私测试继续通过。没有放宽任何路径、权限、共享或身份条件。

## 验证与阶段结论

```text
cargo test -p slothspace-desktop --all-features stale_preparation_cannot_erase_current_generation_cancellation -j 1
cargo clippy --workspace --all-targets --all-features -j 1 -- -D warnings
cargo test --workspace --all-targets --all-features -j 1 --quiet
cargo test -p slothspace-desktop --features experimental-windows-app-ownership native_installed_application_signature_service_chain -j 1 -- --ignored --nocapture
cargo build -p slothspace-desktop --features experimental-windows-app-ownership,experimental-storage-explanation -j 1
```

修复后的 workspace 正常测试 **389 通过、20 跳过、0 失败**；新原生服务链已单独执行通过，严格 Clippy 与实际 desktop
debug 构建通过。既有 MSVC import-library 信息 warning 保留。只修改 Rust 服务/测试和文档，没有修改 TS/CSS/DTO；
不重复运行前端全量或将先前 151 项结果声称为本轮重跑。涉及文件格式与 diff 检查通过，全库历史格式差异不在本轮展开。

本轮按 `slothspace-design-qa` 复核真实安装主体和文件级说明，按 `slothspace-safety-audit` 追踪选择→扫描→目录关联→
文件身份→本地策略签名→结果边界，并修复上述 P2。真实端到端证据缺口现已关闭；仍没有新增状态改变入口或清理权限。
**完整 M4B 设计/安全门槛保持 FAIL（范围和平台矩阵未完成）**，不是发布批准。

依冻结计划，WP5 融合仍依赖完整 WP2/WP3/WP4 和 WP6 契约。下一步先闭合 WP4 的受限 signer 元数据、来源降级/动态语义
与剩余原生矩阵，并补 WP3 验收缺口；随后再推进跨来源融合、便携应用与 WP9–WP11。M4C/M5/M6 的顺序不变。
