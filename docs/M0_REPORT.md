# M0 完成报告

日期：2026-07-13<br />
范围：仅 M0；未开始真实文件系统扫描、注册表读取或清理执行。

## 1. 已创建内容

- 工程：Tauri 2 宿主、React + TypeScript + Vite 桌面前端、pnpm workspace、Cargo workspace。
- Rust 模块：`scan-core`、`fs-model`、`ownership-engine`、`cleanup-engine`、`snapshot-store`、`windows-integration`、`rule-engine`。
- 前端包：`treemap-engine`、`visualizer`、`ui`、`shared-types`。
- 产品文档：PRODUCT、COMPETITORS、ARCHITECTURE、DATA_MODEL、SAFETY、BRAND、DESIGN、MILESTONES、TEST_STRATEGY、OPEN_SOURCE，以及环境检查记录。
- 原型：启动页、Space Map、App Map、Timeline、Cleanup Basket、详情面板、深浅主题、减少动画、搜索、钻取、合成扫描和快照变化演示。
- 合成数据：small、medium、large、pathological、snapshot-before、snapshot-after；覆盖缓存、用户数据、系统节点、链接、硬链接和不可访问节点模型。
- 规则样例：浏览器缓存和系统保护目录，配套 JSON Schema 与校验测试。
- CI：Windows 上分别执行前端与 Rust 的安装、lint、类型检查、测试、格式、Clippy。
- 截图：`output/` 下 7 张要求的原生 Tauri 窗口截图。

## 2. 架构决策

Tauri 2 保留 Windows 原生集成与较小宿主面，同时用 React/TypeScript快速验证高交互可视化。Rust workspace 按领域能力隔离，Windows API 只允许从 `windows-integration` 进入；所有破坏性操作必须通过 `cleanup-engine` 的计划与执行边界。前后端通信使用可序列化 DTO，不把平台句柄或数据库实体直接暴露给 UI。

Treemap 的布局和渲染分离：`treemap-engine` 负责确定性布局、最小面积聚合和稳定顺序，Canvas 组件负责交互与动画。原型只在当前可见层生成布局；后续大数据阶段将依赖聚合、裁剪、布局缓存和 Worker，而不是把完整文件树一次性绘制到 DOM。

M0 刻意没有实现真实扫描、真实注册表读取、SQLite 持久化、回收站删除、卸载调用、提权、MFT、USN Journal、后端、遥测或 AI。相关 Rust 模块目前是接口、模型和可测试策略骨架，不代表 M1–M5 已完成。

## 3. 运行命令

```powershell
# 安装依赖
pnpm.cmd install --frozen-lockfile

# 开发运行（Web 原型 / 原生 Tauri）
pnpm.cmd dev
pnpm.cmd dev:tauri

# 前端质量门禁
pnpm.cmd lint
pnpm.cmd typecheck
pnpm.cmd test
pnpm.cmd build
pnpm.cmd format:check

# 使用包含 rustfmt 与 Clippy 的 Rust stable 工具链
cargo fmt --all --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-targets

# 原生截图
# 先启动 pnpm.cmd dev:tauri，再按 slothspace-design-qa 工作流捕获原生窗口。
```

PowerShell 的执行策略会阻止本机 `pnpm.ps1`，因此以上命令使用 `pnpm.cmd`，无需修改全局策略。

## 4. 原型截图

- `output/start-screen.png`
- `output/space-map-dark.png`
- `output/space-map-light.png`
- `output/app-map.png`
- `output/timeline.png`
- `output/cleanup-basket.png`
- `output/details-panel.png`

截图来自 1440×900 的真实 Tauri Windows 窗口。原生复核覆盖启动页、三种主视图、清理抽屉、详情、深浅主题、减少动画和 Treemap 键盘钻取/返回。

## 5. 测试结果

2026-07-13 本机实际执行：

