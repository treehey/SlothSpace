# SlothSpace Architecture

> 2026-11-06 基础 Preview 构建：默认命令面为只读扫描；清理模块通过 `cleanup-basket` feature 单独注册和初始化，应用归属/工作流解释继续独立 opt-in。命令注册集中在一份带编译条件的清单中。首发范围以 [基础版交付清单](./BASIC_RELEASE_PLAN.md) 为准，下文历史实现不代表默认发行均已开放。

> 状态：M0 架构基线已保留；M1、M2、M3 已验收。本文同时记录 M4A 已完成但仍为 Experimental 的
> pnpm/Cargo Storage Explanation 技术切片；M4B 已有领域、适配接口、IPC 与 UI 的实现提交，2026-10-14 补出受限的真实注册表安装位置关联链路，10-20 补入真实 App Paths 扫描内佐证。多来源采集与完整 M4B 验收仍未完成；M4C 官方卸载尚未开始。当前范围见 [注册表报告](./M4B_REGISTRY_SLICE_REPORT.md)、[App Paths 报告](./M4B_APP_PATHS_REPORT.md)；下文未增补章节仍描述先前基线。
>
> 2026-10-27 增加固定 Start Menu 的缓存目标只读切片，见 [快捷方式报告](./M4B_SHORTCUTS_REPORT.md)。解析在 Windows adapter 内，只读有界 LinkInfo；不调用 Shell Resolve，不读取 StringData/ExtraData，不新增安装根或清理权限。该切片不替代冻结 WP3 的完整验收。
>
> 同日接入 current-user MSIX 元数据与扫描内原始安装目录关联，见 [MSIX 报告](./M4B_MSIX_REPORT.md)。WinRT 对象只在 adapter 线程内存活；包身份留在 Rust，MutablePath 与用户数据不混入安装映射，系统/共享类型保守排除。WP4 与完整融合仍未验收。

> 同日接入当前会话进程路径快照，见 [进程快照报告](./M4B_PROCESS_SNAPSHOT_REPORT.md)。固定上限与协作取消、有限查询权限、同 handle 身份/存活检查均位于 Windows adapter；PID/创建时间/路径留在 Rust。只为扫描内已有安装根增加路径佐证，不提供实时运行状态或清理权限。

> 同日补出扫描绑定的嵌入式签名验证 adapter 和短期有界缓存，见 [签名基础报告](./M4B_SIGNATURE_PROBE_REPORT.md)。原生 API 的只读 handle、cache-only/no-UI 策略和文件版本复核均在 Windows adapter；尚未接入生产 catalog/IPC/UI，不阻塞首次应用列表。
>
> 后续已接入精确 scan/generation/subject/node 的按需查询，见 [签名查询报告](./M4B_SIGNATURE_QUERY_REPORT.md)。服务持有单签名 worker 与短期 session，取消等待原生返回后释放；文件级状态不写回归属结论或清理权限。首次应用列表仍不执行签名验证。

## 1. 架构目标

SlothSpace 是本地优先的 Windows 桌面应用。架构首先服务于三件事：让扫描结果可解释、让大规模层级数据可交互、让任何破坏性操作都经过集中且可测试的安全边界。第一阶段不引入后端、账户、遥测、微服务或为了未来跨平台而设计的通用平台层。

工程采用一个桌面进程边界：Tauri 2 承载 React UI 与 Rust 后端。SQLite、文件系统观察和 Windows API 都在本机。前端只能通过窄的类型化命令请求能力；它不直接获得任意文件系统、注册表或 Shell 执行接口。

M0 的确定性合成数据模式仍保留。M1/M2 提供用户明确选择范围的真实只读扫描与完整 Space Map。M3
新增唯一的受限写路径：Rust-only 扫描身份生成 CleanupPlan，服务端预演/确认后只允许经再次验证的普通/
高风险已确认目标进入 Windows 回收站；没有通用文件写、注册表、进程启动、卸载或提权能力。

M4A 在完成态扫描之后运行独立只读语义旁路，将 pnpm/Cargo 工作流证据映射为版本化、默认脱敏的
Summary/Details DTO，并由 feature-gated App Map 消费。该数据流与 M3 候选索引单向隔离，固定为
`experimental / inform_only / redacted`；它既不是 M4B 的 Windows 应用身份，也不授予 M4C 的卸载权限。

