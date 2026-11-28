# M4B 注册表安装位置关联切片（2026-10-14）

> 后续进展（2026-10-20）：App Paths 已增加真实四视图读取与扫描内 executable 身份佐证，详见
> [App Paths 报告](./M4B_APP_PATHS_REPORT.md)。下文保留 10-14 的历史范围与测试结果，不代表当前所有来源状态。

本轮建立了可运行的真实只读垂直链路，替换 App Map 生产查询中的固定演示应用。它仍是受限技术切片，
不等于 WP2/WP7/WP8 全部完成，也不等于 M4B 验收或用户价值已被验证。

基线 HEAD：`73bb30b`。本轮开始时存在用户所有的未跟踪 `fixtures/application-ownership/`，未修改或归档这些文件。

## 实际改动

- `WindowsRegistryUninstallReader` 通过固定 Uninstall 路径独立读取 HKLM/HKCU 的 32/64 位视图；原生 API 位于 `raw/application_registry.rs`。
- 只请求 KEY_READ；卸载字段仅查询存在性，未读取命令正文。字段长度、枚举数和诊断数有上限，畸形 UTF-16/类型/控制字符降为部分读取，结构字段不截断后使用。
- App Map 只接受当前、完成态、无待退出 worker 的扫描；不接受前端路径，扫描节点复制上限为 100,000。
- 安装位置必须是窄的本地绝对目录，拒绝系统树、Known Folder 整根、穿越、ADS、设备/网络路径、未展开变量和歧义后缀。
- 只对扫描中实际观察到的同一路径目录进行无跟随元数据复核；文件身份与最终路径均须与扫描一致。
- 关联大小来自扫描逻辑大小；未知实际占用保持 null。注册表 EstimatedSize 不参与大小统计。
- 仅安装位置证据最多 Moderate；部分来源或重复记录降为 Weak。内容类型始终 Unknown，不推断缓存、用户数据或可释放空间。
- 多条安装记录指向同一根时保留多个记录并显示未解决的冲突；不按名字合并，不按脱敏 basename 合并。
- 生产查询不生成合成应用。UI token 与 catalog generation 配对，原始注册表 key 不进 DTO；原始绝对路径不出 IPC。
- 增加扫描绑定、固定只读/实验/脱敏标记、来源状态与扫描大小；严格前端解析拒绝额外字段、小数计数、错误任务、错误 generation 和错误分页。
- 单个 catalog worker、有界缓存、协作取消和窗口退出取消；新扫描的结果不得接受旧任务回写。
- 恢复 M4A 已验收的 Storage Explanation 展示为页面内工作流切换；冻结的 semantic V1 没有变化。
- 增加冻结 feature 名 `experimental-windows-app-ownership`，兼容此前的 `experimental-app-map`。

