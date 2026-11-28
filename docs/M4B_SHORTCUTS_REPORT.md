# M4B 开始菜单缓存目标切片（2026-10-27）

> 本文保留首次切片的验证记录。后续块内取消、8MiB 来源预算、问题分类与 100/5,000 原生基准见
> [取消与资源约束报告](./M4B_SHORTCUTS_BOUNDS_REPORT.md)，以该报告更新后的实现和验证为准。

本轮推进 WP3 的真实只读来源接线。基线 HEAD `73bb30b`，沿用此前未提交的注册表、App Paths 与 UI 精修。
未修改用户所有的 `fixtures/application-ownership/`，未提交、推送或发布。M4B 仍进行中，M4C/M5/M6 未开始。

## 实现范围

- 只枚举 `FOLDERID_StartMenu` 和 `FOLDERID_CommonStartMenu`。Known Folder 查询使用 `DONT_VERIFY`，不创建目录；
  既有扫描器拒绝网络卷和根 reparse，子 reparse 只记录、不跟随。不扫描桌面或从目标扩展其他目录。
- 使用长期保留的单 worker `ScanEngine`，工作/结果队列各 2、事件队列 16。观察到 10,000 项或收集到 5,000 个
  `.lnk` 后请求停止；每处来源 3 秒协作预算，10ms watchdog 可在没有新事件时请求取消。
  这些是调度/保留上界与协作预算，不能解释为原生 I/O 的硬超时；缓冲中的观察可能在取消前已产生。
  复用 engine 的 lingering-worker 阻断，未停止的旧枚举 worker 会阻止后续枚举，不为每次取消新建 detached engine。
- 快捷方式内容读取只在 Rust 的 raw adapter 内进行。使用 `OPEN_EXISTING`、READ_DATA/READ_ATTRIBUTES、
  `OPEN_REPARSE_POINT` 和仅 READ sharing；先校验普通文件属性、扫描 FileIdentity 与 handle 最终路径，再解析同一 handle。
  身份缺失/替换、共享冲突、重定向或读取错误均丢弃此项，只保留不含路径的问题数量。
- 按 MS-SHLLINK 读取固定 Header、IDList 长度并跳过其内容、最多 64KiB 的 LinkInfo。
  不解析 StringData/ExtraData，不取得参数、工作目录、图标、AUMID 或属性存储；不调用 COM `Resolve`、搜索、修复、
  保存或执行。正常格式的参数尾部不被读取，测试检查 reader 停止位置；恶意声明的 LinkInfo 也受上述字节上界约束。
- 支持本地固定盘、字面 `.exe` 路径；优先严格 UTF-16，旧格式只接收 ASCII，不猜系统代码页。
  强制忽略 LinkInfo、环境/Darwin/链接别名/UNC 偏好、网络 LinkInfo、损坏偏移/大小、无终止符、非法 UTF-16、
  UNC/设备路径、变量、穿越、ADS、参数与非 executable 目标保守拒绝。PIDL-only 链接也不解析。
- 缓存目标只作不可信路径提示，不能证明快捷方式仍能启动或指向独占应用。原始目标没有 Debug/Serialize，
  不进入日志/DTO。来源标签显式带 `-cached`；即使枚举完整也始终 `Partial`，避免把有限解析写成完整覆盖。
- 与 App Paths 共用扫描内关联规则：目标必须是本次完成扫描中的普通、无 reparse、有 FileIdentity 的文件；
  再次只读复核目标的身份及最终路径，且只能落在唯一已有安装位置。重复/嵌套根、冲突、扫描外或身份变化均不能佐证。
- 仅增加固定来源和 `shortcutCachedTargetScannedIdentityVerified`，去重后计数。不新建应用/安装根、不增加大小、
  不改变 Unknown 内容分类、不升级 Weak/Moderate、不向 Cleanup Basket 产生任何候选。
- UI 只在上述证据存在时解释缓存目标与扫描的匹配；来源可用本身不会产生这段说明。沿用已确认的专业桌面工具样式。

