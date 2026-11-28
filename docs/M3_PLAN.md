# SlothSpace M3 实施计划

> 状态：**历史实施计划；M3 已于 2026-07-19 验收关闭，最终证据见 `M3_REPORT.md`**
> 基线：M2 本地提交 `5c95f5e`
> 范围：Cleanup Basket、服务端预演、Space Guard、普通文件/目录的 Windows 回收站操作、逐项日志和局部重扫
> 明确排除：永久删除、缓存清理、应用卸载、便携应用移除、管理员提权、M4 归属、M5 快照和公开发布

2026-07-16 实现偏差与保守收敛：M1 尚无应用归属或用户资料分类，因此无分类节点一律作为 `Unknown`+
`High` 风险处理，必须独立确认；`Program Files`、`Program Files (x86)` 和整个 `ProgramData` 被 M3 的
Space Guard 阻断，留待 M4 的可解释归属/官方卸载或缓存规则处理。执行后复扫选择所有成功目标的最窄公共
父目录；路径不一致时只回退到用户原始扫描根的只读复扫。2026-07-16 已获得原生确认前 UI、NTFS 普通/
长 Unicode、exFAT 回收站、真实 ACL 拒绝访问、确认后替换、占用目标和最终原生 UI 成功/取消/复扫证据；
替代回收站策略和完整 DPI/辅助技术矩阵仍未完成；2026-07-19 经维护者授权，ADR-006 将它们登记为 M6
Release Candidate 的硬性发布门槛，不能把它们写为已验证或作为支持承诺。

## 1. 完成定义

M3 只有在以下全部成立时才通过：

1. 真实扫描结果中的普通文件/目录只能通过服务端节点身份加入 Cleanup Basket，前端不能提交可执行路径；
2. 每次修改都会生成新的计划 revision，旧预演和旧确认立即失效；
3. 所有已选择项目经过集中 Space Guard、扫描完整性、身份、重解析、范围、重叠、用户数据和卷能力检查；
4. 真实执行端口只接受由 `cleanup-engine` 生成且已确认的不可变计划，不接受路径数组、命令字符串或前端 DTO；
5. M3 唯一真实写操作是通过 Windows Shell 将普通文件/目录移入回收站；不允许永久删除或静默降级；
6. 执行前重新打开目标并复核 volume、file identity、对象类型、最终路径、保护策略和重解析状态；
7. 每个项目有独立状态与持久化 operation record，取消、失败、部分成功和系统调用未知均真实表达；
8. 成功后只重扫受影响父范围，并分别显示源范围变化、卷可用空间变化和未验证状态；
9. 深色、浅色、减少动画、键盘、强制颜色、`900×500`、100%–200% DPI 和长路径状态通过设计检查；
10. 默认自动化不触碰用户文件、用户回收站内容、真实应用或注册表；真实 Shell 验证只在明确隔离的临时卷/VM 中运行；
11. `slothspace-design-qa` 与 `slothspace-safety-audit` 均为 PASS，安全审查是阻断门；
12. 完整 JS/Rust 门禁、原生 Windows 验证、文档、截图和真实测量记录完成后建立独立 M3 本地提交。

## 2. 验收标准到证据的映射

| M3 验收点                    | 必须提供的证据                                                                        |
| ---------------------------- | ------------------------------------------------------------------------------------- |
| 所有写操作来自不可变计划     | 领域状态机测试、确认失效测试、Tauri 命令面审计、IPC 恶意输入测试                      |
| 普通删除进入回收站           | mock 单元测试 + 隔离 NTFS/exFAT 原生 Shell 记录；验证没有永久删除 fallback            |
| 系统路径及变体被阻止         | Known Folder 输入、表驱动路径矩阵、属性/模糊测试、短/长路径和相似前缀测试             |
| TOCTOU/链接替换安全失败      | mock race harness、临时 NTFS junction/symlink/rename 夹具、执行前 handle 身份复核记录 |
| 部分失败准确                 | 多项目混合结果测试、SQLite operation record、原生占用/权限夹具、UI 截图               |
| 取消边界诚实                 | 调度器测试、不可中断 adapter 模拟、原生当前调用等待状态、恢复后的逐项结果             |
| 日志保护隐私                 | schema/序列化测试、无文件内容/命令参数检查、诊断导出脱敏说明                          |
| 操作后局部重扫               | 最小父范围计算测试、扫描 patch 测试、预计/源范围/卷可用空间三值 UI 证据               |
| 无永久删除/自动清理/隐藏提权 | capability 审计、命令注册表审计、代码搜索、设计/安全 Skill 结论                       |

