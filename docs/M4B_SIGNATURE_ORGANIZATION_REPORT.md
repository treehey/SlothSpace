# M4B 签名证书组织元数据切片（2026-10-28）

本轮为文件级按需签名结果增加受限的证书组织名称。只描述当前已验证文件的来源，不是应用唯一身份、完整发布者身份、
整应用可信结论或清理权限。完整 WP4/M4B 仍未验收，M4C/M5/M6 未开始。HEAD `73bb30b`，沿用既有未提交工作；
未修改用户所有的 `fixtures/application-ownership/`，没有提交、推送或发布。

## 原生提取与生命周期

- 保留原有 scan/FileIdentity/size/mtime/no-follow/最终路径复核和 cache-only/no-UI/no-revocation 策略。
  仅当 WinVerifyTrust 的结果恰好为零时尝试提取组织；失败、无签名、摘要不符等结果不附带名称。
- 从这一次仍存活的 `hWVTStateData` 取得 provider、主 signer 0、叶证书 0。不重新按路径打开文件查询证书，
  不读取未经此验证状态关联的另一份签名或注册表 Publisher，也不遍历全部签名者/计数签名者。
- 用 GetModuleHandleW 借用已经由 WinVerifyTrust 静态导入的固定 `wintrust.dll`，按固定导出名动态取得三个 WTHelper 函数；
  没有调用者提供的 DLL 名、额外 DLL 搜索/加载或卸载。导出/状态/证书缺失时组织为 None，签名状态独立保留。
- 检查 signer/certificate 结构尺寸、错误状态、非空证书链和 context。所有 provider/certificate 指针均借自此 trust state，
  不越过函数边界、不独立释放。复制出的 Rust 字符串在原有 RAII CLOSE 之前完成，缓存中没有 Win32 指针或证书 handle。
- CertGetNameStringW 只查询 `CERT_NAME_ATTR_TYPE` 的组织 OID `2.5.4.10`，flags 0。不使用可能回退到邮箱/个人名称的
  Simple/Friendly Display Name，不读取 issuer、CN、SAN 邮箱、完整 DN、序列号、指纹、时间戳或整张证书。
  SDK 的 `szOID_ORGANIZATION_NAME` 也对应此 OID。
- 先查所需长度，再使用固定 129 UTF-16 units 缓冲（含终止符）；超长、长度变化、终止符异常或无效 UTF-16 均丢弃，
  不截断成名称。这里只接受最多 128 UTF-16 units 的非空组织标签。

