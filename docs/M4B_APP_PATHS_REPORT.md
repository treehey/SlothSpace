# M4B App Paths 真实来源接线（2026-10-20）

本轮只推进 WP3 的 App Paths 部分；不是完整 WP3 或 M4B 验收。基线 HEAD `73bb30b`，沿用 10-14 尚未提交的
注册表切片；未改动用户所有的 `fixtures/application-ownership/`。没有提交、推送或发布。

## 实现与边界

- 固定 `SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths`，独立读取 HKLM/HKCU 32/64 视图；共享
  原有 KEY_READ + RAII handle，使用 alternate-view flags，不拼接 Wow6432Node。
- 每视图最多 4,096 条、64 项问题；默认值最多 512 UTF-16 units，严格解码、类型检查、不展开变量、
  不截断成有效结构。不读取 `Path`、DropTarget、参数或工作目录，不修改环境或注册表，不执行目标。
- 只接收字面本地 `.exe` 绝对路径，允许一对外围引号；参数、变量、UNC/设备路径、穿越、ADS、
  无扩展名目标保守拒绝。最后一项是当前受限行为，不是对 Windows 注册规则的完整实现。
- 新 raw observation port 保留原始 target 在 Rust 内存；不从旧的脱敏展示 projection 反推身份。
  原始记录没有 Serialize/Debug；IPC 只增加固定 evidence code 和安全 provenance 标签。
- 目标必须已在当前完成态扫描中观察为 Complete 的普通文件、无 reparse、有 FileIdentity；只对该扫描节点
  进行 no-follow 元数据复核，最终路径及文件身份必须仍一致。扫描外和缺失目标不触发额外文件探测。
- executable 必须落在唯一、已有的安装位置关联中；重复/嵌套安装根或既有冲突不用于佐证。
  同一 target 的重复注册共享一次元数据复核，每个来源标签只添加一次。
- 只增加来源和 `appPathsScannedExecutableVerified`。不新建应用/安装根、不加大小、不提升置信度、不推断
  程序/缓存/用户数据分类、不影响 Cleanup Basket。原有 Weak 保持 Weak，Moderate 不升级 Strong。
- 来源 ready 只表示四视图完整读取，不表示全部目标存在或均已归属；各视图 partial/unavailable 和问题数量
  单独保留。部分来源中的有效记录可佐证，但不能提高既有结论强度；取消结果丢弃。
- UI 只有存在上述 evidence code 时才解释 App Paths 佐证，继续明确“不是独占归属或可安全删除”。

