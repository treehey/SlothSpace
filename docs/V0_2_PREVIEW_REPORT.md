# SlothSpace 0.2.0 Preview 安全审计、原生设计验收与门禁报告

日期：2026-12-28（Asia/Shanghai）
基线：`main` @ `b803c14`（`v0.1.0-preview`）+ 当前 `0.2.0-preview` 实现工作树
交付定位：`0.2.0 Preview`（Windows 11 x64 NTFS 安全清理篮解封加固 + 可选本地零写 `stdio` MCP Server `ADR-009`；**非 M6 全矩阵 RC**）

---

## 1. 候选身份、版本一致性与架构边界

| 检查项                                                                             | 实际值                                                                                                                                                                                                                         | 结果              |
| ---------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ----------------- |
| 根 `Cargo.toml` / `package.json` / `apps/desktop/package.json` / `tauri.conf.json` | 统一 `0.2.0`                                                                                                                                                                                                                   | 一致              |
| `apps/desktop/src-tauri/Cargo.toml` 默认 `features`                                | `default = ["cleanup-basket"]`（全部 `experimental-*` 排除；`--no-default-features` 保持纯只读并通过测试与 Clippy）                                                                                                            | 符合决策          |
| `apps/mcp-server/Cargo.toml` 隔离策略                                              | `#![forbid(unsafe_code)]`，`windows-integration` 设置 `default-features = false`，零 `cleanup-engine` / `tauri` / `tokio` / HTTP 依赖                                                                                          | 编译期强制        |
| `apps/desktop/src-tauri/capabilities/default.json`                                 | `permissions: ["core:default"]`                                                                                                                                                                                                | 最小 WebView 权限 |
| 外部运行时依赖与许可证声明                                                         | 桌面端 `241` 个外部 Rust crate、`slothspace-mcp` 为其 `34` 个真子集（新增第三方 crate 为 `0`）；审计存储绑定 Windows 内置 `winsqlite3.dll`；[`docs/release/THIRD_PARTY_NOTICES.txt`](./release/THIRD_PARTY_NOTICES.txt) 已同步 | 一致              |
| 仓库卫生与边界约束                                                                 | `fixtures/application-ownership/` 保持未跟踪且未入产物；旧 `stash@{0}` 未应用；无密钥/本机绝对路径泄露                                                                                                                         | 通过              |

---

## 2. `slothspace-safety-audit` 安全审查报告

**结论：PASS（`0.2.0-preview` 桌面安全清理篮与本地 `stdio` MCP Server 范围；`ADR-006` 平台/回收站策略/隔离 VM 安装矩阵未测项已于第 2.5 节诚实披露，作为后续 RC 门禁）**

### 2.1 攻击面与状态修改入口全量枚举

1. **桌面端 Tauri IPC（默认 `default = ["cleanup-basket"]`，共注册 21 条命令）**：
   - **11 条只读扫描/浏览命令**：`get_app_info`、`simulate_scan`、`list_scan_roots`、`pick_and_start_scan`、`start_volume_scan`、`cancel_scan`、`get_scan_status`、`get_scan_scope`、`search_scan_nodes`、`rescan_current_root`、`open_scanned_item_location`。
   - **7 条 Cleanup Basket 命令**：`create_cleanup_draft`、`revise_cleanup_draft`、`preview_cleanup_plan`、`confirm_cleanup_plan`、`execute_cleanup_plan`、`cancel_cleanup_execution`、`open_cleanup_item_location`。
   - **3 条外部草案队列（Draft Inbox）命令**：`list_cleanup_draft_inbox`、`import_cleanup_draft_proposal`、`dismiss_cleanup_draft_proposal`。
   - **9 条 `experimental-*` 命令全部被 `#[cfg(feature = "...")]` 编译期移除**，并在独立生产二进制上逐一实测返回 `Command ... not found`。
   - 所有命令请求结构体均启用 `#[serde(deny_unknown_fields)]`，且绝不接收前端传入的原始路径、可执行文件、Shell 参数或提权标志。

