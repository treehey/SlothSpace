<div align="center">
  <img src="./docs/assets/logo.png" alt="SlothSpace Logo" width="108" height="108" />

  <h1>SlothSpace</h1>

  <p><strong>看清空间去了哪里，再安全地收回来。</strong></p>
  <p><em>See where your storage went, and reclaim it safely.</em></p>
  <p>基于 Tauri 2、Rust 与 React 19 构建的本地优先 Windows 存储空间可视化与可解释空间治理桌面工具。</p>

  <p>
    <a href="https://github.com/TreeHey/SlothSpace/actions/workflows/ci.yml"><img src="https://github.com/TreeHey/SlothSpace/actions/workflows/ci.yml/badge.svg" alt="CI 状态" /></a>
    <a href="./LICENSE"><img src="https://img.shields.io/badge/license-MIT-3ca675.svg" alt="MIT 许可证" /></a>
    <img src="https://img.shields.io/badge/platform-Windows%2011%20x64%20(NTFS)-0078D4.svg" alt="Windows 11 x64 (NTFS)" />
    <img src="https://img.shields.io/badge/rust-1.88%2B%20%7C%20unsafe%20forbid-DEA584.svg" alt="Rust 1.88+" />
    <a href="./docs/BASIC_RELEASE_CANDIDATE_REPORT.md"><img src="https://img.shields.io/badge/status-0.1.0%20Preview%20(%E5%8F%AA%E8%AF%BB%E5%88%86%E6%9E%90%E7%89%88)-58b88a.svg" alt="0.1.0 Preview" /></a>
  </p>

  <p>
    <a href="./README.md">English</a> ·
    <strong>简体中文</strong> ·
    <a href="./docs/i18n/README.zh-TW.md">繁體中文</a> ·
    <a href="./docs/i18n/README.ja.md">日本語</a> ·
    <a href="./docs/i18n/README.ko.md">한국어</a>
  </p>

  <p>
    <a href="https://github.com/TreeHey/SlothSpace/releases"><strong>⬇ 下载 0.1.0 Preview · 免安装便携包 ZIP（Windows 11 x64，解压即用）</strong></a>
    &nbsp;·&nbsp;
    <a href="./docs/release/RELEASE_NOTES_0.1.0_PREVIEW.md">发布说明</a>
    &nbsp;·&nbsp;
    <a href="./docs/BASIC_RELEASE_CANDIDATE_REPORT.md">候选审阅报告</a>
  </p>
</div>

> [!NOTE]
> **`0.1.0 Preview` 首发交付说明（只读空间分析版 · 未签名披露）**
>
> - **首发推荐下载**：`SlothSpace-0.1.0-portable-x64.zip` —— 已在 **Windows 11 x64（NTFS）** 完成免安装首次启动、只读 IPC 隔离与 228.7 万项真实大卷扫描复验（无需管理员权限；NSIS 安装包待隔离环境完成安装/覆盖/卸载实测后补齐）。
> - **校验与源码溯源**：预览版产物当前未做 Authenticode 代码签名（Windows SmartScreen 可能提示未知发布者），运行前请通过 `SHA256SUMS.txt` 核对哈希，并通过随包 `BUILD_MANIFEST.txt` 核查精确源码提交。

<div align="center">
  <img src="./docs/assets/demo-workflow.gif" alt="SlothSpace Windows 11 原生核心闭环演示：选择目录、空间地图共鸣、即时搜索、资源管理器定位与重扫" width="100%" />
  <p><sub><em>Windows 11 x64 实机原生闭环演示（约 18 秒）：选择目录 → 空间地图三端悬停共鸣 → 下钻 → <code>Ctrl+K</code> 全范围搜索跳转 → 资源管理器核验定位 → 重新扫描。</em></sub></p>
</div>

<details>
  <summary><strong>展开查看深色 / 浅色主题高清静态空间地图预览</strong></summary>
  <br />
  <div align="center">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="./docs/assets/hero-zh-dark.png" />
      <source media="(prefers-color-scheme: light)" srcset="./docs/assets/hero-zh-light.png" />
      <img src="./docs/assets/hero-zh-dark.png" alt="SlothSpace 空间地图界面" width="100%" />
    </picture>
    <p><sub><em>Windows 11 原生 Tauri 窗口下的确定性示例空间地图（自动适配当前 GitHub 深色 / 浅色主题）。</em></sub></p>
  </div>
