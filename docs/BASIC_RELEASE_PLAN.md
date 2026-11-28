# SlothSpace 0.1.0 Preview 基础版交付

决策日期：2026-11-06。维护者要求先交付基础版本，再持续迭代。首发采用只读空间分析范围，完整 M4B、M4C 和 M5 的完成不再是这个基础版本的前置条件；它们原有的实现与验收要求继续保留，不能因基础版发布而记为完成。

竞品依据见 [DiskTree、WizTree、WinDirStat 与 DaisyDisk 一手资料对照](./BASIC_RELEASE_COMPETITOR_RESEARCH.md)。选择只读首包是为了尽快验证扫描、浏览和定位体验；它不代表已验证市场差异或优于竞品。

## 首发闭环

选择本地磁盘或文件夹 → 查看进度与取消 → 用空间地图、目录树和列表找出占用 → 搜索、筛选、下钻并查看大小 → 在资源管理器定位 → 用户自行处理后重新扫描。

0.1.0 Preview 包含真实只读扫描、空间地图、目录与文件浏览、搜索/筛选、逻辑/实际占用说明、资源管理器定位、深浅主题和键盘等价浏览。发布范围先以受测 Windows 11 x64 环境为准；其他版本与文件系统只按已记录证据说明，不宣传未验证的兼容性或扫描速度。

基础发行构建不注册清理预演/确认/执行命令，不初始化清理审计数据库，不开放应用归属、工作流解释、官方卸载、快照或 Timeline 实验功能。开发者仍可通过显式 feature 验证这些模块。功能是否可用由 Rust 构建能力提供，前端隐藏按钮不能替代后端限制。

交付为 0.1.0 Preview 安装包和免安装 ZIP，附 SHA-256、使用说明、隐私说明和已知限制。免安装不等于所有设置随目录移动；必须说明实际设置位置。未经另行明确授权不推送、不上传或公开发布。

## 固定交付清单

| 工作包                | 退出条件                                                                                         | 状态                                        |
| --------------------- | ------------------------------------------------------------------------------------------------ | ------------------------------------------- |
| B0 产品范围与仓库路线 | 竞品来源可核对；README、AGENTS 和里程碑指向本页；M4 工作保存                                     | 已确定                                      |
| B1 构建能力           | 默认发行只读；可选清理/实验能力显式 opt-in；命令清单与前端可见性测试通过                         | 已通过本机定向检查                          |
| B2 基础体验           | 扫描、地图、搜索、详情、定位、取消和错误流程在原生应用复验；移除面向用户的里程碑术语与未开放入口 | 已完成受测环境复验（未测 DPI/Win10 见报告） |
| B3 分发构建           | 可重复生成安装包和免安装 ZIP；首次启动、安装/卸载与设置位置有实测记录；产物有哈希                | 已生成便携包与安装包（安装器实操待隔离 VM） |
| B4 质量门禁           | 前端/Rust 相关与全仓门禁通过；按发行范围完成设计与安全检查；未测组合明确列出                     | 已通过全仓门禁与只读范围审查                |
| B5 发布资料           | 许可证/依赖 notices、隐私、安全报告途径、截图、Release Notes 与产物一致                          | 已就绪                                      |
| B6 候选审阅           | 本地候选身份、产物、哈希与所有阻断项集中记录；请求最终公开发布授权                               | 本地候选就绪，等待维护者审阅与发布授权      |

只修复会阻断上述闭环、构建、数据准确性或发行安全的问题。新应用规则、签名来源、归属融合、卸载和历史能力进入后续版本，不能扩大这次首发范围。检查失败时修复具体问题；未测能力保持关闭，不用重复扩张研究替代交付。

## 首轮执行记录（2026-11-06）