## 2. 仓库与模块边界

### 2.1 Rust crates

| crate                 | 负责                                             | 不负责                               | 当前状态（M0–M4A）                                          |
| --------------------- | ------------------------------------------------ | ------------------------------------ | ----------------------------------------------------------- |
| `fs-model`            | 节点、文件身份、逻辑/实际占用、聚合语义          | 遍历、持久化、UI                     | 真实节点状态、存储标志、硬链接实际占用去重和纯聚合          |
| `scan-core`           | 扫描请求、进度、取消、结构化问题、扫描器端口     | Windows API、数据库、UI              | 有界扫描、确定性协调、背压、取消和运行时高水位              |
| `ownership-engine`    | 离散证据融合、去重、冲突/Unknown 与可解释结果    | 注册表读取、签名验证、卸载           | M4A 已接工作流证据；M4B Windows 应用身份尚未接入            |
| `rule-engine`         | 规则模型、风险、变量白名单、静态安全校验         | 规则执行、文件删除、隐式环境变量扩展 | 纯校验与测试；M4 前未接真实清理规则                         |
| `cleanup-engine`      | Space Guard、清理计划/篮子、预演、依赖与风险约束 | Windows API、提权、卸载执行          | M3 revision/确认/执行不变量；仅产生私有 validated operation |
| `snapshot-store`      | 快照模型、纯差异、持久化端口、迁移版本           | UI、扫描、当前 SQLite I/O            | 纯差异与端口；M5 前不持久化扫描快照                         |
| `windows-integration` | Win32 扫描、保护位置、SQLite、受限回收站适配     | 领域决策、注册表、卸载、提权         | M3 仅开放读能力与确认后的 Recycle Bin capability            |

依赖方向必须保持单向：

```text
apps/desktop application service
  ├─> scan-core ─> fs-model
  ├─> windows-integration ─> scan-core + fs-model
  └─> shared-types (IPC DTO / runtime validation)

ownership-engine (独立纯领域 crate)
rule-engine      (独立纯领域 crate)
cleanup-engine   ─> fs-model + ownership-engine + rule-engine
snapshot-store  ─> fs-model
```

箭头表示编译期依赖。`windows-integration` 实现 `scan-core::ReadOnlyScanSource`，并把 Win32 观察结果映射成平台无关模型；扫描状态、聚合和安全语义仍由领域 crate 决定。

`windows-integration` 不应成为随处可调用的工具箱。注册表访问、快捷方式解析、数字签名和 Shell API 必须集中在该 crate 的具体适配器内，返回普通数据。领域 crate 不依赖 Win32 类型。

### 2.2 前端 packages

| package          | 职责                                                        |
| ---------------- | ----------------------------------------------------------- |
| `treemap-engine` | 稳定布局、聚合、可见节点裁剪、语义缩放、快照间几何映射      |
| `visualizer`     | Canvas/WebGL 渲染、命中测试、缩放/平移/框选、过渡和性能降级 |
| `ui`             | 设计令牌和可访问的通用控件，不承载扫描或清理业务规则        |
| `shared-types`   | Tauri 边界 DTO 与运行时校验；不得使用 `any` 逃避契约        |

`apps/desktop` 负责页面路由、状态编排、本地化与 Tauri 命令调用。Treemap 布局算法不放进 React 组件；领域风险判断也不在组件事件处理器中复制。

## 3. 运行时分层

```text
React views
  ↓ typed query / command
desktop application service
  ↓ domain request
scan / ownership / rules / snapshots / cleanup domains
  ↓ narrow port
Windows and SQLite adapters
  ↓
NTFS/exFAT, Win32, local SQLite
```

读取路径与写入路径分开：

- 读取模型：扫描或快照产生不可变结果，UI 可以筛选、布局和比较；
- 决策模型：归属证据与规则生成带解释的建议；
- 预演模型：用户选择进入 Cleanup Basket，重新计算风险、冲突和预计空间；
- 执行模型：M3 已引入受限回收站端口，只接受已确认且带 revision/identity/DELETE-handle 校验的计划，
  不接受任意路径或任意命令；只有 M4C 才能增加结构化官方卸载/缓存端口。

## 4. 扫描数据流（M1 当前实现）

