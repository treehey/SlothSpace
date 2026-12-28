# Privacy Notice · 隐私说明

**SlothSpace** is engineered as a **100% local-first** desktop instrument. Your storage layout, file names, application list, and usage habits belong solely to you.

---

## English

### 1. Zero Network Activity & Zero Telemetry

- **No Outbound Connections**: SlothSpace contains zero analytics SDKs, zero crash uploaders, zero account systems, zero cloud sync, and zero remote update/rule fetchers.
- **Enforced Content Security Policy**: The Tauri host enforces `default-src 'self'; connect-src ipc: http://ipc.localhost`, blocking external network calls from the UI layer.
- **Explicit Scope Selection**: SlothSpace only reads filesystem metadata within local drives or folders that you explicitly select during the current session. It never scans in the background on system startup.

### 2. Local Data Footprint (`0.2.0 Preview`)

- **Scan Results**: Held exclusively in process memory (`ScanTree`) and discarded immediately when you start a new scan or close the application.
- **Local Cleanup Audit Log (`slothspace.sqlite3`)**: When Cleanup Basket (`cleanup-basket`, enabled in `0.2.0 Preview`) is built in, SlothSpace initializes `%LOCALAPPDATA%\com.treehey.slothspace\slothspace.sqlite3` to record crash-safe operation state transitions (`pending` / `running` / terminal status). **No raw paths, display paths, filenames, or file contents are stored in this database**—only opaque plan/item IDs, timestamps, byte totals, and stable result codes.
- **Optional External Draft Inbox (`draft-inbox/`)**: If you explicitly configure the optional local `stdio` MCP server (`slothspace-mcp`, ADR-009) with an external local agent (such as Codex, Antigravity, or Claude Code), draft proposals are written locally under `%LOCALAPPDATA%\com.treehey.slothspace\draft-inbox\`. Metadata returned by `slothspace-mcp` enters the context of the external agent you choose to run; pass `--redact-paths` to mask user-profile prefixes, or `--disable-draft-submit` for strictly read-only mode.
- **WebView2 Runtime Cache**: Microsoft Edge WebView2 maintains its standard local browser-engine profile folder under `%LOCALAPPDATA%\com.treehey.slothspace\EBWebView` (including portable builds). Deleting `%LOCALAPPDATA%\com.treehey.slothspace` after closing the app removes all local app caches and audit/draft files without touching your user files.
- **Issue Reports**: SlothSpace never uploads logs automatically. Always redact personal usernames and private folder names before sharing screenshots or text.

---

## 简体中文

### 1. 零联网与零遥测承诺

- **无任何外部通信**：SlothSpace 不内置任何统计分析 SDK、崩溃自动上传、账号登录、云同步或远程规则拉取逻辑。
- **宿主级 CSP 强制隔离**：Tauri 窗口强制执行 `default-src 'self'; connect-src ipc: http://ipc.localhost`，从底层阻断前端发起任何外部网络请求。
- **用户显式授权范围**：应用仅在当前会话内读取你主动点击选择的本地卷或文件夹元数据，绝不开机自启或在后台静默全盘扫描。

### 2. 本地数据痕迹说明（`0.2.0 Preview`）

- **扫描结果仅驻留内存**：扫描生成的紧凑索引树（`ScanTree`）仅保存在当前进程内存中，启动新扫描或关闭窗口即刻释放。
- **本地清理审计库（`slothspace.sqlite3`）**：启用安全清理篮（`0.2.0 Preview` 默认启用）后，应用会在 `%LOCALAPPDATA%\com.treehey.slothspace\slothspace.sqlite3` 记录防崩溃中断的逐项状态迁移日志。**该数据库不记录任何原始路径、展示路径、文件名或文件内容**，仅记录不透明计划/项目 ID、时间戳、汇总字节数与稳定结果码。
- **可选本地 MCP 与外部草案队列（`draft-inbox/`）**：`slothspace-mcp`（ADR-009）默认不启动、不监听任何网络端口。仅当你主动将其配置到外部本地 Agent（如 Codex、Antigravity、Claude Code）时，返回给该 Agent 的目录元数据才会进入你所选 Agent 的上下文；可使用 `--redact-paths` 对用户目录前缀脱敏，或使用 `--disable-draft-submit` 关闭草案提交。Draft-only 待审草案存放在本地 `%LOCALAPPDATA%\com.treehey.slothspace\draft-inbox\`。
- **WebView2 运行时缓存位置**：Windows 系统自带的 Microsoft Edge WebView2 引擎会在 `%LOCALAPPDATA%\com.treehey.slothspace\EBWebView` 下维护标准渲染缓存目录（免安装便携版同样使用该系统目录）。退出程序后可随时手动删除 `%LOCALAPPDATA%\com.treehey.slothspace`，不会影响任何个人文件。
- **问题反馈隐私提醒**：应用绝不会自动上传任何日志。如需在 GitHub 提交 Issue，请务必先行隐去截图或路径中的个人用户名与私人文件夹名称。