## 3. 必须先冻结的产品语义

### 3.1 “移出原位置”不等于“已释放磁盘空间”

回收站通常仍位于同一卷。M3 不把逻辑大小或从源目录消失的字节直接称为磁盘已释放空间。预演和结果分别展示：

- `logical_bytes`：用户看到的文件长度；
- `allocated_bytes`：已知时的实际占用估算；
- `estimated_source_removal_bytes`：操作后预计从当前扫描范围移出的占用；
- `observed_source_reduction_bytes`：局部重扫看到的源范围变化；
- `observed_volume_free_delta_bytes`：卷可用空间变化，可为 `0`、负数或未知；
- `recycle_bin_recoverability`：预计可恢复、系统未确认或不支持。

UI 必须说明“在回收站被清空前仍可能占用磁盘空间”。SlothSpace M3 不提供清空回收站能力。

### 3.2 普通、未知与用户数据

- 只有用户明确选择的节点可以成为 M3 候选，不生成自动建议或默认勾选；
- 已识别普通文件/目录可进入低/中风险预演；
- 未知内容只允许以用户主动选择、高风险和独立确认进入，不称为垃圾；
- 已知用户数据后代至少为 High 风险并要求独立确认；
- User Profile、Documents、Desktop、Pictures、Videos、Projects 等 Known Folder 根本身及当前扫描根不得作为整个目标；
- 系统/共享内容、重解析点本身、不完整目录、聚合块和身份不可复核目标始终阻断。

### 3.3 恢复边界

文案使用“预计可从 Windows 回收站恢复”，不承诺绝对可恢复。卷不支持、系统设置/容量策略无法证明、Shell 计划可能永久删除或恢复语义不明确时，预演必须阻断；不得退化为普通删除。

## 4. 架构决策

### 4.1 Rust 保留操作授权事实源

M2 前端拥有用于展示的节点 DTO，但这些 DTO 不能升级为写权限。M3 在 Tauri 后端保存一个有界的
`OperationCandidateIndex`：

```text
ScanTaskId + NodeId
  → raw PathBuf / OsString（仅 Rust）
  → scan root and volume
  → FileIdentity / node kind / reparse tag
  → logical and allocated sizes
  → scan completeness / descendant summary
  → observed hard-link information
```

候选索引在扫描批次进入 IPC 前从领域节点建立，不从前端 display path 重建。它只保留执行授权所需字段，必须设置节点数/内存
高水位并加入 M1/M2 大规模基准。新扫描或应用重启使旧索引和未执行计划失效。

### 4.2 深模块而不是路径数组

`cleanup-engine` 的公开表面收敛为以下概念：

- `CleanupPlanner`：从可信候选引用创建草案、修改、预演和确认；
- `CleanupPlanId`、`CleanupItemId`、`PlanRevision`：强类型 ID；
- `DraftPlan`、`PreviewedPlan`、`ConfirmedPlan`：不同状态不能互换；
- `ValidatedRecycleOperation`：字段私有，只能由确认流程构造；
- `ProtectionPolicy`：可信 Known Folder/卷输入构建的集中 deny policy；
- `OperationLogPort`：先写 running，再写不可变终态；
- `CleanupExecutionSummary`：从逐项结果计算，不由 UI 推断。

真实路径使用 `PathBuf`/`OsString`，不继续使用当前 M0 `String` 作为执行模型。M0 合成篮子可以通过独立 adapter 保留，不能与真实
`ConfirmedPlan` 混用。

### 4.3 状态机与确认失效

```mermaid
stateDiagram-v2
  [*] --> Draft
  Draft --> Previewed: server preview
  Previewed --> Draft: any item or policy change
  Previewed --> Confirmed: explicit acknowledgements
  Previewed --> Expired: TTL / scan invalidated
  Confirmed --> Executing: consume single-use confirmation
  Confirmed --> Expired: TTL / restart / policy change
  Executing --> Completed: every item succeeded
  Executing --> Partial: mixed outcome
  Executing --> Cancelled: no item started and user cancelled
  Executing --> Failed: no item succeeded and operation failed
  Executing --> Unknown: process interrupted during Shell call
```

