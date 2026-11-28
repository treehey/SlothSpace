# SlothSpace M1 验证报告

> 状态：**已通过 M1 验收；由独立本地 commit 关闭，不代表 Release Candidate**<br />
> 记录日期：2026-07-14（Asia/Shanghai）<br />
> M0 基线：`589e821248ebca60acf0fb077f339a28fb2e2b00`<br />
> 范围：真实、只读的 Windows 文件系统扫描；不包含 M2–M6 能力

## 1. 结论

M1 已形成一条可在原生 Tauri 窗口使用的真实只读链路：用户明确选择目录或服务端枚举的本地卷 →
有界扫描引擎 → Win32 no-follow 适配 → 版本化 Tauri 事件 → 严格前端状态机 → 有界顶层结果投影。
Windows 11 原生目录扫描、仓库扫描、取消、重解析问题、键盘导航、深浅主题和减少动画路径已实际检查；
安全审查未发现 P0/P1 或生产状态变更入口。

最终 `pnpm`/Cargo workspace 门禁已由根任务在同一工作树执行并通过，文档差异检查、原生截图、
设计/安全 Skill 审查和独立本地 commit 均已关闭，因此 M1 通过验收，可以按顺序开始 M2。该结论只
覆盖 M1 的真实只读扫描，不外推为完整发布质量。

M1 不是可公开发布版本，也不能清理用户设备。注册表、回收站、删除/移动、官方卸载、提权、应用归属、
快照持久化、Timeline 和完整深层 Space Map 均未进入当前能力面。

## 2. 实现事实

### 2.1 `fs-model` 与 `scan-core`

- 节点保留 scan-local ID、原始 Windows 名称、父子层级、逻辑大小、可用的实际占用、时间、文件身份、
  稀疏/压缩标志和显式不完整状态。
- 逻辑大小按可见路径累计；实际占用按 `{ volume_serial, file_index }` 去重硬链接。唯一文件的实际占用
  未知时，聚合结果保持未知，不伪装为 0。
- 扫描以固定大小 chunk 和受控 worker 执行；工作、结果、outcome 与 UI 事件队列都有上限、ACK/
  backpressure 和运行时高水位。
- 公开事件是 `Progress | Node | Issue | Terminal`；terminal 唯一且最后。panic、队列断开、worker
  阻塞或协议不变量破坏会 fail closed。
- 取消为协作式。取消 token 已设置时，callback 取消优先于 ACK/job/result channel 断开；若存在未退出
  worker，下一次扫描被阻止并要求重启，避免累积后台线程。

### 2.2 Windows 只读边界

- 扫描只请求读取属性和列目录所需的 handle 权限；不修改 ACL、不提权、不读取文件内容。
- 用户选择的原生根以 no-follow handle 固定，并复核最终路径、卷、对象类别和文件身份；子目录组件在
  进入 worker 前再次验证。
- 重解析点默认只记录，不跟随目标；支持长路径、Unicode、空目录、零长度文件、硬链接和可获得的
  稀疏/压缩/实际占用元数据。
- 文件身份优先使用 `FileIdExtdDirectoryInfo`，再降级到 `FileIdBothDirectoryInfo`；不伪造 reparse tag
  或 128 位身份。
- `CancelIoEx` 只作用于扫描器精确拥有的 active handle。测试和 benchmark 只使用带 ownership marker
  的进程自建临时根。
- 本地卷入口只返回 fixed/removable ready volume；前端回传不透明 volume ID，服务端在启动前重新枚举
  并验证。UNC、映射网络根和任意 JS 路径命令不在 M1 范围。

### 2.3 Tauri / IPC

- 命令面：`list_scan_roots`、`pick_and_start_scan`、`start_volume_scan`、`cancel_scan`、
  `get_scan_status`，以及保留的 M0 `simulate_scan`。
- `slothspace://scan-event` 使用 schema version 1，按 `attemptId + taskId + sequence` 关联。
- `u64` 节点 ID、计数、字节、时间戳和运行时指标以规范十进制字符串传输；无效 UTF-16 显式转义并
  标记，展示路径不能成为未来操作依据。
- 节点/问题批次分别最多 256/64 项，并受 512 KiB 估算 JSON 上限和 50 ms flush 门限约束。
- terminal、最后序号和摘要保留供 cancel/status 恢复；事件发送失败会在同一序号替换成 failed
  terminal，不把缺失批次伪装成完整结果。
- capability 只有 `core:default`，没有通用 filesystem、dialog、shell、process、registry、uninstall、
  recycle-bin 或 elevation 权限；窗口关闭只会取消当前只读扫描。

### 2.4 前端状态与 M1 展示

