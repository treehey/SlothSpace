# M4B 当前会话进程路径快照切片（2026-10-27）

本轮接入真实 Windows 进程可执行路径的只读采样，为已有安装位置关联增加分析时的路径佐证。
这不是完整 WP4/M4B 验收，也不是实时运行检测或 M4C 操作前占用检查。沿用 HEAD `73bb30b`
上的未提交工作；未修改用户所有的 `fixtures/application-ownership/`，未提交、推送或发布。

## 实现与隐私边界

- 新 `application_catalog/process_snapshot.rs` 保存 Rust-only 原始观察，与旧 fixture `processes.rs` 分开。
  原始 PID、进程创建时间、会话号、路径和采集时间没有 Debug/Serialize，不进入 DTO 或逐项日志。
- `raw/process_snapshot.rs` 是唯一新增 unsafe 边界。先用固定 8,192 PID 缓冲调用 `K32EnumProcesses`，
  返回缓冲满即 Partial，不无限扩容或重试。PID 去重、跳过 0，最多保留 4,096 条路径观察。
- 范围是**当前会话**，不等于当前账户：先查询会话号，其他会话不查询可执行路径；会话查询被拒绝则记录
  聚合问题，不为判断用户身份读取 token。系统 PID 枚举本身仍覆盖全系统 PID。
- 仅请求 `PROCESS_QUERY_LIMITED_INFORMATION | SYNCHRONIZE`。`SYNCHRONIZE` 只用于对进程 handle
  执行零超时 `WaitForSingleObject`，观察是否退出；等待不修改进程对象状态。没有 VM_READ、提权、调试权限
  或更大权限 fallback，也没有命令行、环境、内存、模块、token、启动、终止或挂起操作。
- 成功打开的 handle 由 RAII 关闭。同一 handle 核对 PID、读取创建时间，并在读路径前重查会话与存活状态，
  防止两次 PID 查询之间发生复用后读取其他会话路径。返回记录前再次检查存活与取消。
- `QueryFullProcessImageNameW` 使用 flags 0，固定 1,024 UTF-16 units 缓冲（含终止符），严格解码；
  太长、引号、参数、变量、网络/设备路径、ADS、遍历和非 `.exe` 路径保守拒绝，不截断成有效路径。
- 3 秒是协作预算，每个阶段及原生查询前后检查取消/预算。查询返回超时时不发布该项；取消清空本次累积记录。
  Windows 调用本身没有硬抢占。复用现有单活动 generation worker，未返回的 worker 继续占位，不能通过反复取消
  堆积采样线程。来源被拒绝、退出、无效或达到资源上限均有固定分类计数，不含 PID/路径/原生错误正文。