1. 用户从 Rust 返回的本地固定盘/可移动盘目录中选择卷，或使用 Windows 原生目录选择器选择目录。卷 ID 在启动前重新查询并验证；前端不能提交任意目录路径。
2. 应用服务创建 `ScanRequest::safe_default` 和 `CancellationToken`；M1 只公开 `ReparsePolicy::RecordOnly`。
3. `ScanEngine` 使用显式 `ScanLimits` 限制 worker、目录工作队列、结果队列、事件队列和单个目录块；慢消费者通过背压限制内存，而不是无界积累。
4. `WindowsReadOnlyScanSource` 只读取根、目录项和元数据。协调器按稳定顺序发出 `Progress`、`Node`、`Issue` 和唯一的 `Terminal`，工作线程不调用 UI。
5. 聚合阶段自底向上生成目录统计。逻辑大小按可见路径计数；实际占用按 `FileIdentity { volume_serial, file_index }` 去重硬链接，任一唯一文件占用未知时目录实际占用保持未知。
6. Tauri 应用服务把节点按最多 256 项、问题按最多 64 项批量发送，并使用 512 KiB 估算 JSON 上限与 50 ms 延迟门限；终态前先冲刷待发送批次。
7. 内存任务注册表保存最后序号和终态，供取消/状态命令恢复。引擎终态同时报告队列高水位和仍在退出的 source worker；事件缺失不会被伪装成完整扫描。

扫描任务的明确约束：

- Junction、符号链接及其他重解析点默认记录但不跟随；
- 遇到拒绝访问、文件消失或扫描期间变化时记录 `ScanIssue`；
- 不依赖总文件数来计算伪精确百分比；未知总量时显示已观察数量；
- 根、子目录与中间路径在进入枚举前复核范围、对象类型/身份与重解析边界；M1 拒绝 UNC/映射网络根；
- 活动目录枚举句柄暂不共享删除权限，并在读取批次前后复查最终路径；共享冲突产生扫描问题，句柄释放后限制解除。见 [范围修复记录](./M4B_SCAN_SCOPE_REMEDIATION.md)；
- 取消是协作式的，每个有界工作单元和背压等待之间检查令牌；单个无法立即中断的系统调用可能继续退出，此时 `cleanupPending` 阻止启动下一次扫描并要求重启应用；
- 真实 Win32 适配器与 M0 合成模式并存，合成模式继续作为确定性、无副作用的测试面。

## 5. 前后端通信

M1 扫描边界使用以下已实现的窄命令集合：

- `list_scan_roots`：列出当前可扫描的本地卷及能力；
- `pick_and_start_scan`：由 Rust 打开原生目录选择器并启动用户所选目录；
- `start_volume_scan`：接受不透明卷 ID，重新查询并验证本地卷后启动；
- `cancel_scan`：按 `attemptId + taskId` 幂等请求取消，并可返回已保存终态；
- `get_scan_status`：按 `attemptId` 查询活动状态、最后序号、终态和 `cleanupPending`。

事件通道为 `slothspace://scan-event`。版本 1 envelope 包含 `protocolVersion`、`attemptId`、`taskId`、严格递增的 `sequence` 和判别联合 `event`。前端在调用开始命令前先创建 attempt，并只接受同 attempt、同 task、连续序号的数据；旧任务、重复/迟到终态被忽略，序号缺口或结构不一致则 fail closed。事件监听建立失败时不允许开始真实扫描；任务绑定后每秒查询一次状态，以恢复未送达终态而不是覆盖连续事件流。

IPC DTO 与内部模型分离。`u64` 字节数、计数、节点 ID 和时间戳使用经规范校验的十进制字符串，避免 JavaScript `Number` 精度丢失；前端运行时校验精确键集合、枚举、关联和序号。路径在 Rust 内仍是 `PathBuf`/`OsString`，JSON 只传展示文本；无效 UTF-16 code unit 显式写成 `\u{XXXX}` 并设置 escaped 标志，展示文本不得反向用于文件操作。

前端增量节点存放在规范化 `Map` 中，通过 revision 触发更新，不在每个批次复制全量对象。M2 保留该 Map 作为事实源，并只在成功或 partial 的连续终态通过唯一根、父类型、重复 ID 与父链循环校验后构造一次完整层级；扫描中的目录层级绝不被伪造。枚举阶段可显示最多 512 个已接受文件/链接的平面“发现预览”，同时明确提示未展示数量与“不代表完整空间分布”；终态完整层级会替换预览。预览与 Treemap 聚合都不是扫描事实节点，更不是未来操作目标。

