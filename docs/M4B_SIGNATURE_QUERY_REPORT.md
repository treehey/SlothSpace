# M4B 文件级按需签名查询（2026-10-27）

本轮将 [签名验证器基础](./M4B_SIGNATURE_PROBE_REPORT.md) 接到 feature-gated App Map 服务与文件级界面。
后续进展（2026-10-28）：本文记录的真实安装主体端到端缺口已补齐，并修复过期准备调用影响提前取消的竞态，
见 [真实端到端报告](./M4B_SIGNATURE_NATIVE_E2E_REPORT.md)。下文保留本轮当时的验证边界。
首次应用列表不调用 WinVerifyTrust；只有用户选择具体文件后才验证。完整 WP4/M4B 仍未验收，M4C/M5/M6 未开始。
HEAD `73bb30b`，沿用既有未提交工作，未改动用户所有的 `fixtures/application-ownership/`，未提交、推送或发布。

## 查询边界与协议

新增三个独立 V1 命令，均只在 `experimental-app-map` / `experimental-windows-app-ownership` 下注册，默认构建不开放：

- `list_experimental_app_signatures_v1`：输入完成态 scan task、catalog generation、subject ID，返回最多 20 个合格文件的
  node ID、basename、逻辑长度和 hasMore。仅处理已保留扫描元数据，不查签名或接受任意路径。
- `get_experimental_app_signature_v1`：再输入上述列表中的 node ID 与有界 request ID；Rust 选择扫描目标，返回同一
  task/generation/subject/node/request 的固定 status，不返回路径、证书串或原始 API 错误。
- `cancel_experimental_app_signature_v1`：只取消精确 task/generation/request 的读任务，不取消其他文件操作或修改用户文件。

服务要求当前完成态扫描、有效且与缓存一致的十进制 generation、存在的主体和安装关联。只选择无冲突、非共享、Attributed
安装根中的 Complete 普通 executable。除路径组件边界外，还沿扫描 parent ID 检查真实祖先关系，最多 256 层且不得穿过
reparse；不是凭名称或路径前缀认定归属。无身份、无 mtime、变化、扫描外、Unknown 根、过大文件和错误主体均不调用 adapter。
候选最多查看 20 个安装根、保留 21 个合格项来检测截断，展示和验证仅限前 20 个；没有暗中验证其余文件或新增任意文件入口。
扫描节点来源本身限制 100,000 个。文件名只在本地 renderer 展示 basename，控制字符/分隔符/超长名称使用固定替代名；
不写入日志，不包含绝对目录、FileIdentity、PID、签名者或证书信息。basename 仍可能含用户命名信息，不能当作匿名导出数据。

新 DTO 独立于已有 AppMap Summary/Details 字段，前端严格检查完整键集、数量、十进制 u64 字符串、重复节点、basename、
状态枚举及所有 scope/request 配对。未知/额外字段、迟到世代或响应串线均拒绝，不用 `any` 隐藏协议缺口。

生产 summary 增加 `embedded-signature-on-demand: ready` 表示按需接口可调用；聚合 `signatures` 为 Partial，
不再列为完全不可用。它不表示已检查任何文件、完整签名覆盖或整应用可信。签名结果不写回归属强度、根数量、字节、内容分类或清理策略。

## 后台生命周期与取消

每个 AppMapRegistry 同时最多一个签名 worker，缓存 session 绑定 task/generation。worker 自己完成 slot 回收，
即使等待它的 IPC future 被丢弃也不会留下依赖该 future 才能回收的槽位。原生调用 panic 保守转为 Unavailable。
取消仅设置 token；slot 保持占用，直至 Windows 调用实际返回，期间新请求返回 Busy，不创建替代验证线程。
调用返回后再次验证 scan 与 catalog 仍有效，取消/过期结果不能发布。新 catalog、App Map 取消和窗口销毁都会取消对应任务。

还保存最多 64 条、精确 scope 的取消标记，处理取消 IPC 比查询准备更早到达的情况；该 request 不会启动 native 验证。
前端切换主体/扫描或卸载面板时发送精确取消并丢弃迟到结果；取消请求失败不会被擅自标为“已取消”。

沿用 adapter 的每 session 64 请求、8 次 native 调用、累计候选文件长度 128MiB、3 秒活动时间协作预算，
单文件 64MiB、4 条 LRU、30 秒 TTL。session 跨同一 catalog 的主体共享；达到预算会明确要求新扫描。
显式取消会丢弃 session，新 session 仍受单 worker 并发限制。原生调用和底层证书 provider 没有硬抢占保证。

## 界面与设计复核

应用详情增加“文件签名 · 按需查询”普通分隔区，保持现有绿灰、紧凑的专业桌面工具风格。每项显示 basename、
扫描节点、长度与“查询签名”按钮；查询时其他项禁用，当前项可取消，等待退出有独立文字状态。
不查询就不显示可信结果；重查时清除该文件的旧结果，避免历史结果与本次进度混淆。

