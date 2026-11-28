# 基础版资源管理器定位

2026-11-06，分支 `main`（预览版收口基线 `b37aaf8`）。范围为 B2 的只读定位入口，未开放清理或应用归属。

## 实现与边界

- 默认 Tauri 构建注册 `open_scanned_item_location`。请求仅含 `request.taskId/nodeId`；反序列化拒绝额外字段，节点 ID 必须为非零规范 u64。没有 renderer 路径、Shell 参数或任意进程命令。
- Rust 查询当前完整完成的扫描，要求没有活动扫描或遗留 worker，节点存在、普通文件／目录、完整状态、有文件身份、非重解析点，并有原扫描 handle 派生的根锚点。部分、取消、失败、旧任务、缺失身份或锚点全部拒绝。
- 根锚点现在也在默认只读构建保存；仅克隆所选节点的路径、身份和预期最终位置，不复制完整扫描树。它不产生清理权限。
- 请求接受时绑定当前扫描；后台 worker 持有该不可变观察。后来开始新扫描不能把该观察替换成前端路径。调用现有 `windows-integration::reveal_reviewed_path`，再次 no-follow 打开并复核身份、重解析标记和最终路径，然后只用 Windows Shell 选择该项目，不打开文件内容、不修改文件。
- 原生请求全局最多 1 个；许可由 worker 持有到退出，即使等待者退出也不释放正在运行的许可。没有后台重试或累计 worker。Shell 调用无可用的强制取消机制，UI 显示进行中，不假称已取消。
- 前端完成扫描后的只读详情显示定位按钮；模拟模式和非完整完成结果不显示。链接／聚合项禁用，打开时禁用重复请求；节点或任务变化后忽略旧请求的异步结果。错误只显示固定文案，不输出原生路径或错误正文。

## 安全与设计检查

按 `slothspace-safety-audit` 追踪：详情按钮 → 窄 IPC → 扫描候选索引／根锚点 → 只读身份与位置复核 → Shell 选中。未调用 cleanup-engine executor、回收站、注册表、卸载、提权或任意命令构造；现有写能力仍需显式 feature。

残余限制：Shell 的路径选择不是原子的，最终身份复核之后仍存在很短的路径变化窗口；本入口仅定位，不把它作为删除／卸载授权。部分扫描暂不支持定位。Shell／Explorer 可能因系统状态返回失败，统一报告并允许用户重试。

前端沿用详情面板的 `secondary-button`、文字与状态提示，使用原生按钮和 `role=status`，保留键盘可达性与中英文本。尚未完成本轮原生设计 QA，不能以静态代码或组件测试代替原生体验验收。

## 验证记录

- 默认桌面 Rust 首轮：48 通过、3 忽略，包括严格请求解析以及真实 Windows 自建临时根的锚点／文件身份／最终位置绑定；临时根在标记与 canonical parent 复核后移除。
- 定向前端：26 项通过。全仓前端：桌面 162 项通过、2 项测量默认跳过，其他包 16 项通过。lint、typecheck、build 通过；Vite 提示当前主 chunk 约 500.52 kB（gzip 160.20 kB），保留为后续交付性能观察，不提高告警阈值掩盖。
- 全功能桌面 Rust：115 通过、13 忽略；桌面全功能 Clippy（`-D warnings`）通过；现有 Windows `reveal::tests` 替换对象拒绝测试 1 项通过。全仓 Prettier、Rust fmt 与差异空白检查通过。
- 实际默认 Tauri/WebView2 dev 进程启动成功，通过 loopback CDP 连接验证 `safetyMode=read-only-analysis`、`cleanupAvailable=false`。三次真实 IPC 负向请求（非当前任务、非规范节点 ID、额外 path 字段）均被拒绝。没有提交有效 Shell 定位目标。
- 首轮原生窗口控制两条入口均初始化失败：`failed to write kernel assets: 系统找不到指定的路径。 (os error 3)`。未伪造目录选择、扫描结果或系统对话框操作；维护者完成选择后的正向复验见下节。
- 已在原生应用点击“选择文件夹”，WebView 截图显示“等待选择目录”；请求维护者选择 `D:\GitHub\SlothSpace\crates\fs-model` 后继续。截图为 `output/basic-reveal-native-start.png`，实际内容是深色目录选择等待态，1440×900、中文、Windows 11 x64；未测 OS DPI。当前 UI 还有独立未提交改动，本提交仅包含定位相关补丁；以上前端检查来自当前工作区。
- 本轮不把 B2 或发行验收标记为完成。后续继续使用[基础版清单](./BASIC_RELEASE_PLAN.md)。

## 维护者选择目录后的原生复验（2026-11-06）

- 运行中的实际 Tauri/WebView2 dev 应用，Windows 11 x64，1440×900 WebView。维护者明确选定 `crates/fs-model` 后，界面真实完成 7 项扫描、0 问题；逻辑大小 33.47 KiB、实际占用 37.39 KiB。应用显示 20 ms，这是后端扫描计时，不包含人工选择、UI 准备或交互延迟，不能外推整盘速度。
- 目录定位：点击详情“在资源管理器中显示”。通过 Windows Shell COM 的只读窗口查询，仅筛选仓库 `crates` 文件夹，确认 SelectedItems 为 `fs-model`。
- 文件定位：目录栏选择 `Cargo.toml` 后点击定位；仅筛选仓库 `crates/fs-model` 文件夹，确认 SelectedItems 为 `Cargo.toml`。这是实际 Explorer 选择结果，不只依据应用成功文案；未打开或改写文件内容。
- 深色中文与浅色英文各检查详情、定位按钮及成功提示，未见按钮裁切、重叠；1440×900 无横向溢出。WebView 内从当前焦点反复 Tab 可到达 `Show in Explorer`，Enter 激活后成功提示出现；脚本若 40 次 Tab 内不可达会失败，本次通过。减少动画开启后复查按钮和布局，再恢复原设置。
- 原生 QA 发现只读默认说明仍写着“不提供打开位置”，已修正中英文本；对应 i18n/DetailsPanel 4 项测试通过。未调整现有视觉布局。
- 截图已逐张检查：`output/basic-reveal-file-dark.png`、`output/basic-reveal-file-light-en.png`、`output/basic-reveal-file-light-en-reduced.png`。均为实际原生 WebView 截图，不含 Explorer 或系统对话框。
- 当前入口的受测目录／文件定位流程通过。B2 仍未关闭：工作区缺少直接重扫当前范围的快捷入口，未原生复验重扫；未测不同尺寸／DPI、屏幕阅读器与部分结果定位（后者当前明确拒绝）。英文模式的目录栏、Treemap 提示等仍有现存中文硬编码，完整语言质量尚未验收。不据此标记整个基础版设计 QA 或发行门禁通过。

## 重跑

```powershell
cargo test -p slothspace-desktop --no-default-features --lib -j 1 --quiet
cargo test -p slothspace-desktop --all-targets --all-features -j 1 --quiet
cargo clippy -p slothspace-desktop --all-targets --all-features -j 1 -- -D warnings
cargo test -p windows-integration reveal::tests -j 1 --quiet
pnpm.cmd test
pnpm.cmd lint
pnpm.cmd typecheck
pnpm.cmd build
```