2. **唯一文件系统写/移入回收站路径追踪**：

```text
已完成/部分完成 ScanTaskId + 不透明 NodeId
  -> 释放 ScanRegistry 锁后在不可变 Arc<ScanTree> 上批量解析候选与单遍硬链接计数
  -> no-follow 预检 + 打开卷文件系统能力识别（仅 NTFS/exFAT 可进入可确认态）+ 集中 Space Guard
  -> cleanup-engine 修订版 CleanupPlan 预演 + Unknown/UserData 高风险独立勾选 + 显式确认挑战
  -> 私有 ValidatedRecycleOperation + 进程级单计划互斥执行锁（ActiveExecutionGuard 延续至复扫结束）
  -> 执行期 DELETE 权限 no-follow 句柄 + FileIdentity / 规范路径 / 类型 / 重解析点 / 卷能力二次复核
  -> 独立 STA 线程单操作 Windows IFileOperation（仅回收站标志，零永久删除退化、零卸载、零提权）
  -> 无路径 SQLite 操作审计（%LOCALAPPDATA%\com.treehey.slothspace\slothspace.sqlite3）+ 有界局部复扫（>25,000 预估项改为引导手动重扫）
```

3. **本地安全 MCP Server（`slothspace-mcp.exe`，`ADR-009`）**：
   - 传输层仅限本地 `stdio` 换行分隔 JSON-RPC 2.0（单行上限 `512 KiB`），零监听端口、零常驻后台守护进程。
   - **7 个只读查询工具**：`slothspace_list_authorized_roots`、`slothspace_scan_root`、`slothspace_get_scope`、`slothspace_get_top_consumers`、`slothspace_search_nodes`、`slothspace_get_scan_issues_summary`、`slothspace_explain_rules`（强制 `informOnly: true`、`reclaimableGuarantee: false`）。
   - **2 个 Draft-only 协作工具**（传入 `--disable-draft-submit` 时完全移除）：`slothspace_submit_cleanup_draft`、`slothspace_list_draft_statuses`。
   - 启动参数 `--allow-root <LOCAL_DIR>`（最多 16 个）在启动与扫描前均执行词法边界校验 + `no-follow` Win32 句柄与 `FileIdentity` 锚定；拒绝相对路径、`.`/`..`、UNC、设备路径、符号链接与 Junction。
   - 所有返回给外部 Agent 的文件元数据均标记 `untrustedFilesystemData: true` 并清洗 NUL/控制字符/Unicode 双向文本覆盖字符；`--redact-paths` 启用时脱敏 `USERPROFILE` / `APPDATA` / `LOCALAPPDATA` 前缀；`slothspace_list_draft_statuses` 不回显原始路径。
   - 草案落地路径经 `crates/cleanup-proposal` 约束（`<= 64` 项、`<= 64 KiB`、待审上限 `16` 份、仅允许 `review-for-recycle` 动作枚举）；桌面端导入时强制要求当前已完成/部分完成扫描树、强制匹配根 `FileIdentity` 与单项 `FileIdentity`、丢弃外部宣称体积/风险，仅创建标准 `Draft` 计划，绝不跳过预演与人工二次确认。

### 2.2 本轮安全审计发现与修复闭环