- 计划只在 Draft 可编辑；每次修改 revision 单调增加并清除确认；
- Preview 保存 policy/version、候选身份摘要、生成时间和可解释问题；
- Confirm 需要同 revision、服务端生成的单次 challenge 和所有必要确认；
- execute 消费 challenge，重复调用幂等返回同一 execution，不再次执行；
- 每次应用启动把残留 running record 标为 unknown/interrupted，并要求重扫，不自动续跑。

### 4.4 M3 操作 allowlist

领域枚举可以保留 M4 的 `ClearRegenerableCache`、`OfficialUninstall` 和 `RemovePortableApplication`，但 M3 应用服务只注册
`MoveToRecycleBin` adapter。任何其他 operation 在 capability、preview、confirm 和 execute 四层均返回 `not-available-in-m3`。

### 4.5 Space Guard 是多层 deny

预演阶段：

1. 使用 `SHGetKnownFolderPath` 等可信 Windows API 获取实际 Windows、Program Files、ProgramData 和用户 Known Folder；
2. 拒绝相对路径、UNC、设备命名空间、ADS、父穿越、歧义结尾、保留设备名、卷根和扫描根；
3. 使用路径组件边界进行大小写不敏感比较，不把 `Windows.old` 当作 `Windows` 后代；
4. 检查系统/共享、用户数据、完整性、重解析、重叠和目录后代摘要；
5. 对策略无法判断的输入 fail closed。

执行阶段再次：

1. 以 no-follow handle 打开每个路径组件和最终目标；
2. 检查最终路径、volume、file identity、对象类型和 reparse 状态；
3. 使用当前 Known Folder/保护策略重新分类；
4. 身份变化、范围扩大、任何组件变为重解析或目标消失时只安全跳过该项；
5. 不自动采用“当前位置的新对象”，不重新解释旧确认。

### 4.6 硬链接与估算

单个硬链接被移入回收站通常不会释放其物理内容。只有扫描范围完整、文件身份已知、计划覆盖所有已观察链接且系统 link count 与观察数一致时，
才允许把唯一实际占用计入 `estimated_source_removal_bytes`；否则显示 `0` 或“无法估算”，并保留逻辑大小。目录估算也按唯一文件身份聚合，
未知项不伪装为 0。

### 4.7 Windows 回收站适配器

`windows-integration` 新增窄 `RecycleBinPort`，安全 wrapper 位于受审查的 Windows raw 模块中：

- 专用 STA 线程初始化 COM，不占用 Tauri/UI 主线程；
- 使用官方 `IFileOperation`/Shell 回收站语义；
- 设置 owner HWND，让系统确认/错误 UI 归属 SlothSpace；
- 通过 progress sink 捕获单项前后 HRESULT 和 aborted 状态；
- 不调用 `cmd.exe`、PowerShell、通用 Shell 字符串或自行“复制后删除”；
- 不设置会允许永久删除、自动接受系统警告或隐藏关键错误的 fallback；
- 每次 adapter 调用只接收一个 `ValidatedRecycleOperation`，以便逐项日志与取消边界准确；
- active Shell 调用不承诺可抢占，取消只停止调度下一项。

在启用真实命令前必须通过一个隔离原生 spike 证明：受测 Windows/卷组合不会在回收站不可用时静默永久删除。无法证明的组合在
capability/preflight 中阻断并记录为已知限制。

### 4.8 打开位置与复制路径

- “打开位置”使用 `SHOpenFolderAndSelectItems` 等结构化 Shell API，输入仍由 plan/item ID 在服务端解析；
- 不启动可由前端指定的 executable 或参数；
- “复制路径”只复制经过明确标记的展示文本，不把 display path 回传为执行授权；
- 合成模式保持禁用或复制合成说明，不伪装真实资源管理器目标。

### 4.9 单一 SQLite 迁移链

M3 建立项目第一条真实本地 SQLite 迁移，M5 必须沿同一链扩展，不能另建数据库：

- `snapshot-store` 承载 migration runner 和数据库版本入口；
- `cleanup-engine` 定义 operation log port，SQLite adapter 在应用/存储边界实现；
- 初版表只包含 schema migrations、cleanup execution/operation records 和必要索引；
- draft/confirmed plan 默认只驻留内存，重启后失效；operation record 持久化；
- Windows 原生路径使用带版本的无损宽字符 BLOB 编码，另存 sanitized display text；
- 持久化路径只用于本地历史显示和诊断，永远不能用于重新执行；
- 开启外键和事务；日志无法进入 running 状态时不得开始 Shell 操作；
- 数据库损坏、新版 schema、磁盘满和迁移失败均 fail closed，扫描/探索仍可只读使用。