前端不能获得以下通用接口：

- `read_file(path)` 或 `delete(path)`；
- 任意注册表键读取；
- 任意进程启动；
- 拼接 Shell 命令；
- 隐式提权。

## 6. SQLite 持久化

SQLite 只保存本地设置、扫描元数据、紧凑快照、聚合、归属结果和脱敏操作日志。数据库默认位于应用本地数据目录，不写入用户所扫描的卷。

设计规则：

- 每次快照保存使用单事务；中断不留下“完成”状态的半快照；
- 开启外键；使用 WAL 前先验证安装版与便携版的备份/恢复语义；
- 所有 schema 变更是只增不改的编号迁移；
- 启动时拒绝打开比程序更新的 schema，不尝试猜测降级；
- 快照节点批量插入，不逐节点提交；
- 路径与用户可见名称只保存在本机，不进入遥测；
- 清理历史需要明确保留策略，删除历史不能影响真实文件。

M3 使用 Windows 内置 SQLite 运行库建立首个编号迁移，只保存操作的 opaque plan/item ID、状态、结果码和
复扫聚合；它不持久化可执行路径、文件名或内容。草案与后续 M5 扩展约束见 [DATA_MODEL.md](./DATA_MODEL.md)。

## 7. 可视化数据流

```text
snapshot/scan nodes
  → compact hierarchy + aggregates
  → filter projection (type / age / app)
  → small-node aggregation
  → stable treemap layout in worker
  → visible-node culling
  → Canvas/WebGL renderer
  → hit-test selection → details query
```

原始文件节点不直接成为 React DOM。React 管理页面状态、无障碍替代视图和详情，渲染器管理像素。布局在 Web Worker 中运行，并以可转移的紧凑数组返回。大规模状态优先聚合不可见小节点；搜索结果和选中节点即使很小也可被提升显示。

稳定布局使用持久节点 ID 和父子关系作为锚点。比较两个快照时，旧几何是新布局的初始参考：相同节点尽量保持邻域与相对位置，新增/删除节点在所属父区域内进入/退出。不能用每次随机重排制造虚假的空间运动。

性能降级按可见节点数、布局耗时和帧时间触发，而不是猜测硬件：关闭阴影/复杂标签、减少插值节点、缩短或取消过渡。`prefers-reduced-motion` 下取消面积形变动画，但保留最终状态与非颜色变化提示。

## 8. 破坏性操作边界

破坏性操作是一个独立状态机，不是 UI 按钮直接调用 Windows API：

```text
candidate
  → classify + ownership evidence
  → Cleanup Basket
  → server-side preview
  → explicit confirmation
  → revalidate path/identity/protection
  → ordered operation adapter
  → per-item result log
  → rescan affected roots
```

核心不变量：

1. M0 没有 executor，无法执行真实操作。
2. 普通移除只允许进入 Windows 回收站；不定义永久删除操作。
3. 已安装应用只能生成 `OfficialUninstall` 计划，不能用目录删除替代。
4. 卸载命令拆成受信 executable 与 argument vector，禁止经 Shell 拼接。
5. 用户数据需要独立确认，不能附带在卸载或缓存清理中。
6. Space Guard 是集中 deny 层；UI 隐藏按钮不是安全控制。
7. 系统/共享目录、低置信度自动建议、重叠目标和路径歧义在预演中被阻止。
8. 执行前必须重新解析最终对象身份，防止符号链接替换和 TOCTOU。
9. 一个项目失败时记录真实部分结果；卸载失败后不得继续删除目录。
10. 完成或部分完成后重新扫描受影响目录，再报告实际变化。

M3 执行端口已放在 `cleanup-engine` 的应用服务边界之外，由 `windows-integration` 实现最小 Recycle Bin
适配器。端口按操作类型拆分，不提供“执行任意字符串”方法；M4A 没有增加执行端口，M4C 的卸载/缓存
适配器尚未注册。

## 9. Windows API 适配层

Windows 适配器负责把操作系统细节转换为普通 DTO：