API 依据：[Microsoft Application Registration](https://learn.microsoft.com/en-us/windows/win32/shell/app-registration)、
[RegGetValueW](https://learn.microsoft.com/en-us/windows/win32/api/winreg/nf-winreg-reggetvaluew)。

## 安全与设计审查范围

使用 `slothspace-safety-audit` 追踪原有 summary → completed scan → bounded worker → App Paths KEY_READ →
扫描内 metadata → redacted DTO；没有新增 Tauri 命令/capability、注册表写、进程/COM 启动、提权或清理端口。
`cleanup-engine`、`cleanup_service.rs`、冻结 M4A semantic DTO 不因本轮改变。

负例覆盖：字面路径、参数/变量/网络/ADS/穿越、扫描外/缺失/失效身份、链接、目录假冒 executable、
重复/嵌套根、单纯同名、来源失败、取消、重复记录有界复核、原始 target/key 不进 IPC。
UI 文案按 `impeccable` clarify 保留现有风格与事实边界；原生检查按 `slothspace-design-qa` 记录，不用浏览器
预览替代实际 Tauri 宿主。完整 M4B 两个门禁仍未关闭。

## 验证记录

环境：Windows 11 家庭版中文版 10.0.26200 x64，debug Tauri，中文。实际 WebView 初始 viewport
1440×900、DPR 1.25；小窗口仅为 CDP 900×500 仿真，不代表原生外层窗口 resize/DPI 矩阵。

通过的命令与结果：

```text
cargo clippy --workspace --all-targets --all-features -j 1 -- -D warnings
cargo test --workspace --all-targets --all-features -j 1
cargo build -p slothspace-desktop --features experimental-windows-app-ownership,experimental-storage-explanation -j 1
cargo test -p windows-integration --lib native_app_paths_smoke -j 1 -- --ignored --nocapture
cargo test -p slothspace-desktop --lib --features experimental-windows-app-ownership native_app_paths_to_scan_installed_sample_vertical_slice -j 1 -- --ignored --nocapture
pnpm.cmd lint
pnpm.cmd typecheck
pnpm.cmd --filter @slothspace/desktop exec vitest run --maxWorkers=2
pnpm.cmd --filter @slothspace/treemap-engine exec vitest run --maxWorkers=2
pnpm.cmd --filter @slothspace/rules test
pnpm.cmd build
git diff --check
```

- 全特性 Rust：335 passed、11 ignored；忽略项包括原生只读 smoke、测量和需显式隔离环境的回收站测试。
  仅上述两个只读 smoke 本轮被显式执行，没有执行真实删除/卸载/注册表修改。
- Desktop：124 passed、1 skipped；treemap-engine 8 passed，rules 2 passed。
- App Paths 原生读取：4 视图、90 条可接受记录、42 项保留问题、0 个完整视图，31 ms 单样本。
  记录包含跨视图重复，不是唯一应用数量；所有视图保持 Partial，不把拒绝值或缺失字段隐去成 Ready。
- 原生注册表 + App Paths + 实际扫描：285 节点、1 安装记录、1 唯一安装根、1 个身份一致 executable 佐证；
  本次扫描/映射 90 ms 单样本。样本挑选和首次采集不在这个 90 ms 内，不构成性能承诺。
- 首次新增 Rust 测试因借用冲突未编译；修复后全仓测试通过。首次 typecheck 指出测试数组索引可能为空；
  增加显式夹具断言后 typecheck、测试和 build 通过。失败尝试未计为通过。
- 编译期间系统可用内存一度约 30 MB；只停止本轮 Vite，未终止用户其他程序，Cargo 保持 `-j 1`。
  native build 的 linker 只输出创建 import library 的提示，最终成功；最终 strict clippy 通过。

按设计 Skill 实际启动最新 Tauri executable，通过 WebView2 CDP 检查：前端伪造完成态仍被真实 Rust scan
registry 拒绝；深/浅色错误可见；900×500 无横向溢出；reduced-motion 仿真；Tab 从 Windows 应用移到
项目与工作流；无卸载/删除/加入清理按钮，Cleanup Basket 仍为 0。

新说明的正/负组件测试已通过，但原生 UI 正例没有完成。尝试在仅限 QA 的前端夹具 transport 替换 invoke，
因 Tauri 的 invoke 属性为不可写/不可配置而未生效，两次等待超时；未降低限制、未修改产品安全配置，真实 Rust
继续拒绝伪造扫描。该失败不算 UI 正例通过；真实数据正例的证据仅来自上面的原生后端测试。

截图（均为伪造前端完成态被 Rust 拒绝的负例，不含真实应用列表）：

- `output/playwright/m4b-app-paths/rejected-scan-dark.png`
- `output/playwright/m4b-app-paths/rejected-scan-light-900x500.png`

本轮修改文件的定向 Prettier/rustfmt 检查通过。全仓 `pnpm.cmd format:check` 仍失败于原有 6 个文件
（App.tsx、ErrorBoundary.tsx、appStore.ts、O2 审计、shared-types/index.ts、treemap-engine/tsconfig.json）；
`cargo fmt --all --check` 仍失败于既有 evidence/fusion/identity、旧 adapter、filesystem 等格式差异。没有扩散格式改动。

审查结论：新增只读边界的已执行负例与原生正例通过，未发现写权限扩张；完整 M4B 安全门仍为
**FAIL（验收未齐，不批准进入 M4C）**。完整设计门仍为 **FAIL**：真实正例 UI、来源/冲突/shared 状态矩阵、
Windows 10、全部 DPI、英文与原生辅助技术未完成。不得将本轮结果当作里程碑关闭。

## 下一步与未覆盖

先完成 WP3 的 current/public Start Menu shortcut 安全解析及其取消/timeout/fixture/native 验证；再独立推进
WP4 的真实 MSIX/进程/签名等来源。WP5 完整规则与融合、稳定身份/共享计量、WP7 生命周期/冻结 DTO、
WP9 准确率标注集、WP10/11 全矩阵仍待完成。M4C、M5、M6 不提前进入。

原生来源仅在当前机器只读采样，不能外推准确率、覆盖率、性能或 Windows 10/其他架构结论。

## 四视图状态复核（2026-11-04）

发现 App Paths 汇总此前仅要求四条观察均为 Complete；如果适配器异常地重复返回同一视图、遗漏另一视图，
汇总仍会显示 ready。正常 Windows 采集器按固定四视图请求，本次没有观察到生产采集器重复返回；这是对
内部观察契约异常的防御性修复，不说明以往真实来源曾发生该问题。现在只有四个不同的 HKLM/HKCU × 32/64
视图各有一条 Complete 观察时才显示 ready，否则沿用 unavailable/partial 降级。此变更只影响汇总状态，
不改变证据强度、归属、采集权限、路径或清理操作。

- 修复前 `cargo test -p slothspace-desktop --features experimental-windows-app-ownership --lib app_paths_ready_requires_each_distinct_registry_view -j 1`：
  新增隔离测试按预期失败，重复视图错误地返回 ready。
- 修复后 `cargo test -p slothspace-desktop --features experimental-windows-app-ownership --lib application_catalog_runtime -j 1`：
  28 passed、7 ignored，包含完整、重复和缺失视图，以及已有取消、冲突和只读佐证负例。
- `cargo clippy -p slothspace-desktop --all-targets --all-features -j 1 -- -D warnings` 和本次文件的
  `rustfmt --check --edition 2021 --config skip_children=true`：通过。`cargo fmt --all --check` 仍失败于
  本次未修改的既有文件格式差异。
- `cargo test -p windows-integration native_app_paths_smoke_is_read_only_and_bounded -j 1 -- --ignored --nocapture`：
  Windows 11 10.0.26200 x64 当前机器通过；4 个视图、90 条记录、42 个问题事件、完整视图 0，耗时 15 ms。
  这是一次聚合采样，未提供逐视图问题分布，不能外推覆盖率或性能。

按 `slothspace-safety-audit` 复核受影响链路：固定只读来源 → 扫描身份复核 → 只读 DTO；没有新写入口、
Tauri capability、清理转换或原始路径输出。异常重复视图在合成输入中验证，未对真实系统注入故障；
未重跑原生 UI 或完整设计、安全矩阵。完整 WP3/M4B 仍未通过验收。
