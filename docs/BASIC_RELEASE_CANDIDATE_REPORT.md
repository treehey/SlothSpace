# SlothSpace 0.1.0 Preview 候选审阅与门禁报告（B3–B6）

日期：2026-11-29（Asia/Shanghai）
分支：`main`
代码溯源约束：默认由 [`scripts/build-portable.ps1`](../scripts/build-portable.ps1) 强制校验已跟踪 Git 工作树干净（`Tracked-Tree-Clean: true`），并将精确 `HEAD` 提交 SHA、工具链版本与文件哈希写入 `output/release/BUILD_MANIFEST.txt`、便携包内 `BUILD_MANIFEST.txt` 及 `output/release/SHA256SUMS.txt`
目标渠道：`0.1.0 Preview`（只读空间分析版；首发优先交付已完成复验的免安装便携包 ZIP；非完整产品 M6 RC）

---

## 1. 候选身份与版本一致性

| 检查项                                                    | 实际值                                                                                                                  | 结果              |
| --------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------- | ----------------- |
| 根 `Cargo.toml` `workspace.package.version`               | `0.1.0`                                                                                                                 | 一致              |
| 根 `package.json` / `apps/desktop/package.json` `version` | `0.1.0`                                                                                                                 | 一致              |
| `apps/desktop/src-tauri/tauri.conf.json` `version`        | `0.1.0`                                                                                                                 | 一致              |
| `apps/desktop/src-tauri/Cargo.toml` 默认 `features`       | `default = []`                                                                                                          | 只读默认构建      |
| `apps/desktop/src-tauri/capabilities/default.json`        | `permissions: ["core:default"]`                                                                                         | 最小 WebView 权限 |
| 跟踪文件卫生检查（`git ls-files`）                        | 无 `.db`/`.sqlite`/`.exe`/`.zip`/`.env` 或密钥入库；维护者本地 `fixtures/application-ownership/` 保持未跟踪且未打入产物 | 通过              |

---

## 2. 分发构建产物、精确提交绑定与 SHA-256 校验（B3）

通过 `[scripts/build-portable.ps1](../scripts/build-portable.ps1)` 与 `[apps/desktop/src-tauri/tauri.preview-installer.conf.json](../apps/desktop/src-tauri/tauri.preview-installer.conf.json)` 以默认 Cargo features（`default = []`）从**干净已跟踪提交**生成 `output/release/` 候选产物。

> **精确提交绑定说明**：为避免“先打包写哈希、再提交报告导致 `HEAD` 漂移”的循环问题，`scripts/build-portable.ps1` 现默认拒绝未提交的已跟踪工作树改动，自动采集 `git rev-parse HEAD`、分支名、UTC 构建时间、`rustc`/`cargo`/`node`/`pnpm` 版本与精确字节数/SHA-256，同步写入 `output/release/BUILD_MANIFEST.txt`（及便携包根目录 `BUILD_MANIFEST.txt`）与 `output/release/SHA256SUMS.txt`。每次候选打包的唯一权威哈希与源码提交绑定记录以 `output/release/BUILD_MANIFEST.txt` 与 `output/release/SHA256SUMS.txt` 为准。

| 产物文件                                        | 分发定位与验证状态                                                                  | 校验与溯源凭据                                  |
| ----------------------------------------------- | ----------------------------------------------------------------------------------- | ----------------------------------------------- |
| `SlothSpace.exe`（便携包内主程序）              | 默认只读生产二进制（未签名），已完成启动、16 条禁用 IPC 与 8 次负向探测实测         | 见 `output/release/BUILD_MANIFEST.txt`          |
| `SlothSpace-0.1.0-portable-x64.zip`             | **0.1.0 Preview 首发主推免安装便携包**（已完成独立目录解压启动与大卷复验）          | 见 `SHA256SUMS.txt` 及包内 `BUILD_MANIFEST.txt` |
| `SlothSpace_0.1.0_x64-setup.exe`（NSIS 安装包） | 当前用户安装包（已完成 `installer.nsi` 静态审查；**待隔离 VM 安装/覆盖/卸载实测**） | 见 `SHA256SUMS.txt` 与 `BUILD_MANIFEST.txt`     |