- `pnpm.cmd lint`：通过。
- `pnpm.cmd typecheck`：通过。
- `pnpm.cmd test`：通过，共 5 个测试文件、19 项测试。
- `pnpm.cmd build`：通过，Vite 生产构建成功。
- `pnpm.cmd format:check`：通过。
- 原生 Tauri 交互复核：真实 Windows 窗口启动、主题、主视图、清理预演、减少动画与键盘路径通过。
- `cargo fmt --all --check`：通过。
- `cargo clippy --workspace --all-targets --all-features -- -D warnings`：通过。
- `cargo test --workspace --all-targets`：通过，共 24 项测试。
- Tauri 开发宿主：通过 `pnpm.cmd dev:tauri` 构建并启动；安装包构建不属于 M0 验收。

覆盖项包括 Treemap 布局与聚合、快照差异、清理篮子空间计算、系统路径保护、归属证据评分、合成数据和关键 React 流程。

## 6. 已知限制

- 当前所有数据均为确定性合成数据，不访问真实磁盘。
- 用户现有 Rust 工具链未进入 `PATH` 且缺少 rustfmt/Clippy；本轮使用仓库外的一次性工具链完成验证。
- Timeline 是两份合成快照的交互表达，尚无 SQLite 快照持久化。
- Treemap 性能数字尚未做正式 benchmark；界面中的目标值不是性能声明。
- App Map 的归属和置信度为模拟证据，尚未读取系统应用目录。
- Cleanup Basket 只生成视觉预演，不执行文件操作。
- 截图来自 Tauri 开发宿主，不代表 M6 安装版或便携版产物。

## 7. M1 计划

### 任务拆分

1. 固化 `fs-model` 节点、文件身份、分配大小和扫描状态；定义版本化 IPC DTO。
2. 在 `windows-integration` 实现可替换的目录枚举、文件元数据和卷信息适配器。
3. 在 `scan-core` 实现目录任务队列、受控并发、聚合、错误收集和生命周期状态机。
4. 将 Tauri command 限定为启动、暂停、继续、取消与订阅进度；用事件批次向 UI 推送增量结果。
5. 接入 Space Map，但不加入任何删除、卸载或注册表能力。
6. 建立真实文件系统夹具、Windows 专项集成测试和基准程序。

### 数据结构

以 `FileSystemNode`、`FileIdentity`、`ScanProgress`、`ScanIssue`、`ScanSummary` 为核心。逻辑大小和实际占用独立；硬链接按卷序列号与文件 ID 去重；重解析点保留节点与 tag，但默认不跟随。路径内部使用 Windows 原生宽字符/规范化表示，传到 UI 时使用明确的展示路径字段。

### 并发、取消与进度

采用有界目录队列与固定 worker 数，避免为每个文件创建异步任务。目录枚举属于阻塞工作，放入专用线程池；聚合使用单向消息或分片结果，避免全局大锁。取消令牌在目录边界和批次边界检查；暂停不持有系统句柄等待。进度分别报告已访问目录、文件、字节、错误与当前路径，注明文件总数未知时不能展示虚假百分比。

### 错误与一致性

权限不足、文件消失、元数据改变、路径过长、不可用卷和 I/O 错误进入结构化 `ScanIssue`，单点失败不终止全盘扫描。枚举前后元数据不一致的节点标记为 changed-during-scan。Junction/符号链接默认不跟随，并维护访问身份集合防循环。取消返回部分结果与明确状态，不伪装成完整扫描。

### 测试与基准

- 单元：聚合、硬链接去重、分配大小、取消状态机、进度单调性、错误映射。
- 集成：Unicode、长路径、深/宽目录、无权限、链接循环、扫描期间增删、占用文件、不可用盘符。
- 属性测试：树聚合守恒、去重不重复计数、任意失败下状态机终止。
- 基准：100、10K、100K 真实临时夹具；1M 首先使用合成层级。记录首次可见结果、总耗时、峰值内存、吞吐、UI 事件批次和取消延迟。

### 风险与退出条件

主要风险是 Windows 文件身份/分配大小语义、扫描期间竞态、事件洪泛和大树内存。M1 验收要求真实目录可扫描、UI 不冻结、取消可靠、链接不循环、错误可解释、基准有原始数据。达到这些条件后停止；清理、归属和快照持久化仍留在后续里程碑。

## 8. 停止条件

M0 到此结束。下一步等待明确指令，不开始 M1。
