# SlothSpace 0.2.0 Preview 发布说明（Release Notes）

> **See where your storage went, and reclaim it safely.**
> **看清空间去了哪里，再安全地收回来。**
>
> **Channel / 版本范围：`0.2.0 Preview`（Safe Cleanup Basket + Optional Local Zero-Write MCP / 安全清理篮与可选本地零写 MCP 预览版）**
> Building on `0.1.0 Preview`'s bounded-memory `ScanTree`, `0.2.0 Preview` unlocks the audited **Cleanup Basket** (preview-first, `Space Guard` system-path protection, explicit human confirmation, **Windows Recycle Bin only** — never silent permanent delete) and introduces an optional standalone zero-write local `stdio` MCP server (**`slothspace-mcp.exe`**, `ADR-009`) for external coding agents. All 9 `experimental-*` IPC commands remain excluded at compile time.

---

## 1. 分发产物、首发策略与校验（Download & Verification）

正式候选产物由 [`scripts/build-portable.ps1`](../../scripts/build-portable.ps1) 在**干净已跟踪 Git 工作树**（`Tracked-Tree-Clean: true`）上确定性构建（精确源码提交 SHA、工具链版本与文件哈希以随附 `BUILD_MANIFEST.txt` 与 `SHA256SUMS.txt` 为准）：

- **`SlothSpace-0.2.0-portable-x64.zip`（首发推荐 · 桌面免安装便携包）**：已在 **Windows 11 x64（NTFS）** 完成独立目录解压启动、安全 IPC 探测与多态视觉核验，无需管理员权限。内含 `SlothSpace.exe`、`LICENSE`、`README-PREVIEW.txt`、`THIRD_PARTY_NOTICES.txt` 与 `BUILD_MANIFEST.txt`。
- **`SlothSpace-0.2.0-mcp-x64.zip`（可选 · 本地安全 `stdio` MCP Server 免安装包）**：面向 Codex、Antigravity、Claude Code 等本地外部 Agent，内含编译期零写隔离的 `slothspace-mcp.exe`、`LICENSE`、`README.md`、`THIRD_PARTY_NOTICES.txt` 与 `BUILD_MANIFEST.txt`。
- **`BUILD_MANIFEST.txt` & `SHA256SUMS.txt`**：精确源码提交绑定清单与 SHA-256 校验文件。
- **NSIS 安装包策略（`SlothSpace_0.2.0_x64-setup.exe`）**：已完成 `installer.nsi` 静态安全复核（`currentUser` 模式、`RequestExecutionLevel user`、跳过静默下载 WebView2 引导程序）；按仓库隔离发布规范，在完成隔离虚拟机安装、覆盖升级与卸载实操留证前，本波次暂不作为公开 Release 下载资产提供。

在 PowerShell 中核验下载哈希：

```powershell
Get-FileHash .\SlothSpace-0.2.0-portable-x64.zip -Algorithm SHA256
Get-FileHash .\SlothSpace-0.2.0-mcp-x64.zip -Algorithm SHA256
```

> [!WARNING]
> **Unsigned Preview Binaries / 未代码签名提示**
> `0.2.0 Preview` 产物尚未进行 Authenticode 代码签名，首次运行时 Windows SmartScreen 可能提示“未知发布者”；运行前请对照 `SHA256SUMS.txt` 与 `BUILD_MANIFEST.txt` 校验哈希。

---

## 2. 核心新增与加固亮点（Highlights）

### 2.1 安全清理篮解封与大卷 `ScanTree` 适配（Safe Cleanup Basket）

- **全链路受控回收站边界**：前端仅传递不透明 `taskId`/`nodeId`/`planId`/`revision`（全部请求启用 `deny_unknown_fields`）；Rust 侧执行 `no-follow` 预检、卷文件系统能力核验（仅明确识别的 NTFS/exFAT 目标可进入可确认态）、集中式 `Space Guard` 系统路径保护（`Windows`、`Program Files`、`Program Files (x86)`、`ProgramData` 与卷根）、`Unknown`/`UserData` 高风险独立确认勾选、不可变计划锁定与进程级串行化 Windows `IFileOperation` 回收站移入（无永久删除退化、无隐藏提权、无任意 Shell 字符串）。
- **面向百万级节点 `ScanTree` 的性能与状态加固**：
  - 抽取共享紧凑索引 [`crates/scan-index`](../../crates/scan-index)，提供单遍批量硬链接统计与 $O(\text{depth} \times \text{fanout})$ CSR 自顶向下路径定位，并在克隆 `Arc<ScanTree>` 后释放 `ScanRegistry` 锁再遍历；
  - 前端保存只读展示快照 `nativeCleanupSnapshots`，解决紧凑索引模式下从 `Ctrl+K` 搜索或跨页目录加入清理篮后条目消失的问题（执行授权仍完全以 Rust `nodeId` 为准）；
  - `create_cleanup_draft` 异步化（`spawn_blocking`）、`ActiveExecutionGuard` 延长执行互斥锁至局部复扫完成、窗口关闭自动触发协同取消、新扫描自动过期旧计划、大范围执行后（`> 25,000` 预估条目）引导显式带进度重扫。