- 事件监听 ready 后才允许开始扫描；invoke 前建立 attempt，task 绑定后以 status 作为遗漏 terminal 的
  恢复路径。
- 运行时 parser 校验精确键、规范十进制、枚举和关联关系。foreign/stale/terminal-late 事件被忽略；
  连续通道出现不可恢复的 sequence gap 时 fail closed。
- cancel-requested 是 sticky 状态；cancel/status 比 live listener 先取得 terminal 时也能建立一致投影，
  迟到的同序号 terminal 是 no-op。
- 终态验证唯一根、父节点存在且为目录、重复 ID 与父链循环。真实模式只保留根与最多 2,048 个顶层
  项，其余明确聚合；这不是 M2 深层 Space Map。
- 真实模式隐藏 App Map、Timeline、Cleanup Basket、归属颜色和未实现的类型/时间筛选。详情只呈现
  路径、逻辑/实际占用、数量、存储标志、问题与扫描完整性，不生成虚构归属或清理建议。
- 进度对话框只在打开时获取焦点；阶段更新不抢走取消按钮，背景 inert，高频计数不重复 live announce。
  状态进入工作区时焦点落在状态说明，长路径可换行/省略并提供完整 title。

## 3. 自动化与构建证据

以下证据都来自当前 M1 工作树，未沿用 M0 结果。

| 范围/命令                                                              | 结果                     | 环境与说明                                                                                |
| ---------------------------------------------------------------------- | ------------------------ | ----------------------------------------------------------------------------------------- |
| desktop Vitest                                                         | PASS，8 files / 57 tests | scan client/store、cancel/status 竞态、App 与受影响组件                                   |
| desktop ESLint、workspace typecheck                                    | PASS                     | 最新 M1 前端与设计修复后的定向门禁                                                        |
| `fs-model` tests                                                       | PASS，10 tests           | exact Rust 1.88                                                                           |
| `scan-core` tests                                                      | PASS，15 tests           | exact Rust 1.88；另完成 128/128 core regression 循环                                      |
| Windows adapter tests                                                  | PASS，26 tests           | exact Rust 1.88；原生取消路径 10/10                                                       |
| desktop Rust library tests                                             | PASS，12 tests           | exact Rust 1.88；含 IPC/terminal/发送失败恢复                                             |
| native binary build                                                    | PASS                     | exact Rust 1.88；生成 `target/debug/SlothSpace.exe`，13,063,680 bytes；dev 配置，非便携版 |
| `pnpm lint`                                                            | PASS                     | 当前 workspace                                                                            |
| `pnpm typecheck`                                                       | PASS                     | 当前 workspace                                                                            |
| `pnpm test`                                                            | PASS，68 tests           | shared-types 5、rules 2、treemap 4、desktop 57                                            |
| `pnpm build`                                                           | PASS                     | Vite 454 modules，生产 Web build                                                          |
| `pnpm format:check`                                                    | PASS                     | 包含 M1 文档与 benchmark 说明                                                             |
| `cargo fmt --all --check`                                              | PASS                     | exact Rust 1.88                                                                           |
| `cargo clippy --workspace --all-targets --all-features -- -D warnings` | PASS                     | exact Rust 1.88，offline                                                                  |
| `cargo test --workspace --all-targets`                                 | PASS，84 tests           | exact Rust 1.88，offline，包含所有 workspace targets                                      |

仓库已把 MSRV 明确为 Rust 1.88，因为当前 Tauri 依赖图实际要求该版本。下面的 benchmark 使用
Rust 1.97 构建，不代替 exact 1.88 的编译、Clippy 与测试门禁。

一次使用全新隔离 target 的离线重建在 `webview2-com-sys` build script 处失败：临时 Cargo 源缓存缺少
`WebView2Loader.dll.lib`，尚未运行到项目测试。复用同一 exact 1.88 工具链已经验证并实际启动过的
workspace target 后，全量 84 项测试与严格 Clippy 再次 PASS。该缓存完整性问题按环境可复现性债务
保留，不能记为代码测试失败，也不能据此声称完成 clean-room 构建验证。

## 4. Windows 原生验证

主机：Windows 11 x64，workspace 和 benchmark 临时根均位于 NTFS；应用在 Vite dev server 运行时通过
真实 Tauri/WebView2 窗口启动。只选择仓库内目录，没有访问或修改仓库外用户数据。直接启动该 debug
二进制而没有 dev server 会显示 localhost `ERR_CONNECTION_REFUSED`，因此这次 build/launch 不能称为
standalone、portable 或 installer 验证；这些产物与验证属于 M6。