规范依据：[MS-SHLLINK LinkInfo](https://learn.microsoft.com/en-us/openspecs/windows_protocols/ms-shllink/6813269d-0cc8-4be2-933f-e96e8e3412dc)、
[LinkFlags](https://learn.microsoft.com/en-us/openspecs/windows_protocols/ms-shllink/ae350202-3ba9-4790-9e9e-98935f4ee5af)。

## 测试与原生证据

环境：Windows 11 家庭中文版 `10.0.26200` x64，PowerShell，debug 构建；没有更改系统执行策略。

| 命令                                                                                                                                                                    | 结果                                                                                                     |
| ----------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------- |
| `cargo test -p windows-integration application_catalog::shortcuts -j 1`                                                                                                 | 6 通过，1 个显式原生采样默认跳过                                                                         |
| `cargo test -p windows-integration native_start_menu_cached_target_smoke -j 1 -- --ignored --nocapture`                                                                 | 通过；2 scopes、119 个可用缓存目标、80 个问题、188ms                                                     |
| `cargo test -p slothspace-desktop --features experimental-windows-app-ownership native_shortcuts_to_scan_installed_sample_vertical_slice -j 1 -- --ignored --nocapture` | 通过；真实安装目录 51 nodes、1 matched record、1 root、1 shortcut corroboration；采集/扫描关联阶段 160ms |
| `cargo test --workspace --all-targets --all-features -j 1 --quiet`                                                                                                      | 343 通过，13 跳过，0 失败                                                                                |
| `cargo clippy --workspace --all-targets --all-features -j 1 -- -D warnings`                                                                                             | 通过                                                                                                     |
| `pnpm.cmd lint` / `pnpm.cmd typecheck`                                                                                                                                  | 通过                                                                                                     |
| `pnpm.cmd test -- --maxWorkers=2`                                                                                                                                       | 143 通过，1 跳过（其中 desktop 128 通过）；该命令原样记录，不据此宣称实际 worker 数                      |
| `pnpm.cmd build`                                                                                                                                                        | 通过                                                                                                     |
| `cargo build -p slothspace-desktop --features experimental-windows-app-ownership,experimental-storage-explanation -j 1`                                                 | 通过；MSVC 输出创建 import library 的 linker warning，严格 Clippy 无警告失败                             |

计时都是本机单次样本，不是性能保证、准确率或覆盖率。真实源采集和安装目录选择也不是同一个计时区间；
上述 160ms 不包含测试挑选安装样本的前置采集。没有运行任何被忽略的破坏性集成测试。

本轮文件的 Prettier / rustfmt 检查和 `git diff --check` 通过。全库 `pnpm.cmd format:check` 未通过：
6 个本轮未修改文件有既有差异（`App.tsx`、`ErrorBoundary.tsx`、`appStore.ts`、
`o2-path-identity-optimization.md`、`packages/shared-types/src/index.ts`、`packages/treemap-engine/tsconfig.json`）。
`cargo fmt --all --check` 也未通过：本轮模块排序已修正，其余 15 个未修改文件的差异分布在既有 ownership/rule
模块、`scan-core/engine.rs`、旧 catalog adapter 与 `windows-integration/filesystem.rs`。未批量改写无关文件，
不把全库格式门禁报告为通过。

负例覆盖固定 header/CLSID、各截断点、畸形大小/偏移、禁用/特殊目标标志、非法编码、字面路径限制、
参数尾部未读取、预取消、Unavailable/Cancelled、重复目标、同根/嵌套冲突、扫描外目标、目标复核失败、
不新建主体、大小/分类/强度不升级及 Summary/Details 不泄漏目标。共用关联规则原有 App Paths 负例继续通过。
原生隔离测试只创建带 marker 的进程自有临时根，验证读取前后文件字节相同及真实文件替换拒绝；清理前检查 marker 与临时根边界。

## 设计 QA

按 `slothspace-design-qa` 与此前 Impeccable 的 Operate 方向复核实际 `SlothSpace.exe` / WebView2。
使用 Playwright CLI 连接本轮进程 CDP；仅此子进程带 loopback 调试参数，结束后移除 UI mock 并关闭本轮应用/服务。

UI 正向状态使用明确写有“UI 夹具”的前端模块 mock；它没有替换 Rust 函数或增加 capability。
**这些截图不作为真实应用归属正确性的证据**；真实来源/身份正例由上面的原生 Rust 垂直测试分别验证。

检查：中文；1440×900 深色、1100×700 和 900×500 浅色；CDP DPR 1.25；减少动画与 forced-colors 模拟。
三种尺寸无文档横向溢出；详情焦点轮廓约 1.6 CSS px；PageDown 在中/窄窗口分别滚动约 43.2/229.6 CSS px；
新增说明完整可读，无新增卸载/删除/加入清理按钮。无 console error；Motion 输出减少动画启用提示。

截图（滚动后的详情用于检查长文本）：

- `output/playwright/m4b-shortcuts/cached-target-dark-1440.png`
- `output/playwright/m4b-shortcuts/cached-target-light-1100.png`
- `output/playwright/m4b-shortcuts/cached-target-light-900.png`
- `output/playwright/m4b-shortcuts/cached-target-forced-colors-900.png`

受影响说明和状态的本机原生设计复核 **PASS**。这不是完整 M4B 设计验收：没有验证 OS 级 100/150/200% DPI、
第二台 Windows、Narrator/NVDA、真实高对比系统设置、原生目录选择器驱动的正向 UI 归属全链路。

## 安全审查与未关闭门槛

按 `slothspace-safety-audit` 追踪 completed-scan query → 单活动 generation worker → 固定 Start Menu →
no-follow 内容读取 → 扫描内目标身份复核 → 脱敏 DTO。读取入口仍由已有实验 feature 和已完成扫描限定，
没有新 Tauri command/capability、进程执行、提权、注册表写、数据库写或清理入口；原有 M3 预演/确认/回收站边界未改。
未发现本切片新增 P0/P1 缺陷；取消后的结果不提交。该结论不批准完整 M4B 或发布。

完整 M4B 安全门禁保持 **FAIL（验收证据未齐）**，原因和下一步明确如下：

1. 当前只读缓存解析是增量切片，不替代冻结 WP3 的完整 shortcut Resolve/AUMID 契约；后续已补问题分类与
   100/5,000 shortcuts 资源/取消基准，完整协议覆盖仍未完成。不得把“无 COM 调用”写成“完整 COM 超时验收通过”。
2. 原生文件/目录 I/O 仍可能阻塞。后续已补逐块检查、模拟慢读取/无事件阻塞、原生共享冲突与 lingering-worker
   阻断证据；3 秒仍只触发协作取消，真实慢盘/内核故障条件待补。保留单 generation/单枚举 worker 的约束。
3. PIDL-only、MSI advertised、环境目标、AUMID/包应用和非 ASCII ANSI 等不支持项保持 Partial；来源存在不等于已归属。
4. MSIX/process/signature/WinGet、便携应用、完整规则/融合、冻结生命周期/DTO 与 WP9–WP11 真值、准确率、原生矩阵仍未完成。
5. 继续完成 M4B 后才进入 M4C；完整 M4A/M4B/M4C 均通过后才进入 M5。公开发布仍受 M6 门槛约束。