</details>

---

## 为什么做 SlothSpace？

传统磁盘工具往往走向两个极端：要么只有密集的目录树，只告诉你“有多大”却不解释“属于谁、删了会怎样”；要么变成制造焦虑的“一键电脑管家”，用夸张的健康分与大面积红色把未知文件统称为“垃圾”并诱导不可逆删除。

**SlothSpace** 以克制、可核实的空间透明性为核心设计原则：

- **100% 本地优先与零遥测**：完全离线运行，无账号、无后端、无云同步、无统计上报，严格启用 Tauri CSP（`default-src 'self'`）。
- **Apple 空间仪器级视觉与三端共鸣交互**：采用低饱和度自然矿物/植物色板绘制 Bento 空间地图，内置凹陷式子目录嵌套预览、弹簧缩放钻取动画，以及**目录树 ⇄ 顶部容量构成色带 ⇄ 空间画布**三端双向实时悬停聚光联动。
- **诚实的文件系统语义**：严格区分逻辑大小与 NTFS 物理簇实际占用；同一卷内硬链接文件物理占用仅计一次；默认绝不跟随重解析点（Junction / 符号链接）；无权限或未完整读取分支如实标记，绝不伪造为零字节或完整快照。
- **有界内存索引架构**：后端采用紧凑 Rust CSR 连续内存索引树（`ScanTree`）与有界发现预览流，在数百万节点大卷上依然保持低内存稳态、流畅帧率与毫秒级安全取消。
- **先解释，后操作（安全铁律）**：路线图中所有状态修改能力均必须经过 `cleanup-engine`、`Space Guard` 系统路径保护、明确预演确认与 Windows 回收站兜底——绝不提供静默永久删除或拼接任意 Shell 命令。

### 明确非目标（绝不引入）

SlothSpace **不是**全能系统优化器，绝不加入：注册表清理、内存/开机/网络加速、杀毒查杀、永久粉碎删除、虚假健康评分、付费墙或 AI 猜测式清理建议。

---

## 当前发布状态与里程碑路线

> [!IMPORTANT]
> **当前发行渠道：`0.1.0 Preview`（基础只读空间分析版）**
> 根据维护者交付路线决策（[`docs/BASIC_RELEASE_PLAN.md`](./docs/BASIC_RELEASE_PLAN.md)），首个公开预览版 `0.1.0 Preview` 严格限定为**只读空间分析范围**（Cargo `default = []`）。默认 Release 二进制在编译期隔离了全部 16 条清理与实验性 IPC 命令，且不会初始化或触碰 SQLite 数据库。

| 里程碑  | 核心能力边界                                                                                                        | 仓库代码实现状态                                            | `0.1.0 Preview` 默认发行版 |
| :------ | :------------------------------------------------------------------------------------------------------------------ | :---------------------------------------------------------- | :------------------------- |
| **M0**  | 产品/架构/安全规范与确定性合成 Space Map 原型                                                                       | 已验收                                                      | 已内置（示例空间）         |
| **M1**  | Win32 原生只读卷/目录扫描、结构化进度、安全取消、硬链接与重解析点处理                                               | 已验收                                                      | **预览版默认启用**         |
| **M2**  | 交互式空间地图、`ScanTree` 按需分页与全盘搜索、资源管理器核验定位、当前根重扫、深浅主题与中英双语、全键盘与辅助列表 | 已验收                                                      | **预览版默认启用**         |
| **M3**  | `Cleanup Basket` 预演、`Space Guard` 保护、Windows 回收站适配、SQLite 逐项审计与复扫                                | 已验收（`--features cleanup-basket`）                       | 编译期默认关闭             |
| **M4A** | 脱敏、只读的 `pnpm` / `Cargo` 开发工作流存储解释（Storage Explanation）                                             | 实验性完成（`--features experimental-storage-explanation`） | 编译期默认关闭             |
| **M4B** | Windows 已安装/便携应用身份识别、MSIX/注册表/快捷方式归属证据与按需数字签名核验                                     | 推进中（见 [`docs/M4B_STATUS.md`](./docs/M4B_STATUS.md)）   | 后续版本开放               |
| **M4C** | 可信官方卸载器拉起与缓存 / 配置 / 用户数据独立确认边界                                                              | 规划中                                                      | 后续版本开放               |
| **M5**  | 本地存储快照（`M5A` A/B 差异对比）与完整 `Timeline` 变化回放（`M5B`）                                               | 领域骨架就绪                                                | 后续版本开放               |
| **M6**  | 完整 Windows 10/11、NTFS/exFAT、多级 DPI 缩放与原生屏幕阅读器公开发行矩阵                                           | 准备中                                                      | 正式版目标                 |