| 流程                   | 结果             | 观察                                                                                                                                 |
| ---------------------- | ---------------- | ------------------------------------------------------------------------------------------------------------------------------------ |
| 选择 `crates/fs-model` | PASS             | 7 entries、0 issues、19 ms；33.47 KiB logical / 37.39 KiB allocated                                                                  |
| 扫描仓库根             | PASS             | 最新验收运行 31,886 entries、771 issues、1563 ms；6.7 GiB logical / 6.15 GiB allocated；顶层显示 `target`、`node_modules`、`apps` 等 |
| reparse 问题           | PASS（受测范围） | 展开问题列表后，抽样均为 `node_modules` 中的 reparse-point-not-followed；未进入目标                                                  |
| 取消                   | PASS             | 仓库扫描中请求取消，回到启动页并显示“当前结果不是完整快照”；焦点恢复到“选择文件夹”                                                   |
| 键盘                   | PASS             | 从画布以键盘移动选择，详情随选择更新到 `Cargo.toml`                                                                                  |
| 主题 / reduced motion  | PASS（受测范围） | 原生深色、浅色均实际渲染；reduced motion 控件与组件行为检查通过                                                                      |

仓库扫描期间窗口仍可接收键盘导航和取消输入，取消后焦点恢复也已实际操作，因而可确认受测流程没有 UI 冻结；
这是一项人工交互观察，不是可比较的 UI input-latency 数值。当前 JSONL benchmark 只测引擎首次结果、总耗时、
内存和取消响应，不能被描述成 UI 主线程或 FPS benchmark。

原生截图已保存并逐张检查，均只显示 SlothSpace 窗口：

- [`../output/m1-start-dark.png`](../output/m1-start-dark.png)：深色启动页与本地只读范围选择；
- [`../output/m1-space-map-dark.png`](../output/m1-space-map-dark.png)：深色真实仓库扫描结果；
- [`../output/m1-space-map-light.png`](../output/m1-space-map-light.png)：浅色真实仓库扫描结果。

进度状态已在原生窗口与可访问性树中检查到实时路径、计数和“取消扫描”按钮，但仓库扫描约 1.5 秒即
完成，延迟落盘会得到选择器或终态，因此没有提交一张冒充进度证据的截图。取消流程已有原生交互记录、
组件焦点测试和引擎取消测试；没有单独把取消终态截图列为已保存。

最小窗口连续 resize、DPI 100%/125%/150%/200%、Windows 10、ACL 根失败和输入法组合没有完成原生
验证。组件测试覆盖了 modal overflow、长 Unicode 路径、focus/inert、主题和 reduced motion，但不把
它们表述为完整原生矩阵。

## 5. Benchmark

原始说明与 checksum：[`../benchmarks/results/m1/README.md`](../benchmarks/results/m1/README.md)。四个
JSONL 文件记录 deterministic、process-owned NTFS fixtures；每个 profile 结束后都重新验证 marker 并
删除临时根，额外检查确认残留目录为 0。

这是一轮 **debug coverage run**：`rustc 1.97.0`、每 profile 1 个 measured sample、0 warm-up、Windows
file cache 未刷新。它证明测量与取消路径工作，不是 release baseline 或宣传结论。

| Profile      | Entries | Generate (ms) | First node (ms) | Total scan (ms) | Peak WS (MiB) | Cancel response (ms) |
| ------------ | ------: | ------------: | --------------: | --------------: | ------------: | -------------------: |
| small        |     100 |        57.922 |           1.184 |           9.924 |         6.023 |                2.949 |
| medium       |  10,000 |     7,010.791 |           2.116 |         144.918 |        16.402 |                2.704 |
| large        | 100,000 |    73,807.689 |           5.807 |       1,186.637 |        91.602 |                4.367 |
| pathological |  10,000 |     6,391.439 |           4.490 |         345.406 |        16.676 |                2.090 |

每个 measured scan 都以 `completed` 结束，issues 0、lingering workers 0、terminal 1、terminal 后事件 0；
独立 cancel sample 都以 `cancelled` 结束并满足同样不变量。pathological fixture 包含宽/深目录、长名、
Unicode、零长度文件和 36 个硬链接。

这些数字不能用于声称“极速”“百万级流畅”、发布内存上限或相对其他产品的优势。可比较基线仍需要
release build、至少一次 warm-up、多个 measured samples、明确缓存条件和同一 fixture/schema。

## 6. 安全审查

`slothspace-safety-audit` 结果：**PASS**。