- **无路径本地 SQLite 操作审计与双语打磨**：
  - `%LOCALAPPDATA%\com.treehey.slothspace\slothspace.sqlite3`（绑定系统内置 `winsqlite3.dll`）仅记录不透明计划/项目 ID、状态迁移与汇总字节数，**不记录任何原始路径、文件名或文件内容**；
  - Cleanup Basket 与 Details Panel 完成中英双语（`zh`/`en`）补齐，移除内部里程碑标签，新增逐项实时进度展示与资源管理器定位按钮。

### 2.2 可选本地安全 `stdio` MCP Server（`slothspace-mcp`，[`ADR-009`](../adr/009-local-safe-mcp-server.md)）

- **编译期物理零写隔离**：独立二进制 [`apps/mcp-server`](../../apps/mcp-server/README.md) 启用 `#![forbid(unsafe_code)]`，以 `default-features = false` 依赖 `windows-integration`，在编译期物理排除 `cleanup-engine`、`tauri`、Windows 回收站/卸载写适配器及任何 HTTP/监听端口运行时，通过本地 `stdio` JSON-RPC 2.0 按需拉起、随会话退出。
- **显式根目录白名单（`--allow-root`）**：仅扫描启动参数显式授权并通过 `no-follow` 句柄 + `FileIdentity` 双重锚定的本地目录（最多 16 个）；自动拒绝相对路径、`.`/`..`、UNC、设备路径、符号链接与 Junction。支持 `--redact-paths` 脱敏用户主目录前缀，响应统一标记 `untrustedFilesystemData: true` 并清洗控制字符与 Unicode 双向覆盖字符。
- **7 个只读空间工具 + 2 个可选 Draft-only 草案工具**：
  - **只读查询**：`slothspace_list_authorized_roots`、`slothspace_scan_root`、`slothspace_get_scope`、`slothspace_get_top_consumers`、`slothspace_search_nodes`、`slothspace_get_scan_issues_summary`、`slothspace_explain_rules`（`informOnly: true`）；
  - **Draft-only 协作**（传入 `--disable-draft-submit` 可完全关闭）：`slothspace_submit_cleanup_draft`、`slothspace_list_draft_statuses`。仅向 `%LOCALAPPDATA%\com.treehey.slothspace\draft-inbox\` 投递有界纯声明草案（`<= 64` 项、`<= 64 KiB`、待审上限 `16` 份）；桌面端导入时强制要求当前活跃 `ScanTree`、强制核验根 `FileIdentity` 与单项 `FileIdentity`、丢弃外部宣称体积/风险，所有预演、`Space Guard` 阻断与二次确认均须由用户本人在 SlothSpace 桌面端完成。

---

## 3. 本地数据足迹、实测范围与已知限制（Privacy & Known Limitations）

- **本地数据位置（零遥测、零外网请求）**：
  - `ScanTree` 扫描结果仅驻留进程内存，关闭窗口即释放；
  - 清理操作无路径审计库：`%LOCALAPPDATA%\com.treehey.slothspace\slothspace.sqlite3`；
  - 外部 MCP 待审草案目录（仅在使用 Draft 协作时写入）：`%LOCALAPPDATA%\com.treehey.slothspace\draft-inbox\`；
  - WebView2 引擎缓存：`%LOCALAPPDATA%\com.treehey.slothspace\EBWebView`。
- **受测与未测矩阵（`ADR-006`，非完整 M6 RC）**：
  - **已实测**：Windows 11 x64（NTFS 本地卷，100% DPI）完整门禁、隔离 NTFS 回收站（含 `>260` 字符 Unicode 长路径）、独立便携包与 MCP 二进制 E2E 及跨进程 Draft Inbox 联调（详见 [`docs/V0_2_PREVIEW_REPORT.md`](../V0_2_PREVIEW_REPORT.md)）。
  - **未测组合（诚实披露）**：Windows 10 x64、特殊回收站策略（禁用 / 配额耗尽 / 超大目标）、原生 125%–200% 系统 DPI、Windows 原生高对比模式人工走查、Narrator / NVDA 屏幕阅读器语音实测及隔离 VM 中的 NSIS 安装/升级/卸载。
- **暂未纳入默认构建的后续里程碑**：Windows 已安装/便携应用归属（`M4B`）、可信官方卸载编排（`M4C`）与历史快照时间线（`M5`）。

---

## 4. 反馈与安全报告（Feedback & Security）

- 普通功能建议与 Bug 反馈：[GitHub Issues](https://github.com/treehey/SlothSpace/issues)
- 安全漏洞或边界绕过隐患：**请勿提交公开 Issue**，请通过 [GitHub 私密安全通告（Security Advisories）](https://github.com/treehey/SlothSpace/security/advisories/new) 联系维护者（详见 [`SECURITY.md`](../../SECURITY.md)）。
- 开源许可：[MIT License](../../LICENSE) · 第三方依赖声明：[`THIRD_PARTY_NOTICES.txt`](./THIRD_PARTY_NOTICES.txt)。