API 行为依据：[Microsoft RegGetValueW](https://learn.microsoft.com/en-us/windows/win32/api/winreg/nf-winreg-reggetvaluew)、
[alternate registry views](https://learn.microsoft.com/en-us/windows/win32/winprog64/accessing-an-alternate-registry-view)。

## 限制与下一步

本切片不是完整的 AppMapDtoV1 冻结契约实现。当前仍使用此前两条 query command，并补入取消命令；
计划中的显式 refresh/status 生命周期、完整 observed time/mapping generation、分页 summary、running state、
统一应用/工作流/组件聚合、版本化 golden 和安装实例/产品身份相关性尚待完善。

只支持注册表中明确给出 InstallLocation、且该目录根恰好在本次完成扫描中被观察到的记录。
只扫描安装目录子范围、缺少 InstallLocation、便携软件、MSIX 或分散缓存时保持未关联。
不同安装记录和嵌套安装根之间可能重复关联；页面不提供跨记录的磁盘占用总和。

App Paths、快捷方式、MSIX、进程、签名、WinGet 的生产读取器尚未接入，本轮明确显示 unavailable。
WP6 规则与 WP5 完整融合尚未进入这条生产映射通路。一个 native 正例不能代替 WP9 标注集和误差报告。

下一轮应分别补齐生产 Windows 来源及领域融合，再执行 WP9 的 labelled fixture/准确率报告和 WP10/11 的完整验收。
M4C、M5、M6 的原有阶段门槛保持适用。

## 安全审查（slothspace-safety-audit）

本轮新入口：summary、details 和取消只读分析。它们只读取固定注册表来源、当前扫描 registry 与只读元数据，
或修改进程内读取任务状态；没有新增文件/注册表写、进程启动、提权、数据库写、回收站或卸载入口。

可达链路：query → exact completed scan → bounded catalog worker → KEY_READ/native metadata → redacted DTO。
details 在原始扫描已失效或 generation 不匹配时拒绝。取消只能命中对应任务；没有其他任务可清理的路径数组。
`cleanup-engine` 与 `cleanup_service.rs` 的 diff 为空；扫描关联查询前后 M3 candidate 集合相同的回归断言已通过。

覆盖的负例：畸形字符串、超长结构字段、路径边界/根范围、链接、身份未核验、同名不同根、重复安装根、
不完整/取消/失败扫描、旧扫描回写、伪造前端完成态、generation 串线、额外权限字段、字节精度和只读标记。

结论：本次受限通路的上述安全断言通过；完整 M4B 安全门仍未关闭，不能把本报告作为 M4B → M4C 批准。

## 原生与设计 QA（slothspace-design-qa）

环境：Windows 11 10.0.26200 x64，debug Tauri 宿主，中文，原始 WebView viewport 1440×900，测得 DPR 1.25。
构建 feature：`experimental-windows-app-ownership,experimental-storage-explanation`。

Computer Use 初始化两次失败：`failed to write kernel assets ... os error 3`。
随后通过实际 SlothSpace.exe 的 WebView2 CDP 连接完成有限原生检查；不是独立 Chrome 网页预览。
[Microsoft WebView2 debug 方法](https://learn.microsoft.com/en-us/microsoft-edge/webview2/how-to/debug-visual-studio-code)
只用于本轮 debug 进程环境，未修改系统注册表或增加产品 IPC。

实际覆盖：

- 尚无真实扫描的 App Map 空态；
- 前端测试脚本伪造 completed/task ID 后，真实 Rust registry 拒绝，界面显示 unavailable；该脚本只修改内存中的前端状态，没有给 Rust 注入扫描结果；
- 深色和浅色，900×500 的 CDP WebView viewport；这不是原生外层窗口 resize/DPI 矩阵；
- Tab 将焦点移到“项目与工作流”，Enter 切换成功；
- WebView reduced-motion 模拟；不是 Windows 系统设置验收；
- 两次状态查询都没有改变 Cleanup Basket 的 0 项状态。

修复的视觉问题：App Map 与真实扫描横幅组合多出 grid 行；侧栏错误使用全局 absolute 空态样式导致被主区遮挡；
请求失败时仍显示“等待加载”。修复后在浅色 900×500 viewport 确认错误可见且不重叠。

当前证据：

- `output/playwright/m4b-registry/empty-dark.png`
- `output/playwright/m4b-registry/error-light-900x500-fixed.png`
- `output/playwright/m4b-registry/workflow-error-light-reduced.png`

未完成：通过原生目录选择器建立正常扫描并在 UI 中显示真实正例；Ready/Partial/Unknown/shared/conflict 全矩阵；
全部 DPI、Windows 10、原生辅助技术、英文完整文案和大规模性能。
因此完整 M4B 设计 QA 尚未通过。Skill 要求“PASS only when all applicable checks pass”，本轮不声称已关闭该门槛。

## 验证记录

已运行并通过：

- `cargo clippy --workspace --all-targets --all-features -- -D warnings`
- `cargo test --workspace --all-targets`
- `cargo test --workspace --all-targets --all-features -j 1`：最终重跑 326 passed、9 ignored。
- `pnpm.cmd lint`、`pnpm.cmd typecheck`、`pnpm.cmd test`、`pnpm.cmd build`
- App Map 定向前端回归：4 个文件、39 个测试；完整 desktop suite：123 passed、1 skipped。
- 原生四视图读取：458 条原始记录、3 条保留诊断；`complete=false`，没有将问题显示成空列表或完整成功。记录不是唯一应用数量。
- 原生注册表到扫描正例：31 个节点、1 个匹配安装记录、1 个经身份核验的安装根；只打印聚合计数。

原生命令：

```text
cargo test -p windows-integration --lib native_registry_smoke -- --ignored --nocapture
cargo test -p slothspace-desktop --lib --features experimental-windows-app-ownership native_registry_to_scan_installed_sample_vertical_slice -- --ignored --nocapture
```

最初指定 Node.js 及常见工具白名单样本的尝试失败，因为本机没有符合条件的 InstallLocation。
随后选择明确位于 Program Files 下、非系统组件、可只读验证的已安装目录完成正例；没有降低身份、完整性或路径保护条件。
原生真实回收站/ACL/exFAT 破坏性测试未重跑，保持 ignored；本轮没有执行清理。

最终并行全仓重编译曾因系统内存分配失败而触发 rustc 错误；关闭本轮测试宿主和 Vite 后，使用 `-j 1`
重跑全部特性测试通过。该失败没有记为代码测试通过，也没有调整系统内存/安全设置。

全仓格式检查尚有历史差异：Prettier 报出 App.tsx、ErrorBoundary.tsx、appStore.ts、既有 O2 审计文档、
shared-types/index.ts 和 treemap-engine/tsconfig.json；Rust fmt 还包含既有领域与适配文件的格式差异。
本轮所改文件单独格式化；不以这些全仓检查尚未通过的状态宣称 clean milestone checkpoint。

## WP2 / B-D1 取消与规模证据（2026-11-04）

当第二个视图读取期间触发取消时，原采集器仍返回先前读取的记录。App Map 映射会拒绝取消结果，
但采集契约本身仍能把记录交给其他 Rust 调用方。现在，取消令牌置位或任一读取器返回 Cancelled 时，
采集器会丢弃本轮全部记录，保留已到达视图的取消状态，并停止读取后续视图。

回归用例 `cancellation_during_second_view_discards_earlier_records_and_stops_reads` 在修复前返回 2 条记录，
修复后验证取消令牌与读取器取消两条路径都返回 0 条记录、0 个安装实例。Windows 上
`cargo test -p windows-integration application_catalog::registry -j 1 --quiet` 为 18 通过、2 忽略。
按 `slothspace-safety-audit` 追踪了采集器到 App Map 映射。变更限于取消结果的内存处理，
原生读取依旧使用固定注册表视图和只读访问，取消态在映射前被拒绝。

本机四视图原生读取耗时 133.719 ms，共 460 条记录、3 条诊断。HKLM 64 为 Partial，其余视图为 Complete。
记录数包含不同视图的记录，不能用于推断唯一安装数。运行环境为 Windows 11 10.0.26200 x64、
AMD Ryzen 9 7940HX、Rust 1.98.1 debug。

合成记录均匀分布在四视图。每种规模各预热一次、测量 20 次，采用 nearest-rank 分位数。
采集时间包括在内存中复制合成记录并组装目录。取消时间从第二个视图模拟读取完毕、即将置位令牌开始，
到采集器丢弃观察并返回为止。内存列为测试进程的累计工作集峰值，包含夹具和之前的样本。

| 记录数 | 采集 p50 (µs) | 采集 p95 (µs) | 取消 p95 (µs) | 该规模的采集前 → 最高峰值 (bytes) |
| -----: | ------------: | ------------: | ------------: | --------------------------------: |
|     10 |           4.4 |           4.7 |           1.9 |             9,121,792 → 9,297,920 |
|  1,000 |         401.4 |         417.8 |         110.0 |            9,719,808 → 10,027,008 |
| 10,000 |       3,746.0 |       3,821.9 |       1,121.7 |           12,836,864 → 16,052,224 |

命令、样本和时间戳见 [WP2 原始结果](../benchmarks/results/m4b/2026-11-04/registry-wp2.txt)。
合成测试的计时不涵盖真实注册表 I/O，也未验证原生 API 阻塞时的取消延迟。WP2 仍需核对重复记录、
失效安装位置与四视图异常矩阵后才能关闭 B-D1。完整 App Map 原生设计和安全验收仍在 WP10。

## 四视图完整性复核

目录观察结果的 `is_fully_complete` 原先只检查已有视图的状态，空集合或四条重复视图会被误判为完整。
该辅助方法目前用于原生来源汇总测试，App Map 映射使用自己的来源状态处理。现在它要求四个固定
HKLM/HKCU × 32/64 组合各出现一次且均为 Complete。新增合成回归覆盖正常、重复、缺失、空集合、
Partial、Unavailable 和 Cancelled。该修改只改变完整性判断，不产生应用归属或操作权限。
Windows 11 x64 上运行 `cargo test -p windows-integration application_catalog::registry -j 1 --quiet`，
19 项通过、2 项忽略；`cargo fmt --all --check` 通过。

局部安全复核按 `slothspace-safety-audit` 检查了只读采集到 App Map 映射路径；结果不涉及新的写入
入口。真实重复视图故障未在 Windows 系统中注入，WP2 的失效位置、来源异常和完整安全验收仍待收口。

## 不可用来源的安装实例投影

注册表观察对象的旧 `to_installations` 转换此前会消费 Unavailable 视图中的异常残留记录，也会在
其他视图标记 Cancelled 时返回实例。它目前没有接入产品 App Map。现在 Unavailable 记录被跳过，
任一视图 Cancelled 时丢弃整次投影，Partial 和 Complete 的记录继续保留来源。
四视图合成测试覆盖这三类状态以及取消后的空结果。

Windows 11 x64 上运行 `cargo test -p windows-integration application_catalog::registry -j 1 --quiet`，
20 项通过、2 项忽略。局部安全复核沿用 `slothspace-safety-audit`，变更只涉及内存中只读数据的
投影，完整 WP2/M4B 验收仍待完成。

该旧投影没有检查安装位置，现将保留的实例均标为 Incomplete。缺失的安装位置和未经检查的
位置不能据此断定目录已不存在。实际位置状态仍需后续以受限范围和身份复核确定。

## 四视图混合状态与未观察位置

新增 `registry_four_view_mixed_failure_and_unobserved_location_are_conservative` 合成测试，
同时覆盖四个来源中的 Complete、Partial、Unavailable，以及未落入扫描树的安装位置。测试确认
不可用来源中的异常残留记录不触发身份核验，已核验的健康记录仍能关联，另一个扫描节点保持 Unknown，
并保留各视图来源状态。未观察到路径只能说明这次扫描没有该节点，不能推断它在磁盘上不存在。

已有 `overlapping_records_are_not_forced_into_exclusive_ownership` 覆盖同一安装根的重复登记，
将重叠记录保留为冲突并按唯一根计数。以上均是内存夹具；真实文件失效、原生调用阻塞与完整 UI
矩阵仍需各自证据，WP2 和 M4B 验收尚未关闭。

Windows 11 x64 上 `cargo test -p slothspace-desktop --features experimental-windows-app-ownership --lib application_catalog_runtime -j 1 --quiet`
为 29 通过、7 忽略；桌面端 all-features Clippy 通过。

## 扫描后安装目录移动

在进程自建且带所有权标记的 Windows 临时根中扫描子目录，然后将该目录移到同一夹具根内的
另一个名称。使用原扫描节点和锚点重新核验时，旧路径不再通过文件身份复核，注册表映射也不再
生成应用主体。测试随后恢复目录并由夹具清理。
`cargo test -p slothspace-desktop --features experimental-windows-app-ownership --lib source_evidence_uses_handle_root_spelling_for_selected_alias -j 1 -- --nocapture`
在 Windows 11 10.0.26200 x64 上通过。此样本覆盖目录移动后旧路径消失。

后续在同一隔离夹具中扩展该测试：旧目录移走后，在原路径创建新的普通目录，确认其文件身份与扫描
记录不同，身份复核失败且注册表映射不生成主体。测试先恢复夹具，再检查断言；该样本不覆盖其他
文件系统、权限变化或调用阻塞。定向测试和桌面端 all-features Clippy 均在 Windows 11 x64 上通过。

## 卸载字段存在性查询的失败状态

固定卸载注册表视图仅读取 `UninstallString` 和 `QuietUninstallString` 是否存在。此前任意
查询错误都会返回 false，可能把访问拒绝或系统错误误记为字段缺失并保留 Complete。现在只有
`ERROR_FILE_NOT_FOUND` 表示缺失，其他错误计入有界字段问题并将该视图降为 Partial。查询仍只取得
存在性，问题不包含命令正文，App Map 消费 Partial 来源时按现有规则降低证据强度。

Windows 11 10.0.26200 x64 上 `cargo test -p windows-integration raw::application_registry -j 1 --quiet`
为 3 项通过。只读 `native_registry_smoke_is_read_only_and_bounded` 为 4 个视图、460 条记录、
3 个问题，HKLM-64 Partial、其余 Complete。该次没有注入真实注册表故障，错误分类由合成状态测试验证。
局部按 `slothspace-safety-audit` 检查了固定读取和来源降级路径，完整 M4B 安全门槛仍待审查。

## 读取器返回错误视图

注册表采集器逐一请求四个固定视图。现在每次读取后核对返回的 hive 和位数；如果与请求不符，
丢弃该返回记录，将请求的视图标为 Unavailable 并记录 `ViewMismatch`。其余视图继续采集。
取消优先于视图核验，取消结果使用请求的来源标签且丢弃全部已读取记录。

`cargo test -p windows-integration application_catalog::registry -j 1 --quiet` 在 Windows 11
10.0.26200 x64 上为 22 通过、2 忽略；覆盖四个请求视图分别被错误标记、保留其余视图，以及错误
标签和取消同时出现。该异常由测试读取器模拟，未在实际 Windows 读取中观察到。受影响包 all-features
Clippy 通过。采集路径仍是只读，完整 WP2 和 M4B 设计、安全验收继续按看板执行。
重新运行只读 `native_registry_smoke_is_read_only_and_bounded` 通过，四视图共 460 条记录、
3 个问题；HKLM-64 为 Partial，其余为 Complete。这是本机一次来源采样。

## 原生字段读取的取消检查

Uninstall 视图中的每条记录需要多次同步 Windows 查询。采集器现在在每次字段查询前后检查取消，
并在枚举调用返回后立即检查；取消时丢弃该视图已采集记录，外层采集器也丢弃本次其他视图结果。
单次 Windows 调用仍可能阻塞，检查点只在调用返回后生效。

Windows 11 10.0.26200 x64 上，`cargo test -p windows-integration application_registry -j 1 --quiet`
4 项通过，包含在模拟字段读取期间取消、丢弃该结果以及禁止启动后续字段查询。只读原生四视图
`native_registry_smoke_is_read_only_and_bounded` 通过，460 条记录、3 个问题，HKLM-64 Partial，
其余 Complete；受影响包 all-features Clippy 通过。没有对真实注册表 API 注入阻塞或权限故障，
完整 M4B 设计、安全和原生矩阵仍待验收。

## 字段结果异常覆盖

将 Win32 查询结果的解码和降级逻辑提取为可测试边界。新增测试覆盖 Unicode 路径、缺失字段、
超长数据、畸形 UTF-16、嵌入 NUL、类型不支持、错误 DWORD 长度和访问拒绝。超长路径不会被截断
后作为有效位置使用，异常会保留问题并使来源变为 Partial。

Windows 11 10.0.26200 x64 上 `cargo test -p windows-integration raw::application_registry -j 1 --quiet`
为 6 项通过；只读四视图采样为 460 条记录、3 个问题，HKLM-64 Partial，其余 Complete。受影响包
all-features Clippy 和全仓 rustfmt 检查通过。首次 Clippy 因重构引入多余引用失败，修正后重跑通过。
字段错误由合成系统调用结果注入，未修改真实注册表，也未模拟真实 API 阻塞。完整 WP2 和 M4B 验收
仍需其余来源、原生和安全证据。

## 单视图重复键

在单个 Uninstall 视图中，枚举返回相同键名时只保留第一次观察，记录不含键名的 DuplicateKey
问题，并将来源降为 Partial。比较覆盖完全相同的 Unicode 名称及 ASCII 大小写差异；不同视图使用
独立集合，保留各自来源。该比较没有实现完整 Windows Unicode 大小写等价规则。

Windows 11 10.0.26200 x64 上，`cargo test -p windows-integration raw::application_registry -j 1 --quiet`
7 项通过，`cargo test -p windows-integration application_catalog::registry -j 1 --quiet`
22 项通过、2 项忽略。只读原生四视图采样通过，460 条记录、3 个问题；本次未在真实枚举中注入
重复键。新增集合受每视图 4,096 项上限约束，键名只在 Rust 内存中用于比较，不写入问题或 DTO。
当前改动没有证明枚举期间所有其他并发变化都可检测，完整 WP2 与 M4B 验收仍待完成。

## 原生问题分类与未验证位置（2026-11-04）

只读原生 smoke 现在按视图输出问题类别和固定字段名的汇总，不输出键名、字段值或路径。本机 Windows 11 10.0.26200 x64、普通权限、debug 的一次采样为 460 条记录：HKLM-64 的 3 项问题分别为 DisplayName、Publisher、DisplayIcon 的 InvalidFieldValue，另外三个视图完整。该类别目前合并了字段类型、解码和系统读取失败等原因，不能据此断言具体根因；采集器仍按 Partial 保守处理。采样耗时约 143 ms，仅描述本次运行。

新增合成回归确认缺失 InstallLocation 和未观察位置的记录在注册表观察及安装实例投影中保留独立来源，状态为 Incomplete；未查询磁盘，不把它们标为 stale。扫描映射仍只展示身份核验成功的扫描目录，不能把扫描范围以外的路径推断为失效。计划要求的已证实失效记录与 issue 仍需实现和验证。

`cargo test -p windows-integration application_catalog::registry -j 1 --quiet`：23 通过、2 忽略；`cargo test -p windows-integration application_catalog::registry::tests::native_registry_smoke_is_read_only_and_bounded -j 1 -- --ignored --nocapture`：1 通过。此处为 WP2 定向验证，不构成完整设计、安全审查或 M4B 验收。

### 区分字段内容与系统查询失败

注册表字符串、DWORD 和卸载字段存在性查询现在将系统调用错误保留为 `FieldReadError`（固定字段名与系统状态码）；调用成功但内容不能解码仍为 `InvalidFieldValue`，缓冲区不足仍单独标记。三者都拒绝字段值并使来源 Partial，不将字段原文写入问题、日志或 DTO。原生 smoke 再次只读采样，HKLM-64 的上述 3 项均为调用成功后的 InvalidFieldValue，而非系统查询错误；尚未区分编码、终止符和控制字符等具体原因。

Windows 11 10.0.26200 x64：`cargo test -p windows-integration application_registry -j 1 --quiet` 7 项通过；注册表来源测试 23 通过、2 忽略；只读 native smoke 1 项通过；`cargo clippy -p windows-integration --all-targets --all-features -j 1 -- -D warnings` 通过。按 `slothspace-safety-audit` 定向检查，此变更只影响只读错误分类，无新增状态改变接口；完整 M4B 安全门槛不因此通过。

### 失效位置来源层契约

增加按 catalog generation 和原始记录下标关联的只读位置观察批次。来源记录本身保留：调用方限定允许检查的本地路径后，结果区分存在、系统明确报告不存在、无法判断和未检查；只有明确不存在构成失效位置证据，不产生路径归属或操作权限。不可用视图不调用探测，取消会丢弃整批结果，并限制为四视图和每视图既有键数上限。Windows 原生探测使用已有 no-follow 元数据入口；错误仅在 `NotFound` 时记为不存在，其他错误为无法判断。结果是当时的观察，不保证路径之后不会变化。

合成测试覆盖不同结果、来源索引、拒绝的路径、取消及上限；Windows 测试仅创建并删除本进程新建的临时空目录，验证存在和不存在。此契约目前**尚未接入 App Map 生产路径**，也没有完成缺失目录的归属融合、UI 与完整安全验收；不能据此关闭 WP2 或宣称 M4B 完成。调用方仍需限制路径范围、处理同步系统调用阻塞和复核 generation。

Windows 11 10.0.26200 x64：`cargo test -p windows-integration application_catalog::registry -j 1 --quiet` 27 通过、2 忽略；`cargo clippy -p windows-integration --all-targets --all-features -j 1 -- -D warnings` 通过。定向安全复核确认新增接口没有写入或清理能力，探测结果不可作为删除授权；完整技能门槛仍未完成。

位置观察的消费接口现绑定 catalog 世代、来源视图和完整记录快照：世代变化、记录重排或修改、视图不可用或取消、重复视图时拒绝返回结果。快照只存于 Rust 内存，调试输出隐藏记录和路径。对应合成测试覆盖失效绑定与脱敏；Windows 上注册表测试 28 通过、2 忽略，受影响包 all-features Clippy 通过。此功能仍未连接 App Map，WP5 融合仍受工作包依赖约束。

### 取消请求的界面状态

应用分析的同步系统调用可能在取消后继续运行。界面不再立即声称分析已停止：发送期间显示请求中，后端确认时说明系统读取仍可能需要时间；后端返回当前任务没有运行或请求失败时分别说明。取消后迟到的 summary 被丢弃，不再加载详情；取消响应不是布尔值时视为协议错误。此变更不增加操作权限或改变 worker 的单槽约束。

Windows 11 10.0.26200 x64、debug、中文深色、1442×931 原生窗口，已授权 Chrome 安装目录只读扫描及应用关联可用；本次分析结束太快，未能在原生界面捕获取消状态。相关状态通过组件及协议测试验证，原生阻塞取消、截图保存、其他主题、尺寸、DPI 与键盘矩阵仍未覆盖，`slothspace-design-qa` 完整结果仍为 FAIL（证据不全）。

`pnpm.cmd --filter @slothspace/desktop exec vitest run src/components/AppMapView.test.tsx src/lib/applicationCatalogCancellation.test.ts`：16 通过；`pnpm.cmd lint` 和 `pnpm.cmd typecheck` 通过。

### 受控阻塞来源的跨层取消

新增跨层测试：模拟注册表读取器在第二视图阻塞，向同一扫描发出取消，并在解除阻塞前确认另一扫描无法取得单工作槽。读取返回后，采集器丢弃先前视图的记录，服务拒绝发布旧 generation 的结果；工作线程退出后新扫描才可取得工作槽。Windows 11 x64 debug 上 `cargo test -p slothspace-desktop --features experimental-windows-app-ownership --lib application_catalog_service -j 1 --quiet`：13 通过、1 忽略。

阻塞由测试通道模拟，未阻塞真实 Win32 注册表 API，不能用来声明原生阻塞时的取消延迟或强制中断能力。同步系统调用无法及时返回时，工作槽仍可能长时间占用；界面已按“请求停止”表达。WP2 的真实原生阻塞证据和失效位置生产链仍待完成。

### 四视图合成异常矩阵

对 HKLM/HKCU × 32/64 的每个视图分别注入权限拒绝、视图不支持和无效字段，共 12 种组合；其余视图的记录与独立来源仍保留，不完整来源不被报告为完整，安装实例保持 Incomplete。另对四个视图各测试令牌取消和读取器返回 Cancelled，共 8 种组合，确认已收集记录被丢弃且不再读取后续视图。

Windows 11 10.0.26200 x64：`cargo test -p windows-integration application_catalog::registry -j 1 --quiet` 为 30 通过、2 忽略；`cargo clippy -p windows-integration --all-targets --all-features -j 1 -- -D warnings` 通过。异常由抽象读取器注入，不修改真实注册表，不证明真实系统权限故障或原生调用阻塞的行为。WP2 的失效位置生产链与原生阻塞证据仍未完成。

### 扫描范围内的失效安装记录

实验性 App Map 采集链仅在注册表位置的直接父目录是本次扫描中唯一、完整且身份可复核的目录，并通过位置策略时，才只读检查该位置。扫描锚点保留扫描源的只读根句柄，从该对象逐级相对打开、复核节点链，子路径读取前后复查句柄；如果目录变化、权限不足、位置不在范围内或父目录未被观察，保持未知。观察与原 catalog 世代及记录绑定，取消时丢弃。

范围内确认未找到的记录以脱敏安装记录保留，显示“安装位置未找到”，没有路径归属、扫描大小、签名查询或清理权限；它表示复核时的观察，不保证路径之后不会变化。原位置在扫描后移动、目录重新出现或父目录被替换的场景使用进程自有临时夹具验证，范围外位置不标失效；组件测试覆盖无归属和无删除入口。根位置自身、父目录不在扫描结果中的位置和无法读取的路径不会被推断为失效，因此这不是完整注册表 stale 检测。

复核包含同步只读元数据查询，每次最多尝试 64 个位置并在调用之间执行 2 秒协作预算，超限记录保持未知；阻塞的系统调用不能硬中断。原生夹具中持有的目录仍可重命名，因此不能依赖句柄阻止重命名：逐级打开不跟随末级重解析点，复核发现变化时丢弃结果。替换同名目录的自有夹具验证了相对检查仍指向原目录；这不证明所有文件系统或过滤驱动的竞态行为。根句柄以共享删除方式打开，随扫描锚点的最后一个克隆释放；现有扫描注册表保留当前完成扫描，句柄生命周期有单元测试。尚未测量真实大范围扫描的新增延迟和其他文件系统行为。未修改真实注册表、应用或用户文件。完整 M4B `slothspace-safety-audit` 与 `slothspace-design-qa` 仍未通过；原生窗口内的失效显示已用模拟数据复验，但真实来源到界面的端到端行为尚未复验。

Windows 11 10.0.26200 x64、debug、中文深色原生窗口约 1442×931：使用此前授权的 Chrome 安装目录只读扫描，286 个节点、0 个扫描问题，正常应用关联仍可展示。该样本没有触发失效记录，不能作为失效状态的原生 UI 证据；截图仅在会话中观察，未保存。失效显示由组件测试覆盖，真实缺失与父目录替换由进程自有临时文件系统夹具覆盖。其他主题、尺寸、DPI、键盘与真实权限故障未覆盖。

同一 Windows 主机 debug 模式下，对同一进程自有临时扫描根构造 70 条缺失候选；运行 `cargo test -p slothspace-desktop --all-features --lib source_evidence_uses_handle_root_spelling_for_selected_alias -j 1 -- --nocapture` 三次，分别观察到 64 条缺失、42,448 µs；64 条、43,880 µs；64 条、41,894 µs。计时覆盖范围筛选、逐级句柄复核及结果提取，不包含整个扫描、注册表采集或启动；这是少量同机样本，不代表生产规模、冷缓存、其他存储设备或阻塞系统调用。

2026-11-04 在同一 Windows 11 主机，运行 `cargo test -p slothspace-desktop --all-features --lib native_scoped_location_probe_cost_for_authorized_chrome -j 1 -- --ignored --nocapture`，只读扫描此前授权的 Chrome `Application` 目录，得到 286 个节点。对真实四视图采集的 460 条记录运行三次范围筛选和结果读取，分别为 12,684、11,293、11,131 µs；全部记录均未在该范围获准检查，真实存在、缺失和不确定结果均为零。该结果只测到筛选开销，不能代表真实命中位置的 I/O 成本。随后以同一真实扫描根和进程内合成的缺失位置记录走后端复核与投影，得到一条脱敏失效记录、零路径归属；未创建文件或写注册表，也不代表该记录真实存在于注册表。

相对打开使用 `NtCreateFile` 的目录句柄和单个名称，依据 [Microsoft 文档](https://learn.microsoft.com/windows-hardware/drivers/ddi/ntifs/nf-ntifs-ntcreatefile) 使用只打开现有对象、末级不跟随重解析点的选项。返回值与 I/O 状态块出现异常或不一致时按未知处理；单元测试覆盖状态不一致，自有夹具覆盖正常存在和缺失，不构成对所有文件系统驱动异常的验证。补充失效记录到达 1,000 条显示上限时停止追加，保留已收集结果；定向回归测试覆盖该上限。

本切片安全复核：入口为完成态扫描绑定的实验 App Map summary/detail 查询；注册表路径和名称视为不可信，检查受位置策略、扫描根句柄及父链限制。新增适配器只请求元数据、使用 `FILE_OPEN`，输出不含路径和操作令牌；缺失记录无扫描节点、归属大小或签名查询，不进入 Cleanup Basket，也没有新增卸载、删除、注册表写入或进程执行入口。状态不一致、不可读取、越界和取消保守降级；夹具使用本进程所有的临时目录。该检查仅覆盖新增链路，不替代完整 M4B 对所有来源、能力与清理隔离的端到端安全审计。由于未覆盖其他文件系统/过滤驱动竞态、真实权限异常及原生阻塞，完整 M4B 安全门禁结论仍为 **FAIL（证据未齐）**，不声称安全验收通过。

### 原生窗口模拟失效状态复验

2026-11-04，基线 `bd5ef77` 加本轮界面文案修改；Windows 11 10.0.26200 x64，Tauri debug，中文，WebView 视口 1440×900、DPR 1.5。启动真实 Tauri 窗口后，通过本机调试连接临时替换 App Map 客户端模块返回的摘要与详情，并在内存中设定模拟完成扫描；**没有执行真实扫描或读取真实失效注册表记录**。系统文件夹选择器在自动化下无法完成操作，因此没有沿用之前授权目录；截图中的“扫描完成/0 个项目”也是夹具状态。没有新增应用测试入口、修改注册表或绕过清理能力，调试进程已关闭。

模拟记录显示“位置未找到”、无法估算、未建立路径归属和不可据此判断可删除；未显示签名区域或应用删除入口。深浅主题均在重建并重启后观察，来源说明通过鼠标展开、键盘空格收起；截图为 WebView 内容区，位于本机忽略目录 [深色](../output/m4b-native-qa/stale-dark.png)、[浅色](../output/m4b-native-qa/stale-light.png)。另用浏览器调试协议模拟 900×500 视口和减少动态效果，未见页面级水平溢出；[模拟视口截图](../output/m4b-native-qa/stale-light-viewport900.png)不代表实际原生窗口尺寸调整。修复详情中英文实现术语，改为“实验功能 · 只读 · 路径已隐藏”。

这只证明当前原生窗口中的模拟 UI 表现，不能证明真实数据传输、真实缺失来源、其他 DPI、实际最小窗口、系统减少动画或完整键盘导航；这些组合及 M4B 整体设计审查仍未通过。`pnpm.cmd --filter @slothspace/desktop build`、`pnpm.cmd lint`、`pnpm.cmd typecheck` 通过；`pnpm.cmd --filter @slothspace/desktop exec vitest run src/components/AppMapView.test.tsx` 最初因旧文案断言失败，更新断言后 14 项通过。

验证：`cargo test -p windows-integration --all-targets -j 1 --quiet` 为 210 通过、16 忽略；`cargo test -p slothspace-desktop --all-targets --all-features -j 1 --quiet` 为 111 通过、11 忽略；`cargo clippy -p windows-integration --all-targets --all-features -j 1 -- -D warnings`、`cargo clippy -p slothspace-desktop --all-targets --all-features -j 1 -- -D warnings`、`pnpm.cmd lint`、`pnpm.cmd typecheck` 通过；`pnpm.cmd --filter @slothspace/desktop exec vitest run src/components/AppMapView.test.tsx` 为 14 通过。组件测试曾因详情异步加载而过早断言失败，改为等待详情出现后重跑通过。注册表名称同时按前端 UTF-16 长度上限截取，避免补充字符使整个响应无法解析。
