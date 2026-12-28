<div align="center">
  <img src="./docs/assets/logo.png" alt="SlothSpace" width="96" height="96" />

  <h1>SlothSpace</h1>

  <p><strong>看清 Windows 存储空间去了哪里，并通过“先预演、仅走回收站”的安全清理篮与可选本地零写 MCP 安全回收空间。</strong></p>

  <p>
    <a href="https://github.com/treehey/SlothSpace/releases/tag/v0.2.0-preview"><img src="https://img.shields.io/github/v/release/treehey/SlothSpace?include_prereleases&style=flat-square&label=preview&color=3ca675" alt="最新预览版" /></a>
    <a href="https://github.com/treehey/SlothSpace/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/treehey/SlothSpace/ci.yml?branch=main&style=flat-square&label=CI" alt="CI 状态" /></a>
    <img src="https://img.shields.io/badge/Windows%2011%20x64-NTFS-0078D4?style=flat-square" alt="Windows 11 x64 NTFS" />
    <a href="./LICENSE"><img src="https://img.shields.io/badge/license-MIT-4b5563?style=flat-square" alt="MIT 许可证" /></a>
  </p>

  <p>
    <a href="./README.md">English</a> ·
    <strong>简体中文</strong>
  </p>

  <p>
    <a href="https://github.com/treehey/SlothSpace/releases/download/v0.2.0-preview/SlothSpace-0.2.0-portable-x64.zip"><strong>⬇ 下载 Windows 免安装版（Portable ZIP）</strong></a>
    &nbsp;·&nbsp;
    <a href="https://github.com/treehey/SlothSpace/releases/download/v0.2.0-preview/SlothSpace-0.2.0-mcp-x64.zip">本地 MCP 包</a>
    &nbsp;·&nbsp;
    <a href="https://github.com/treehey/SlothSpace/releases/tag/v0.2.0-preview">发行说明与校验哈希</a>
  </p>
</div>

<div align="center">
  <img src="./docs/assets/demo-workflow.gif" alt="SlothSpace 实机闭环演示：选择目录、浏览空间地图、Ctrl+K 即时搜索、在资源管理器定位与重新扫描" width="100%" />
  <p><sub><em>选择目录、查看嵌套空间占比、<code>Ctrl+K</code> 全范围定位任意文件、在资源管理器中核验并重新扫描。</em></sub></p>
</div>

---

## 下载体验（`0.2.0 Preview`）

**SlothSpace `0.2.0 Preview`** 是基于 Rust、Tauri 2 与 React 构建的本地优先 Windows 存储空间分析与安全回收工具。扫描始终保持严格只读；经你审阅的清理目标需经过 **Cleanup Basket 安全清理篮** 预演、`Space Guard` 系统路径保护、人类二次确认后，统一移入 **Windows 回收站**（绝不静默永久删除）。同时提供可选的独立本地零写 `stdio` MCP Server（`slothspace-mcp.exe`），支持 Codex / Antigravity / Claude Code 查询已授权目录并提交 Draft-only 清理草案，由你在桌面端本人审核决策。