本地策略接受始终附“未检查吊销”；无嵌入签名附“未查询目录签名”。摘要不符、证书时间/信任链失败、拒绝、不确定、
文件变化、不可读、预算、取消各有独立说明。整段明确说明结果不代表整个应用可信、独占归属或可安全删除。
冲突/共享等空结果与来源读取失败各有说明，不显示无文件时仍要求选择文件的提示。没有卸载、删除或结束进程按钮。

按 `slothspace-design-qa`、Impeccable Operate 与 React best-practices 检查：实际 Tauri/WebView2 debug，
Windows 11 家庭中文版 `10.0.26200` x64，中文；1440×900 深色、1100×700 与 900×500 浅色，CDP DPR 1.25；
普通/减少动画，键盘 Enter/Tab、鼠标、forced-colors 模拟。修正重查旧状态、与原容器叠加的垂直间距和失败/空状态提示后重建、重启复核。
三种尺寸无横向溢出，查询按钮键盘焦点约 1.6 CSS px；状态使用文字，不只依赖颜色。受影响本机 UI 检查通过。

截图在 `output/playwright/m4b-signature/`：`cancelling-dark-1440.png`、`results-dark-1440.png`、
`results-light-1100.png`、`results-light-900.png`、`results-forced-colors-900.png`、`conflict-empty-900.png`、`unavailable-900.png`。
截图数据明确标“UI 夹具”，通过临时前端模块 mock 提供；实际 Rust IPC 拒绝夹具的伪造 scan/task 范围。
mock 在复核后撤销，不是生产后门。UI 正例与真实 Authenticode 正例分开验证；本轮没有完成真实安装主体从 UI 点击到
WinVerifyTrust 返回的单条端到端正例，不能把夹具截图当作此证据。CDP 模拟也不等于真实 OS DPI/高对比设置。
最终复核后已关闭 CLI 会话及核验路径/命令行的本轮自建 Tauri、Vite 进程；1420/9223 不再监听，无签名夹具残留。

## 自动检查与原生验证

新增 5 个服务逻辑测试、4 个组件测试和 2 个协议测试，覆盖祖先/组件边界、冲突/共享/扫描状态、scope/generation、
单 worker、取消先到、取消后槽位占用、过期结果、DTO 隐私、显式启动、等待取消、卸载迟到与响应配对/额外字段拒绝。

真实原生 adapter 测试重新通过：带签名文件本地策略接受、重复查询命中缓存、无嵌入签名、损坏 PE 不确定、
marker-owned 签名副本篡改得到 DigestMismatch、持 handle 时写入/改名拒绝、同路径替换拒绝。单样本 5,452,616 bytes，
冷查询 82,452µs、缓存 359µs、含准备/扫描/清理 175ms；不是完整性能矩阵或准确率结论。未操作真实应用内容。

```text
cargo clippy --workspace --all-targets --all-features -j 1 -- -D warnings
cargo test --workspace --all-targets --all-features -j 1 --quiet
cargo test -p slothspace-desktop --features experimental-windows-app-ownership application_catalog_service::signatures -j 1
cargo test -p windows-integration native_signature_probe_scan_binding_local_policy_and_replacement -j 1 -- --ignored --nocapture
cargo build -p slothspace-desktop --features experimental-windows-app-ownership,experimental-storage-explanation -j 1
pnpm.cmd lint
pnpm.cmd typecheck
pnpm.cmd -r --if-present test --maxWorkers=2
pnpm.cmd --filter @slothspace/desktop test --maxWorkers=2 AppSignaturePanel signatureClient
pnpm.cmd build
```

Rust workspace 全量 **388 通过、19 跳过、0 失败**；前端全量 **151 通过、1 跳过**（desktop 136 通过）。
严格 workspace Clippy、lint、typecheck、前端/原生 debug 构建通过；最后的服务范围收紧又经专项检查。
既有 MSVC import-library 信息 warning 与全库历史格式差异保留；只检查本轮文件格式。

## 安全结论与后续

按 `slothspace-safety-audit` 追踪三个新命令到 adapter：输入不含路径/命令，目标从完成扫描与 catalog 解出，
验证使用只读 no-follow handle 和本地 cache-only/no-UI 策略；没有到 cleanup-engine 操作、任意进程、注册表写入、
提权、卸载或持久化的转换。验证仍不检查在线吊销，不接受 publisher 等同于 product。未发现本轮新增 P0/P1。

**完整 M4B 设计/安全门槛仍为 FAIL（范围与矩阵未完成）**。剩余包括真实安装主体 UI→IPC→native 正例、
实际 WinTrust 阻塞/权限/网络隔离/竞态与 worker 退出压力、完整 OS DPI/Narrator/NVDA/第二系统、全部文件分页及更完整预算交互、
signer 元数据/catalog 签名、跨来源融合、便携应用与 WP9–WP11 真值/准确率/验收。不得据本切片进入 M4C/M5/M6。

下一步先补真实安装主体按需查询的原生端到端证据，再推进来源融合；不增加清理权限。