- 无 P0/P1；没有清理 executor 或状态变更 production entry point。
- 根路径、no-follow、最终路径/卷/身份、子组件和服务端卷重枚举均在 Rust 边界验证。
- Tauri capability 没有通用 filesystem/shell/process/registry/uninstall/elevation 能力。
- 结构化错误、唯一 terminal、取消和 lingering-worker fail-closed 行为均有测试。
- benchmark/集成测试只使用 marker + canonical-parent 校验的进程自建临时根。

剩余安全风险不是阻塞 M1 只读能力，但不能遗忘：缺少文件身份的文件系统只能保守降级；扫描期间仍有
只读 TOCTOU；单个 Win32 调用的取消响应不是硬实时保证；Windows 10、exFAT/FAT、完整 ACL 和具备
symlink privilege 的矩阵未测。M3 引入任何状态变更能力前必须重新运行阻塞式安全审查。

## 7. 设计审查

受影响状态的原生与组件检查未发现阻塞级问题：真实模式不暴露 M2+ 控件；Treemap 保持视觉核心；
完成/取消/问题状态与数据完整性一致；焦点、inert、长路径、键盘、深浅主题和 reduced motion 已覆盖；
dark/light muted 文本静态对比度最低记录为 4.51:1。

截图覆盖深色启动页与深/浅真实结果；没有原生最小窗口/DPI/Windows 10/ACL 错误根矩阵，也没有单独
保存进度/取消终态截图。本轮结论只覆盖实际运行和自动化覆盖到的 M1 状态，不能替代 M2 的完整
Space Map QA 或 M6 发布前视觉矩阵。

## 8. 平台与文件系统矩阵

| 环境/能力                      | 状态                | 说明                                                        |
| ------------------------------ | ------------------- | ----------------------------------------------------------- |
| 当前 Windows 11 x64 / NTFS     | PASS（M1 受测范围） | native scan、cancel、issue、keyboard、dark/light；3 张截图  |
| exact Rust 1.88 build          | PASS                | 原生 debug binary 已生成                                    |
| Windows 10 x64                 | 未测                | 当前主机不能替代确认的 Win10 VM/机器                        |
| 第二个 Windows 11 x64          | 未测                | 尚无跨机器证据                                              |
| exFAT                          | 未测                | actual allocation、identity、cancel 降级无原生记录          |
| FAT/FAT32                      | 未测                | hard-link/identity 能力差异未验证，不作支持承诺             |
| symlink/Junction privilege     | 部分                | 测试因 Win32 error 1314 明确 SKIP；no-follow 仓库实物已观察 |
| ACL denied / permission change | 未测                | 需隔离用户或 VM，不接触真实受保护用户目录                   |
| 最小窗口 / DPI                 | 未测                | 组件级 overflow 有覆盖，不是原生证据                        |

## 9. 已知限制

- 真实 UI 只展示有界顶层投影；深层钻取、完整搜索/筛选与大规模交互属于 M2。
- M1 没有 pause/resume、扫描持久化、后台监控、网络卷或 MFT/USN 路径。
- actual allocation、identity、sparse/compression 可能不可用；未知保持未知，但 storage flags DTO 仍是
  布尔值而非三态。
- 展示路径中的无效 UTF-16 使用 escape，只适合本地展示/诊断，不能作为未来操作路径。
- status 轮询仍无法恢复连续事件缺失时会保守失败，不展示可能缺批次的结果。
- 没有发布性能、FPS、规模、内存上限、Windows 10 或 exFAT 支持承诺。
- 没有单独保存进度/取消终态截图；已保存启动页和深/浅真实结果，进度/取消由原生交互与自动化留证。

## 10. 最终关闭清单

- [x] 实现真实只读扫描、严格 IPC/前端状态和有界资源；
- [x] 分层 Rust/前端测试、exact Rust 1.88 原生 build；
- [x] Windows 11 原生 scan/cancel/issues/keyboard/theme 验证；
- [x] 保存 benchmark 原始 JSONL、环境限制和 checksum；
- [x] `slothspace-safety-audit` PASS；
- [x] 完成受影响设计状态检查并记录未测矩阵；
- [x] 根任务在最终工作树运行并记录全部 `pnpm` 与 exact Rust 1.88 workspace 门禁；
- [x] `git diff --check`、路径/隐私扫描和文档一致性检查通过；
- [x] 保存并人工检查 M1 原生启动页与深/浅真实扫描截图；
- [x] 创建清晰的本地 M1 commit，工作区剩余内容可解释；
- [x] 由根任务确认 M1 验收后才进入 M2。

未完成的平台矩阵和单独进度/取消截图是明确的后续验证债务，不得在 README、Release Notes 或简历中隐去。M1 最终
关闭也不代表 `v0.1.0` Release Candidate；公开测试标准只有完成 M2–M6 后才能评估。