API 依据：[EnumProcesses](https://learn.microsoft.com/en-us/windows/win32/api/psapi/nf-psapi-enumprocesses)、
[QueryFullProcessImageNameW](https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-queryfullprocessimagenamew)、
[WaitForSingleObject](https://learn.microsoft.com/en-us/windows/win32/api/synchapi/nf-synchapi-waitforsingleobject)、
[Wait Functions](https://learn.microsoft.com/en-us/windows/win32/sync/wait-functions)。

## 归属与时间语义

生产采集在注册表、MSIX、App Paths 和快捷方式之后接入。进程路径只能匹配本次完成扫描的普通 Complete 文件，
要求扫描 FileIdentity、无 reparse，并用当前 no-follow handle 复核文件身份及最终路径。
还必须落在已有且无重叠冲突的唯一安装根内；失败、扫描外、Unknown 或多根歧义不生成证据。
同一路径的多个 PID 只做一次文件复核，不重复增加证据。

成功后只增加固定 source `process-current-session` 和 code `processSnapshotPathScannedIdentityVerified`。
不创建应用主体、安装根，不增加大小或改变内容分类，也不提升已有证据强度。来源可用不能修复基础目录身份来源的
Unavailable。`processes` 与 `process-current-session` 的 ready/partial/unavailable 仅描述本次采样。

进程报告的路径和当前磁盘文件身份一致，**不能证明已加载映像就是当前磁盘版本**；进程也可能随后立即退出。
因此结果缓存只表示本次分析时取得的事实。UI 显式说明“本次分析时的进程快照”“不是实时运行状态”，不显示
“正在运行”徽标，不产生清理、卸载或结束进程权限。M4C 的操作前实时复核不得复用该快照当作放行条件。

## 自动检查与原生样本

环境：Windows 11 家庭中文版 `10.0.26200` x64，PowerShell，debug，未提高权限。

原生采样单次返回 382 个 PID，检查 381 个非零 PID，排除 2 个已知其他会话 PID，保留 183 条路径观察；
196 次访问被拒绝，其他问题分类为 0，耗时 14ms，来源 Partial。拒绝可能发生在会话判断之前，
因此不能将 196 解释为“当前会话应用数”。输出仅为聚合计数，不是准确率或普遍性能承诺。

原生垂直测试选择一个已存在且可读的安装应用，真实扫描 980 nodes，经生产多来源采集/映射入口返回
1 个已有安装根和 1 条进程路径佐证；App Paths 与快捷方式各有 1 条佐证。安装根数量及大小不因进程证据增加。
扫描及完整采集/映射共 823ms，不含前置来源采集和样本选择；没有启动、关闭或修改该真实应用。

新增 9 个来源逻辑测试、3 个运行时关联测试、1 个前端测试，另有 2 个显式 ignored 原生只读测试，已单独执行。
覆盖资源上限、去重、慢调用返回后的预算处理、取消丢弃、失败设置阶段与取消优先级、退出/权限/损坏元数据、
PID/会话/创建时间校验、无身份/冲突/扫描外/复核失败、不增根/字节/置信度、DTO 隐私和快照 UI 语义。
PID 复用与真实不可中断 Win32 调用未做操作系统级故障注入；慢调用测试使用私有 observer seam。

执行命令：

```text
cargo test -p windows-integration application_catalog::process_snapshot -j 1
cargo test -p windows-integration native_current_session_process_snapshot_smoke -j 1 -- --ignored --nocapture
cargo test -p slothspace-desktop --features experimental-windows-app-ownership application_catalog_runtime::process_snapshot -j 1
cargo test -p slothspace-desktop --features experimental-windows-app-ownership native_process_snapshot_to_scan_installed_sample_vertical_slice -j 1 -- --ignored --nocapture
cargo clippy --workspace --all-targets --all-features -j 1 -- -D warnings
cargo test --workspace --all-targets --all-features -j 1 --quiet
cargo build -p slothspace-desktop --features experimental-windows-app-ownership,experimental-storage-explanation -j 1
pnpm.cmd lint
pnpm.cmd typecheck
pnpm.cmd -r --if-present test --maxWorkers=2
pnpm.cmd build
```

最终 Rust 全量 **376 通过、18 跳过、0 失败**；前端全量 **145 通过、1 跳过**（desktop 130 通过）。
严格 Clippy、lint、typecheck、前端构建和原生 debug 构建通过。原生构建仍有既有 MSVC import library 信息 warning。
未执行被忽略的破坏性测试；全库既有 6 个 Prettier 文件和 15 个 Rust 文件的格式差异保留，本轮只检查涉及文件。

## 设计与安全复核

沿用用户确认的 Impeccable 专业桌面工具方向，按 `slothspace-design-qa` 在实际 Tauri/WebView2 检查：
1440×900 深色、1100×700 与 900×500 浅色，CDP DPR 1.25，普通/减少动画和 forced-colors 模拟。
三种尺寸无横向溢出；详情焦点轮廓约 1.6 CSS px；中/窄窗口 PageDown 分别滚动约 67.2/252.8 CSS px。
快照说明、有限证据、冲突和不完整均能以文字区分，没有新增装饰或危险操作入口。检查截图未发现新增布局缺陷。

UI 数据明确标为“UI 夹具”，通过临时前端模块 mock 注入；真实进程关联由上述 Rust 原生垂直测试独立验证。
实际 Rust IPC 拒绝伪造 scan ID；结束后撤销 mock。截图不能作为真实应用识别准确率证据。
复核后已关闭本轮 CLI 会话及核验路径/命令行的自建 Tauri、Vite 进程，1420/9223 不再监听。
截图位于 `output/playwright/m4b-process/`：`install-dark-1440.png`、`install-light-1100.png`、
`install-light-900.png`、`conflict-light-900.png`、`conflict-forced-colors-900.png`。
CDP 模拟不等于真实系统 DPI/高对比设置；本轮没有覆盖 Narrator/NVDA、OS 100/150/200% DPI 或全部页面。

按 `slothspace-safety-audit` 追踪 fixed-scope source → 有限权限原生查询 → Rust-only 路径 → 扫描内身份复核 →
固定证据与脱敏 DTO：没有新增写入口，未发现本切片新增 P0/P1。M3 的服务端预演、独立确认和回收站边界不变。
受影响界面的本机复核通过；**完整 M4B 设计/安全门槛为 FAIL（范围未完成）**，不构成发布批准。

剩余阻断项：

- Windows 10/第二个 Windows 11、不同会话/账户/权限、PPL 与真实 API 阻塞及 PID 复用压力矩阵。
- 完整进程动态状态/刷新语义、签名来源、完整 WP3 与 MSIX mutable/user-data 及系统/共享类型表达。
- 跨来源身份融合、便携应用、内容规则、冻结 DTO 契约和 WP9–WP11 真值/准确率/原生验收。

M4B 继续进行，M4C/M5/M6 未开始。下一步优先补只读签名来源及其扫描身份绑定，再推进跨来源融合与完整验收。