1. **SA-1（中风险，防御纵深 — 已修复）**：`apps/desktop/src-tauri/src/cleanup_service.rs` 中 `import_draft_proposal` 初版对 `proposal.root_identity` 使用 `if let Some(...)`，若本地恶意进程直接向 `draft-inbox` 写入省略 `rootIdentity: null` 的 JSON，可跳过根身份锚定比对（虽单项仍校 `expected_identity`）。**修复**：改为 fail-closed 强制要求 `root_identity` 非空且与当前 `ScanTree` 根 `FileIdentity` 严格一致，否则返回 `draft-root-identity-required`；已补齐回归测试验证。
2. **SA-2（中低风险，Windows 重解析点与有界读 TOCTOU — 已修复）**：`crates/cleanup-proposal/src/lib.rs` 读取草案 JSON 初版在 `symlink_metadata` 之后调用无界 `fs::read`，且目录/文件链接判定仅用 `is_symlink()`。**修复**：Windows 平台改为同时校验 `FILE_ATTRIBUTE_REPARSE_POINT`（覆盖 NTFS Junction 与全部重解析点），读取改用 `File::take((MAX_PROPOSAL_FILE_BYTES + 1) as u64)` 有界读并在 `write_atomic` 前后复核目录与目标非重解析点；已补齐超大文件拒绝测试。
3. **SA-3（低-中风险，CLI 路径边界 — 已修复）**：`apps/mcp-server/src/config.rs` 初版未对可选 `--draft-inbox <DIR>` 做词法路径检查。**修复**：新增 `validate_draft_inbox_path`，拒绝空路径、NUL、相对路径、`.`/`..`、UNC 与设备前缀，已补齐单测与二进制实测。
4. **生命周期与并发边界加固（G2–G5 — 已修复）**：
   - `cleanup_candidates` 与 `cleanup_range_observation` 改为克隆 `Arc<ScanTree>` 后释放 `ScanRegistry` 锁再遍历，并引入单链接快路径与单遍批量硬链接统计，避免大卷上阻塞全局扫描互斥锁；
   - `create_cleanup_draft` 改为 `async` + `spawn_blocking`；
   - `ActiveExecutionGuard`（RAII）将进程级执行互斥锁保持至局部复扫结束；
   - `lib.rs` 窗口关闭（`CloseRequested | Destroyed`）显式触发 `CleanupRegistry::cancel_active()`；
   - `confirm_cleanup_plan` 与 `execute_cleanup_plan` 执行前通过 `ensure_plan_scan_current` 自动过期被新扫描取代的旧计划；
   - 内存中最多保留 `32` 份终态历史计划防长期使用内存累积；
   - `post_cleanup_rescan` 超过 `25,000` 预估条目时不再静默执行无进度整卷复扫，而是诚实返回 `rescanRequired: true` 引导用户点击显式重扫。

### 2.3 安全实测证据

- **依赖隔离证明**：`cargo tree -p slothspace-mcp --depth 2` 实测确认零 `cleanup-engine`、零 `tauri`、零 `tokio`/HTTP crate；`cargo_manifest_enforces_compile_time_zero_write_isolation` 测试与 `scripts/check-repo-hygiene.mjs` 双重门禁保护。
- **真实隔离 NTFS 回收站集成测试**（`TEMP`/`TMP` 绑定至 `D:\GitHub\SlothSpace\target\v02-recycle-temp`，测完自动清理）：
  - `cargo test -p windows-integration recycle::tests::reviewed_process_owned_file_moves_to_the_windows_recycle_bin -- --ignored --nocapture` — **PASS（0.45s）**
  - `cargo test -p windows-integration recycle::tests::reviewed_process_owned_long_unicode_file_moves_to_the_windows_recycle_bin -- --ignored --nocapture` — **PASS（0.24s）**