- 预览版收口工作流自基线 `0f0ae97` 推进并已合入 `main`。M4B 未完成修改保存在独立本地开发分支与 stash 中；维护者原有未跟踪 `fixtures/application-ownership/` 没有纳入提交或发行。
- 默认 Cargo features 为空；`cleanup-basket` 显式开启才编译注册清理模块和初始化其数据库。原生 handler 由一份带 `cfg` 条件的清单生成。默认完成扫描不调度未开放的工作流解释任务。前端没有能力确认时保持只读，模拟数据也不显示清理和 Timeline 入口。
- `cargo test -p slothspace-desktop --no-default-features --all-targets -j 1 --quiet`：44 通过、2 忽略。默认版 Clippy 最初发现未使用清理复扫方法，收紧编译条件后 `cargo clippy -p slothspace-desktop --no-default-features --all-targets -j 1 -- -D warnings` 通过。
- `cargo test -p slothspace-desktop --all-targets --all-features -j 1 --quiet`：112 通过、12 忽略。`cargo clippy -p slothspace-desktop --all-targets --all-features -j 1 -- -D warnings` 通过，保留开发功能可编译。
- `pnpm.cmd lint`、`pnpm.cmd typecheck`、`pnpm.cmd build` 通过。`pnpm.cmd test` 最终全套通过：桌面 157 通过、1 个基准跳过，其他前端包 16 项通过。检查曾因旧清理演示断言失败，按只读首发行为更新测试；能力缺失/无效、完成扫描强制只读和显式清理能力仍可用均有定向回归。
- `pnpm.cmd format:check` 与 `cargo fmt --all --check` 通过。加入 `.gitattributes`，使 Windows checkout 使用与 rustfmt/Prettier 一致的源文件换行，避免恢复工作文件后仅因 CRLF 反复失败。
- 使用 `pnpm.cmd --filter @slothspace/desktop exec tauri dev` 启动实际默认 Tauri 进程。本机调试调用确认 `safetyMode=read-only-analysis`、`cleanupAvailable=false`、两个实验开关均为 false；全部 16 条清理、签名、应用/工作流实验命令返回 `Command … not found`。没有提交有效文件操作请求。调试进程已关闭。
- 本轮是 B0/B1 的能力收敛检查，尚未构建或验收安装包，也未完成 B2/B4 的完整原生设计、安全与发行检查。资源管理器定位仍需接入只读扫描节点入口，不能用基础范围决策冒充已交付功能。

## 后续迭代

只读定位专项（2026-11-06）：已实现当前完成扫描的 task/node ID 定位命令与详情按钮，后端复核身份和最终位置，拒绝旧扫描、链接与不完整结果；[定位验证记录](./BASIC_REVEAL_REPORT.md)列出测试与原生复验缺口。B2 继续进行中。

维护者选择 `crates/fs-model` 后，原生目录／文件定位正向复验通过；深浅主题、中英定位文案、Tab/Enter 和减少动画完成定向检查。已修复说明仍称“不提供打开位置”的旧文案。B2 下一项为当前范围重扫入口及端到端复验；其他尺寸／DPI、完整语言覆盖和发行检查继续保留。

当前范围重扫（2026-11-06）：已实现只提交旧任务／新尝试 ID 的重扫命令、原根复核及工作区按钮，复用既有进度与取消通道；[重扫记录](./BASIC_RESCAN_REPORT.md)跟踪自动化与原生证据，B2 仍进行中。

重扫原生链路已复验：3 次连续重扫、新旧任务隔离、重扫后 Explorer 文件定位，以及浅色英文下 Tab/Enter 重扫通过；自建 10,000 文件样本的原生命令取消显示不完整结果，测试数据核验后清理。后续开始分发构建准备，同时关闭 B2/B4 尚缺的受测范围；不将未测 DPI、语言或安装矩阵记为通过。

扫描性能专项（2026-11-06）：已修复进度事件冲刷批次及满额发现预览反复排序／重建的问题，组件基准与回归见[扫描管道性能记录](./BASIC_SCAN_PERFORMANCE.md)。B2 的原生完整流程、真实目录端到端计时及资源管理器定位仍待验收；此项不扩大首发功能范围。