免安装 ZIP 内含文件：

- `SlothSpace.exe`（默认只读构建主程序）
- `LICENSE`（MIT License 原文）
- `README-PREVIEW.txt`（中英双语使用说明、数据位置、未签名提示、免安装首发说明与 GitHub 私密安全通告地址）
- `THIRD_PARTY_NOTICES.txt`（精确对齐 `pnpm-lock.yaml` 与 `Cargo.lock` 默认特性图的 8 个前端运行时包与 241 个链接 Rust crate 许可证及 MPL-2.0 源码地址清单）
- `BUILD_MANIFEST.txt`（记录构建对应的精确 Git 提交 SHA、`Tracked-Tree-Clean` 状态、工具链版本与 `SlothSpace.exe` SHA-256）

### 2.1 免安装版首次启动与数据位置实测

1. 将 `SlothSpace-0.1.0-portable-x64.zip` 解压至独立运行目录 `%TEMP%\slothspace-portable-verify`，核对包内 `BUILD_MANIFEST.txt` 记录的 `Source-Commit` 与当前 `HEAD` 一致、`Tracked-Tree-Clean: true`，且解压后的 `SlothSpace.exe` SHA-256 与 `SHA256SUMS.txt` 完全匹配。
2. 在无 Vite 开发服务器的条件下直接启动 `%TEMP%\slothspace-portable-verify\SlothSpace.exe`，通过 loopback CDP 连接实测：
   - 窗口标题为 `SlothSpace`，内嵌生产前端资源正常加载并渲染启动页（截图保存于 `output/release/verify/portable-start.png`）；`get_app_info` 返回 `safetyMode=read-only-analysis`、`cleanupAvailable=false`、两项实验开关均为 `false`；
   - `list_scan_roots` 正常返回本机 2 个就绪 NTFS 卷；
   - 逐一调用 16 条清理与实验命令（`cancel_cleanup_execution`、`confirm_cleanup_plan`、`create_cleanup_draft`、`execute_cleanup_plan`、`preview_cleanup_plan`、`revise_cleanup_draft`、`open_cleanup_item_location`、`cleanup_available`、`debug_get_experimental_semantic_v1`、`get_experimental_storage_explanation_summary_v1`、`get_experimental_storage_explanation_subject_details_v1`、`get_experimental_app_map_summary_v1`、`get_experimental_app_map_subject_details_v1`、`cancel_experimental_app_map_v1`、`experimental_app_map_available`、`get_application_catalog`），**16 条全部返回 `Command ... not found`**；
   - 对 4 条只读敏感命令（`open_scanned_item_location`、`rescan_current_root`、`get_scan_scope`、`search_scan_nodes`）分别发起 8 次负向 IPC 探测（注入非法 `path` 字段及过期 `taskId`），**8 次全部被 Rust 严格拒绝**；
   - 示例空间详情面板已实测按千分位展示文件数（如 `1,067 个`）；
   - `performance.getEntriesByType("resource")` 仅包含本地 `http://ipc.localhost/*` 调用，无任何外部网络请求；
   - 启动前后对比 `%LOCALAPPDATA%\com.treehey.slothspace\slothspace.sqlite3*` 的 `LastWriteTime` 与 `Length`，**完全未变**（`SQLite unchanged: True`），确认默认发行版不初始化或触碰 SQLite 数据库；
   - 实际本地痕迹位置：WebView2 运行时在 `%LOCALAPPDATA%\com.treehey.slothspace\EBWebView` 维护浏览器引擎缓存，应用自身不持久化用户扫描数据；该事实已写入 `README-PREVIEW.txt` 与 `RELEASE_NOTES_0.1.0_PREVIEW.md`。
   - 验证结束后已终止进程并清理 `%TEMP%\slothspace-portable-verify`。