---

## 系统架构与工程分层

Rust 独占文件系统遍历、对象身份核验、Windows 平台集成、安全决策与一切状态变更；React 仅负责空间呈现、渐进式披露、用户意图表达与无障碍等价视图。核心领域 Crate 严格禁止 `unsafe` 代码且不依赖 Win32 或前端类型。

```mermaid
flowchart TB
  subgraph UI["前端层 · React 19 + TypeScript + Canvas 2D"]
    App["apps/desktop (桌面视图与交互框架)"]
    Treemap["packages/treemap-engine"]
    Shared["packages/shared-types & packages/ui"]
  end

  subgraph Host["Tauri 2 宿主层 · 窄边界结构化 IPC"]
    Tauri["apps/desktop/src-tauri (ScanTree 索引、特性门控命令)"]
  end

  subgraph Domain["纯 Rust 领域层 (#![forbid(unsafe_code)])"]
    FS["crates/fs-model"]
    Scan["crates/scan-core"]
    Own["crates/ownership-engine"]
    Rule["crates/rule-engine"]
    Clean["crates/cleanup-engine"]
    Snap["crates/snapshot-store"]
    Sem["crates/semantic-validation"]
  end

  subgraph Platform["Windows 平台适配边界"]
    Win["crates/windows-integration (Win32、Shell、回收站、签名)"]
  end

  App --> Treemap
  App --> Shared
  App <-->|"不透明 taskId / nodeId DTO"| Tauri
  Tauri --> Scan
  Tauri --> FS
  Tauri --> Clean
  Tauri --> Own
  Tauri --> Sem
  Tauri --> Snap
  Scan --> FS
  Clean --> Rule
  Tauri --> Win
```

### 仓库目录结构

```text
SlothSpace/
├── apps/desktop/          # Tauri 2 原生宿主 (src-tauri) 与 React 19 桌面端界面
├── crates/                # 纯 Rust 领域模块与隔离的 Windows 适配层
│   ├── fs-model/          # 文件系统节点模型、硬链接去重与精确容量聚合
│   ├── scan-core/         # 有界并发扫描引擎、结构化进度、取消与问题分类
│   ├── cleanup-engine/    # Cleanup Basket、Space Guard、风险与依赖不变量
│   ├── ownership-engine/  # 可解释的应用归属证据链与置信度评估
│   ├── rule-engine/       # Schema 校验的清理规则模型与危险通配符拦截
│   ├── semantic-validation/# 确定性 pnpm/Cargo 工作流存储语义解释
│   ├── snapshot-store/    # 快照/差异模型端口与 SQLite 审计持久化
│   └── windows-integration/# 唯一允许调用 Win32、Shell、回收站、注册表与签名的适配层
├── packages/              # 前端 TypeScript 工作区包
│   ├── shared-types/      # 前后端显式协议 DTO（严禁使用 `any` 掩盖契约差异）
│   ├── treemap-engine/    # 确定性矩形树图布局、空间邻接方向键导航与极小块裁剪
│   ├── ui/                # 光学圆角、阴影层级、动效曲线与自然矿物色板 Token
│   └── visualizer/        # 空间渲染基础原语
├── rules/                 # 版本化应用清理规则集、JSON Schema 与正负向夹具测试
├── benchmarks/            # 可重复合成树与组件性能基准套件
├── scripts/               # 便携包/NSIS 打包脚本与一次性 VHD/ACL 隔离测试脚本
└── docs/                  # 产品、架构、安全、视觉规范与里程碑工程留证中心
```

---

## 快速开始

### 环境要求

- **操作系统与文件系统**：`0.1.0 Preview` 已在 **Windows 11 x64（NTFS 本地卷）** 实机验证，需安装 Microsoft Edge WebView2 Runtime（_Windows 10 x64 与 exFAT/ReFS 属于 M6 待验证目标环境，当前预览版尚未覆盖_）
- **Node.js**：`>= 20.19.0`，**pnpm**：`>= 10.0.0`（工作区锁定 `pnpm@10.13.1`）
- **Rust**：`>= 1.88`（`stable-x86_64-pc-windows-msvc`）及 Microsoft C++ Build Tools