视觉与交互专项（2026-11-19）：完成启动页多卷网格与刻度条、Treemap 块内子结构排序预览／统一占比徽章／连续接力动画／右下角辅助列表避让、目录栏折叠无障碍隔离（`inert`）与搜索自动展开、`?` 快捷键浮层、`Ctrl+L` 复制路径、详情面板范围占比条以及全量中英文统一，未新增写能力或实验入口。全套前端门禁（`lint` / `typecheck` / 169 项桌面单测及包单测 / `format:check` / `build`）与默认桌面 Rust 库测试（49 通过、3 忽略）通过；默认 Tauri/WebView2 原生窗口（`1440×900` 与 `900×500`）已确认 `cleanup_available` 未注册、真实本地卷加载及深浅主题／中英文无横向溢出。

分发构建、门禁与候选审阅（2026-11-19）：已新增 `[scripts/build-portable.ps1](../scripts/build-portable.ps1)`、`[tauri.preview-installer.conf.json](../apps/desktop/src-tauri/tauri.preview-installer.conf.json)` 及发布资料（`[README-PREVIEW.txt](./release/README-PREVIEW.txt)`、`[THIRD_PARTY_NOTICES.txt](./release/THIRD_PARTY_NOTICES.txt)`、`[RELEASE_NOTES_0.1.0_PREVIEW.md](./release/RELEASE_NOTES_0.1.0_PREVIEW.md)`），可重复产出 `SlothSpace-0.1.0-portable-x64.zip`、`SlothSpace_0.1.0_x64-setup.exe` 与 `SHA256SUMS.txt`。解压便携版首次启动、16 条非首发命令关闭、SQLite 零触碰、WebView2 缓存位置（`%LOCALAPPDATA%\com.treehey.slothspace\EBWebView`）及全仓前端／Rust 门禁已记录于 `[候选审阅报告](./BASIC_RELEASE_CANDIDATE_REPORT.md)`。为遵守宿主机不写注册表红线，NSIS 安装包已核对 `installer.nsi`（`currentUser` / `RequestExecutionLevel user`），实操安装与卸载留待隔离 VM；未经维护者明确授权，不推送或公开发布。

大卷内存与响应性专项（2026-11-19）：针对真实 `D:` 卷测试暴露的扫描期内存飙升（`~6.9 GB`、`RADAR_PRE_LEAK_64`）与 UI 卡死阻塞项，重构为 Rust 侧紧凑索引树（`scan_tree.rs`）+ 有界扫描预览流（最多 512 预览文件 / 256 问题样例）+ 按需只读分页视图与全量搜索命令（`get_scan_scope` / `search_scan_nodes`），同时消除 `fs-model` 百万单文件哈希表分配、`scan-core` 全局路径去重集与前端每批次 Worker 重复索引。重打 0.1.0 Preview Release 便携包后，在本机 `D:`（`2,287,352` 项、`618.54 GiB`）实测：扫描期 UI 保持 ~135 FPS（最大帧间隔 `8–9 ms`）、中途点击取消 `469.4 ms` 响应且 Rust 内存立降至 `44.7 MB`、完整扫描后稳态内存 `1,074 MB`（其中 `SlothSpace.exe` `476.2 MB`、`WebView2` 恒定 `~598 MB`）、全盘搜索 `package.json`（命中 `17,770` 项）耗时 `803.5 ms` 并可跨层跳转、`RADAR_PRE_LEAK` 事件为 `0`。详细前后对照见 `[扫描管道性能记录](./BASIC_SCAN_PERFORMANCE.md)` 与 `[候选审阅报告](./BASIC_RELEASE_CANDIDATE_REPORT.md)`。

- 下一版：根据基础版反馈修复扫描/浏览体验；清理篮子在独立的回收站策略和安全矩阵通过后加入。
- 后续功能版：完成 M4B 的应用归属证据与 Unknown/shared/conflict 表达，再按 M4C 验收官方卸载及内容处理。
- 历史功能版：按 M5 引入快照差异与 Timeline。

完整产品 M6 的广泛支持矩阵继续保留。本页定义的是较窄的基础 Preview 发行，不能借此宣称完整产品或未开放能力已验收。