### 2.2 真实大卷端到端扫描、取消、下钻与搜索复验（本机 `D:` 618 GiB / 228.7 万项）

在解压后的 Release 便携版 `SlothSpace.exe` 上直接扫描本机真实 `D:` 卷（`2,287,352` 观察项、`11,249` 条权限/重解析问题、`618.54 GiB` 逻辑容量，原始日志 `output/release/verify/scan-d-fixed.log`）：

| 指标                                   | 修复前（`2f49bcf`，约 69.9 万项时）     | 修复后（本候选，完整 228.7 万项）                                                               |
| -------------------------------------- | --------------------------------------- | ----------------------------------------------------------------------------------------------- |
| 扫描中峰值内存（`SlothSpace.exe`）     | `2,974.2 MB`（持续飙升）                | `1,161.0 MB`（汇总释放后稳态 **`476.2 MB`**）                                                   |
| 扫描中峰值内存（`msedgewebview2.exe`） | `3,903.8 MB`（IPC 积压致渲染冻结）      | **`599.1 MB`**（从 15 万至 228 万项保持恒定无增长）                                             |
| 扫描期 UI 帧率 / 最大帧间隔            | 界面冻结（截图 20s 超时、取消 5s 超时） | `53–54 帧 / 400 ms`（~135 FPS），稳态最大帧间隔 `8–9 ms`                                        |
| 中途点击「取消扫描」（约 34 万项时）   | 点击 5s 超时失败                        | **`469.4 ms`** 完成取消，`SlothSpace.exe` 降至 `44.7 MB`                                        |
| 完整扫描完成后稳态总内存               | `4,854–5,771 MB`                        | **`1,074.0 MB`**（含 228.7 万项全量可搜索索引）                                                 |
| 全盘 `package.json` 搜索与跨层点击定位 | 未通过（此前在全盘测试中冻结/超时）     | **`803.5 ms`** 命中 `17,770` 条（返回前 200），点击成功跳转至目标子项目目录（已脱敏）并展示详情 |
| Windows `RADAR_PRE_LEAK_64` 事件       | 双向触发（`SlothSpace` 与 `WebView2`）  | **`0` 条**（最近 15 分钟 Application 日志核查）                                                 |

截图证据保存于 gitignored 目录 `output/release/verify/`：`scan-d-mid.png`、`scan-d-complete.png`、`scan-d-drill.png`、`scan-d-search.png`、`scan-d-search-reveal.png`，`pageErrors` 为空。

### 2.3 NSIS 安装包配置与安全边界核查

1. 核对生成的 `target/release/nsis/x64/installer.nsi`：
   - `INSTALLMODE` 为 `"currentUser"`，`RequestExecutionLevel user`（不请求管理员提权）；
   - 已嵌入 MIT `LICENSE` 与 `icons/icon.ico`，包含 `SimpChinese` 与 `English` 双语资源；
   - `INSTALLWEBVIEW2MODE` 为空（`webviewInstallMode.type = "skip"`，不静默下载或运行外部引导程序）；
   - 卸载注册表路径为 `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\SlothSpace`。
2. **宿主机安全约束说明**：遵循 [SAFETY.md](./SAFETY.md) 与 [CONTRIBUTING.md](../CONTRIBUTING.md) 的宿主机隔离红线（涉及状态变更的测试仅允许使用 Mock、仓库夹具、进程独占临时目录、一次性卷或隔离虚拟机，严禁触碰真实用户数据/应用/注册表），**未在当前开发宿主机上直接运行 `SlothSpace_0.1.0_x64-setup.exe` 修改真实用户 `HKCU` 注册表或开始菜单**。安装包在隔离 VM / Windows Sandbox 中的安装、覆盖与卸载实操留证列为公开发布前的隔离环境检查项。

---

## 3. 全仓质量门禁结果（B4）

所有门禁均在当前工作树上实测通过：