- **独立 `slothspace-mcp.exe` Release 二进制实机 E2E 验证**（隔离目录 `target\v02-mcp-qa`，测完自动清理）：
  - `--version` 返回 `slothspace-mcp 0.2.0`，`--help` 声明零破坏性执行；
  - 6 组非法 CLI 参数（相对路径、`..`、UNC、`\\?\`、非法 `--draft-inbox`）全部非零退出 fail-closed；
  - `--disable-draft-submit` 模式仅暴露 7 个只读工具，调用 `slothspace_submit_cleanup_draft` 返回 `isError: true`；
  - 完整 9 工具多轮 JSON-RPC 2.0 `stdio` 会话：拒绝注入 `"path": "C:\\Windows"`、正常完成只读扫描/分页/Top-K/搜索/问题摘要/`explain_rules`（`informOnly: true`、`reclaimableGuarantee: false`、`evaluated-inform-only`）、提交 Draft-only 草案（`executed: false`、`status: "pending-user-review"`）、`list_draft_statuses` 不泄漏 `targetPath`，且原测试夹具文件字节 100% 未修改。
- **独立生产 `SlothSpace.exe` 原生 IPC 安全实测**（通过 `tauri build --no-bundle` 构建，隔离 `WEBVIEW2_USER_DATA_FOLDER`）：
  - `get_app_info` 返回 `version: "0.2.0"`、`safetyMode: "preview-confirm-recycle-bin"`、`cleanupAvailable: true`，两项 `experimental*` 标志均为 `false`；
  - 9 条 `experimental-*` 命令全部返回 `Command ... not found`；
  - 9 次负向 IPC 探测（向 `create_cleanup_draft`、`import_cleanup_draft_proposal`、`dismiss_cleanup_draft_proposal`、`get_scan_scope`、`search_scan_nodes`、`open_scanned_item_location`、`open_cleanup_item_location` 注入非法 `path` 或穿越 `draftId`）全部被 Rust 严格拒绝；
  - **跨进程 `slothspace-mcp.exe` → `SlothSpace.exe` Draft Inbox 联调实测通过**：MCP 投递临时草案后桌面端 `list_cleanup_draft_inbox` 成功读出，未匹配扫描时调用 `import_cleanup_draft_proposal` 立即以 `scan-required-for-draft` fail-closed 拒绝，调用 `dismiss_cleanup_draft_proposal` 正常移出待审队列，随后清理临时文件且未影响用户目录；
  - `performance.getEntriesByType("resource")` 仅含 `http://tauri.localhost/*` 与 `http://ipc.localhost/*`，零外部网络请求。

### 2.4 剩余风险与未测条件（ADR-006）

- **本轮未在宿主机复测的项目**（保留 M3 既有隔离证据或延后至完整 M6 RC）：
  - 一次性 exFAT VHDX 挂载与回收站测试（`scripts/m3-disposable-vhd.ps1`，需独立管理员挂载；保留 M3 既有记录）；
  - NTFS `DELETE` 拒绝 ACL 协调脚本（`scripts/run-m3-acl-integration.ps1`，保留 M3 既有记录与 Rust 单测契约）；
  - Windows 10 x64、回收站禁用/配额耗尽/超大目标策略、FAT32/ReFS 实卷验证；
  - 隔离 VM / Windows Sandbox 中的 NSIS 安装包安装、覆盖升级与卸载实操；
  - 本机二进制尚未进行 Authenticode 代码签名（需用户在下载后核验 `SHA256SUMS.txt` 与 `BUILD_MANIFEST.txt`）。