API 依据：[WTHelperProvDataFromStateData](https://learn.microsoft.com/en-us/windows/win32/api/wintrust/nf-wintrust-wthelperprovdatafromstatedata)、
[WTHelperGetProvSignerFromChain](https://learn.microsoft.com/en-us/windows/win32/api/wintrust/nf-wintrust-wthelpergetprovsignerfromchain)、
[WTHelperGetProvCertFromChain](https://learn.microsoft.com/en-us/windows/win32/api/wintrust/nf-wintrust-wthelpergetprovcertfromchain)、
[CertGetNameStringW](https://learn.microsoft.com/en-us/windows/win32/api/wincrypt/nf-wincrypt-certgetnamestringw)。

这些 WTHelper 接口按官方说明可能缺失或变化，所以组织字段为可选；不以元数据不可用改判签名失败，也不猜测组织。

## 展示与隐私边界

新 `SignerOrganization` 是私有字符串包装，没有 Debug/Serialize；拒绝控制字符、常见双向/不可见格式控制、
路径/邮箱/URL 分隔符、首尾空白及超长文本，不展开变量或解释内容。组织字段仍可能包含用户命名信息，
不声称匿名；仅在本机按需展示，不记录原始证书信息到日志、SQLite 或导出。

`SignatureProbeObservation` 将状态与受限组织标签作为同一文件版本的观察返回。缓存一起保存该观察，仍逐次重开核验文件；
policy version 更新为 2，容量、TTL、请求/字节准入与协作时间预算不变。旧 `.probe()` 状态接口保留，新 `.probe_details()`
供服务使用，不重复运行 WinVerifyTrust。组织读取计入同一活动预算，不是新的线程或独立后台任务。

服务端在 finish 阶段再次确认未取消且 catalog 仍匹配，然后才投影 `publisherOrganization: string | null`。
只有 `acceptedLocalPolicy` 可带非空字段；取消、过期或任何错误均丢弃名称。原有提前取消标记和过期准备检查不变。
现有 AppMap Summary/Details 冻结字段没有改变，也没有把名称写回归属、来源强度、内容分类、字节或任何操作对象。

新增字段属于独立的实验性 SignatureResult V1；当前 host 与 frontend 必须配套更新。前端严格要求 7 个完整字段，
检查 scope/request、状态、nullable 名称、长度和相同展示字符约束，拒绝非接受状态携带名称、路径/邮箱等异常值。
不是让旧客户端静默忽略新字段的向后兼容协议。

## 界面与原生 QA

具体文件查询结果下显示“签名证书组织：…”。接受状态没有可展示名称时显示“未提供可展示信息”；其他状态不展示组织。
说明保留“未检查吊销”，并明确“证书组织名仅作来源说明，不作为应用身份”。没有可信发布者徽标、置信度升级或操作按钮。
重查清除整个旧结果，状态与组织一起更新；两者放在同一条具名、原子更新的无障碍 status 通知中。

按 Impeccable 专业桌面工具方向与 `slothspace-design-qa` 复核实际 Tauri/WebView2 debug：中文，
1440×900 深色、1100×700/900×500 浅色，CDP DPR 1.25，普通/减少动画、键盘 Enter/Tab、forced-colors 模拟。
正常组织名、128 字符中文长名称、缺失名称、取消、摘要不符、来源失败和冲突空状态均检查；长名称正常换行，
三种尺寸无横向溢出，按钮键盘焦点约 1.6 CSS px。无障碍 status 语义调整后已重建、重启并重跑受影响流程。

截图在 `output/playwright/m4b-signature-publisher/`：`results-dark-1440.png`、`results-light-1100.png`、
`results-light-900.png`、`organization-long-900.png`、`organization-unavailable-900.png`、
`cancelling-dark-1440.png`、`results-forced-colors-900.png`、`conflict-empty-900.png`、`unavailable-900.png`。

UI 组织字符串为明确的前端夹具，真实提取由下面的原生测试独立验证；没有用截图证明实际应用识别准确率。
实际 Rust IPC 仍拒绝伪造 scan ID。复核后撤销临时模块 mock；没有生产后门。
已关闭本轮 CLI 会话及核验路径/命令行的自建 Tauri/Vite 进程，1420/9223 不再监听；未发现签名测试夹具残留。
本轮没有重做“真实组织字段由 UI 点击直到原生返回”的单条正例；之前的真实签名状态端到端证据保留在
[端到端报告](./M4B_SIGNATURE_NATIVE_E2E_REPORT.md)。OS DPI、Narrator/NVDA/真实系统高对比和第二台 Windows 未验证。

## 测试结果

新增 2 个 Rust 正常测试，验证显示标签约束、缓存配对、未接受状态不保留名称、缺失名称不改变接受状态和取消丢弃。
现有 source 原生测试加强为必须取得受限组织属性；服务原生链要求名称实际进入 DTO，且即使持有已算出的组织观察，
取消后的 finish 仍必须返回 Cancelled 和 None。新增 1 个前端协议测试与 1 个组件测试，并补结果状态通知断言。

Windows 11 家庭中文版 `10.0.26200` x64、本机 debug 原生样本：

- 带签名样本的组织提取断言通过；原有接受/无签名/损坏/篡改/同路径替换/写共享约束也通过。单文件 5,452,616 bytes，
  冷查询 79,112µs、缓存查询 256µs，含目录扫描及 marker-owned 夹具准备/清理共 185ms。
- 真实 Chrome 服务链：284 nodes、1 subject、10 candidates，签名组织进入 DTO、取消后组织丢弃、旧世代拒绝均通过，
  扫描及多来源/服务链 886ms，不含前置注册表采集和样本选择。只输出聚合计数，不记录真实组织名称。

这些是单机单样本，不是准确率、增量开销或普遍性能承诺。

```text
cargo test -p windows-integration signature_probe -j 1
cargo test -p windows-integration native_signature_probe_scan_binding_local_policy_and_replacement -j 1 -- --ignored --nocapture
cargo clippy --workspace --all-targets --all-features -j 1 -- -D warnings
cargo test --workspace --all-targets --all-features -j 1 --quiet
cargo test -p slothspace-desktop --features experimental-windows-app-ownership native_installed_application_signature_service_chain -j 1 -- --ignored --nocapture
cargo build -p slothspace-desktop --features experimental-windows-app-ownership,experimental-storage-explanation -j 1
pnpm.cmd lint
pnpm.cmd typecheck
pnpm.cmd -r --if-present test --maxWorkers=2
pnpm.cmd --filter @slothspace/desktop test --maxWorkers=2 AppSignaturePanel signatureClient
pnpm.cmd build
```

Rust 全量 **391 通过、20 跳过、0 失败**；前端全量 **153 通过、1 跳过**（desktop 138 通过）。
严格 Clippy、lint/typecheck、前端与实际原生 debug 构建通过。最终无障碍语义调整后重跑专项、构建与原生窗口流程通过。
既有 MSVC import-library 信息 warning 与全库历史格式差异保留，涉及文件格式及 diff 检查通过。
本轮没有新增依赖版本、Tauri command/capability、网络、提权或写入口。

## 安全结论与剩余边界

按 `slothspace-safety-audit` 追踪同一文件 handle→同次接受状态→借用叶证书→组织 OID→受限 Rust 标签→取消/世代复核→
显式 DTO→纯文本展示。没有证书/信任库修改、Shell/进程操作、清理权限或 publisher 等同于 product 的推导；未发现本轮新增 P0/P1。
受影响界面的本机复核通过，**完整 M4B 设计/安全门槛仍为 FAIL（范围与矩阵未完成）**。

未覆盖真实缺少组织 OID/不同 trust provider/缺失 helper 导出/旧结构版本的原生故障矩阵、真实不可中断验证与内存峰值、
多签名与 catalog signature、完整 signer 身份/时间戳语义、Windows 10/其他 Windows 11 和辅助技术矩阵。
下一步继续闭合 WP4 来源降级与动态语义、WP3 完整验收，再进入依赖这些结果的 WP5 融合；M4C/M5/M6 顺序不变。