### 4.10 单执行器与局部重扫

- 同一时刻只允许一个 cleanup execution；执行时不允许启动新的真实扫描；
- 成功项以其仍存在的父目录作为重扫根，去除重复/嵌套父范围；
- 重扫路径只能来自 confirmed plan 的服务端 raw path，不能由前端提供；
- 复用 `scan-core` 的有界、可取消只读扫描，对当前 M2 节点仓库提交受控 subtree patch；
- patch 使用 NodeId/file identity 校验，失败时不猜测 UI 结果；
- 局部重扫和卷容量复查分别产生状态，操作成功不因重扫失败而改写，但 UI 标记“实际变化尚未验证”。

## 5. 窄 Tauri 协议

建议命令只接受不透明 ID、revision 和结构化确认：

```text
create_cleanup_draft(scanTaskId, nodeIds[])
revise_cleanup_draft(planId, expectedRevision, change)
preview_cleanup_plan(planId, expectedRevision)
confirm_cleanup_plan(planId, expectedRevision, challenge, acknowledgements)
execute_cleanup_plan(planId, confirmationId)
cancel_cleanup_execution(executionId)
get_cleanup_status(executionId)
open_cleanup_item_location(planId, itemId)
```

禁止：

```text
delete(path)
recycle(paths[])
execute(operationFromFrontend)
open(executable, args)
retry(operationRecordWithPath)
```

cleanup event envelope 使用独立协议版本、`executionId`、严格递增 sequence 和唯一 terminal。前端沿用 M1 的关联、失序、终态恢复和 fail-closed
原则；任何 gap 不得把未知执行结果显示为成功。所有 `u64` 继续使用规范十进制字符串并执行严格 runtime validation。

## 6. UI 实施约束

UI 先遵循 [M3_DESIGN_BRIEF.md](./M3_DESIGN_BRIEF.md) 冻结设计，再进入组件实现。核心约束：

- 沿用 M2 Quiet Studio token、图标库、面板结构和 Treemap 上下文；
- 当前 M0 `CleanupBasket.tsx` 只作为信息架构参考，真实模式必须消费服务端 preview DTO；
- 前端不再运行 `cleanupItemFromNode` 或 `calculateBasketBytes` 来决定真实安全性/预计结果；
- 底部状态栏只显示服务端计划摘要；宽检查层负责完整预演；`900×500` 转为工作区全宽检查视图；
- 主动作写“移入 Windows 回收站”，不写模糊“清理”；
- 默认焦点不落在执行按钮；执行没有单键快捷方式；
- 阻断原因、高风险、恢复边界、部分失败和重扫失败不能只用 toast；
- 动效只用 opacity/transform 和现有 Motion 能力，可中断；减少动画即时收敛；
- 设计完成前先产出填充检查层、确认面、部分失败三张组合稿，并与 M2 原生截图同 viewport 对照。

## 7. 实施批次与停止门

### M3.0 设计与威胁模型冻结

交付：

- 完成三张源于 M2 原生截图的 UI 组合稿和状态 storyboard；
- 冻结本计划、设计 brief、回收站语义、数据字段和威胁模型增量；
- 形成 ADR：真实节点授权索引、SQLite 归属、Shell API/取消语义；
- 用 mock 走通候选 → 预演 → 确认 → 执行 → 部分失败 → 重扫状态图。

停止门：设计稿未对照、回收站空间语义仍含糊、任意路径 IPC 未消除时，不进入真实代码。

### M3.1 领域模型与纯安全边界

交付：

- 强类型计划/项目/revision/state/result；
- 不可伪造 `ConfirmedPlan` 与 `ValidatedRecycleOperation`；
- 动态 ProtectionPolicy 输入与完整路径矩阵；
- overlap、dependency DAG、用户数据、未知内容、硬链接和估算模型；
- operation log/reconcile/recycle ports；
- M0 合成 adapter 与真实领域类型彻底分离。

测试先行：先写失败测试，再实现；纯 Rust 全部通过后才允许增加 Windows adapter。