- **Draft Inbox 本地同用户信任前提**：`%LOCALAPPDATA%\com.treehey.slothspace\draft-inbox\` 与当前 Windows 登录用户同权限；同用户下的其他本地程序理论上可写入待审草案，但该目录数据仅视作不可信建议，永不能绕过桌面端 `ScanTree` 重新绑定、根/项 `FileIdentity` 核验、`Space Guard` 与人类二次确认。

---

## 3. `slothspace-design-qa` 原生设计验收报告

**结论：PASS（受测 Windows 11 x64 NTFS 100% DPI 原生环境；未测环境组合已于第 3.4 节诚实列明）**

### 3.1 测试环境与构建模式

- **宿主机**：Windows 11 64-bit（`Microsoft Windows NT 10.0.26300.0`，`DisplayVersion 26H2`，Build `26300.10251`），逻辑 DPI 96（100%）。
- **工具链**：`rustc 1.98.1`、`cargo 1.98.1`、`Node v22.18.0`、`pnpm 10.13.1`。
- **原生构建模式**：`pnpm.cmd --filter '@slothspace/desktop' exec tauri build --no-bundle` 生成内嵌生产前端资源的独立 `target/release/SlothSpace.exe`（经隔离 `WEBVIEW2_USER_DATA_FOLDER` 启动并用 loopback CDP 截屏及布局测量）。
- **覆盖维度**：深色/浅色主题、简体中文/英文（`zh`/`en`）、`1440×900` 与 `900×500` 最小窗口、`prefers-reduced-motion: reduce`、指针与键盘操作、启动页 / 示例工作区 / Cleanup Basket 抽屉 / DetailsPanel。

### 3.2 已目视核验的原生截图证据

全部截图已保存至 gitignored 目录 `output/v0.2-native-qa/` 并逐张完成目视检查（`pageErrors: []`、`consoleErrors: []`、全部 `overflowX: false`、`hasM3Text: false`）：

- `output/v0.2-native-qa/01-start-dark-1440.png`：中文深色启动页（`1440×900`），真实 `C:`/`D:` NTFS 卷卡片、空间雕塑与操作按钮对齐清晰。
- `output/v0.2-native-qa/02-start-light-1440.png`：中文浅色启动页（`1440×900`），对比度与留白层次良好。
- `output/v0.2-native-qa/03-sample-workspace-dark-1440.png`：中文深色主工作区（`1440×900`），Treemap 稳居视觉中心，目录栏/顶部色带/DetailsPanel 无遮挡，右下角 `Cleanup Basket` 入口清晰。
- `output/v0.2-native-qa/04-sample-basket-dark-1440.png`：中文深色 Cleanup Basket 抽屉展开态（`1440×900`），摘要/序号/风险标签/默认保留说明/底部操作栏层次清楚无截断。
- `output/v0.2-native-qa/05-sample-workspace-light-en-1440.png`：英文浅色主工作区（`1440×900`），全界面英文完整、零中文残留、右下角 `Cleanup Basket 1 17.4 GB` 精准展示。
- `output/v0.2-native-qa/06-sample-workspace-dark-900x500.png`：中文深色最小可用窗口（`900×500`），自适应切换上下布局，无横向滚动条、无按钮重叠。
- `output/v0.2-native-qa/07-sample-reduced-motion-1440.png`：`prefers-reduced-motion: reduce` 下主工作区稳定渲染，无闪烁或错位。

### 3.3 本轮 UI 与交互修复摘要

- **G1 修复（紧凑索引跨页/搜索项持久化）**：`appStore` 新增只读展示快照 `nativeCleanupSnapshots`，在 `Workspace` 加入清理篮时留存节点展示信息，`NativeCleanupBasket` 按 `activeNodeMap -> indexedSearchNodes -> nativeCleanupSnapshots -> findNode -> fallback` 稳定渲染，彻底解决从 `Ctrl+K` 搜索或跨页目录加入清理篮后消失的问题（已由 `NativeCleanupBasket.test.tsx` 回归覆盖）。
- **G6/G7/G8 修复（双语一致、去内部标签与交互闭环）**：
  - `i18n.ts` 补齐 `t.cleanup` 全套中英双语字典，全面移除 `DetailsPanel` 与 `NativeCleanupBasket` 中的 `"M3"` 内部里程碑字样；
  - `DetailsPanel` 在清理预演模式补齐「在文件资源管理器中查看」入口；
  - `NativeCleanupBasket` 接入 `subscribeCleanupProgress` 实时展示逐项执行进度、补充部分扫描受阻引导与大范围执行后「重新扫描当前范围」显式按钮，并新增外部 Agent Draft Inbox 审阅卡片（带「外部 Agent 建议」醒目标识、单项建议理由、跳过项统计与独立导入/忽略按钮，全部中英文均由 `NativeCleanupBasket.test.tsx` 覆盖）。
- **构建实测排障**：原生启动实测发现直接 `cargo build --release -p slothspace-desktop` 未启用 `tauri/custom-protocol` 会加载 `localhost:1420`；改用 `tauri build` 验证内嵌生产前端的独立 `SlothSpace.exe` 一次通过。

### 3.4 未测组合（明确列出，不伪称已覆盖）

- Windows 10 x64 及第二台独立 Windows 11 物理机/VM；
- 系统级原生 125% / 150% / 200% DPI 缩放走查；
- Windows 原生高对比模式开关（High Contrast）人工走查；
- Narrator / NVDA 原生屏幕阅读器逐项语音播报实测；
- 原生窗口内通过系统文件夹对话框手工点选隔离夹具并触发真实 `NativeCleanupBasket` 回收站移入的截屏复演（由于 `pick_and_start_scan` 按安全红线禁止注入测试路径，本轮通过真实隔离 NTFS 回收站集成测试、跨进程 `slothspace-mcp` → `SlothSpace.exe` Draft Inbox IPC 实测及 7 项 `NativeCleanupBasket.test.tsx` 交互回归测试协同验证，并保留 `docs/M3_DESIGN_QA.md` 既有真实回收站 UI 留证）。

---

## 4. 全仓质量门禁实测清单

| 命令                                                                                     | 结果     | 说明                                                                                                                                      |
| ---------------------------------------------------------------------------------------- | -------- | ----------------------------------------------------------------------------------------------------------------------------------------- |
| `pnpm.cmd repo:check`                                                                    | **PASS** | `version 0.2.0`、`default = ["cleanup-basket"]`（零 `experimental-*`）、`slothspace-mcp` 零写依赖边界、跟踪文件与多语相对链接全量校验通过 |
| `pnpm.cmd format:check`                                                                  | **PASS** | 全仓 Prettier 格式检查通过                                                                                                                |
| `pnpm.cmd lint`                                                                          | **PASS** | `rules`、`apps/desktop`（`--max-warnings 0`）与根 ESLint 零警告通过                                                                       |
| `pnpm.cmd typecheck`                                                                     | **PASS** | `apps/desktop`、`rules`、`packages/treemap-engine` 类型检查通过                                                                           |
| `pnpm.cmd test`                                                                          | **PASS** | **194 通过、0 失败、2 显式跳过**（`shared-types` 6、`rules` 3、`treemap-engine` 8、`apps/desktop` 177）                                   |
| `pnpm.cmd build`                                                                         | **PASS** | Vite 生产前端构建通过                                                                                                                     |
| `cargo fmt --all --check`                                                                | **PASS** | 全仓 Rust 格式检查通过                                                                                                                    |
| `cargo clippy --workspace --all-targets --all-features -- -D warnings`                   | **PASS** | 全仓全特性 Clippy 零警告                                                                                                                  |
| `cargo clippy -p slothspace-desktop --no-default-features --all-targets -- -D warnings`  | **PASS** | 纯只读桌面宿主变体零警告                                                                                                                  |
| `cargo clippy -p slothspace-mcp --all-targets -- -D warnings`                            | **PASS** | 本地安全 MCP Server 零警告                                                                                                                |
| `cargo clippy -p windows-integration --no-default-features --all-targets -- -D warnings` | **PASS** | 剥离写适配器的 Windows 集成层零警告                                                                                                       |
| `cargo test --workspace --all-targets --quiet`                                           | **PASS** | **454 通过、0 失败**（含 `cleanup-proposal`、`scan-index`、`slothspace-mcp`、`slothspace-desktop` 等全仓单测与集成测试）                  |
| `cargo test -p slothspace-desktop --no-default-features --all-targets --quiet`           | **PASS** | 纯只读变体 52 通过、0 失败、3 忽略                                                                                                        |
| `cargo test -p slothspace-desktop --all-targets --all-features --quiet`                  | **PASS** | 全特性组合 123 通过、0 失败、13 忽略                                                                                                      |
| 隔离 NTFS 回收站集成测试（2 项 `--ignored`）                                             | **PASS** | `target\v02-recycle-temp` 隔离通过（0.45s + 0.24s），零触碰用户数据                                                                       |
| `slothspace-mcp.exe` Release 实机 E2E 校验                                               | **PASS** | 5 组实机测试全过，原夹具未修改                                                                                                            |
| `SlothSpace.exe` Release 原生窗口安全与设计校验                                          | **PASS** | 9 禁用命令 + 9 负向 IPC + 跨进程 Draft Inbox 联调 + 7 张原生多态截屏全部通过                                                              |
