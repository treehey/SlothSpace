# Privacy Notice · 隐私说明

**SlothSpace** is engineered as a **100% local-first** desktop instrument. Your storage layout, file names, application list, and usage habits belong solely to you.

---

## English

### 1. Zero Network Activity & Zero Telemetry

- **No Outbound Connections**: SlothSpace contains zero analytics SDKs, zero crash uploaders, zero account systems, zero cloud sync, and zero remote update/rule fetchers.
- **Enforced Content Security Policy**: The Tauri host enforces `default-src 'self'; connect-src ipc: http://ipc.localhost`, blocking external network calls from the UI layer.
- **Explicit Scope Selection**: In `0.1.0 Preview`, SlothSpace only reads filesystem metadata within local drives or folders that you explicitly select during the current session. It never scans in the background on system startup.

### 2. Local Data Footprint (`0.1.0 Preview`)

- **Scan Results**: Held exclusively in process memory (`ScanTree`) and discarded immediately when you start a new scan or close the application. No SQLite database (`slothspace.sqlite3`) is created in the default `0.1.0 Preview` read-only build.
- **WebView2 Runtime Cache**: Microsoft Edge WebView2 maintains its standard local browser-engine profile folder under `%LOCALAPPDATA%\com.treehey.slothspace\EBWebView` (even when running the portable executable). SlothSpace does not store user scan trees in this directory, and you may delete `%LOCALAPPDATA%\com.treehey.slothspace` at any time after closing the app.
- **Issue Reports**: If you choose to report a bug on GitHub, SlothSpace never uploads logs automatically. Always redact personal usernames and private folder names before sharing screenshots or text.

---

## 简体中文

### 1. 零联网与零遥测承诺

- **无任何外部通信**：SlothSpace 不内置任何统计分析 SDK、崩溃自动上传、账号登录、云同步或远程规则拉取逻辑。
- **宿主级 CSP 强制隔离**：Tauri 窗口强制执行 `default-src 'self'; connect-src ipc: http://ipc.localhost`，从底层阻断前端发起任何外部网络请求。
- **用户显式授权范围**：在 `0.1.0 Preview` 中，应用仅在当前会话内读取你主动点击选择的本地卷或文件夹元数据，绝不开机自启或在后台静默全盘扫描。

### 2. 本地数据痕迹说明（`0.1.0 Preview`）

- **扫描结果仅驻留内存**：扫描生成的紧凑索引树（`ScanTree`）仅保存在当前进程内存中，关闭窗口即刻释放；默认只读发行版不会创建或写入任何 SQLite 数据库文件。
- **WebView2 运行时缓存位置**：Windows 系统自带的 Microsoft Edge WebView2 引擎会在 `%LOCALAPPDATA%\com.treehey.slothspace\EBWebView` 下维护标准渲染缓存目录（免安装便携版同样使用该系统目录）。应用不会在其中持久化你的扫描文件清单；退出程序后可随时手动删除 `%LOCALAPPDATA%\com.treehey.slothspace`。
- **问题反馈隐私提醒**：应用绝不会自动上传任何日志。如需在 GitHub 提交 Issue，请务必先行隐去截图或路径中的个人用户名与私人文件夹名称。