停止门：任何 raw path list 能绕过 planner，或修改计划后确认仍有效，M3.1 失败。

### M3.2 权威候选索引、IPC 与 SQLite

交付：

- ScanRegistry/完成扫描持有有界 `OperationCandidateIndex`；
- 只接受 scanTaskId + nodeIds 的 draft/preview 命令；
- cleanup registry、单活动 execution、幂等 status/cancel；
- 第一条 SQLite migration、事务 operation log、启动恢复；
- 前后端严格 DTO/runtime parser；
- Tauri capability 仍无通用 filesystem/shell/process 权限。

停止门：前端 display path 能影响目标、数据库不可写仍可执行、event gap 被显示成功，M3.2 失败。

### M3.3 Windows 预检与回收站 adapter

交付：

- Known Folder/卷能力 adapter；
- no-follow handle 身份与最终路径复核；
- 专用 STA Shell worker、`IFileOperation`、progress sink；
- structured adapter error/outcome；
- `SHOpenFolderAndSelectItems` 打开位置；
- NTFS/exFAT 隔离测试 harness 和明确运行说明。

停止门：发生或可能发生静默永久删除、真实测试无法限制在隔离根、Shell 调用结果无法逐项归因时，不向 UI 注册 execute 命令。

### M3.4 Cleanup Basket UI

交付：

- Space Map 候选入口、状态栏入口、宽检查层/最小窗口全宽模式；
- 筛选、排序、移除、清空、展开、打开位置和路径复制；
- 预演摘要、阻断项、恢复边界、用户数据独立确认；
- 确认面、默认安全焦点、过期/重新计算状态；
- 深浅主题、减少动画、键盘、强制颜色和屏幕阅读器语义；
- 执行结果的逐项状态、部分失败和受控重试入口。

停止门：真实 UI 仍依据 Zustand 合成篮子决定安全性，或最小窗口/键盘不能完成确认返回流程，M3.4 失败。

### M3.5 执行编排与局部重扫

交付：

- 先日志、再执行、逐项终态、依赖/取消边界；
- restart 恢复 unknown；
- 最小父范围计算、局部扫描、M2 节点 patch；
- source reduction、volume free delta 和估算误差；
- 失败项新计划重试，已成功项不可重放。

停止门：已成功项可能被重复执行、取消宣称回滚、重扫失败覆盖真实操作结果，M3.5 失败。

### M3.6 验收关闭

交付：

- 默认全量门禁、隔离 Windows 矩阵、关键 E2E、视觉截图和真实 benchmark；
- 运行 `slothspace-design-qa` 和 `slothspace-safety-audit`；
- 修复全部 P0/P1 与阻断项，再重复完整门禁；
- 更新 PRODUCT、ARCHITECTURE、DATA_MODEL、SAFETY、DESIGN、TEST_STRATEGY、MILESTONES、README 和 M3 报告；
- 清理测试进程/挂载/ACL，确认无用户数据和缓存进入 Git；
- 创建独立本地 M3 提交，不推送。

停止门：安全审查非 PASS、隔离 Shell 验证缺失或存在已知严重误移风险时，M3 不得完成，也不得进入 M4。

## 8. 测试矩阵

### 8.1 Rust 纯领域

- 草案/预演/确认/执行状态转换与非法转换；
- revision、TTL、策略版本、扫描失效和单次 confirmation；
- item 上限、重复 ID、空计划、整数溢出和异常大输入；
- 父子/同路径/大小写/分隔符重叠与预计字节去重；
- dependency 拓扑排序、循环、失败后停止依赖项；
- system/shared、unknown、user-data、installed-app/cache M3 capability 阻断；
- hard link 全覆盖/部分覆盖/身份未知估算；
- 完整/partial/disappeared/reparse/aggregate/root 节点候选判定；
- item result → plan result 聚合，取消/失败/unknown/partial；
- retry 只包含未成功项目并生成新 plan/revision。

### 8.2 路径与 Space Guard