- 卷和文件身份、分配大小、重解析 tag；
- HKLM/HKCU 与 32/64 位卸载信息；
- App Paths、开始菜单快捷方式、运行进程路径、签名；
- M3 的 `IFileOperation`/Shell 回收站语义；
- M4 的可信官方卸载调用。

适配器不计算归属置信度，也不决定一个路径是否应清理。注册表读取不得散落在应用服务或 ownership 代码中。平台错误保留 Win32 code 供本地诊断，并映射成稳定的领域错误类型。

初版默认以普通用户运行。需要管理员权限的项目在预演中明确标注；应用不在启动时主动提权，也不把 UAC 失败解释为清理成功。

## 10. 错误处理

错误按作用域分层：

- `ScanIssue`：单路径非致命问题，继续其他目录；
- task error：任务无法继续，例如根目录不可用；
- validation error：请求、规则或计划不满足不变量；
- adapter error：Win32、SQLite、IPC 等实现失败；
- operation result：每个清理项的成功、跳过、取消、部分完成、失败及原因。

用户消息给出发生了什么、影响范围和可采取的下一步，不暴露敏感路径内容以外的文件数据。内部日志保留错误类别、平台 code、任务 ID 和经过策略处理的路径；不记录文件内容、命令中的潜在密钥或完整环境。

禁止以 `anyhow` 字符串跨越公共 crate/IPC 边界。应用最外层可以附加诊断上下文，但领域接口使用可枚举的结构化类型。

## 11. 取消与生命周期

每个 M1 扫描由应用服务注册 `attemptId`、任务 ID、取消令牌、最后序号和可恢复终态。窗口关闭/销毁或用户取消时发出取消请求；已有活动任务或上一任务仍有 worker 退出时，新任务被拒绝。当前实现没有“替代扫描”或暂停语义。

工作线程不得持有 UI 引用。事件接收端关闭被视为取消信号之一。数据库事务在取消时回滚；已经完成的真实文件操作不能伪装回滚，必须逐项记录后停止调度新项目。

暂停比取消复杂，M1 可先实现取消；若实现暂停，必须定义资源占用上限，不能无限保留打开的目录 handle。

## 12. 线程模型

当前与后续模型：

- Tauri 主线程：窗口和轻量命令分发；
- Tauri async runtime：命令编排；真实扫描通过 `spawn_blocking` 离开命令线程；
- `scan-core` 受控 worker：目录枚举/元数据、结果协调和有界事件背压；
- Web Worker：M2 的纯 Treemap 布局、全范围本地搜索索引与结果上限；每个请求带 request ID、revision 或 cache key，主线程只接受尚未 supersede 的结果；
- UI 线程：React 状态和 Canvas/WebGL 提交。

扫描并发不是“线程越多越快”。默认并发应小且可配置，在 HDD、SSD、网络/不可用卷上测量后确定；同一目录的结果排序不能依赖线程完成顺序。事件批量发送并设置有界队列，消费端变慢时产生背压，而不是无上限积累节点。

## 13. 性能与容量原则

- 先测量首次可见结果、总耗时、峰值内存、队列深度和 UI 帧时间，再声明性能；
- 节点数据采用紧凑、可分批的表示，避免每个小文件产生多个长字符串副本；
- 路径可通过父 ID 与名称重建展示，但操作前仍使用经过验证的原始身份；
- SQLite 使用 prepared statement 与批事务，索引服务于实际查询；
- Treemap 只布局/渲染当前语义层级和小节点聚合，所有原始成员仍通过辅助列表可达；
- 搜索索引与主扫描解耦，并以 revision 丢弃过时 Worker 结果；
- 100、1 万、10 万、100 万合成层级用于容量测试，不等于真实扫描性能承诺。

性能预算和基准方案见 [TEST_STRATEGY.md](./TEST_STRATEGY.md)。

## 14. 架构决策记录

### ADR-001：单桌面应用而非服务

接受。产品不需要账户或远程协作；单进程产品面更小、隐私边界更清楚。后台常驻扫描不属于默认行为。

### ADR-002：领域 crate 不依赖 Win32

接受。平台 DTO 在适配层转换，便于纯测试和安全审查；这不是跨平台承诺。

### ADR-003：Canvas/WebGL 与 React 分工

接受。大量矩形不进入 DOM；React 保留控制、详情和无障碍替代界面。

### ADR-004：SQLite 保存紧凑快照