| 命令                                                                                         | 结果     | 说明                                                                                                                 |
| -------------------------------------------------------------------------------------------- | -------- | -------------------------------------------------------------------------------------------------------------------- |
| `pnpm.cmd repo:check`                                                                        | **PASS** | 版本一致性、`default = []` 只读边界、Git 跟踪文件/本机路径卫生与多语文档相对链接全量通过                             |
| `pnpm.cmd format:check`                                                                      | **PASS** | 全仓 Prettier 格式检查通过                                                                                           |
| `pnpm.cmd lint`                                                                              | **PASS** | `rules`、`apps/desktop`（`--max-warnings 0`）与根 ESLint 通过                                                        |
| `pnpm.cmd typecheck`                                                                         | **PASS** | `apps/desktop`、`rules`、`packages/treemap-engine` 类型检查通过                                                      |
| `pnpm.cmd test`                                                                              | **PASS** | 全仓 191 项通过（`shared-types` 6 项、`rules` 3 项、`treemap-engine` 8 项、`apps/desktop` 174 项；2 项显式基准跳过） |
| `pnpm.cmd build`                                                                             | **PASS** | Vite 生产前端构建通过                                                                                                |
| `cargo fmt --all --check`                                                                    | **PASS** | 全仓 Rust 格式检查通过                                                                                               |
| `cargo clippy -p slothspace-desktop --no-default-features --all-targets -j 1 -- -D warnings` | **PASS** | 默认只读发行目标零警告通过                                                                                           |
| `cargo clippy --workspace --all-targets --all-features -j 1 -- -D warnings`                  | **PASS** | 全仓全特性 Clippy 零警告通过                                                                                         |
| `cargo test -p slothspace-desktop --no-default-features --all-targets -j 1 --quiet`          | **PASS** | 56 通过、0 失败、3 忽略（含真实 NTFS `ScanTree` 索引定位、文件变更重扫与旧任务退休回归）                             |
| `cargo test --workspace --all-targets -j 1 --quiet`                                          | **PASS** | 430 通过、0 失败、19 忽略                                                                                            |
| `cargo test -p slothspace-desktop --all-targets --all-features -j 1 --quiet`                 | **PASS** | 123 通过、0 失败、13 忽略                                                                                            |

---

## 4. 发行范围设计与安全审查（B4）

### 4.1 `slothspace-safety-audit`（0.1.0 Preview 只读范围）：**PASS**

- **攻击面与已注册命令**：默认构建仅在 `apps/desktop/src-tauri/src/lib.rs` 注册 11 条只读命令：`get_app_info`、`simulate_scan`、`list_scan_roots`、`pick_and_start_scan`、`start_volume_scan`、`rescan_current_root`、`get_scan_status`、`get_scan_scope`、`search_scan_nodes`、`cancel_scan`、`open_scanned_item_location`。
- **写路径隔离**：`cleanup_service`、`semantic_debug`、`storage_explanation`、`application_catalog_service` 均由 `#[cfg(feature = "...")]` 在编译期隔离；Release 二进制实测 16 条非首发命令全部 `not found`，且不创建 `slothspace.sqlite3`。
- **只读索引查询边界**：`get_scan_scope` 与 `search_scan_nodes` 均启用 `deny_unknown_fields`，仅接受严格校验的不透明 `taskId`/`nodeId` 与有界分页/搜索参数（拒绝任意路径字段），仅绑定当前已完成/部分完成扫描任务的不可变 `Arc<ScanTree>` 执行纯内存查询，不执行任何磁盘/注册表/Shell 访问，响应尺寸严格有界（单页 `<= 1,024`，搜索 `<= 1,000`）。
- **路径与定位边界**：前端无法传入任意文件系统路径启动扫描或定位；`rescan_current_root` 与 `open_scanned_item_location` 仅接受不透明 `taskId`/`attemptId`/`nodeId`，由 Rust 从当前完整完成扫描的根句柄锚点出发，通过 `no-follow` 复核 `FileIdentity`、重解析标签与最终规范路径，且全局最多 1 个定位/预检 worker。