- **桌面免安装便携包（解压即用，无需管理员权限）**：[下载 `SlothSpace-0.2.0-portable-x64.zip`](https://github.com/treehey/SlothSpace/releases/download/v0.2.0-preview/SlothSpace-0.2.0-portable-x64.zip)
  1. 解压到任意文件夹，直接运行 `SlothSpace.exe`。
  2. 选择本地驱动器或指定目录开始扫描（过程随时可取消）。
  3. 在空间地图或 `Ctrl+K` 搜索中核验目录与文件，可点击 **在资源管理器中查看**，或将普通文件/子目录加入 **Cleanup Basket** 预演并移入 Windows 回收站。
- **可选本地安全 MCP Server**：[下载 `SlothSpace-0.2.0-mcp-x64.zip`](https://github.com/treehey/SlothSpace/releases/download/v0.2.0-preview/SlothSpace-0.2.0-mcp-x64.zip)（内含 `slothspace-mcp.exe`，用法见 [`apps/mcp-server/README.md`](./apps/mcp-server/README.md)）。

> **系统要求与安全校验**：已在 **Windows 11 x64（NTFS）** 实机验证（系统自带 WebView2 Runtime）。当前预览版尚未进行代码签名，首次运行可能触发 Windows SmartScreen 提示；请在 [Release 页面](https://github.com/treehey/SlothSpace/releases/tag/v0.2.0-preview) 对照 `SHA256SUMS.txt` 与 `BUILD_MANIFEST.txt` 核验哈希：
>
> ```powershell
> Get-FileHash .\SlothSpace-0.2.0-portable-x64.zip -Algorithm SHA256
> ```
>
> _NSIS 安装包待隔离虚拟机完成安装、覆盖升级与卸载实测后正式推荐，当前优先建议使用免安装便携包。_

---

## 核心特性

- **交互式空间地图**：矩形树图（Treemap）结合次级目录嵌套预览、目录树、顶部构成条与详情面板实时联动。
- **准确的 NTFS 容量语义**：自由切换**逻辑大小**与**实际占用**；同卷硬链接仅计一次物理空间；默认不跟随符号链接与目录联接（Junction），避免循环遍历；无权限目录如实标示，不伪装成 `0 B`。
- **大卷实测验证**：Rust 紧凑内存索引（`ScanTree`）配合有界预览流，已在一个约 229 万项的 NTFS 卷上实测验证了完整扫描、全范围搜索与中途取消（见[测试条件与实测记录](./docs/BASIC_RELEASE_CANDIDATE_REPORT.md#22-真实大卷端到端扫描取消下钻与搜索复验本机-d-618-gib--2287-万项)）。
- **本地即时搜索与筛选**：`Ctrl+K` 全范围检索文件名/目录名，支持按类型、修改时间和排序方式过滤。
- **安全清理篮（仅走 Windows 回收站）**：基于不透明 ID 的服务端预演、`Space Guard` 集中保护（`Windows`、`Program Files`、`ProgramData` 与卷根）、高风险/未知项独立确认、逐项可取消执行、无路径本地 SQLite 操作审计（`%LOCALAPPDATA%\com.treehey.slothspace\slothspace.sqlite3`）与执行后复扫。
- **可选本地安全 MCP Server（`slothspace-mcp`）**：独立零写 `stdio` JSON-RPC 2.0 二进制（`#![forbid(unsafe_code)]`，编译期物理隔离 `cleanup-engine` / `tauri` / HTTP）。支持通过显式 `--allow-root` 向本地外部 Agent 提供 7 个只读空间工具及 2 个可选 Draft-only 草案协作工具（传入 `--disable-draft-submit` 切换纯只读），绝不直接删除文件。
- **核验后定位与一键重扫**：打开资源管理器前以 `no-follow` 重新核验对象身份；外部处理完文件后可一键重扫当前根目录。
- **完全离线、零遥测**：无账号、无云同步、无统计上报、零外部网络请求（严格 CSP `default-src 'self'`）。
- **无障碍与双语**：内置深色 / 浅色主题、中英双语切换、减少动画模式、全键盘导航与等价辅助列表。

<details>
  <summary><strong>深色 / 浅色主题静态截图</strong></summary>
  <br />
  <div align="center">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="./docs/assets/hero-zh-dark.png" />
      <source media="(prefers-color-scheme: light)" srcset="./docs/assets/hero-zh-light.png" />
      <img src="./docs/assets/hero-zh-dark.png" alt="SlothSpace 空间地图截图" width="100%" />
    </picture>
    <p><sub><em>自动随当前 GitHub 深色 / 浅色主题切换对应截图。</em></sub></p>
  </div>
</details>

---

## 常用快捷键

| 快捷键            | 功能                   |
| :---------------- | :--------------------- |
| `Ctrl+K`          | 聚焦全范围搜索框       |
| `方向键`          | 在空间地图中移动选中项 |
| `Enter`           | 钻取进入当前选中目录   |
| `Backspace`       | 返回上一级目录         |
| `Alt+←` / `Alt+→` | 浏览历史后退 / 前进    |
| `[`               | 折叠或展开左侧目录栏   |
| `Ctrl+L`          | 复制当前选中项路径     |
| `?`               | 打开快捷键速查浮层     |

---

## 开发路线

SlothSpace 采用分阶段渐进发布策略，所有涉及文件修改的能力均需通过独立安全审计后才会开放：

- [x] **只读空间地图（`0.1.0 Preview`）**：Win32 原生扫描、空间地图与目录树联动、搜索筛选、资源管理器核验定位与重扫。
- [x] **安全清理篮与本地安全 MCP（`0.2.0 Preview`）**：适配紧凑索引 `ScanTree` 的安全清理篮（预演、`Space Guard`、仅走 Windows 回收站、无路径 SQLite 审计）与独立零写 `stdio` MCP Server（`slothspace-mcp` + Draft-only 草案协作）。
- [ ] **应用归属与官方卸载**：识别已安装/便携应用的空间归属，并将卸载本体、可再生缓存与用户数据分离确认。
- [ ] **空间变化时间线**：本地快照与 A/B 差异对比，看清磁盘是怎样一步步变满的。
- [ ] **更广环境矩阵**：覆盖 Windows 10 x64、exFAT/ReFS、多档系统 DPI、屏幕阅读器语音实测与签名安装包。

SlothSpace **绝不加入**注册表清理、一键“加速”、永久粉碎删除、广告、付费墙或任何远程遥测。

---

## 从源码构建

### 环境要求

- **系统**：Windows 11 x64（NTFS），已安装 Microsoft Edge WebView2 Runtime
- **Node.js** `>= 20.19.0` 与 **pnpm** `>= 10.0.0`（锁定 `pnpm@10.13.1`）
- **Rust** `>= 1.88`（`stable-x86_64-pc-windows-msvc`）及 Microsoft C++ Build Tools

```powershell
# 安装依赖（若 PowerShell 策略拦截 pnpm.ps1，直接使用 pnpm.cmd 即可）
pnpm.cmd install --frozen-lockfile

# 启动原生桌面端（默认 v0.2 安全清理篮构建）
pnpm.cmd dev:tauri

# 构建纯只读桌面端变体（禁用清理篮）
cargo build -p slothspace-desktop --no-default-features

# 构建可选本地零写 stdio MCP Server
cargo build --release -p slothspace-mcp

# 启动纯浏览器示例界面（仅加载合成数据，不访问磁盘）
pnpm.cmd dev

# 打包便携版 ZIP（桌面端 + MCP）、NSIS 安装包、BUILD_MANIFEST.txt 与 SHA256SUMS.txt
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\build-portable.ps1
```

<details>
  <summary><strong>架构分层、目录结构与全量检查命令</strong></summary>

Rust 负责文件系统遍历、对象身份核验、Win32 平台适配与全部安全决策（核心领域 Crate 启用 `#![forbid(unsafe_code)]`）；React 负责空间渲染、交互导航与无障碍支持。

```text
SlothSpace/
├── apps/desktop/              # Tauri 2 原生宿主 (src-tauri) 与 React 19 界面
├── apps/mcp-server/           # 独立零写本地 stdio MCP Server (ADR-009)
├── crates/
│   ├── fs-model/              # 文件系统节点模型、硬链接去重与精确聚合
│   ├── scan-core/             # 有界并发扫描引擎与取消契约
│   ├── scan-index/            # 共享紧凑索引 ScanTree、分页、搜索与 Top-K
│   ├── cleanup-proposal/      # 纯声明式 Draft-only 草案契约与本地有界队列
│   ├── cleanup-engine/        # 清理篮子、Space Guard 与安全不变量
│   ├── ownership-engine/      # 可解释的应用归属证据模型
│   ├── rule-engine/           # Schema 校验规则与路径边界保护
│   ├── semantic-validation/   # 只读工作流存储语义解释
│   ├── snapshot-store/        # 快照差异模型与存储端口
│   └── windows-integration/   # 隔离的 Win32、Shell、回收站（特性隔离）与签名适配层
├── packages/                  # shared-types、treemap-engine、ui、visualizer
├── rules/                     # 版本化规则定义与 Schema 测试
├── benchmarks/                # 可复现的合成与组件性能基准
├── scripts/                   # 打包脚本与一次性 VHD/ACL 隔离测试脚本
└── docs/                      # 架构规范、安全文档与验收留证
```

提交 PR 前请确认通过完整检查：

```powershell
pnpm.cmd repo:check
pnpm.cmd format:check
pnpm.cmd lint
pnpm.cmd typecheck
pnpm.cmd test
pnpm.cmd build

cargo fmt --all --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-targets
cargo test -p slothspace-desktop --all-targets --all-features
```

</details>

---

## 文档、安全与贡献

- **文档索引**：[`docs/README.md`](./docs/README.md) · [`docs/ARCHITECTURE.md`](./docs/ARCHITECTURE.md) · [`docs/SAFETY.md`](./docs/SAFETY.md) · [`docs/V0_2_PREVIEW_REPORT.md`](./docs/V0_2_PREVIEW_REPORT.md) · [`docs/adr/009-local-safe-mcp-server.md`](./docs/adr/009-local-safe-mcp-server.md)
- **隐私与安全**：零外部数据上传（[`PRIVACY.md`](./PRIVACY.md)）。如发现安全漏洞或边界绕过隐患，请通过 [GitHub 私密安全通告](https://github.com/treehey/SlothSpace/security/advisories/new) 联系维护者（[`docs/i18n/SECURITY.zh-CN.md`](./docs/i18n/SECURITY.zh-CN.md)）。
- **参与贡献**：请参阅 [`docs/i18n/CONTRIBUTING.zh-CN.md`](./docs/i18n/CONTRIBUTING.zh-CN.md) 与 [`docs/i18n/CODE_OF_CONDUCT.zh-CN.md`](./docs/i18n/CODE_OF_CONDUCT.zh-CN.md)。
- **开源许可**：[MIT](./LICENSE) · 第三方依赖声明见 [`docs/release/THIRD_PARTY_NOTICES.txt`](./docs/release/THIRD_PARTY_NOTICES.txt)。