- 大小写、`/`/`\`、尾斜杠、`\\?\` 长路径和不同系统盘；
- `Windows.old` 相似前缀、short-name alias、Unicode 规范化和无效显示编码；
- `..`、相对路径、UNC、device path、ADS、控制字符、尾点/空格、保留设备名；
- volume root、scan root、Windows、System32、WinSxS、Installer、DriverStore、Common Files、ProgramData、System Volume Information、Recycle Bin；
- User Profile/Known Folder 根和后代的风险/独立确认；
- 表驱动测试 + property/fuzz，所有 panic/歧义输入 fail closed。

### 8.3 SQLite

- 空库创建、migration checksum、重复运行幂等、旧版升级、新版拒绝；
- running → terminal 事务、崩溃残留 → unknown、retry 链；
- 外键、非法状态、重复 terminal 和并发写；
- 磁盘满/只读/损坏数据库/迁移回滚；
- 宽字符路径 BLOB round-trip、sanitized display、无执行用途；
- 操作日志不含文件内容、环境全集或任意命令行。

### 8.4 Windows adapter（默认 mock，真实套件显式启用）

- no-follow handle、volume/file identity、rename/replace/junction swap；
- Unicode、长路径、hard link、占用文件、权限拒绝、目标消失；
- NTFS 与 exFAT 专用测试卷；unsupported/network/device path；
- 用户取消、系统中止、过大目标、回收站不可用/设置差异；
- 部分失败和当前 Shell 调用不可中断；
- 确认 source 不存在、Shell outcome 与 operation record 一致；
- 不运行永久删除测试，不修改真实注册表，不需要时不提权。

真实 suite 只有在显式设置隔离根/卷和确认 marker 后才能运行；根必须位于专用临时目录、一次性 VHDX 或隔离 VM。若需要管理员权限或系统设置变化，按用户安全边界暂停请求授权。

### 8.5 Tauri/React

- strict DTO：未知键、非法 u64、错误 revision/sequence/plan 关联全部拒绝；
- command allowlist 没有 path/executable/args 字段；
- synthetic/real basket capability 不串线；新扫描使旧计划过期；
- 加入/移除/清空/筛选/排序/展开/重新预演；
- blocked、expired、database unavailable、adapter unavailable；
- 确认焦点、背景 inert、Escape 返回、执行无 Enter 快捷；
- item progress、cancel pending、partial、unknown、retry；
- source reduction 与 volume delta 的三值表达；
- 深/浅、减少动画、强制颜色、长中英文文案和路径换行。

### 8.6 关键 E2E

1. 真实只读测试扫描 → 选择普通文件 → 加入篮子 → 预演 → 返回修改 → 旧确认失效；
2. mixed selection → 系统目标阻断、普通目标可检查 → 不清除阻断前不能确认；
3. 高风险未知/用户数据 → 独立确认 → mock 回收站成功 → 局部重扫；
4. 目标在确认后被替换为 junction → 安全跳过，其他独立项继续；
5. 第二项占用失败 → 第一项成功、第三项未开始/按策略继续 → partial 准确；
6. 当前 Shell 调用中取消 → 等待当前项结束、其余 cancelled-not-started；
7. 事件丢失/应用重启 → status 恢复或 unknown，不显示全部成功；
8. retry 只生成失败项新计划；
9. 900×500 键盘完成 review → 返回，不执行真实 mutation；
10. 隔离原生 suite 验证 NTFS/exFAT 回收站能力与不支持时阻断。

## 9. 性能与容量记录

只报告真实测量。至少记录：

- `OperationCandidateIndex` 在 10k/100k/真实扫描节点下的建立时间、额外内存和高水位；
- 1/100/512 项草案的预演、Space Guard、overlap、dependency 和确认耗时；
- SQLite migration、逐项 running/terminal 写入和 512 条日志查询耗时、数据库大小；
- add-to-basket 首次反馈、检查层打开、筛选/排序、滚动帧时间和峰值内存；
- 取消请求到停止调度下一项的响应时间；
- 局部重扫首次结果、总耗时和 subtree patch 时间；
- 原生 Shell 调用只记录隔离测试数据，不把 OS 确认等待时间包装成应用性能；
- 机器、Windows build、CPU、RAM、GPU、WebView2、文件系统、卷类型、数据规模、冷/热条件和采样方法。

计划最大项目数设为 512；超过时提示拆分计划，避免不可审查和无界执行。任何性能阈值若未实测，只能标记为待验证目标，不能进入 README 宣传。

## 10. 视觉与原生证据矩阵

必须保存并检查：

- Space Map 加入候选后的状态栏入口；
- 空篮子、普通安全计划、混合阻断计划、高风险独立确认；
- 计划过期/正在重新计算/数据库不可用/卷不支持；
- 执行中、取消等待、成功、部分失败、unknown、重扫失败；
- 深色、浅色、减少动画、强制颜色；
- `1440×900`、`1080×680`、`900×500`；
- 100%、125%、150%、175%/200% DPI（系统最大预设不足时必须明确区分原生与 WebView DPR 仿真）；
- 键盘焦点、屏幕阅读器等价状态和长 Unicode/长路径。

截图须来自正式 Tauri build；浏览器预览和合成 mock 只能作为补充。设计 QA 报告必须列出实际测过与未测组合。

## 11. 风险清单

| 风险                        | 严重度   | 控制与阻断证据                                                        |
| --------------------------- | -------- | --------------------------------------------------------------------- |
| 回收站不可用时永久删除      | Critical | adapter 无 fallback；隔离卷验证；无法证明即阻断 capability            |
| 前端路径/DTO 变成执行权限   | Critical | node ID → 后端候选索引；命令面无 path；恶意 IPC 测试                  |
| 计划后目标被链接/对象替换   | Critical | no-follow component walk、identity/final path recheck、TOCTOU fixture |
| 系统/共享/根目录误移        | Critical | Known Folder policy、动态路径、fuzz、双层 revalidation                |
| 用户数据被普通分类覆盖      | High     | Known Folder 风险、根阻断、独立确认、未知保守策略                     |
| 部分失败被显示成功或重放    | High     | 先日志、逐项状态、唯一 terminal、retry 新计划                         |
| 回收站仍占空间却显示已释放  | High     | source reduction/volume delta 分离，文案/测试/设计阻断门              |
| 硬链接估算虚高              | High     | identity/link count 覆盖判定，未知不计实际释放                        |
| SQLite 不可用导致无审计执行 | High     | 日志 running 写入失败即不执行，事务/磁盘满测试                        |
| Shell 调用不可取消导致误解  | Medium   | 单项调用、停止后续调度、当前调用等待文案                              |
| 候选索引复制导致内存回退    | Medium   | 紧凑字段、上限/高水位、100k 基准                                      |
| 视觉层压缩 Treemap/焦点丢失 | Medium   | 宽检查层/最小窗口全宽模式、同 viewport 比较、设计 Skill               |
| 实测污染用户回收站          | Critical | 真实 suite 仅隔离卷/VM + marker；默认测试全 mock                      |
| M4 能力提前泄漏             | High     | M3 operation allowlist；cache/uninstall adapter 未注册                |

## 12. Sol 5.6 → Terra 交接契约

Sol 规划阶段交付给 Terra：

- 本计划与 `M3_DESIGN_BRIEF.md`；
- 三张冻结组合稿和状态 storyboard；
- ADR 清单、领域类型草图、Tauri DTO 草图和 SQLite migration 草图；
- 每个实施批次的 red tests 与停止门；
- 隔离 Windows 测试环境要求和不能自主执行的管理员/系统设置步骤；
- 明确的非目标和 M4 capability 禁止清单。

Terra 实现规则：

1. 严格按 M3.0 → M3.6 顺序，不从 UI 直接跳到 Windows API；
2. 每批先运行相关 red tests，再实现、重构并运行完整门禁；
3. 设计稿未冻结前不实现最终 UI；真实 Shell spike 未通过前不注册执行命令；
4. 遇到停止门立即修复，不把 Critical/High 风险带入下一批；
5. 重要偏差写 ADR 并更新本计划，不能在组件或 adapter 中隐式改变产品语义；
6. 真实破坏性验证只作用于明确创建的隔离夹具；需要管理员权限/设置变化时暂停请求授权；
7. M3 关闭前运行两个项目 Skill、完整门禁和本地提交；不推送、不开始 M4。

## 13. 明确不做

- 永久删除、Shift+Delete、清空回收站或绕过回收站；
- 自动选择、后台清理、定时清理、一键优化；
- 应用缓存清理、应用卸载、便携应用移除、残留清理；
- 管理员 helper、隐藏提权或为权限不足自动重试；
- 任意文件路径、任意 Shell/进程/PowerShell/cmd IPC；
- 网络盘、UNC、设备路径或未经验证卷的写操作；
- 以聚合 Treemap 块、扫描中预览或 lossy display path 作为操作目标；
- 备份、恢复管理、LossMap、快照时间线或 M4/M5/M6 功能；
- 为了演示效果降低安全检查、删除测试或把 mock 结果写成原生验证。