### 4.2 `slothspace-design-qa`（0.1.0 Preview 受测范围）：**PASS（受测环境）**

- **已验证原生流程**：
  - `crates/fs-model` 真实扫描、目录/文件 Explorer 定位（经 Windows Shell COM 核实 `SelectedItems`）、连续 3 次当前范围重扫、旧任务定位拒绝，以及进程自建 10,000 文件夹具的原生取消（见 `[BASIC_REVEAL_REPORT.md](./BASIC_REVEAL_REPORT.md)`、`[BASIC_RESCAN_REPORT.md](./BASIC_RESCAN_REPORT.md)`）；
  - 启动页与 Space Map 在 `1440×900` 与 `900×500` 最小窗口、深色/浅色主题、中/英文、减少动画、目录栏折叠（`inert` 隔离与搜索自动展开）、三端联动容量构成色带（`DirectorySidebar` ⇄ `Scope Ribbon` ⇄ `TreemapCanvas`）、多色矿物调色与凹陷嵌套托盘预览、悬停毛玻璃 Tooltip、`?` 快捷键浮层及 `Ctrl+L` 路径复制的原生 WebView2 复验（截图见 `output/release/verify/ui-start-dark-1440.png`、`ui-start-light-1440.png`、`ui-start-dark-900x500.png`、`ui-scan-modal-dark.png`、`ui-real-d-dark-1440.png`、`ui-real-d-light-1440.png`、`ui-real-d-en-light-1440.png`、`ui-real-d-drill.png`、`ui-real-d-900x500.png`，全部 `overflowX: false`）。
- **未测组合（明确列出，不伪称已覆盖）**：
  - Windows 10 x64 及第二个独立 Windows 11 物理机/VM；
  - exFAT / FAT32 / ReFS 文件系统卷；
  - 系统级 125% / 150% / 200% 原生 DPI 缩放与 Windows 高对比模式人工走查；
  - Narrator / NVDA 原生屏幕阅读器语音播报实测；
  - 真实超大目录/整盘冷缓存端到端扫描耗时基线（不做扫描速度承诺）。

---

## 5. 发布资料核对（B5）与候选结论（B6）

- 已生成并与实际构建产物对齐的资料：
  - `[docs/release/README-PREVIEW.txt](./release/README-PREVIEW.txt)`（已打入便携包 ZIP）
  - `[docs/release/THIRD_PARTY_NOTICES.txt](./release/THIRD_PARTY_NOTICES.txt)`（已打入便携包 ZIP，精确对齐锁文件运行时依赖）
  - `[docs/release/RELEASE_NOTES_0.1.0_PREVIEW.md](./release/RELEASE_NOTES_0.1.0_PREVIEW.md)`
  - `output/release/BUILD_MANIFEST.txt`（亦随便携包打入，绑定精确源码提交 SHA 与工具链信息）
  - `output/release/SHA256SUMS.txt`
- **首发分波次交付建议与公开发布前事项**：
  1. **首发渠道建议**：优先发布已完成启动、16 条非首发命令隔离、SQLite 零触碰与真实大卷复验的免安装便携包 **`SlothSpace-0.1.0-portable-x64.zip`**（附 `SHA256SUMS.txt` 与 `BUILD_MANIFEST.txt`）；
  2. **安装包后续补齐**：在隔离 VM / Windows Sandbox 中对 `SlothSpace_0.1.0_x64-setup.exe` 完成安装、覆盖升级与卸载实测留证后，再将其纳入公开 Release 推荐下载；
  3. **未签名状态披露**：产物当前未做 Authenticode 代码签名（五语 README、`README-PREVIEW.txt` 与 Release Notes 均已显式披露 SmartScreen 提示及 SHA-256 / `BUILD_MANIFEST.txt` 核验方式）；
  4. **发布授权门禁**：需维护者审阅最终提交绑定的本地产物与哈希清单后，另行明确授权方可推送远程分支或创建公开 GitHub Release。