> [!TIP]
> 若本机 Windows PowerShell 执行策略拦截 `pnpm.ps1`，请直接调用 `pnpm.cmd`（例如 `pnpm.cmd install`），无需修改系统全局执行策略。

### 本地开发

```powershell
# 1. 安装工作区依赖
pnpm.cmd install --frozen-lockfile

# 2. 启动纯 Web 界面原型（仅加载本地确定性演示数据，不访问真实磁盘）
pnpm.cmd dev

# 3. 启动原生 Tauri 桌面应用（默认 0.1.0 Preview 只读分析能力集）
pnpm.cmd dev:tauri
```

如需在开发环境中验证受编译期特性保护的模块（不包含在 `0.1.0 Preview` 默认发行包内）：

```powershell
# 显式开启 M3 清理篮子与回收站预演链路进行开发验证
pnpm.cmd --filter @slothspace/desktop exec tauri dev -- --features cleanup-basket
```

### 构建免安装便携包与 NSIS 安装包

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\build-portable.ps1
```

产物输出至 `output/release/`（包含 `SlothSpace-0.1.0-portable-x64.zip`、`SlothSpace_0.1.0_x64-setup.exe`、`BUILD_MANIFEST.txt` 与 `SHA256SUMS.txt`）。脚本默认强制校验已跟踪 Git 工作树处于干净状态，确保二进制产物严格绑定到精确源码提交。

### 全仓质量门禁

提交任何改动前，请确保通过与 CI 一致的全量检查：

```powershell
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

---

## 文档导航中心

完整规范与阶段留证请参阅 **[`docs/README.md`](./docs/README.md)**：

- **产品与品牌边界**：[`docs/PRODUCT.md`](./docs/PRODUCT.md) · [`docs/BRAND.md`](./docs/BRAND.md) · [`docs/MILESTONES.md`](./docs/MILESTONES.md)
- **架构与数据模型**：[`docs/ARCHITECTURE.md`](./docs/ARCHITECTURE.md) · [`docs/DATA_MODEL.md`](./docs/DATA_MODEL.md) · [`CONTEXT.md`](./CONTEXT.md)
- **安全与隐私承诺**：[`docs/SAFETY.md`](./docs/SAFETY.md) · [`PRIVACY.md`](./PRIVACY.md) · [`docs/i18n/SECURITY.zh-CN.md`](./docs/i18n/SECURITY.zh-CN.md)
- **视觉规范与候选验收**：[`docs/DESIGN.md`](./docs/DESIGN.md) · [`docs/TEST_STRATEGY.md`](./docs/TEST_STRATEGY.md) · [`docs/BASIC_RELEASE_CANDIDATE_REPORT.md`](./docs/BASIC_RELEASE_CANDIDATE_REPORT.md)

---

## 安全与隐私说明

- **零外部网络传输**：应用不发起任何外部 HTTP/WebSocket 请求；你的目录结构、路径名称与磁盘容量永远不会离开本机。
- **不透明句柄核验**：前端永远无法直接向后端传递任意路径执行定位或操作；Rust 仅接受当前有效扫描的 `taskId` / `nodeId`，并在根句柄锚点下以 `no-follow` 方式复核 `FileIdentity`。
- **私密漏洞报告**：若发现疑似路径保护绕过、重解析点越界或潜在数据损失风险，**请勿提交公开 Issue**，请通过 [GitHub 私密安全通告](https://github.com/TreeHey/SlothSpace/security/advisories/new) 报告（详见 [`docs/i18n/SECURITY.zh-CN.md`](./docs/i18n/SECURITY.zh-CN.md)）。

---

## 参与贡献

欢迎参与文档完善、多语言本地化、无障碍体验改进、确定性夹具测试与架构共建！提交 Issue 或 Pull Request 前请先阅读 **[`docs/i18n/CONTRIBUTING.zh-CN.md`](./docs/i18n/CONTRIBUTING.zh-CN.md)** 与 **[`docs/i18n/CODE_OF_CONDUCT.zh-CN.md`](./docs/i18n/CODE_OF_CONDUCT.zh-CN.md)**。

## 开源许可

本项目采用 **[MIT License](./LICENSE)** 开源。二进制分发包涉及的第三方依赖声明见 [`docs/release/THIRD_PARTY_NOTICES.txt`](./docs/release/THIRD_PARTY_NOTICES.txt)。