接受。MVP 保存所有目录、阈值以上文件和聚合，不承诺保存每个小文件。

### ADR-005：无通用破坏性接口

接受。操作按回收站、缓存和官方卸载分型；所有路径在执行前重新验证。M0 完全没有执行器。

### ADR-006：M3 机制验收与 M6 发布支持矩阵分离

接受（2026-07-19，经项目维护者明确授权）。M3 必须在真实 Windows 11 夹具上证明 CleanupPlan、
身份复核、Space Guard、仅回收站调用、逐项日志、局部复扫和取消的机制；它不将未取得的替代回收站
设置、Windows 10、第二个 Windows 11 构建及原生辅助技术矩阵伪称为已覆盖。

这些环境条件被登记为 M6 Release Candidate 的硬性发布门槛：Windows 10 与两个不同 Windows 11
构建上的 NTFS/exFAT；回收站禁用、配额与过大目标；原生 125%/150%/200% DPI、Windows High Contrast、
读屏器叙述和长 Unicode 路径抽屉。任一项未记录为通过，v0.1.0 RC 不得通过。M4/M5 不得依赖这些
未验证平台行为，也不得在 README、截图、基准或 Release Notes 中作支持性承诺。

### ADR-007：M4 应用身份、证据、协议与只读边界

状态：**Accepted（2026-08-01）**。见 [ADR-007](./adr/007-m4-application-ownership.md)。它冻结应用主体与安装
实例、离散 evidence、Windows catalog seam、独立 `AppMapDtoV1`、有界内存和 M4B `InformOnly` 的分离；M4A
冻结 DTO 不变，M4B 不能转换到 Cleanup Basket。

ADR-008 留给尚未开始的 M4C-CP0，届时才冻结 trusted authority、提权和 MSIX point-of-no-return 的执行
contract。ADR-007 的接受只关闭 WP0，不授权 Windows adapter、M4C executor 或任何写能力。

### ADR-009：本地安全 MCP Server（只读查询与 Draft-only 协作边界）

状态：**Accepted（2026-12-28）**。见 [ADR-009](./adr/009-local-safe-mcp-server.md)。通过抽取纯只读
`crates/scan-index` 并提供独立无 GUI、零写依赖的本地 `stdio` 二进制 `slothspace-mcp`，向用户显式授权的
外部本地 Agent 提供有界只读空间分析与 Phase 2 本地 Draft Inbox（Draft-only）建议投递；严禁任何删除、
回收站、卸载、Shell 执行或自动确认工具，所有预演与人工确认仍留在桌面端 `cleanup-engine`。

## 15. M0–M4A 证据边界

M0 可以证明模块依赖、领域模型、合成数据可视化、纯规则和安全测试；M1/M2 的关闭证据分别以
[M1_REPORT.md](./M1_REPORT.md) 与 [M2_REPORT.md](./M2_REPORT.md) 为准。M3 能证明 CleanupPlan、窄 IPC、
SQLite 操作日志、NTFS 临时夹具回收站、确认后替换/占用 fail-closed，以及原生成功、取消和复扫 UX；它不能
证明替代回收站策略或完整原生辅助技术矩阵。隔离 exFAT 回收站和真实 ACL 拒绝访问现已有 marker-guarded
平台记录。M3 的关闭结论以 [M3_REPORT.md](./M3_REPORT.md)、[M3_SAFETY_AUDIT.md](./M3_SAFETY_AUDIT.md)
和 [M3_DESIGN_QA.md](./M3_DESIGN_QA.md) 为准；ADR-006 将未覆盖环境列为 M6 RC 阻塞项。

M4A 当前能证明真实完成态扫描到 pnpm/Cargo/Unknown 解释、脱敏 Summary/Details IPC、任务隔离和原生
App Map 的只读链路；截图保存在 `output/storage-explanation-native-qa/20260729/`，协议与规则证据见
[EXPERIMENTAL_SEMANTIC_IPC_V1.md](./EXPERIMENTAL_SEMANTIC_IPC_V1.md) 和
[SEMANTIC_VALIDATION.md](./SEMANTIC_VALIDATION.md)。它不能证明真实用户价值、Windows 应用归属、注册表/
签名证据或官方卸载。后者属于 M4B/M4C；快照恢复和安装/便携发布仍分别属于 M5/M6。
