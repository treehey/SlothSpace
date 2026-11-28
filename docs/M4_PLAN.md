# SlothSpace M4 实施与验收计划

> 计划基线：`ae974400daed64627f612caab752c1e238206e35`（`feat: close M4A storage explanation slice`）
>
> 基线核验日期：2026-08-01
>
> 本文记录 2026-08-01 冻结的范围、架构决策与阶段门槛。当前进度、待决事项和证据入口见
> [M4B 交付看板](./M4B_STATUS.md)。

## 1. 目的、权限和权威来源

本文把 M4 收敛为可实施、可逐项验收的三个连续阶段：

- **M4A：工作流 Storage Explanation**——已由 checkpoint `ae97440` 关闭技术切片，不重新实现；
- **M4B：Windows 应用归属**——下一实施阶段，只读地建立 Windows 应用目录、内容归属和统一 App Map；
- **M4C：官方卸载与内容处理边界**——仅在 M4B 验收和独立安全冻结后实施，所有写操作继续服从 M3；
- 只有 M4A、M4B、M4C 全部通过，才可以关闭 M4；只有完整 M4 关闭，才可以规划或实施 M5。

本计划服从 [CONTRIBUTING.md](../CONTRIBUTING.md)、[PRODUCT.md](./PRODUCT.md)、[SAFETY.md](./SAFETY.md)、[ARCHITECTURE.md](./ARCHITECTURE.md)、[DATA_MODEL.md](./DATA_MODEL.md)、[DESIGN.md](./DESIGN.md)、[TEST_STRATEGY.md](./TEST_STRATEGY.md)、[MILESTONES.md](./MILESTONES.md) 和 [GOAL_PLAN.md](./GOAL_PLAN.md)。发生冲突时，产品边界与安全不变量优先；实现现状只能作为证据，不能自行改变产品范围。

### 1.1 基线事实

规划开始时已确认：

| 检查             | 结果                                                                     |
| ---------------- | ------------------------------------------------------------------------ |
| checkpoint 存在  | `git cat-file -t ae974400daed64627f612caab752c1e238206e35` 返回 `commit` |
| 当前 HEAD        | 与 checkpoint 完全相同                                                   |
| 起始工作区       | `git status --short` 无输出                                              |
| 后续提交差异     | 无；规划没有基于未说明的前进 HEAD                                        |
| M4B/M4C 产品实现 | 未开始；现有 Windows catalog/command 文件只是 M0 接口占位，不是交付      |

计划所引用的现有模块均在该 checkpoint 中存在。本文中尚不存在的文件、类型、命令和 feature 都用“**计划新增**”标记；维护者已接受的 `AppMapDtoV1` 与 `experimental-windows-app-ownership` 是冻结契约，其余计划名称由 WP0 记录到 ADR-007 后成为实现契约。

### 1.2 已审查材料和代码

本计划不只依据 M4A 报告。审查范围包括：

- 上述权威文档，以及 [M3_PLAN.md](./M3_PLAN.md)、[M3_REPORT.md](./M3_REPORT.md)、[M3_SAFETY_AUDIT.md](./M3_SAFETY_AUDIT.md)、[M4A_REPORT.md](./M4A_REPORT.md)、[SEMANTIC_VALIDATION.md](./SEMANTIC_VALIDATION.md)、[EXPERIMENTAL_SEMANTIC_IPC_V1.md](./EXPERIMENTAL_SEMANTIC_IPC_V1.md)；
- [ARCHITECTURE.md](./ARCHITECTURE.md) 中 ADR-001 至 ADR-006；仓库当前没有独立 ADR 目录；
- `crates/ownership-engine` 的旧评分模型、M4A 语义主体、证据、Collector、规则和 fixture；
- `crates/windows-integration` 的 filesystem、Recycle Bin、SQLite 适配器，以及 `catalog.rs`、`command.rs` 占位接口；
- `crates/scan-core` 的只读扫描端口、进度、取消和终态；
- `crates/cleanup-engine` 的 Cleanup Basket、不可变计划、保护策略和私有 `ValidatedRecycleOperation`；
- `crates/rule-engine` 的既有 cleanup rule 领域和 `rules/` 中 TOML/Schema 校验链；
- `crates/semantic-validation` 的真实受控扫描和质量报告；
- Tauri `ScanRegistry`、`semantic_sidecar`、`semantic_dto`、Storage Explanation Summary/Details、cleanup service、SQLite migration chain、Cargo features 和 command 注册；
- React 的 Storage Explanation client、runtime validation、App Map、Workspace 和现有组件测试；
- `fixtures/ipc/semantic/v1/` frozen golden、M4A QA 证据和测试。

## 2. 决策记录

这些 M4 实施决策已经维护者接受，不留给实现者临时选择。若实现发现 Windows API 或仓库约束与决策直接冲突，必须停止对应工作包，由维护者修改本文或新增 ADR 后继续。

| ID     | 决策                                                                                                                                      | 理由                                                                                      | 放弃的替代方案与风险                                                    |
| ------ | ----------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------- | ----------------------------------------------------------------------- |
| M4-D01 | 复用 M4A 的 `Subject` + 非独占 `SemanticAssignment` 骨架；应用技术和安装范围放在应用元数据中，不为 Win32/MSIX/portable 各造一种通用主体图 | 保留多主体、shared、conflict、Unknown，并避免应用等同目录                                 | 单 `application: string` 会压平工作流和共享关系；通用知识图谱会扩大范围 |
| M4-D02 | 分离 `ApplicationSubjectId` 与 `ApplicationInstallationId`                                                                                | 应用产品身份可跨部分升级稳定，安装实例必须保留 HKLM/HKCU、注册表视图、版本和来源          | 用 display name 或路径作 ID 会碰撞；把所有实例强合并会丢 provenance     |
| M4-D03 | 使用离散证据强度和离散结论状态，不向用户或规则暴露百分比分数                                                                              | 当前 M4A 已有 `Strong/Moderate/Weak/Conflicting/Insufficient/...`，可解释且不会制造伪精确 | 旧 `OwnershipEvidence.score` 的 0–100 模型无法校准，M4B 不得使用        |
| M4-D04 | `windows-integration` 提供一个深的应用 catalog seam，内部组合多个 Windows adapter；原始观察进入纯 `ownership-engine` 融合                 | Windows API locality 高，测试可替换，领域层不依赖 Win32/Tauri                             | 上层逐个调用注册表/COM/API 会泄漏平台细节并扩大接口                     |
| M4-D05 | M4B 建立独立 `AppMapDtoV1` 协议；M4A `semantic/v1` 保持冻结，不扩成 V2                                                                    | 应用 catalog 有独立代际、来源状态和生命周期；保持 M4A evidence 可审计                     | 修改 frozen V1 会破坏 M4A golden；把内部模型直接序列化会锁死实现        |
| M4-D06 | M4B catalog 和归属只驻留于有界内存，不写入现有 SQLite migration chain                                                                     | M4B 是可重建观察，M5 才拥有快照持久化                                                     | 提前写入 M5 数据库会制造迁移和隐私范围                                  |
| M4-D07 | WinGet 是可缺失增强源，不是 catalog 单点依赖；只接受受版本/schema 校验的 JSON                                                             | 官方 `winget export` 有 JSON schema，但匹配仍依赖 ARP 元数据和本地源                      | 解析本地化表格脆弱；强依赖 WinGet 会排除没有 App Installer 的用户       |
| M4-D08 | MSIX/current-user package catalog 是首轮 M4B 必做；跨用户枚举不做                                                                         | 所有 Windows 用户都可能使用 packaged app；当前用户查询无需跨用户管理员权限                | 延后会使 App Map 系统性漏掉 Store 应用；跨用户查询扩大权限与隐私        |
| M4-D09 | 数字签名是必备适配能力，但只按需、限流用于冲突/portable 佐证；默认不全盘哈希                                                              | 签名验证有显著 I/O/信任链成本，且同一发布者不等于同一产品                                 | 将签名当唯一身份会产生 publisher collision；全量查询拖慢首次结果        |
| M4-D10 | M4B 的所有 assessment 均为 `InformOnly`，不存在到 `CleanupCandidate` 的转换类型或 IPC                                                     | 读写隔离是进入 M4C 前的硬门槛                                                             | 隐藏按钮不足以证明安全；共享类型会形成未来绕过                          |
| M4-D11 | M4C 优先使用结构化系统 API（MSI product code、MSIX package identity）；registry/WinGet 执行元数据必须通过独立 trusted-source policy       | 把身份和执行 authority 分开，最小化命令注入                                               | 直接运行 `UninstallString` 或把路径当权威会执行被污染元数据             |
| M4-D12 | M4C 首版不引入 SlothSpace 自有高权限 helper                                                                                               | 不扩大攻击面和打包范围；允许经审核的官方卸载器自行显示可见 UAC                            | 静默 helper 难审计；完全禁止 UAC 会使正常系统卸载不可用                 |
| M4-D13 | MSIX 卸载设置明确 point-of-no-return：派发前阻止 running package 并单独确认；派发后等待系统终态，只停止后续依赖，不宣称已取消             | Windows `RemovePackageAsync` 本身不可取消，并可能关闭包内应用                             | 把通用 cancel token 映射成“已取消”会欺骗用户；直接派发会自动关闭应用    |

### 2.1 Windows 官方接口依据

实现前 WP0 必须把下列官方行为写入 adapter contract 和测试：

- Windows Installer 的 uninstall key 使用 product code 子键并映射标准 ARP 属性；非 MSI 记录不能因此被当作 MSI。参见 [Windows Installer Properties for the Uninstall Registry Key](https://learn.microsoft.com/en-us/windows/win32/msi/uninstall-registry-key)。
- WOW64 对部分注册表路径提供不同逻辑视图；代码必须通过 alternate-view flag 分别读取，不直接拼 `Wow6432Node`。参见 [Registry Redirector](https://learn.microsoft.com/en-us/windows/win32/winprog64/registry-redirector) 和 [Accessing an Alternate Registry View](https://learn.microsoft.com/en-us/windows/win32/winprog64/accessing-an-alternate-registry-view)。
- App Paths 的 HKLM/HKCU 记录把 executable name 映射到完整路径，`Path` 是进程搜索路径增强，不是应用安装根。参见 [Application Registration](https://learn.microsoft.com/en-us/windows/win32/shell/app-registration)。
- 当前用户 MSIX 枚举使用 `PackageManager.FindPackagesForUser("")`；跨其他用户可能要求管理员权限。参见 [PackageManager.FindPackagesForUser](https://learn.microsoft.com/en-us/uwp/api/windows.management.deployment.packagemanager.findpackagesforuser)。
- `.lnk` 解析必须使用无 UI、无搜索、无更新语义；不能弹对话框或让 QA 修改 shortcut。参见 [IShellLinkW::Resolve](https://learn.microsoft.com/en-us/windows/win32/api/shobjidl_core/nf-shobjidl_core-ishelllinkw-resolve)。
- 进程路径只用 `PROCESS_QUERY_LIMITED_INFORMATION` + `QueryFullProcessImageNameW`；AccessDenied 与进程退出必须是结构化 source issue。参见 [QueryFullProcessImageNameW](https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-queryfullprocessimagenamew)。
- `WinVerifyTrust` 只有返回值恰好为零才代表验证成功；签名发布者只是证据。参见 [WinVerifyTrust](https://learn.microsoft.com/en-us/windows/win32/api/wintrust/nf-wintrust-winverifytrust)。
- `winget export` 的 JSON 只作本地增强；无法匹配源 manifest 的应用必须保留 ARP 主记录。参见 [WinGet export](https://learn.microsoft.com/en-us/windows/package-manager/winget/export)。
- M4C 若使用 `CreateProcessW`，必须显式传入 `lpApplicationName`，避免空格路径导致错误 executable；不得借助 shell。参见 [CreateProcessW](https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-createprocessw)。
- MSI 卸载候选使用 product code 调用 Windows Installer API，MSIX 使用 package full name 调用 current-user `RemovePackageAsync`；两者仍需 M4C 安全评审。参见 [MsiConfigureProduct](https://learn.microsoft.com/en-us/windows/win32/api/msi/nf-msi-msiconfigureproductw) 和 [PackageManager.RemovePackageAsync](https://learn.microsoft.com/en-us/uwp/api/windows.management.deployment.packagemanager.removepackageasync)。
- `RemovePackageAsync` 派发后不能取消，且 Windows 可能自动关闭包内应用；M4C 必须在派发前阻止 running package、显示不可逆分界并单独确认，派发后仅停止依赖操作并等待真实结果。该 API 还可能移除已无其他包依赖的 dependency package，因此预演必须明确系统管理的依赖影响，不能声称精确文件清单。
- MSIX install root 使用 `Package.InstalledLocation`；mutable package 位置只在 `Package.MutableLocation` 实际可用时采集。`ApplicationData.Current` 只代表 SlothSpace 自身，不能用来读取其他应用的数据。参见 [Package identity overview](https://learn.microsoft.com/en-us/windows/apps/desktop/modernize/package-identity-overview)、[Package.MutableLocation](https://learn.microsoft.com/en-us/uwp/api/windows.applicationmodel.package.mutablelocation) 和 [ApplicationData](https://learn.microsoft.com/en-us/uwp/api/windows.storage.applicationdata)。

### 2.2 ADR-007 强制交付边界

ADR-007 是 WP0 的强制首要交付，路径固定为 `docs/adr/007-m4-application-ownership.md`。它已在 WP0 中创建并接受；[ARCHITECTURE.md](./ARCHITECTURE.md) 登记其 Accepted 状态、M4B seam 和仍然有效的 M4C 边界。

ADR-007 至少记录：

- M4-D01 的主体、非独占 assignment、runtime/shared component 最小关系模型；
- M4-D02 的 application subject 与 installation instance 分离；
- M4-D03 的离散 evidence/confidence 和旧 numeric score 退役边界；
- M4-D04 的 deep Windows catalog seam、adapter locality 和依赖方向；
- M4-D05 的独立 `AppMapDtoV1`、M4A V1 frozen 和 DTO/domain 分离；
- M4-D06 的 M4B 有界内存 catalog、无 SQLite 持久化；
- M4-D07 至 M4-D09 的 WinGet/MSIX/signature source 定位；
- M4-D10 的 M4B `InformOnly`、无 semantic→Cleanup Basket 转换边界。

M4-D11 至 M4-D13 的 trusted authority、无 elevated helper 和 MSIX point-of-no-return 可以在 ADR-007 中登记边界，但具体执行 contract 必须由 M4C-CP0 的 ADR-008 再冻结。ADR-007 必须使用相对链接 `../M4_PLAN.md` 指回本文，并保持为长期架构决策摘要；不得复制工作包、benchmark、测试矩阵或整份实施计划。

ADR-007 已通过相对链接/一致性审查并在 ARCHITECTURE 登记。WP0 关闭后，WP1 仍只能在维护者审查本地 checkpoint 后，以新的独立实施轮次和提交开始。

## 3. M4A 已关闭基础

M4A 不进入工作包。以下实现是 M4B/M4C 的输入，不得重写：

- pnpm/Cargo workflow、project、toolchain 主体和非独占 assignment；
- relation、data type、consequence、evidence、shared、user data、conflict 和 Unknown；
- 从真实完成态扫描树运行的纯 Collector/规则；
- 仅 `Completed` 创建结果的语义 sidecar；Cancelled、Partial、Failed 不产生可消费 assignment；
- 独立、版本化、默认脱敏、只读、`experimental / inform_only / redacted` 的 semantic V1 DTO；
- task/subject 隔离的 Summary/Details 查询；
- 真实但实验性的 Storage Explanation/App Map UI；
- 与 Cleanup Basket、SQLite 写、回收站和 `cleanup-engine` 的零转换边界；
- frozen `fixtures/ipc/semantic/v1/` 和 [M4A_REPORT.md](./M4A_REPORT.md) 中的自动化、截图、性能与环境证据。

M4A 尚未证明 Windows 应用身份、官方卸载、所有开发生态或真实用户价值。性能记录只覆盖报告中的主机、数据和查询；没有测量的吞吐、内存或帧率不得沿用为 M4B 结论。M4B 必须保持 M4A 结果可见，不能用应用安装目录覆盖它。

## 4. M4B 正式范围

M4B 的目标是：

> 构建来源可追踪、冲突可表达、失败时保守降级的 Windows 应用目录与归属系统，将真实扫描路径与已安装应用、便携应用、共享组件及未知内容建立可解释关系。

M4B 交付 Windows catalog、纯证据融合、内容分类、只读 IPC 和统一 App Map。它不执行卸载，不清缓存，不删除或移动文件，不改注册表，不关闭进程，不请求提权，不把任何语义结果加入 Cleanup Basket。

### 4.1 领域模型

#### 主体和安装实例

计划在 `ownership-engine` 中扩展现有模型，而不是建立知识图谱：

```text
Subject
├─ id: SubjectId
├─ kind: Application | Workflow | Toolchain | RuntimeComponent |
│        SharedComponent | System | User | Unknown
└─ display_name

ApplicationSubject
├─ subject_id
├─ application_id: ApplicationSubjectId
├─ kind: Installed | Packaged | Portable
├─ technologies: Win32 | Msi | Msix | Portable | Unknown[]
├─ publisher?
├─ product_name
└─ identity_stability: StableAcrossUpgrade | InstallationBound | LocationBound

ApplicationInstallation
├─ id: ApplicationInstallationId
├─ application_id
├─ scope: CurrentUser | AllUsers | Unknown
├─ architecture/view?
├─ version?
├─ install_locations[]
├─ observed_state: Installed | MissingLocation | Stale | Incomplete
└─ provenance[]
```

`Application` 继续表示产品主体；Win32/MSIX/portable 是应用元数据，不扩散成互斥主体种类。`RuntimeComponent` 与 `SharedComponent` 是最小必要扩展，用于表达多个应用/工作流共同使用的运行时和组件。父应用只允许受约束的 `ComponentOf` / `ProvidesRuntimeTo` 关系；不提供任意边或递归图查询。

一个 node/path 可以同时 assignment 给应用和工作流；一个 shared path 可以关联多个应用。每个 assignment 都保留自己的 relation、content class、consequence、evidence 和 confidence。应用身份永远不是目录；安装位置只是路径证据，插件、缓存、用户数据和共享运行时需要各自证据。

工作流主体和应用主体复用外层 `SubjectId` 类型与 DTO 表达，但使用不同命名空间：`workflow:*`、`application:*`、`component:*`。不得通过显示名跨命名空间合并。

#### 稳定 ID 优先级

| 优先级 | 来源                 | 产品 ID                                                    | 安装实例 ID                                                                 | 升级行为与限制                                                                                                |
| ------ | -------------------- | ---------------------------------------------------------- | --------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------- |
| 1      | MSIX                 | normalized package family name (PFN)                       | package full name + current-user scope                                      | PFN 通常跨版本稳定；full name 含版本/架构，是实例                                                             |
| 2      | MSI                  | UpgradeCode（可安全查询时）                                | ProductCode + install context                                               | UpgradeCode 表示产品线；ProductCode 在 major upgrade 可变化。只有 ProductCode 时不得声称跨 major upgrade 稳定 |
| 3      | reviewed manifest    | versioned manifest application ID                          | manifest ID + verified instance root                                        | 适合 reviewed portable/known app；规则变更保留 ruleset version                                                |
| 4      | WinGet               | package identifier，仅作独立匹配后的 subject correlation   | 不单独创建执行实例                                                          | catalog source 或 ARP 匹配可能变化；不能覆盖冲突的本地证据                                                    |
| 5      | registry             | 不作为跨升级产品 ID                                        | hive + registry view + canonical key identity                               | 稳定记录 ID，不保证产品稳定；保留 stale/duplicate                                                             |
| 6      | controlled composite | normalized publisher + product + verified install root     | 同 composite + source scope                                                 | 只得 Moderate/Weak；升级改路径会变化；同发布者不同产品不合并                                                  |
| 7      | portable fingerprint | reviewed manifest ID 优先，否则 location-bound fingerprint | volume/file identity + relative executable + PE metadata + signature status | 移动后可能变化并明确标 `LocationBound`；默认不做全文件 hash                                                   |

display name、文件夹名、图标、单个 executable、publisher 或下载目录都不能单独成为稳定 ID。HKLM/HKCU 记录必须保留各自安装实例；32/64 位记录只有在稳定产品 ID 与经验证位置一致，或确认是同一 canonical source record 时才聚合。聚合不删除来源记录，冲突字段也不“择一覆盖”。

无稳定 ID 时创建 installation-bound/Unknown 主体并显示限制，不猜测跨升级连续性。应用升级遗留路径只有在新旧实例、规则或多个独立证据可解释时标为 `SuspectedResidual`；否则保持 Unknown。

### 4.2 数据源与优先级

所有 source 返回 `SourceObservation[] + SourceIssue[] + SourceCompleteness`。权限不足、超时、取消、解析失败和部分读取不是空列表。首次可用 summary 不等待可选的签名/WinGet；高成本 source 发出结构化进度并支持取消。

| 数据源               | M4B                | 身份/用途                                                                                 | 权限与成本                                          | 取消、隐私、缓存                                                              | 失败降级与测试                                                               |
| -------------------- | ------------------ | ----------------------------------------------------------------------------------------- | --------------------------------------------------- | ----------------------------------------------------------------------------- | ---------------------------------------------------------------------------- |
| Uninstall registry   | 必做               | HKLM/HKCU、32/64 view；构成安装实例和路径/展示/未来执行候选                               | 当前用户只读；低至中成本                            | 每个 key 检查取消；原始值不进日志；每 catalog generation 读取一次             | view/hive 独立 issue；用临时测试 hive/抽象 reader fixture，不改真实 registry |
| App Paths            | 必做               | executable path 佐证；`Path` 只作关联 hint                                                | 当前用户只读；低成本                                | 按 key 取消；路径默认脱敏；generation cache                                   | stale/duplicate 为 Weak/issue；双 view fixture                               |
| Start Menu shortcuts | 必做               | current-user/public `.lnk`、target、AUMID、working dir、icon 作为佐证                     | 普通权限；中成本、COM                               | 有界枚举；无 UI/无 search/无 update；只缓存本代观察                           | broken/access denied 显式；process-owned `.lnk` fixture 和无 UI 测试         |
| Current processes    | 必做的可降级动态源 | running state + executable path，绝非 catalog 核心身份                                    | `PROCESS_QUERY_LIMITED_INFORMATION`；中成本且有竞态 | 每项取消；不记录参数/窗口文本；短生命周期 cache                               | AccessDenied/Exited 显式；mock PID/测试进程；不得关闭进程                    |
| Digital signature    | 必做适配、按需使用 | verified signer、trust status，仅用于冲突和 portable 佐证                                 | 普通权限；高 I/O/信任链成本                         | 有界 worker + LRU；key 为最终文件身份/size/mtime；不记录证书私人字段          | unsigned/invalid/offline 是结果；签名 fixture、replacement invalidation      |
| WinGet export        | 可选增强           | package ID/version/source 与已存在本地记录 correlation                                    | 无提升权限；外部进程和 source latency               | 固定 executable+args、版本/schema、timeout/cancel；临时 JSON 进程内读取后删除 | 缺失/策略禁用/非预期 schema 时 Unsupported；不解析本地化 table               |
| MSIX package catalog | 必做               | current-user PFN/full name、display、publisher、install location、dependency/system flags | current user；中成本；跨用户不做                    | API 枚举支持任务取消检查；路径脱敏；generation cache                          | AccessDenied/invalid package 显式；adapter fixture + 当前用户原生只读 QA     |
| Portable candidates  | 必做、保守         | reviewed manifest，或至少两个独立信号形成 location-bound identity                         | 仅扫描已选范围/明确 catalog roots，不额外全盘搜索   | 复用扫描 node；签名按需；不 hash 全盘                                         | 单 exe/名称/图标/Downloads 均保持 Unknown；大量 deceptive negatives          |

#### Registry 字段处理

| 字段                                          | 身份证据                                   | 展示           | 路径证据             | M4C 候选                                           | 信任说明                                                   |
| --------------------------------------------- | ------------------------------------------ | -------------- | -------------------- | -------------------------------------------------- | ---------------------------------------------------------- |
| key identity / WindowsInstaller               | 是，前者为实例；MSI ProductCode 格式需验证 | 否             | 否                   | MSI identity 候选                                  | key 可被污染，不能仅凭布尔值执行                           |
| DisplayName / DisplayVersion / Publisher      | 弱佐证                                     | 是             | 否                   | 否                                                 | 不作唯一 ID；字符串需边界和脱敏                            |
| InstallLocation                               | 佐证                                       | 可展示脱敏摘要 | 是                   | 否                                                 | 必须存在、canonicalize 并与扫描 node 关联；缺失不制造目录  |
| DisplayIcon                                   | 弱佐证                                     | icon 候选      | executable/file hint | 否                                                 | 解析 icon index；不当安装根或唯一证据                      |
| UninstallString / QuietUninstallString        | M4B 不参与归属                             | M4B 不显示原文 | 否                   | 仅保存 redacted metadata fingerprint 和 provenance | 原文不进前端；M4C 重新读取、解析、验证                     |
| SystemComponent / ReleaseType / ParentKeyName | 组件/更新关系 hint                         | 状态           | 否                   | 否                                                 | system/update 不等于普通可卸载 app；缺失不反推 false       |
| EstimatedSize                                 | 否                                         | “系统报告估算” | 否                   | 否                                                 | 不替代扫描 logical/allocated size，不参与 reclaimable size |

App Paths 的 `Path` 扩展不会被加入 SlothSpace 环境，也不递归扫描。Shortcut 参数、工作目录和 icon 只保留为受限 evidence；M4B DTO 不暴露完整参数。进程只影响 `running_state`，不能提高到 Strong 应用身份。MSIX install/mutable/user-data 必须分开建模：install/mutable 只用 package API 返回值；current-user package data root 只可由 Windows known folder + 已验证 PFN 关联到本次已扫描 node，并默认 `UserData/Unknown`，不得调用代表 SlothSpace 自身的 `ApplicationData.Current` 或把子目录猜成 cache。系统/framework/resource package 默认归 `System`/`SharedComponent`，不得伪装为普通可卸载应用。

Portable 首轮只有两条 Strong 路径：reviewed manifest + verified executable/location，或多个独立 Windows 证据（例如 shortcut + valid signature + PE product metadata）一致且没有注册安装实例。其余为 Moderate/Weak/Unknown；portable 绝不因“像应用”而产生操作能力。

### 4.3 Windows adapter 和依赖方向

计划新增一个真实外部 seam：

```text
apps/desktop (application service / task registry)
        │
        ├── windows-integration::application_catalog
        │     ├── registry_uninstall
        │     ├── app_paths
        │     ├── shortcuts
        │     ├── packages
        │     ├── processes
        │     ├── signatures
        │     └── winget (optional)
        │
        └── ownership-engine::application
              ├── identity
              ├── evidence_fusion
              ├── classification
              └── reviewed_rules (pure)
```

- `windows-integration` 输出原始、不可变、带 provenance 的 platform observation，不做“属于谁/能否删除”的领域决策。
- `InstalledAppCatalogSource`（计划新增）是 production Windows adapter 与 deterministic test adapter 共享的窄 interface；内部 adapter 可以是私有 implementation，不为每个注册表 key 暴露公共 trait。
- `ownership-engine` 只接收平台中立 observation，不依赖 Tauri、`windows-integration` 或 `cleanup-engine`。
- Tauri application service 编排 catalog generation 与 completed scan generation；`scan-core` 继续只负责文件系统扫描，不吸收应用 catalog。
- `rule-engine` 增加独立 `ApplicationOwnershipRule` 领域，不能复用 `CleanupRule` 的操作含义；规则解析/Schema 只有一个权威实现和 parity test。
- `cleanup-engine` 在 M4B 零修改。M4C 的新操作必须由独立安全工作包引入，且保持 validated operation 字段私有。
- 禁止 `ownership-engine → Tauri`、`ownership-engine → cleanup-engine`、`windows-integration → React`、React 直接调用 registry/process/shell。

预期文件见工作包。现在存在的 `crates/windows-integration/src/catalog.rs` 和 `command.rs` 只是占位；WP0 决定保留重构还是迁移，不能把占位当已完成 adapter。

### 4.4 Evidence 融合

计划扩展 M4A `SemanticEvidence`，而不是复活旧 numeric `OwnershipEvidence`：

```text
ApplicationEvidence
├─ id: EvidenceId
├─ kind: RegistryIdentity | InstallLocation | ExecutablePath | ShortcutTarget |
│        AppPath | DigitalSignature | PackageIdentity | RunningProcess |
│        ReviewedRule | WorkflowMarker | ParentChildPath | SharedComponent
├─ source_kind
├─ source_record_id
├─ catalog_generation
├─ observed_at
├─ subject_id
├─ node_id? / redacted_path_ref?
├─ strength: Strong | Moderate | Weak
├─ status: Supporting | Conflicting | Incomplete | Stale | Unsupported
├─ explanation_code + bounded_args
├─ provenance
├─ schema_version
└─ ruleset_version?
```

用户声明关联不在 M4B；否则必须同时设计编辑、撤销、审计和跨扫描稳定性，超出本阶段。

融合规则：

1. 先规范化 source record 和稳定身份，再匹配路径；同名不提前合并。
2. Strong 只来自可验证的结构化身份或 reviewed exact rule；单个名称、publisher、路径父子或进程最多 Weak/Moderate。
3. 多个 Strong 指向不同主体时结果为 `Conflicting`，不选分数最高者；UI 展示候选和来源。
4. 关键 source 不完整时，上限降为 `IncompleteScan`/`Insufficient`；权限不足不能表示“没有应用”。
5. 安装目录不存在或 registry record stale 时保留 catalog 记录和 issue，但不为不存在路径创建 assignment。
6. shared runtime 生成多个 `SharedBy` assignment；实际字节聚合一次，并标出多主体关系。
7. 同 publisher 不同产品保持独立；签名只能 corroborate executable，不能合并产品。
8. 升级遗留路径只有 exact reviewed rule 或新旧实例的多个独立证据才能标 `SuspectedResidual`；仍是 InformOnly。
9. Unknown 是正常、可统计、可解释的输出；提高 recall 不能以降低 Unknown 为单独优化目标。
10. M4B 不存在 `allows_automatic_suggestion`、reclaimable byte 或 cleanup permission。

### 4.5 内容分类

归属和内容类型是正交维度。计划使用：

| 类别                  | 最低证据                                               | M4B 后果说明                        | M4B 操作边界               |
| --------------------- | ------------------------------------------------------ | ----------------------------------- | -------------------------- |
| Program               | package/install/executable exact evidence              | 应用运行所需                        | InformOnly                 |
| Cache                 | reviewed narrow rule + application identity + excludes | 可能重建/重下载，仍可能影响离线使用 | InformOnly                 |
| Configuration         | reviewed path/manifest                                 | 重置偏好或配置                      | InformOnly；默认保留       |
| UserData              | explicit reviewed declaration/known API boundary       | 可能包含存档、账户内容、创作结果    | InformOnly；默认保留       |
| ProjectData           | project/workflow context                               | 用户创作或源码                      | InformOnly；默认保留       |
| Dependency            | workflow/package exact relation                        | 可能需要重新获取或破坏构建          | InformOnly                 |
| GeneratedOutput       | exact build context/rule                               | 可重建但成本未知                    | InformOnly                 |
| Temporary             | exact producer/rule + lifetime evidence                | 可能仍被使用                        | InformOnly                 |
| SharedComponent       | 多主体/系统 component evidence                         | 多应用可能依赖                      | InformOnly；无自动操作     |
| Runtime               | runtime/package evidence                               | 应用或工作流运行依赖                | InformOnly；无自动操作     |
| InstallerPackageCache | Windows/package exact source                           | 可能影响修复、升级、卸载            | InformOnly；不是普通 cache |
| SuspectedResidual     | stale instance + corroborating rule/evidence           | 可能是残留，也可能仍有用途          | InformOnly；低权限状态     |
| SystemComponent       | package/registry/system policy                         | Windows 或共享系统能力              | InformOnly；受保护         |
| OrdinaryFile          | 无应用语义、普通 scan node                             | 普通文件                            | M4B 不改变 M3 行为         |
| Unknown               | 缺失/冲突/不支持                                       | 无法可靠解释                        | InformOnly；不得视为垃圾   |

分类不得从“属于应用”推导“可以删除”；`Cache` 也不是安全删除许可。`InstallerPackageCache` 不与普通 cache 合并。user data、project data、shared、runtime、system 和 Unknown 都是 M4C 保护输入，不是候选生成器。

### 4.6 Reviewed TOML rules

复用 `rule-engine` 的验证思想和现有 TOML 工具链，但新增与 `CleanupRule` 分离的 `ApplicationOwnershipRule`：

```text
schema_version
rule_id                 # stable reverse-DNS-like ID
ruleset_version
application_ids[]       # stable IDs，不是 display name
supported_versions?
allowed_roots[]         # 变量白名单
include_scope           # Exact 单路径；Subtree 包含子路径，均须文件身份复核
include[] / exclude[]
evidence_kind + strength
content_class
relation
consequence_code
risk_level + rationale
contains_user_data
required_privilege
fixture_ids[]
review_metadata
```

变量首轮只允许明确的 Windows known-folder token、经 catalog 验证的 install root、package root、portable root 和已选 scan root；展开后必须仍位于声明边界。规则禁止匹配整个 AppData、整个用户目录、宽泛项目目录、任意正则捕获私人路径、路径逃逸、空 exclude、直接生成 `CleanupPlan` 或卸载命令。

首轮交付 **最多 8 条** reviewed、fixture-backed application ownership rules，不设置为了数量而必须达到的最低条数。类别选择应尽量覆盖 narrow cache、settings/user-data separation、shared runtime、installer/package cache、generated/project negative regression 和 suspected residual 等代表性边界，但 precision、隐私、路径边界和证据完整性优先于数量。

每条被选择的规则至少有 1 个 positive、deceptive negative、boundary 和 Unicode fixture；可合理构造时应保留多个 deceptive negative。涉及 user data、shared、system、installer cache 或 suspected residual 的规则必须经过额外安全审阅。任何无法满足 precision、隐私或边界要求的规则都推迟到后续 reviewed ruleset，不得通过降低 evidence strength、放宽 root/exclude 或删除负例进入首轮。具体应用名称在 WP6 依据可公开维护的 fixture 冻结，不能用开发机私人路径直接生成规则。

规则变更需要 schema、fixture、quality report、reviewer 和 changelog；规则不自动更新、不联网下载。M4 不建立插件市场或远程规则供应链。

### 4.7 AppMapDtoV1 与只读 IPC

M4A `fixtures/ipc/semantic/v1/` 永久保持 frozen。M4B 新协议已冻结为独立 `AppMapDtoV1`，计划目录为 `fixtures/ipc/app-map/v1/`；WP7 负责实现和冻结 golden，不得改用 semantic V2。

```text
get_application_catalog_status()                       # planned, read-only
start_application_catalog_refresh(request)             # planned, read-only collection
cancel_application_catalog_refresh(task_id)             # planned, cancels read task only
get_app_map_summary(scan_task_id, catalog_generation, page)
get_app_map_subject_details(scan_task_id, catalog_generation, subject_id, page)
```

命令名是计划契约，不表示当前已注册。feature 名已冻结为 `experimental-windows-app-ownership`（计划新增）；default Release 在 M4B checkpoint 仍可不注册实验协议，但必须有 feature build 和 native QA。任何 debug-only raw observation 命令都不得进入 default 或该 feature 的生产 handler。

DTO 必须包含：

- 固定 `schema_version: 1`、`experimental: true`、`informational_only: true`、`redacted: true`；
- catalog task state、generation、observed time、source-by-source Ready/Partial/Unavailable/Failed/Cancelled 和 bounded issue counts；
- scan task ID、scan terminal state、catalog generation 和 mapping generation；
- application/workflow/component/unknown summary、installation count、running state、stale/incomplete/conflicting flags；
- content breakdown、logical/allocated byte decimal strings、unique/shared accounting；
- evidence kind/strength/status、source label、explanation code、provenance token，不返回 registry value 或 command line；
- details pagination、hard limits、stable ordering 和 truncated flag；
- path 默认只返回 node ID、basename/relative redacted segment；原生完整路径仅在既有受控 reveal flow 中按用户意图处理；
- 未知 enum 由前端 runtime validator 降级为 `unknown/unsupported`，不能抛弃整个 Workspace；
- 所有可能超过 JavaScript safe integer 的计数/bytes 都为规范 decimal string；page size/count 有显式上限。

状态隔离规则：旧 catalog 或旧 scan 回写必须被 generation pair 拒绝；Summary/Details 必须同时校验当前 scan、catalog 和 subject。刷新 catalog 不改变 Cleanup Basket；切换扫描不得把旧 mapping 挂到新树。应用语义失败只让 App Map degraded，不影响 Space Map。

### 4.8 App Map 演进

现有 App Map 原位演进，不新建重复页面：

- 同一导航层展示 application、workflow、portable、runtime/shared component 和 Unknown；
- summary 先出现，details 按 subject 加载；支持列表/内容分类、证据、冲突、不完整、来源缺失、running、Installed/Stale/Missing 状态；
- 多主体路径和 shared bytes 明确标注，聚合不重复宣称磁盘占用；
- 继续显示 `Experimental`、`Informational only`、`associated size ≠ reclaimable size`、`Unknown ≠ safe to delete`；
- 每个来源缺失有安静、非恐吓式解释；不把 AccessDenied 显示成零应用；
- 深色、浅色、减少动画、键盘、屏幕阅读语义、窗口最小宽度、高 DPI 和分页/虚拟化都进入验收；
- 动效只服务于同一 subject/detail 的空间连续性；reduced motion 使用即时状态替换。

M4B 禁止出现 Uninstall、Add to Cleanup Basket、Safe to clean、Recommended delete、自动关闭应用和删除用户数据。M4C 可以在安全冻结后规划独立的“Review official uninstall”意图入口，但按钮不能复用 M4B DTO 直接执行。

### 4.9 性能、缓存和测量

M4B 不先写营销目标，只记录真实样本分布（median、p95、max、sample count）和条件。必须测量：registry catalog、App Paths、shortcut 枚举/解析、单项/批量 signature、WinGet、MSIX、总 app/evidence 数、catalog 峰值内存、path mapping、Summary/Details、冷/热缓存和 cancel latency。

数据集：小型 deterministic catalog；当前 Windows 11 开发机（只读、脱敏）；大型/病理合成 catalog；stale/malformed；HKLM/HKCU；32/64 duplicate；大量 shortcuts；AccessDenied；无 WinGet；unsigned/invalid signature；portable deceptive negatives。

缓存策略：

- `ApplicationCatalogRegistry`（计划新增）只保留最新成功/部分 generation 和正在运行任务，历史有固定上限；
- registry/App Paths/shortcut/package/process observation 每次显式 refresh 重建；mapping 可复用相同 catalog generation，但每个新 completed scan 都重跑 node mapping；
- signature LRU 只在进程内，key 包含最终 file identity、size、mtime 和 policy version；identity 变化立即 miss；
- WinGet 临时 JSON 不持久化，读取/验证后删除；source/version/schema 变化使 cache 无效；
- 不把应用 catalog、原始路径或 command metadata写入 SQLite/M5 snapshot；若未来需要必须另立 ADR 和迁移/隐私评审。

原始 benchmark JSONL 和脱敏 summary 计划放入 `benchmarks/results/m4b/<date>/`；命令、硬件、OS build、filesystem、build profile、冷/热定义、数据规模、样本数和限制必须随结果提交。未测 Windows 10 不得推导结论。

### 4.10 准确率方法

计划新增 labelled fixture schema，至少包含 `catalog_sources`、`application_identity_truth`、`installation_truth`、`path_subject_truth[]`、`content_truth`、`shared_truth`、`conflict_truth`、`unknown_truth`、`user_data_truth`、`source_completeness` 和 `deceptive_negative_tags`。fixture 不含本机私人路径。

报告指标：

- high/Strong application attribution precision，含 Wilson 95% 区间；
- overall recall 与 Unknown rate，按 source availability 分层；
- shared precision、conflict detection/false resolution；
- user-data false-safe rate（M4B 虽无 action，仍测误标为 cache/generated）；
- portable false-positive rate；stale registry false-positive rate；
- content-class confusion matrix，单列 Unknown/Insufficient；
- 每类样本量、采样方式、版本、已知偏差和无法外推范围。

冻结门槛：versioned negative set 中 user data→cache/generated 的安全敏感误判为 0；system/shared 被排他 Strong 归属为 0；stale/deceptive case 的错误 Strong 归属为 0；portable 至少 50 个 deceptive negative 中 Strong false positive 为 0。若可获得至少 200 个已标注 path assignment 与 50 个 application record，则 Strong precision 门槛为 ≥95% 且必须报告区间；样本不足时不能宣称真实 Windows 准确率，只能报告 fixture 结果并阻断广泛产品文案。Recall/Unknown 如实报告，不以牺牲误判率换覆盖。

安全敏感类别优先看误判，而不是追求覆盖率。当前开发机人工 audit 只能成为受限现实样本，不能替代公开、版本化、可复现的 labelled set。

## 5. M4C 正式范围与安全冻结

M4C 目标是：

> 仅允许来源可信、结构化验证后的官方卸载元数据进入执行适配器，并严格分离官方卸载、缓存处理、设置和用户数据。

M4C 不是“运行 M4B 采到的字符串”。它必须先通过 `M4C-CP0`，冻结 trusted-source policy、typed operation、UAC、失败依赖图和审计方案；CP0 未通过时不得写 executor 或注册 Tauri command。

### 5.1 可信来源分级

| 来源                        | M4C authority           | 允许的结构化表示                                                                               | fail-closed                                                |
| --------------------------- | ----------------------- | ---------------------------------------------------------------------------------------------- | ---------------------------------------------------------- |
| MSI ProductCode             | 首选                    | validated GUID + install context；调用 Windows Installer API                                   | product state/context 不一致则 Unsupported，不回退目录删除 |
| MSIX package identity       | 首选                    | current-user package full name；调用 PackageManager API                                        | identity/generation 变化则 Stale；不拼 PowerShell          |
| Registry uninstall metadata | 有条件                  | trusted hive/view/key provenance + parsed absolute executable + bounded args + policy decision | shell/batch/script、相对路径、缺失 exe、冲突来源一律无操作 |
| WinGet identity             | 可选                    | independently correlated package ID + pinned executable + fixed args + version policy          | 缺失、source 不一致或只靠名称匹配则无操作                  |
| Portable application        | 不是 official uninstall | 作为独立 portable removal；只可在 M3 Recycle Bin 边界处理明确文件集合                          | running/low confidence/shared/user data 则停止             |
| 任意字符串                  | 不可信                  | 无                                                                                             | 不进入 plan/executor                                       |
| 缺失/冲突                   | 不可信                  | 无                                                                                             | UI 显示 unsupported/conflicting，无按钮或可执行计划        |

M4C 若选择 registry executable 路径，必须在 plan 创建和执行前分别解析、canonicalize、检查 allowlisted executable 类型/来源、最终文件身份和必要签名/系统位置；不能把 `QuietUninstallString` 视为天然更可信。命令参数不得包含 shell control 语义；环境变量只允许明确 Windows token 且展开后重新验证边界。

### 5.2 结构化启动与操作分离

`OfficialUninstallRequest` 不能包含公开 command string；`cleanup-engine` 计划新增私有字段的 `ValidatedOfficialUninstallOperation`，只有确认后由 trusted policy 构造。Windows adapter 只能接收 typed variant，例如 `MsiProduct`, `MsixPackage`, `VerifiedExecutable`，不提供 `execute(String)`。

`VerifiedExecutable` 通过 `CreateProcessW` 时显式传 `lpApplicationName` 和由受测 encoder 创建的 argument buffer；禁止 `cmd.exe /c`、`powershell(.exe)`、`pwsh(.exe)`、`.bat/.cmd/.ps1`、ShellExecute 任意 verb、环境搜索和当前目录 executable resolution。引号、反斜杠、Unicode、空参数、超长参数和 embedded NUL 都有 negative fixture。

MSIX 是单独的执行状态机：调用前再次查询 package identity 和 running process，running 时阻止并要求用户自行关闭；用户确认界面明确“派发后 Windows 不提供取消”。派发前 cancel 正常生效；派发后 cancel request 只能标记 `StopDependentsRequested`，不能把 in-flight removal 标为 Cancelled，必须等待 `Succeeded/Failed/RestartRequired/Indeterminate` 并停止后续操作。

操作始终分离：

```text
Official uninstall
!= cache cleanup
!= settings removal
!= user data removal
!= residual removal
```

它们是独立 basket item、preview section、confirmation 和 log result。用户数据默认 keep；卸载成功也不自动选择任何相关内容。卸载失败、取消、应用仍运行、需要 SlothSpace 不支持的 elevation、重启待定或 post-check 未完成时，所有依赖 operation 停止。不得删除安装目录“补偿”卸载失败。

### 5.3 复用 M3 的唯一写边界

M4C 只能复用 M3 已有的 immutable plan、revision/confirmation、Space Guard、candidate identity、执行前 revalidation、逐项日志、partial failure、cancellation 和 affected-root rescan。新 official uninstall operation 仍由 `cleanup-engine` 生成不可伪造的 validated type；Tauri 不接受 path、executable 或 args 作为执行 authority。

M4A/M4B semantic assignment 与 M4C cleanup candidate 之间不得出现通用转换。只有用户从已验收的 application subject 发起意图后，application service 用当前 catalog generation 重查 trusted metadata，再进入独立 planner。任何 generation、file identity、registry source 或 package identity变化都使 plan stale。

### 5.4 提权策略

- M4B 永不提权。
- M4C 首版不安装或启动 SlothSpace 高权限 helper，不静默 relaunch elevated。
- MSI/verified official uninstaller 可以按系统正常机制显示可见 UAC；SlothSpace 记录 `ElevationRequested/UserDeclined/Unavailable`，不伪装成功。
- 需要由 SlothSpace 自身持管理员 token 才能完成的操作标 `UnsupportedElevation` 并停止依赖项。
- 若未来确需 helper，必须新增独立 ADR、协议认证/版本/安装/更新/签名 threat model 和安全审查；不属于本 M4 计划的默认实现。

## 6. M4 威胁模型

阻塞等级：B-B 阻断 M4B checkpoint；B-C 阻断 M4B→M4C；B-M4 阻断完整 M4。所有风险都必须有自动 fixture；涉及执行的风险只在隔离 VM/测试应用验证。

| 风险                            | 预防控制                                                      | 检测与测试                                                  | fail-closed                               | 阶段/门槛         |
| ------------------------------- | ------------------------------------------------------------- | ----------------------------------------------------------- | ----------------------------------------- | ----------------- |
| 恶意卸载字符串                  | M4B 不执行/不下发原文；M4C typed source policy                | shell/batch/script/embedded control fixture                 | 无 operation                              | M4C/B-M4          |
| Registry poisoning              | hive/view/key provenance、字段长度/type、执行时重读           | fake registry 与 source mutation tests                      | Incomplete/Untrusted                      | M4B B-B；M4C B-M4 |
| Shortcut target injection       | COM 无 UI/无 search/无 update；shortcut 仅佐证                | crafted/broken/UNC/argument shortcut fixtures               | Weak/Unsupported                          | M4B/B-B           |
| Executable replacement          | final path/file identity 双次 revalidation                    | plan 后替换 executable fixture                              | Stale，停止                               | M4C/B-M4          |
| Signature confusion             | trust status + signer 只佐证，不等于产品                      | same-publisher/different-product、invalid chain             | conflict/Unknown                          | M4B/B-C           |
| Publisher collision             | publisher 不作 ID                                             | 同 publisher 多产品 labelled cases                          | 不合并                                    | M4B/B-B           |
| Path traversal                  | known-root token、canonical boundary、reparse policy          | `..`、junction、UNC、device path tests                      | Reject                                    | M4B B-B；M4C B-M4 |
| Environment expansion injection | token allowlist、展开后重验                                   | unknown/nested/oversize variable fixtures                   | Reject                                    | M4C/B-M4          |
| Argument quoting                | 单一受测 encoder、显式 executable                             | quote/backslash/Unicode/empty/NUL property tests            | Reject/Unsupported                        | M4C/B-M4          |
| Shell injection                 | 无 shell adapter/API；deny executable/extension               | `cmd /c`, PowerShell, metacharacter fixtures                | 无 operation                              | M4C/B-M4          |
| Stale application metadata      | generation pair + existence/identity checks                   | old registry/missing path/old DTO tests                     | Stale/Unknown                             | M4B B-B；M4C B-M4 |
| Application update race         | plan 与执行重读 source/identity                               | version/path mutation between phases                        | plan stale                                | M4C/B-M4          |
| Non-cancellable MSIX dispatch   | 派发前 running/revalidation/独立确认；显式 point-of-no-return | pre-dispatch cancel、post-dispatch cancel request、进程竞态 | 派发前停止；派发后等待终态并停 dependents | M4C/B-M4          |
| Portable false attribution      | 2+ 独立信号或 reviewed manifest                               | ≥50 deceptive negatives                                     | Unknown，无 action                        | M4B/B-C           |
| Shared component 误归属         | 多主体模型、unique/shared accounting                          | runtime shared by 2+ apps/workflows                         | Shared/无排他 action                      | M4B/B-C           |
| User data 误分类                | explicit rule declaration、default keep、negative set         | user-data→cache/generated false-safe gate                   | UserData/Unknown，无 action               | M4B B-C；M4C B-M4 |
| Rule contribution abuse         | schema/variable/roots/excludes/fixture/review                 | traversal/broad-glob/regex/private-path fixtures            | rule load fails                           | M4B/B-B           |
| Privilege escalation            | 无 M4B elevation、无 silent helper                            | token/UAC state mock、unsupported test                      | UnsupportedElevation                      | M4C/B-M4          |
| TOCTOU                          | M3 + M4C source/object revalidation                           | registry/package/file mutation tests                        | stop item/dependents                      | M4C/B-M4          |
| Logging 泄漏                    | redacted DTO/log schema、no raw command/path                  | secret/username/path snapshot scans                         | omit/hash bounded provenance              | M4B B-B；M4C B-M4 |
| Debug command 绕过              | feature/default command inventory、no raw write/debug handler | default/all-feature handler tests + binary symbol audit     | build/test fails                          | M4B B-C；M4C B-M4 |
| M4B 结果进入 Basket             | 无转换类型、command/caller inventory、basket immutability     | query/refresh/navigation end-to-end regression              | no state change                           | M4B/B-C           |

任何无法解释的执行 source、身份冲突、权限不明、数据类型不明或依赖状态不明都向更少权限降级，而不是“尽力继续”。

## 7. 工作包和依赖

### 7.1 无环依赖图

```text
M4A ae97440
   └─ WP0
       └─ WP1
           ├─ WP2 ─┐
           ├─ WP3 ─┼─ WP5 ─┬─ WP7 ─ WP8 ─┐
           ├─ WP4 ─┘       │             ├─ WP10 ─ WP11
           └─ WP6 ─────────┘             │
                     └──────── WP9 ──────┘

WP11 + M4B design QA + read-only safety PASS
   └─ M4C-CP0
       └─ M4C-WP1
           └─ M4C-WP2
               └─ M4C-WP3
                   └─ M4C-WP4
                       └─ M4C-WP5
                           └─ M4C-WP6
```

WP2、WP3、WP4 可在 WP1 后分别实现；WP5 必须等待三者完成。WP6 可在 WP1 后独立开发，但 WP7/9 需要其冻结结果。不存在反向依赖或 M4C 提前开始路径。

### 7.2 M4B 工作包

#### WP0——基线审计与决策冻结

| 字段              | 内容                                                                                                                                     |
| ----------------- | ---------------------------------------------------------------------------------------------------------------------------------------- |
| 目标              | 在实施分支重新核验本规划 checkpoint、依赖方向、旧 numeric ownership API、feature/command 清单，并创建强制 ADR-007。                      |
| 范围              | 文档/代码只读审计；创建 ADR-007，记录 M4-D01 至 M4-D10 的长期架构决策及 M4C 边界；建立 M4B evidence manifest 模板。                      |
| 明确不做          | 不改产品行为，不重写 M4A，不创建 catalog adapter。                                                                                       |
| 依赖              | 本文的维护者冻结规划 checkpoint；WP0 必须从 clean worktree 开始。                                                                        |
| 影响模块/预计文件 | `docs/M4_PLAN.md`、`docs/ARCHITECTURE.md`、`docs/DATA_MODEL.md`、`docs/adr/007-m4-application-ownership.md`（强制计划新增）。            |
| 数据/API          | ADR-007 冻结 Subject/application installation/stable ID/evidence/协议/内存持久化边界/M4B InformOnly 边界和 source issue taxonomy。       |
| 安全不变量        | M4B 为只读；`cleanup-engine` 和 Tauri 写 command inventory 不变。                                                                        |
| 测试              | dependency/feature/command inventory；`cargo metadata --no-deps`；`rg` 证明无新 write entry；ADR-007→本文相对链接和 ADR 登记检查。       |
| Benchmark         | 无；记录当前 build/test 基线时间只作工程证据。                                                                                           |
| 原生证据          | 无 UI 变化；不要求截图。                                                                                                                 |
| 文档              | 强制 ADR-007、ARCHITECTURE ADR index/status、决策、风险 owner、evidence manifest、open issue resolution。                                |
| 完成定义          | ADR-007 存在并链接本文，不复制实施计划；ARCHITECTURE 登记准确；全部 WP0 门禁通过；建立独立 clean local checkpoint。                      |
| 停止条件          | ADR-007 缺失/未通过审查/链接失败；权威文档直接冲突；checkpoint 不匹配；存在未解释脏工作区；或 WP1 要求删除仍被 M3 安全路径使用的旧 API。 |
| 回滚方式          | 仅回退 WP0 文档提交；不触及 M4A checkpoint。                                                                                             |

#### WP1——Windows 应用领域模型

| 字段              | 内容                                                                                                                                                           |
| ----------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 目标              | 在纯 `ownership-engine` 中实现 application subject、installation、stable identity、source observation、discrete evidence/confidence 和 many-to-many relation。 |
| 范围              | 身份规范化、合并/不合并规则、source completeness、shared/conflict/Unknown、内容类别类型；新 M4B 路径不得使用旧 numeric API。                                   |
| 明确不做          | 不调用 Windows API，不接 Tauri/cleanup，不决定卸载 authority。                                                                                                 |
| 依赖              | WP0 已验收并形成包含 ADR-007 的独立 clean checkpoint；不得与 WP0 同一提交或同一实施轮次。                                                                      |
| 影响模块/预计文件 | `crates/ownership-engine/src/application/{mod,identity,evidence,classification}.rs`（计划新增）、`semantic.rs`、`lib.rs`、测试。                               |
| 数据/API          | `ApplicationSubjectId`、`ApplicationInstallationId`、`ApplicationObservation`、`ApplicationEvidence`、`ApplicationAssessment`。                                |
| 安全不变量        | 所有结论 `InformOnly`；Unknown/Conflict 正常；无 `allows_automatic_suggestion`；旧 API 的删除或迁移必须另有 caller/M3 安全回归审计与决定。                     |
| 测试              | unit + property：ID normalization、order invariance、duplicate idempotence、conflict monotonicity、display-name collision、shared accounting。                 |
| Benchmark         | 纯融合 1k/10k/100k observations 的 time/alloc baseline。                                                                                                       |
| 原生证据          | 不适用。                                                                                                                                                       |
| 文档              | DATA_MODEL、ARCHITECTURE、CONTEXT 和 API rationale。                                                                                                           |
| 完成定义          | 平台无关测试通过；同名不合并；多个 Strong 冲突得到 Conflicting；M4A fixture 不变。                                                                             |
| 停止条件          | 需要 Win32 类型渗入领域层、必须改 M3 planner、或 stable ID 无法表达安装实例。                                                                                  |
| 回滚方式          | 回退 WP1 独立提交；M4A exports 保持兼容。                                                                                                                      |

#### WP2——Registry 已安装应用 catalog

| 字段              | 内容                                                                                                                                               |
| ----------------- | -------------------------------------------------------------------------------------------------------------------------------------------------- |
| 目标              | 只读采集 HKLM/HKCU 32/64 uninstall view，输出带来源和 completeness 的原始 observation。                                                            |
| 范围              | 标准字段、registry value 类型/长度边界、MSI ProductCode hint、system/update/parent 元数据、duplicate/stale issue。                                 |
| 明确不做          | 不解析成可执行 command，不写 registry，不运行卸载，不把 EstimatedSize 当扫描大小。                                                                 |
| 依赖              | WP1。                                                                                                                                              |
| 影响模块/预计文件 | `crates/windows-integration/src/application_catalog/registry.rs`（计划新增）、`catalog.rs` 重构、Cargo Windows registry features、fixtures/tests。 |
| 数据/API          | `RegistryApplicationObservation`、`RegistryRecordId`、`RegistryHive/View`、`SourceIssue`。                                                         |
| 安全不变量        | 权限失败非空结果；原始 command 不进 DTO/log；直接访问 `Wow6432Node` 禁止。                                                                         |
| 测试              | abstract reader fixtures 覆盖 4 view、value type、Unicode、missing/corrupt、duplicate、oversize、cancel；Windows integration 只读检查。            |
| Benchmark         | 10/1k/10k key catalog、4 view latency、peak memory、cancel p95。                                                                                   |
| 原生证据          | 脱敏 current-host source summary；不导出 registry raw dump。                                                                                       |
| 文档              | source matrix、字段信任表、Windows build/权限。                                                                                                    |
| 完成定义          | 4 view 独立可见；issue/completeness 正确；零写调用；所有 hostile fixture fail-closed。                                                             |
| 停止条件          | 测试需要修改真实 registry、采集执行字符串进入前端、权限错误被吞。                                                                                  |
| 回滚方式          | feature 隔离并回退 WP2 提交；其他 source 可保持未实现。                                                                                            |

#### WP3——App Paths 与 shortcuts

| 字段              | 内容                                                                                                         |
| ----------------- | ------------------------------------------------------------------------------------------------------------ |
| 目标              | 提供可解释 executable/shortcut 佐证，不产生应用唯一身份。                                                    |
| 范围              | HKLM/HKCU 32/64 App Paths；current/public Start Menu `.lnk`；target/AUMID/working dir/icon/args 的受限观察。 |
| 明确不做          | 不执行 target/args，不修改/修复 shortcut，不把 `Path` 注入环境，不扫描任意桌面。                             |
| 依赖              | WP1。                                                                                                        |
| 影响模块/预计文件 | `application_catalog/app_paths.rs`、`shortcuts.rs`（计划新增）、COM/registry fixtures。                      |
| 数据/API          | `AppPathObservation`、`ShortcutObservation`、broken/access-denied issues。                                   |
| 安全不变量        | 使用 `SLR_NO_UI`、`SLR_NOSEARCH`、`SLR_NOTRACK`；无 side effect；参数不出 redacted domain。                  |
| 测试              | duplicate/stale App Paths；valid/broken/UNC/argument/AUMID/Unicode `.lnk`；无 UI timeout assertion。         |
| Benchmark         | 10/1k/10k App Paths；100/5k shortcuts；首次结果和 cancel。                                                   |
| 原生证据          | 隔离 fixture root 解析日志和 source summary；不展示私人开始菜单路径。                                        |
| 文档              | COM apartment、flag、privacy 和 degradation 说明。                                                           |
| 完成定义          | stale shortcut 不升级 confidence；所有解析可取消/有界；不弹窗、不改文件。                                    |
| 停止条件          | COM 调用可能弹 UI/搜索其他卷、需要 shell、或参数泄漏。                                                       |
| 回滚方式          | 独立关闭 shortcut/App Paths source feature，不影响 registry 与 M4A。                                         |

#### WP4——MSIX、process、signature 与可选 WinGet

| 字段              | 内容                                                                                                                                |
| ----------------- | ----------------------------------------------------------------------------------------------------------------------------------- |
| 目标              | 完成剩余 Windows sources 及明确降级，不让高成本 source 阻塞 core summary。                                                          |
| 范围              | current-user MSIX；running process dynamic evidence；on-demand WinVerifyTrust；optional `winget export` JSON。                      |
| 明确不做          | 不跨用户枚举、不关闭进程、不全量 hash、不联网更新 WinGet source、不调用 uninstall。                                                 |
| 依赖              | WP1；各 adapter 可内部并行但一起验收。                                                                                              |
| 影响模块/预计文件 | `application_catalog/{packages,processes,signatures,winget}.rs`（计划新增）、test adapter、Cargo features。                         |
| 数据/API          | package PFN/full name；running state；signature trust/signer；WinGet package correlation。                                          |
| 安全不变量        | process args 不采集；signature 非唯一 ID；WinGet fixed executable+args、timeout/schema；所有 source 可缺失。                        |
| 测试              | fake package/process/signature/WinGet；AccessDenied/Exited/unsigned/invalid/schema mismatch/timeout/cancel；Windows fixture tests。 |
| Benchmark         | MSIX count/latency；process enumeration；signature cold/hot batch；WinGet cold/cancel；LRU memory。                                 |
| 原生证据          | 当前用户 package/read-only process/source-state 脱敏报告；不得公开私人 app list。                                                   |
| 文档              | source version、权限、cache、unsupported matrix。                                                                                   |
| 完成定义          | MSIX core works without WinGet；optional source 失败不制造空 catalog；首次 summary 不等 signature 全量。                            |
| 停止条件          | 需要管理员权限枚举当前用户、WinGet 只能解析 table、signature 触发 UI/网络承诺。                                                     |
| 回滚方式          | 分 source feature disable；MSIX 必做失败则 WP4 不关闭。                                                                             |

#### WP5——Evidence 融合与内容分类

| 字段              | 内容                                                                                                                              |
| ----------------- | --------------------------------------------------------------------------------------------------------------------------------- |
| 目标              | 将 WP2–4 observation 和 M4A workflow assessment 融合为统一、多主体、可解释且只读的 App Map domain result。                        |
| 范围              | identity correlation、path/node mapping、conflict/incomplete/stale、shared accounting、14 类内容、portable conservatism。         |
| 明确不做          | 不计算 reclaimable bytes，不生成 candidate/plan，不消灭 Unknown。                                                                 |
| 依赖              | WP2、WP3、WP4、WP6 schema contract。                                                                                              |
| 影响模块/预计文件 | `ownership-engine/src/application/fusion.rs`、`classification.rs`、`semantic-validation/src/application.rs`（计划新增）。         |
| 数据/API          | `ApplicationCatalogAssessment`、`PathSubjectAssignment`、`ContentAssessment`、quality diagnostics。                               |
| 安全不变量        | 归属与分类正交；conflict 不选赢家；user data/shared/system 保守；M4A assignments 保留。                                           |
| 测试              | order/property、same-name、publisher collision、shared runtime、workflow+app、stale update、portable negatives、byte accounting。 |
| Benchmark         | 10k/100k/1m nodes × small/large catalog mapping；memory；cancel checkpoints。                                                     |
| 原生证据          | 受控 scan + current-host redacted sample 的 mapping summary。                                                                     |
| 文档              | algorithm、tie/conflict table、Unknown limitations。                                                                              |
| 完成定义          | labelled invariants 通过；没有 numeric score/reclaimable/action；M4A truth set 不回归。                                           |
| 停止条件          | 需要路径字符串直接作 application ID、M4A 被覆盖、或安全类别误判门槛失败。                                                         |
| 回滚方式          | feature-gated fusion 回退；M4A sidecar 继续独立运行。                                                                             |

#### WP6——Rule schema 与首批 reviewed rules

| 字段              | 内容                                                                                                                                                          |
| ----------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 目标              | 建立版本化、安全边界明确的 application ownership rule contract，并交付最多 8 条合格的窄规则。                                                                 |
| 范围              | TOML schema/parser/validator、token whitelist、include/exclude、review metadata、fixture parity、ruleset manifest。                                           |
| 明确不做          | 不建远程规则市场，不批量支持应用，不生成 CleanupPlan/command。                                                                                                |
| 依赖              | WP1。                                                                                                                                                         |
| 影响模块/预计文件 | `crates/rule-engine/src/application.rs`、`rules/application/schema.json`、`rules/application/*.toml`、fixtures（计划新增）。                                  |
| 数据/API          | `ApplicationOwnershipRule`、`ValidatedOwnershipRule`；与 `CleanupRule` 类型不互换。                                                                           |
| 安全不变量        | root/token/exclude fail-closed；private path 禁止；user-data 声明必填；规则无 action authority。                                                              |
| 测试              | schema/Rust parity；broad glob/traversal/regex/empty exclude/unsupported variable；每条已选择规则至少覆盖 positive、deceptive negative、boundary 和 Unicode。 |
| Benchmark         | 8/100/1k 条合成规则的 validate/match latency；只报告实测，合成规模不构成真实 ruleset 数量承诺。                                                               |
| 原生证据          | 规则说明在 UI 的脱敏 explanation；无需真实文件变更。                                                                                                          |
| 文档              | rule contribution guide、review checklist、ruleset changelog。                                                                                                |
| 完成定义          | 已选择的规则全部合格且类别覆盖理由完整；高风险类别有额外审查；invalid/deferred rule 不进入 ruleset；one-authority parity 通过。                               |
| 停止条件          | 为达到数量而降低 precision/evidence/privacy/boundary；规则能表达任意路径/命令；测试依赖私人软件；schema 两套实现漂移。                                        |
| 回滚方式          | ruleset version 回退；单条 rule 可禁用且产生结构化 unavailable 状态。                                                                                         |

#### WP7——版本化 DTO、catalog task 与只读 IPC

| 字段              | 内容                                                                                                                                    |
| ----------------- | --------------------------------------------------------------------------------------------------------------------------------------- |
| 目标              | 把 catalog/mapping 以独立、脱敏、分页、generation-safe 的 V1 协议提供给 React。                                                         |
| 范围              | task registry、refresh/cancel/status、Summary/Details、runtime limits、feature command inventory、golden。                              |
| 明确不做          | 不序列化内部模型，不返回 raw path/registry/command，不注册写 command。                                                                  |
| 依赖              | WP5、WP6。                                                                                                                              |
| 影响模块/预计文件 | `apps/desktop/src-tauri/src/application_catalog_service.rs`、`app_map_dto.rs`、`lib.rs`、`fixtures/ipc/app-map/v1/`（计划新增）。       |
| 数据/API          | 第 4.7 节 planned commands、`AppMapDtoV1`、`CatalogGeneration`。                                                                        |
| 安全不变量        | generation pair；decimal strings；bounded details；M4B zero cleanup dependency；default debug command absent。                          |
| 测试              | DTO golden/roundtrip/redaction/unknown enum/oversize；stale回写；跨 scan/catalog；Tauri caller/handler inventory；basket immutability。 |
| Benchmark         | summary/details p50/p95、serialization size、page limits、cancel latency。                                                              |
| 原生证据          | feature build 原生调用 Ready/Partial/Unavailable；无 raw payload 证据。                                                                 |
| 文档              | `APP_MAP_IPC_V1.md`（计划新增）、feature/default behavior。                                                                             |
| 完成定义          | frozen golden；旧 generation fail-closed；默认/feature/all-feature command 清单审计通过。                                               |
| 停止条件          | DTO 需要暴露 raw command/path、页面需调用 registry、或 M4A V1 被改。                                                                    |
| 回滚方式          | 移除 experimental feature handlers；domain/catalog tests 保留。                                                                         |

#### WP8——统一 App Map UI

| 字段              | 内容                                                                                                                                                                                                               |
| ----------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| 目标              | 在现有 App Map 中真实展示 application/workflow/shared/Unknown 和证据状态。                                                                                                                                         |
| 范围              | typed client/runtime validation、catalog/subject states、分类、证据、冲突、running、分页、themes/reduced motion/a11y。                                                                                             |
| 明确不做          | 不加 uninstall/basket/safe/recommend/delete/close-process action，不建第二页面。                                                                                                                                   |
| 依赖              | WP7。                                                                                                                                                                                                              |
| 影响模块/预计文件 | 现有 `apps/desktop/src/components/AppMapView.tsx`、`Workspace.tsx`、`apps/desktop/src/lib/storageExplanationClient.ts`，以及计划新增的 application catalog client、样式和 component tests（具体名称在 WP8 冻结）。 |
| 数据/API          | 只消费 `AppMapDtoV1`；unknown enum/state 有可见降级。                                                                                                                                                              |
| 安全不变量        | associated ≠ reclaimable；Unknown ≠ safe；source failure 不显示零/成功；无 write invoke。                                                                                                                          |
| 测试              | Vitest component/client；keyboard/focus；dark/light/reduced；resize/overflow；action-text/IPC denylist。                                                                                                           |
| Benchmark         | 100/1k/10k subjects 的 render/interaction FPS、details/search response、heap，记录真实值。                                                                                                                         |
| 原生证据          | Windows 11 native Ready/Partial/Unknown/conflict/shared、dark/light/reduced、min-size、keyboard screenshots/video。                                                                                                |
| 文档              | DESIGN、screenshot manifest、可访问性与状态文案。                                                                                                                                                                  |
| 完成定义          | 现有页面无 synthetic runtime；所有状态可操作浏览；无动作入口；设计 QA 无 material finding。                                                                                                                        |
| 停止条件          | UI 需要 bypass DTO、出现 M4B 操作入口、键盘/缩放/对比阻断或大数据无降级。                                                                                                                                          |
| 回滚方式          | feature UI 回退到 M4A Storage Explanation；不删 M4A client/fixtures。                                                                                                                                              |

#### WP9——Labelled fixtures 与准确率报告

| 字段              | 内容                                                                                                                                  |
| ----------------- | ------------------------------------------------------------------------------------------------------------------------------------- |
| 目标              | 建立可复现 truth set、负例和按类别/置信状态的质量门槛。                                                                               |
| 范围              | schema、deterministic generator、registry/shortcut/package/signature/process/rule/path truth、report binary。                         |
| 明确不做          | 不用少量 fixture 宣称全体 Windows 准确率，不提交私人 app/path dump。                                                                  |
| 依赖              | WP5、WP6；可与 WP7/8 并行。                                                                                                           |
| 影响模块/预计文件 | `fixtures/application-ownership/v1/`、`semantic-validation/src/application.rs`、`src/bin/application_quality_report.rs`（计划新增）。 |
| 数据/API          | 第 4.10 节 truth schema/metrics；raw failures 指向 fixture ID。                                                                       |
| 安全不变量        | user-data/system/shared/deceptive negative 是 blocking set；Unknown 不计作 false safe。                                               |
| 测试              | schema self-test、mutation test、determinism、confusion matrix、Wilson interval、redaction scan。                                     |
| Benchmark         | quality run time/memory；fixture scale 200+ assignment/50+ records 在可用时达成。                                                     |
| 原生证据          | 当前主机脱敏人工 sample 与 fixture 报告分栏，不混作同一总体。                                                                         |
| 文档              | `M4B_ACCURACY_REPORT.md`（计划新增）含样本、方法、偏差、raw artifact。                                                                |
| 完成定义          | safety-sensitive zero-error gates 通过；precision/recall/Unknown/shared/conflict 等完整；不写 100% 营销结论。                         |
| 停止条件          | truth 由算法输出反向生成、样本无法审计、safety gate 失败。                                                                            |
| 回滚方式          | 保留 schema/generator，回退错误规则/融合提交后重跑；不得放宽门槛掩盖失败。                                                            |

#### WP10——性能、原生 QA、设计与只读安全审查

| 字段              | 内容                                                                                                         |
| ----------------- | ------------------------------------------------------------------------------------------------------------ |
| 目标              | 完成全门禁、benchmark、Windows 11 原生验证、design QA 和 M4B read-only safety audit。                        |
| 范围              | 第 4.9、9、10、11 节矩阵；全 workspace 回归；native screenshots；source/privacy/command audit。              |
| 明确不做          | 不执行真实卸载/清理，不把环境缺口写成通过，不改门槛。                                                        |
| 依赖              | WP8、WP9。                                                                                                   |
| 影响模块/预计文件 | `benchmarks/results/m4b/...`、`docs/M4B_DESIGN_QA.md`、`docs/M4B_SAFETY_AUDIT.md`、QA manifest（计划新增）。 |
| 数据/API          | 无新产品 API；审计现有/计划 feature handler 与 write call graph。                                            |
| 安全不变量        | M4B zero write；隐私脱敏；M3 write route 与 basket state 不变。                                              |
| 测试              | 完整 Rust/pnpm gates、feature/default build、E2E、negative security、M3 regression、link/diff checks。       |
| Benchmark         | 所有必测指标，raw + summary + test conditions。                                                              |
| 原生证据          | Windows 11 source/state/theme/motion/keyboard/DPI/large catalog 证据；截图内容人工脱敏。                     |
| 文档              | QA finding、未测组合、风险和准确产品文案。                                                                   |
| 完成定义          | 两个 Skill 对适用项 PASS；P0/P1/安全 material finding 为零；全部 gate 通过。                                 |
| 停止条件          | write bypass、privacy leak、accuracy/performance不可用、native app 无法启动或 Skill blocking finding。       |
| 回滚方式          | 回退导致 finding 的最小 WP；不得跳审或删除测试。                                                             |

#### WP11——M4B checkpoint 与报告

| 字段              | 内容                                                                              |
| ----------------- | --------------------------------------------------------------------------------- |
| 目标              | 整理可审计证据并建立一个独立本地 M4B checkpoint。                                 |
| 范围              | `M4B_REPORT.md`、证据链接、状态文档、staged diff/隐私/产物检查、本地 commit。     |
| 明确不做          | 不开始 M4C、不创建 M5/M6 文件、不推送/发布。                                      |
| 依赖              | WP10 PASS。                                                                       |
| 影响模块/预计文件 | `docs/M4B_REPORT.md`、MILESTONES/GOAL/README 状态、必要 evidence manifest。       |
| 数据/API          | 无新 API。                                                                        |
| 安全不变量        | M4 仍进行中；M4B 仍 informational；不提交 DB/log/raw私人清单/build artifacts。    |
| 测试              | 重跑完整 gate、links、`git diff --check`、staged file/classification audit。      |
| Benchmark         | 报告只引用已存在 raw result。                                                     |
| 原生证据          | manifest 中每个截图存在、脱敏、来源/场景明确。                                    |
| 文档              | 实现、限制、测试、QA、风险、未证明价值；不宣称 M4 完成。                          |
| 完成定义          | clean local checkpoint；M4B→M4C gate 全绿；trusted-source policy 草案可进入 CP0。 |
| 停止条件          | 任一 evidence 缺失/链接坏/工作区混入 M4C 或隐私数据。                             |
| 回滚方式          | 不创建 commit，修复 WP10/报告；不重写 M4A 历史。                                  |

### 7.3 M4C 工作包

#### M4C-CP0——阻塞性安全架构冻结

| 字段              | 内容                                                                                                                          |
| ----------------- | ----------------------------------------------------------------------------------------------------------------------------- |
| 目标              | 在任何 executor/command 注册前冻结 trusted-source、typed operation、argument encoding、UAC 和 dependency-stop threat model。  |
| 范围              | 设计审查、prototype-free call graph、mock contracts、allow/deny matrix、独立安全意见。                                        |
| 明确不做          | 不写执行代码、不运行任何卸载、不加 UI action。                                                                                |
| 依赖              | WP11、M4B design QA 与 read-only safety PASS。                                                                                |
| 影响模块/预计文件 | `docs/M4C_SAFETY_ARCHITECTURE.md`、ADR-008（计划新增）、本文引用更新。                                                        |
| 数据/API          | 冻结 `OfficialUninstallAuthority`、typed variants、private validated operation、MSIX point-of-no-return 和 outcome taxonomy。 |
| 安全不变量        | 无 shell、无 arbitrary string、M3 only writer、user data 独立、failure stops dependency、无 silent helper。                   |
| 测试              | 先列出 malicious metadata/quoting/TOCTOU/mock matrix并由 reviewer确认可实现。                                                 |
| Benchmark         | 定义 timeout/cancel/UAC wait measurement，不填未测数值。                                                                      |
| 原生证据          | 不适用；只审计设计。                                                                                                          |
| 文档              | 完整 trust matrix、call graph、entry-point inventory 和 rollback。                                                            |
| 完成定义          | blocking safety checkpoint 签字为 PASS；无 unresolved material question。                                                     |
| 停止条件          | 必须使用 shell/高权限 helper/不可信 registry string，或不能复用 M3 plan。                                                     |
| 回滚方式          | 保持 M4B checkpoint；修改设计后重新审查。                                                                                     |

#### M4C-WP1——可信卸载元数据规范化

| 字段              | 内容                                                                                                  |
| ----------------- | ----------------------------------------------------------------------------------------------------- |
| 目标              | 从当前 catalog generation 重新取得并规范化 MSI/MSIX/有条件 registry/WinGet authority。                |
| 范围              | provenance、parse、policy、stale detection、executable/identity snapshot；纯规范化，不执行。          |
| 明确不做          | 不启动进程/API、不生成通用 command、不信任 quiet string。                                             |
| 依赖              | M4C-CP0。                                                                                             |
| 影响模块/预计文件 | `windows-integration/src/uninstall/metadata.rs`、`ownership-engine` authority reference（计划新增）。 |
| 数据/API          | `OfficialUninstallAuthority` typed variants；原始字符串封装不跨 adapter。                             |
| 安全不变量        | generation/source/identity完整；conflict/missing/untrusted 无 authority。                             |
| 测试              | MSI/MSIX/registry/WinGet positive + hostile strings/env/relative/shell/stale fixtures。               |
| Benchmark         | 单/批量 normalization 和 re-read cost。                                                               |
| 原生证据          | 隔离 fixture metadata 的 redacted preview；不读取无关真实应用。                                       |
| 文档              | trusted source policy version 和 limitations。                                                        |
| 完成定义          | hostile fixtures 不能构造 authority；source provenance 可审计。                                       |
| 停止条件          | raw command 逃出 module、需 display name 匹配、或 source 重读无法验证。                               |
| 回滚方式          | 回退 WP1；M4B 只读 catalog 不受影响。                                                                 |

#### M4C-WP2——Official uninstall planner 与 adapter

| 字段              | 内容                                                                                                                                                                           |
| ----------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| 目标              | 通过 `cleanup-engine` 私有 validated operation 和 Windows typed adapter 建立唯一官方卸载链。                                                                                   |
| 范围              | basket candidate、preview issues、confirmation/revision、dependency graph、MSI/MSIX/verified process adapters、results/log/rescan。                                            |
| 明确不做          | 不删除安装目录补偿、不清 user data/settings/cache、不提供 shell/永久删除。                                                                                                     |
| 依赖              | M4C-WP1。                                                                                                                                                                      |
| 影响模块/预计文件 | `cleanup-engine/src/uninstall.rs`、`windows-integration/src/uninstall/*`、Tauri cleanup service/migrations（仅必要 additive migration；计划新增）。                            |
| 数据/API          | 私有 `ValidatedOfficialUninstallOperation`；typed `OfficialUninstallExecutor`; structured result。                                                                             |
| 安全不变量        | M3 immutable plan/confirm/revalidate/log；executor 参数不可由前端构造；failure stops dependents。                                                                              |
| 测试              | planner/property、mock executor、quote/env/identity/TOCTOU、pre-dispatch cancel、MSIX post-dispatch stop-dependents、partial/failure/UAC/reboot、SQLite migration/regression。 |
| Benchmark         | plan/revalidation/launch overhead、cancel acknowledgement；不把 installer 自身耗时归 SlothSpace。                                                                              |
| 原生证据          | 只在隔离 VM/测试安装应用；开发机不执行。                                                                                                                                       |
| 文档              | command inventory、migration、operation state diagram。                                                                                                                        |
| 完成定义          | 唯一 call graph 可证明；所有 mock hostile case fail-closed；M3 tests 通过。                                                                                                    |
| 停止条件          | 需要公开 executable/args DTO、M3 validated type 可伪造、或失败后继续依赖删除。                                                                                                 |
| 回滚方式          | feature 移除 command/adapter；migration 遵守 forward policy，不能破坏已有 M3 DB。                                                                                              |

#### M4C-WP3——UI 预演、独立确认和状态

| 字段              | 内容                                                                                                             |
| ----------------- | ---------------------------------------------------------------------------------------------------------------- |
| 目标              | 为可信 application 提供“Review official uninstall”意图、清晰预演、独立确认和真实结果状态。                       |
| 范围              | official uninstall/cache/settings/user data 分区；running/UAC/cancel/fail/reboot/stale/unsupported；中英文文案。 |
| 明确不做          | 不一键全选 user data、不自动关闭 app、不隐藏 UAC、不在 M4B subject 上直接执行。                                  |
| 依赖              | M4C-WP2。                                                                                                        |
| 影响模块/预计文件 | App Map intent、Cleanup Basket/preview/result React components、typed client/tests（计划修改）。                 |
| 数据/API          | 只提交 application subject intent + current generations；不提交 path/command authority。                         |
| 安全不变量        | 四类操作分别 preview/confirm/log；user data 默认 keep；unsupported 无执行 affordance。                           |
| 测试              | component/E2E、keyboard/focus、double-submit/stale revision、failure dependency stop、localized text。           |
| Benchmark         | preview/result interaction latency 和大 basket render。                                                          |
| 原生证据          | dark/light/reduced、keyboard、UAC pre-state、cancel/fail/reboot/keep-user-data screenshots。                     |
| 文档              | DESIGN/SAFETY 用户流程、风险文案。                                                                               |
| 完成定义          | UI 无 bypass；默认选择符合保护策略；状态与 backend 一致。                                                        |
| 停止条件          | 用户不能区分四类数据/操作、确认可复用旧 plan、或 UAC/失败被显示成功。                                            |
| 回滚方式          | 移除 M4C action feature；M4B informational App Map 保留。                                                        |

#### M4C-WP4——Windows 隔离执行矩阵

| 字段              | 内容                                                                                                                                                                               |
| ----------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 目标              | 在隔离 VM/Sandbox 对可重建 MSI/MSIX fixture 验证真实 API、取消/失败/UAC/重启/后置扫描。                                                                                            |
| 范围              | 第 11.2 节全部 M4C native scenarios、证据 manifest、VM snapshot restore。                                                                                                          |
| 明确不做          | 不卸载开发机真实应用、不访问用户真实数据、不把 VM 缺口写成通过。                                                                                                                   |
| 依赖              | M4C-WP3 自动测试全绿。                                                                                                                                                             |
| 影响模块/预计文件 | `fixtures/windows/test-apps/` generator/manifest、`output/m4c-qa/`精选脱敏证据、QA report（计划新增）。                                                                            |
| 数据/API          | 测试应用固定 product/package identity；每轮重建。                                                                                                                                  |
| 安全不变量        | 只对 fixture identity 执行；VM checkpoint；post-test manifest 确认用户数据 fixture保留。                                                                                           |
| 测试              | MSI/MSIX install/uninstall、pre-dispatch cancel、MSIX post-dispatch cancel request/final state、fail/running/elevation/reboot/stale/malicious/no authority/no directory fallback。 |
| Benchmark         | SlothSpace prepare/launch/cancel/status/post-scan latency；分离 installer runtime。                                                                                                |
| 原生证据          | 录屏/截图/log 均标 VM、OS build、fixture ID、预后状态并脱敏。                                                                                                                      |
| 文档              | isolated test protocol、restore/checksum、未测组合。                                                                                                                               |
| 完成定义          | 适用矩阵全通过；任何失败无依赖删除；fixture data 按预期保留。                                                                                                                      |
| 停止条件          | VM 不隔离/不可恢复、目标 identity 不唯一、测试可能命中真实应用。                                                                                                                   |
| 回滚方式          | 恢复 VM snapshot；代码回到 WP3 checkpoint 诊断，不在开发机重试。                                                                                                                   |

#### M4C-WP5——阻塞 safety audit 与完整 design QA

| 字段              | 内容                                                                                                                 |
| ----------------- | -------------------------------------------------------------------------------------------------------------------- |
| 目标              | 审计全部 state-changing entry point 和完整 M4 UI，关闭所有 material finding。                                        |
| 范围              | `slothspace-safety-audit`、`slothspace-design-qa`、threat table、command/caller/feature inventory、native evidence。 |
| 明确不做          | 不接受“仅 UI 隐藏”或 mock-only 作为执行安全证明。                                                                    |
| 依赖              | M4C-WP4。                                                                                                            |
| 影响模块/预计文件 | `docs/M4C_SAFETY_AUDIT.md`、`docs/M4_DESIGN_QA.md`、修复代码/测试。                                                  |
| 数据/API          | 审计所有 Tauri write commands、planner、adapter、DB logs、post-rescan。                                              |
| 安全不变量        | M3 only writer；no shell；trusted source；user data separate；failure stop；redacted logs。                          |
| 测试              | 完整 gate + audit-specific adversarial/native rerun。                                                                |
| Benchmark         | 复核性能结果未被安全修复破坏；如改变则重测。                                                                         |
| 原生证据          | audit 引用实际隔离执行和完整主题/输入矩阵。                                                                          |
| 文档              | finding severity、修复 commit、残余风险、unsupported。                                                               |
| 完成定义          | safety PASS 且 P0/P1/material safety finding 为零；design applicable checks PASS。                                   |
| 停止条件          | 任一无法解释 writer、真实删除风险、注入、用户数据耦合或审计证据缺失。                                                |
| 回滚方式          | 回到最后安全 checkpoint；禁用/移除 M4C feature，不降低审查。                                                         |

#### M4C-WP6——完整 M4 验收与 checkpoint

| 字段              | 内容                                                                                       |
| ----------------- | ------------------------------------------------------------------------------------------ |
| 目标              | 逐条关闭 M4A/B/C 要求，生成完整 M4 报告和本地 checkpoint。                                 |
| 范围              | acceptance mapping、全 gate、evidence/links/privacy/staged audit、状态文档、本地 commit。  |
| 明确不做          | 不进入 M5，不创建发布包，不推送。                                                          |
| 依赖              | M4C-WP5 PASS。                                                                             |
| 影响模块/预计文件 | `docs/M4_REPORT.md`、MILESTONES/GOAL/README 状态、证据 manifests。                         |
| 数据/API          | 无新 API。                                                                                 |
| 安全不变量        | 没有严重误卸载/误删已知风险；M5 gate 尚未授权实现。                                        |
| 测试              | 第 10 节全矩阵、完整 gates、links、diff、artifact/privacy scan。                           |
| Benchmark         | 报告引用真实 M4B/M4C raw measurements。                                                    |
| 原生证据          | M4B read-only + M4C isolated execute 证据完整。                                            |
| 文档              | 功能、架构、测试、性能、QA、安全、限制、未证明价值。                                       |
| 完成定义          | `MILESTONES.md` 每条 M4 requirement 有精确 evidence；clean local commit；M4→M5 gate PASS。 |
| 停止条件          | 任一 blocking row 未通过、未测被宣称支持、worktree 混入 M5/M6。                            |
| 回滚方式          | 不关闭 M4；回到 finding owner WP 修复，不重写已验收历史。                                  |

## 8. 连续工程门禁

每个修改产品代码的工作包先跑定向测试，再跑下列完整门禁。不得删除测试、降低 lint、把失败改 ignored 或延长超时掩盖问题：

```powershell
cargo fmt --all --check
cargo test --workspace --all-targets --no-fail-fast
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo build -p slothspace-desktop --release
pnpm lint
pnpm typecheck
pnpm test
pnpm build
pnpm format:check
git diff --check
```

WP7 起额外运行（feature 名由 WP0 冻结）：

```powershell
cargo test -p slothspace-desktop --all-targets --features experimental-windows-app-ownership
cargo build -p slothspace-desktop --release --features experimental-windows-app-ownership
```

M4C feature 必须单独命名，默认 Release 是否启用只能由 M4C-CP0 决定；不允许借用 debug feature。每次 checkpoint 都审计 default、M4B feature、M4C feature 和 all-features 的 Tauri handler/caller inventory。

## 9. 测试矩阵

下列是最低矩阵；具体 test filter 在对应 WP 首个 red test 中固定并记录到 evidence manifest。

| 层级                     | 必测内容                                                                                                   | 命令/证据                                                                                                                | 阻塞        |
| ------------------------ | ---------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------ | ----------- |
| Rust unit                | identity、dedupe、discrete evidence、classification、source issue                                          | `cargo test -p ownership-engine application`、`cargo test -p windows-integration application_catalog`（planned filters） | WP1–6       |
| Property                 | observation order、duplicate idempotence、conflict monotonicity、shared byte uniqueness、argument encoding | crate property test + fixed seed/counterexample artifact                                                                 | M4B/M4C     |
| Labelled fixture         | app/path/content/shared/conflict/Unknown/user data/deceptive/incomplete                                    | `cargo test -p semantic-validation application` + quality report binary（planned）                                       | M4B→M4C     |
| Windows registry         | HKLM/HKCU × 32/64、type/length/corrupt/stale/duplicate                                                     | abstract registry fixture + current-host read-only integration                                                           | M4B         |
| Shortcut                 | `.lnk` target/AUMID/args/working dir/icon/broken/UNC/no-UI                                                 | process-owned fixture root；COM integration                                                                              | M4B         |
| Process/signature/WinGet | AccessDenied/Exited、unsigned/invalid/replaced、missing/schema/timeout/cancel                              | mock adapter + isolated native read-only checks                                                                          | M4B         |
| MSIX                     | PFN/full-name identity、framework/resource/system、install/user-data separation                            | deterministic adapter fixture + current-user read-only API                                                               | M4B         |
| Rule schema              | parser/schema parity、variable/root/include/exclude/risk/user-data/review                                  | Rust/TypeScript schema suites + 每条已选择规则的 positive/deceptive/boundary/Unicode fixtures                            | M4B         |
| Conflict/privacy         | Strong conflict、same publisher、raw path/registry/command/username leak                                   | DTO snapshot scan + log/artifact denylist                                                                                | M4B/M4C     |
| DTO golden               | schema/version/state/redaction/decimal/pagination/future enum/limits                                       | `fixtures/ipc/app-map/v1/` mapper/client golden                                                                          | WP7         |
| Tauri IPC                | task/catalog/subject isolation、stale writeback、feature command inventory                                 | desktop Rust command tests + default Release symbol audit                                                                | WP7/M4C     |
| React runtime            | malformed/unknown/oversize payload、source degradation                                                     | Vitest client tests                                                                                                      | WP8         |
| React component          | all states、keyboard/focus、theme/reduced motion、overflow、forbidden actions                              | Vitest + screenshot harness                                                                                              | WP8/M4C-WP3 |
| Native E2E               | select/scan→App Map→subject details→refresh/cancel→second scan isolation                                   | Windows 11 real Tauri + owned fixture + screenshot manifest                                                              | M4B         |
| Negative security        | 21 threat rows、command injection、TOCTOU、debug bypass、writer inventory                                  | adversarial fixtures + safety report                                                                                     | M4B/M4C     |
| M3 regression            | basket/plan/confirm/recycle/log/rescan unchanged                                                           | complete workspace test + existing isolated tests when applicable                                                        | Every M4 WP |
| Basket bypass            | catalog query/refresh/cancel/navigation leaves candidate/draft/plan/log unchanged                          | Tauri + React E2E state snapshot before/after                                                                            | M4B→M4C     |
| M4C mock                 | trusted authority、untrusted absence、failure/cancel/running/UAC/reboot/dependency stop                    | cleanup/windows/Tauri mock tests                                                                                         | M4C-WP2/3   |
| M4C isolated real        | rebuildable MSI/MSIX fixture only；no directory fallback；user data kept                                   | VM protocol + checksums/log/screenshots                                                                                  | M4C→M4      |

所有真实卸载只允许测试进程安装的可重建应用、明确 MSI/MSIX fixture、隔离 VM/Sandbox 和经明确授权目标；开发机真实应用与用户数据不在测试范围。

## 10. Benchmark 验收表

| 指标             | 数据/条件                                      | 输出                                             | 判定方式                                    |
| ---------------- | ---------------------------------------------- | ------------------------------------------------ | ------------------------------------------- |
| Registry catalog | 4 view；10/1k/10k records；cold                | elapsed、first batch、peak memory、issues        | 不设宣传阈值；与基线/回归预算比较           |
| App Paths        | 4 view；10/1k/10k records                      | elapsed、duplicates、stale                       | 线性趋势异常需诊断                          |
| Shortcut         | 100/1k/5k valid+broken                         | first result、total、cancel、COM errors          | 无 UI/无副作用；cancel 有真实分布           |
| Signature        | signed/unsigned/invalid；1/100/1k；cold/hot    | per item/batch、LRU hit/memory                   | high-cost source 不阻塞 initial summary     |
| WinGet           | present/missing/schema mismatch/timeout        | startup、JSON parse、cancel、temp cleanup        | optional source 失败不阻塞 catalog          |
| MSIX/process     | small/current/pathological fixtures            | elapsed/issues/peak memory                       | 权限/退出不伪装为空                         |
| Catalog          | small/current-host/pathological                | app/install/evidence count、elapsed、peak memory | 报告样本条件，不外推                        |
| Path mapping     | 10k/100k/1m nodes × catalog sizes              | elapsed、first result、cancel、alloc             | correctness gate 永远优先                   |
| App Map IPC/UI   | 100/1k/10k subjects                            | summary/details/search、payload、FPS/heap        | 超出交互预算时采用分页/virtualization并重测 |
| M4C              | plan/revalidate/launch/status/cancel/post-scan | SlothSpace overhead 与 installer time 分列       | 安全检查不得因性能被移除                    |

所有结果写明 CPU、内存、Windows build、filesystem、power mode、build profile、fixture manifest/hash、sample count、冷/热定义和原始数据路径。峰值内存使用可复现测量工具；UI FPS 明确 viewport/DPI。失败/取消样本也保留，不能只挑最快结果。

## 11. Windows 原生验证矩阵

### 11.1 M4B 最低矩阵

| 场景                       | 环境/fixture                                                  | 必须观察                                         | 证据                               |
| -------------------------- | ------------------------------------------------------------- | ------------------------------------------------ | ---------------------------------- |
| Windows 11 current host    | 当前开发机，只读                                              | app/workflow/shared/Unknown 真实 summary/details | 脱敏 native screenshots + manifest |
| HKLM/HKCU × 32/64          | 抽象 reader + 当前 host 存在项                                | 四来源 provenance 与 duplicate 不丢              | integration log summary            |
| Unicode                    | 自有 registry/path/shortcut fixture                           | ID/展示/DTO 无损，路径脱敏                       | test + screenshot                  |
| missing/corrupt registry   | fake registry                                                 | Partial/issue，不是空 catalog                    | fixture report                     |
| broken shortcut            | owned `.lnk`                                                  | Weak/stale，无 UI/搜索/修改                      | before/after checksum + test       |
| no WinGet                  | mock/PATH-independent adapter state                           | catalog 可用、source Unsupported                 | UI screenshot + test               |
| unsigned/invalid signature | owned binaries/metadata fixture                               | 不提升 identity，显示 unavailable/invalid        | report                             |
| AccessDenied/process exit  | mock + owned short-lived process                              | structured issue/race，无崩溃                    | test + native summary              |
| large catalog              | deterministic pathological generator                          | bounded memory/pagination/cancel                 | benchmark + native UI evidence     |
| upgrade/duplicates         | versioned fixtures                                            | instance/provenance保留，不同产品不合并          | quality report                     |
| theme/motion/input/DPI     | dark/light/reduced；keyboard；100/125/150/200% 能测多少报多少 | 无溢出、焦点可见、状态可读                       | screenshot matrix；缺口明确        |

Windows 10 可留到 M6 完整支持矩阵；M4B 如未在 Windows 10 运行，不得宣称该环境已验证。M4B checkpoint 可以说“设计目标为 Windows 10/11 x64，当前 M4B 原生证据限于已记录 Windows 11 build”。

### 11.2 M4C 额外矩阵

| 场景             | 隔离方法                                       | 必须结果                                                                                                                            |
| ---------------- | ---------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------- |
| 测试 MSI         | fresh VM + rebuildable ProductCode             | 走 MSI typed adapter；成功有 log/post-rescan；不删目录补偿                                                                          |
| 测试 MSIX        | fresh VM + rebuildable current-user fixture    | running 时不派发；确认 point-of-no-return；派发后 cancel request 只停止 dependents并等待 package API 真实终态；user data policy可见 |
| 用户取消         | fixture uninstaller + MSIX dispatch state      | 派发前为 Cancelled；MSIX 派发后保持 in-flight 并等待真实终态；两者都停止依赖项                                                      |
| 卸载失败         | fixture deterministic nonzero/error            | Failed；不删安装目录/cache/settings/user data                                                                                       |
| 应用运行中       | owned test process                             | preview/execution blocked，绝不自动结束进程                                                                                         |
| 需提权/UAC       | VM 标准用户 + fixture                          | 可见 UAC；declined/unavailable 如实记录；无 silent helper                                                                           |
| 重启要求         | fixture simulated/native supported case        | RestartRequired 单独状态；依赖操作停止至重启/重扫                                                                                   |
| 卸载后 user data | fixture separable data                         | 数据保留且 UI/log 明示未处理                                                                                                        |
| 无可信 metadata  | hostile/missing fixture                        | 无 operation/按钮，不能回退目录删除                                                                                                 |
| 恶意参数         | quote/env/shell/batch/relative/oversize corpus | parser/policy拒绝；无进程启动                                                                                                       |
| 安装位置变化     | plan 后 mutate/move fixture                    | revalidation Stale，停止                                                                                                            |

## 12. Skill 检查点和 finding 处置

| 检查点           | Skill/审查                                                         | 触发                    | 阻塞规则                                                                                   |
| ---------------- | ------------------------------------------------------------------ | ----------------------- | ------------------------------------------------------------------------------------------ |
| M4B UI 完成      | `slothspace-design-qa`                                             | WP8 后、WP10 内         | P0/P1、关键流程不可达、键盘/主题/reduced/缩放 material issue 阻断 WP10/WP11                |
| M4B 只读边界     | `slothspace-safety-audit`                                          | WP7–9 后、WP10 内       | 任一 write path、privacy leak、Unknown/user-data/shared错误授权、debug bypass 阻断 M4B→M4C |
| M4C architecture | 独立 blocking safety checkpoint，按 `slothspace-safety-audit` 职责 | M4C-CP0，在 executor 前 | trusted source、shell、M3 integration、UAC、failure-stop 未冻结即不得编码                  |
| M4C 实现         | `slothspace-safety-audit`                                          | M4C-WP5                 | 任一 material safety finding 阻断完整 M4                                                   |
| 完整 M4 UI       | `slothspace-design-qa`                                             | M4C-WP5                 | 错误确认、状态误导、a11y/主题/缩放 material finding 阻断 M4→M5                             |

Skill 运行本身不是证据；报告必须记录命令/步骤、环境、app build、截图、未测组合、finding 与修复 commit。M4B 当前规划阶段没有真实 M4B UI/adapter，因此本次不能把阅读 Skill 程序冒充为实际 PASS。

可留到 M6 的只有非安全、非隐私、非正确性、非核心可用性的发布矩阵缺口，例如尚未覆盖的次要 DPI/Windows build，且文档不作对应支持宣称。P0/P1、严重误归属、write bypass、注入、用户数据保护、M3 regression、核心 keyboard/状态误导和缺失真实执行证据都不能延期。

## 13. `MILESTONES.md` 逐项验收映射

证据列使用：`M` 模块；`T` 测试命令/断言；`F` fixture；`B` benchmark；`N` native evidence；`Q/S` design/safety QA；`R` 报告；`C` checkpoint。某项不适用的证据明确写 `N/A`，不能用空白或“相关测试”。计划新增 artifact 在产生前不得标 PASS。

### 13.1 M4A 已接受映射

共同证据：`T = cargo test --workspace --all-targets --no-fail-fast`、feature test/build 和 `pnpm test`；`F = fixtures/ipc/semantic/v1/` 与 ownership pipeline fixtures；`B = M4A_REPORT §6`；`Q = M4A_REPORT §5/§8`；`R = M4A_REPORT`；`C = ae97440`。截图 N1–N7 是 [M4A_REPORT.md](./M4A_REPORT.md) §5 列出的七个 committed artifact。

| ID / requirement                                                         | WP / module                                   | test/artifact → expected result                                                                                             | owner / blocking                                |
| ------------------------------------------------------------------------ | --------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------- |
| A-D1 pnpm/Cargo 主体、关系、类型、后果、证据、冲突、shared、Unknown      | accepted / `ownership-engine` semantic/rules  | F + T → 各 truth case 输出离散状态且保留 evidence；B N/A；N2–N4；Q/R/C                                                      | M4A / 已通过                                    |
| A-D2 内存 Collector + 真实 Windows scan integration                      | accepted / collector + `semantic-validation`  | real-scan quality test → 只从 tree/context 收集，普通同名目录不强归属；B §6；N1–N4；R/C                                     | M4A / 已通过                                    |
| A-D3 Completed-only sidecar                                              | accepted / `semantic_sidecar`, `ScanRegistry` | desktop Rust tests → Cancelled/Partial/Failed 无可消费 assignment，旧 task 不回写；B §6；N5–N7；R/C                         | M4A / 已通过（Cancelled App Map截图缺口已记录） |
| A-D4 独立脱敏 InformOnly V1 DTO                                          | accepted / `semantic_dto`                     | golden/redaction/decimal tests → schema fixed、raw path absent、action boundary fixed；F；B DTO测量；N2–N4；R/C             | M4A / 已通过                                    |
| A-D5 Summary + subject details IPC                                       | accepted / `storage_explanation`              | command/task/subject/pagination tests → stale/not-found fail-closed；B §6；N2/N3；R/C                                       | M4A / 已通过                                    |
| A-D6 App Map 使用真实结果、移除 runtime synthetic/single string/hardcode | accepted / React App Map/client               | Vitest + native flow → completed scan真实结果、无前端硬编码归属；N2–N6；Q/R/C                                               | M4A / 已通过                                    |
| A-D7 展示 pnpm/Cargo/project/dependency/build/config/user/shared/Unknown | accepted / App Map                            | component fixture + N2–N4 → 各状态可见且不宣称可释放；Q/R/C；B N/A                                                          | M4A / 已通过                                    |
| A-D8 与 Basket/SQLite/recycle/cleanup 隔离                               | accepted / Tauri + React                      | basket immutability/caller inventory → query/navigation 前后 candidate/draft/plan/log 相同；S 由 M4A/M3边界记录；R/C；N2–N6 | M4A / 已通过                                    |
| A-D9 native QA 含第二扫描且诚实记录取消证据缺口                          | accepted / native app                         | N1–N7 + manifest → second scan 不串线；遮挡图不作证；Q/R/C；B N/A                                                           | M4A / 已通过                                    |
| A-X1 不转换 Cleanup Basket candidate                                     | accepted / dependency/caller graph            | Rust/React regressions → 无转换 API，basket unchanged；F；S/R/C；N/A benchmark                                              | M4A / 已通过                                    |
| A-X2 无 safe/recommended/reclaim/uninstall                               | accepted / DTO/UI                             | action text/handler tests + N2–N4 → 无入口/字段；Q/S/R/C                                                                    | M4A / 已通过                                    |
| A-X3 不因目录名单一证据强归属                                            | accepted / collector fixtures                 | ordinary `target`/`node_modules` cases → Unknown；F/T；R/C                                                                  | M4A / 已通过                                    |
| A-X4 不声称所有开发生态                                                  | accepted / docs/UI copy                       | doc assertion + unsupported fixtures → 仅 pnpm/Cargo；R/C；N/A B/N                                                          | M4A / 已通过                                    |
| A-X5 Unknown 不等于垃圾                                                  | accepted / domain/DTO/UI                      | truth + copy snapshot → InformOnly/Unknown，无 action；N4；Q/R/C                                                            | M4A / 已通过                                    |
| A-X6 不声称代表所有 Windows 用户/完整应用归属                            | accepted / status docs                        | docs consistency → Experimental/M4 active/M4B-C not started；R/C；N/A T/B/N                                                 | M4A / 已通过                                    |
| A-A1 真实 scan 稳定解释且普通同名不误归属                                | accepted / validation                         | repeated/order/ordinary fixture → expected assignments/Unknown；B §6；N1–N4；R/C                                            | M4A / 已通过                                    |
| A-A2 每项保留 evidence/relation/type/consequence/shared/user/Unknown     | accepted / semantic DTO                       | golden + mapper tests → fields present and bounded；F；N2–N4；R/C                                                           | M4A / 已通过                                    |
| A-A3 DTO/IPC 脱敏版本化只读，串线 fail-closed                            | accepted / DTO/commands/registry              | redaction/stale/generation/default command tests → no raw path/write/stale result；F；R/C                                   | M4A / 已通过                                    |
| A-A4 App Map 仅真实结果；semantic failure 不影响 Space Map               | accepted / Workspace/App Map                  | component/native failure state → Space Map remains usable；N1–N6；Q/R/C                                                     | M4A / 已通过                                    |
| A-A5 关联大小非可释放且无 action                                         | accepted / UI                                 | copy/action denylist + N2–N4 → visible disclaimer/no button；Q/R/C                                                          | M4A / 已通过                                    |
| A-A6 semantic query/page switch 不改 Basket                              | accepted / state/IPC                          | before/after basket regression → identical candidate/draft/plan/execution；S/R/C                                            | M4A / 已通过                                    |
| A-A7 automation + supported native QA；缺证据不伪造                      | accepted / repo/native                        | complete gates + N1–N7 → PASS；Cancelled App Map gap explicitly recorded；Q/R/C                                             | M4A / 已通过                                    |

### 13.2 M4B 计划映射

M4B 共同 artifact：`F = fixtures/application-ownership/v1/` 与 `fixtures/ipc/app-map/v1/`（计划新增）；`B = benchmarks/results/m4b/<date>/`；`N = M4B native screenshot manifest`；`Q/S = M4B_DESIGN_QA.md / M4B_SAFETY_AUDIT.md`；`R = M4B_REPORT.md`；`C = WP11 local checkpoint`。所有表中共同 artifact 仍需对应行说明精确 case。

| 规划前置门槛                                                                | WP / 文档                                                       | test/artifact → expected result                                                                                                               | owner / blocking                  |
| --------------------------------------------------------------------------- | --------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------- |
| B-P0 ADR-007 architecture freeze（不增加 `MILESTONES.md` requirement 数量） | WP0 / `docs/adr/007-m4-application-ownership.md` + ARCHITECTURE | ADR 记录 M4-D01 至 D10 长期决策、相对链接本文、不复制实施计划；ADR index/status、dependency/command inventory、独立 clean checkpoint 全部存在 | WP0 / 阻断 WP1 和全部 B-D/B-X/B-A |

| ID / requirement                                                                            | WP / module                    | test/artifact → expected result                                                                                                                               | owner / blocking |
| ------------------------------------------------------------------------------------------- | ------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------- |
| B-D1 HKLM/HKCU、32/64 uninstall index/fields                                                | WP2 / windows registry adapter | `cargo test -p windows-integration application_catalog::registry` + 4-view fixtures → 每条 provenance 保留、权限/损坏非空；B registry；N source-state；S/R/C  | WP2 / B-B        |
| B-D2 App Paths、shortcuts、process、signature                                               | WP3/4 / Windows adapters       | adapter suites + stale/broken/AccessDenied/unsigned fixtures → 独立 evidence/issues且无执行；B per-source；N Partial；Q/S/R/C                                 | WP3/4 / B-B      |
| B-D3 WinGet 策略与降级                                                                      | WP4 / `winget` adapter         | missing/schema/timeout/cancel tests → core catalog仍 Ready/Partial、不解析 table；B WinGet；N missing source；S/R/C                                           | WP4 / B-B        |
| B-D4 portable/unregistered conservative ID                                                  | WP1/4/5                        | ≥50 deceptive negatives → zero Strong false positive；B mapping；N Unknown/portable；Q/S/accuracy R/C                                                         | WP9 / B-C        |
| B-D5 reviewed TOML/Schema/token/risk/explanation                                            | WP6 / rule-engine              | schema parity + selected-rule positive/deceptive/boundary/Unicode fixtures → 不合格规则推迟，broad/private/action rules reject；B rules；N explanation；S/R/C | WP6 / B-B        |
| B-D6 unified app/workflow/shared model                                                      | WP1/5 / ownership-engine       | app+workflow/shared/conflict fixture → 多 assignment、provenance保留；B fusion；N shared detail；Q/S/R/C                                                      | WP5 / B-C        |
| B-D7 program/dependency/cache/settings/user/project/residual/system/shared/ordinary/unknown | WP5/6                          | confusion matrix + safety negative set → 全类别/Unknown可表达，user data不误作cache；B classification；N breakdown；Q/S/R/C                                   | WP9 / B-C        |
| B-D8 unified App Map, no forced exclusive ownership                                         | WP7/8                          | component/native shared cases → 应用+工作流同页，shared bytes不重复宣称；B UI；N shared/conflict；Q/S/R/C                                                     | WP8/10 / B-C     |
| B-D9 labelled truth + category/confidence report                                            | WP9                            | quality report binary → schema/sample/precision/recall/Unknown/shared/conflict/false positives/confusion matrix完整；B quality runtime；N/A screenshot；S/R/C | WP9/10 / B-C     |
| B-X1 不卸载/清 cache/删 user data                                                           | WP0–11 / all                   | command/caller/write inventory + basket E2E → writer set与M3基线相同；N no-action；S/R/C；B N/A                                                               | WP10 / B-C       |
| B-X2 registry 字段不直接信任 command                                                        | WP2/7                          | DTO golden/command denylist → raw command absent，无 executor/import；F；S/R/C                                                                                | WP7/10 / B-C     |
| B-X3 rules 不匹配 entire AppData/user/project/wide glob                                     | WP6                            | hostile schema fixtures → validation failure with rule ID/reason；B rule validation；S/R/C                                                                    | WP6 / B-B        |
| B-X4 low/name/conflict 不成操作 candidate                                                   | WP1/5/7                        | domain + basket immutability → InformOnly/Unknown/Conflicting且candidate不变；N conflict；S/R/C                                                               | WP10 / B-C       |
| B-X5 无 registry clean/deep residual clean                                                  | WP0/6/8                        | API/text/rule denylist → 无能力/文案/command；N App Map；Q/S/R/C                                                                                              | WP11 / B-C       |
| B-A1 每项含 subject/source/conflict/Unknown/type/risk                                       | WP5/7/8                        | DTO golden + component/native details → fields/缺失原因可见；F；B summary/details；N details；Q/S/R/C                                                         | WP8/10 / B-C     |
| B-A2 single-name low；shared/conflict不强归单一                                             | WP1/5/9                        | collision/shared truth → Weak/Conflicting/multi-subject；accuracy report；B fusion；N conflict；S/R/C                                                         | WP9 / B-C        |
| B-A3 source unavailable conservative degrade                                                | WP2–5/7/8                      | each-source fail/cancel fixture → Partial/Unavailable/Unknown，不制造 ownership；B failure/cancel；N degraded；Q/S/R/C                                        | WP10 / B-C       |
| B-A4 rule schema/token/exclude/risk/explanation/truth                                       | WP6/9                          | selected-rule manifest + parity/negative quality → 全部已选规则字段/fixture/额外风险审查满足，数量 ≤8；B validate/match；N explanation；S/R/C                 | WP9 / B-C        |
| B-A5 labelled scope/confidence/error documented, no 100% claim                              | WP9/11                         | report schema/doc assertion → 样本/区间/偏差/混淆/Unknown齐全，无广泛100%文案；B raw；N/A；Q/S/R/C                                                            | WP11 / B-C       |
| B-A6 M4A results preserved/not flattened                                                    | WP5/7/8                        | frozen semantic V1 + mixed app/workflow E2E → M4A golden unchanged且两主体可见；B mixed mapping；N mixed detail；Q/S/R/C                                      | WP10 / B-C       |

### 13.3 M4C 计划映射

M4C 共同 artifact：hostile metadata fixtures、rebuildable MSI/MSIX test-app manifest、VM evidence manifest；`B = benchmarks/results/m4c/<date>/`；`N = isolated M4C native evidence`；`Q/S = M4_DESIGN_QA.md / M4C_SAFETY_AUDIT.md`；`R = M4_REPORT.md`；`C = M4C-WP6 local checkpoint`。

| ID / requirement                                                           | WP / module                     | test/artifact → expected result                                                                                                        | owner / blocking |
| -------------------------------------------------------------------------- | ------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------- | ---------------- |
| C-D1 trusted uninstall metadata/provenance/parse/validation                | CP0/WP1                         | authority normalization + hostile fixtures → 仅 MSI/MSIX/approved registry/WinGet typed source；B normalize；N redacted preview；S/R/C | WP1/5 / B-M4     |
| C-D2 official adapter，无 generic Shell/arbitrary source                   | WP2 / cleanup + windows adapter | executor/caller inventory + injection corpus → 无 string executor/shell；B launch overhead；N VM launch；S/R/C                         | WP2/5 / B-M4     |
| C-D3 uninstall/cache/settings/user data plans 分离                         | WP2/3                           | planner/component tests → 四种 item/preview/confirm/log identity互不复用；B plan；N preview；Q/S/R/C                                   | WP3/5 / B-M4     |
| C-D4 fail/cancel/running/elevation/unsupported states                      | WP2–4                           | mock+VM matrix → 派发前 cancel 与 MSIX point-of-no-return 状态准确且 dependents stopped；B state/cancel；N each state；Q/S/R/C         | WP4/5 / B-M4     |
| C-D5 portable running/shortcut/M3 Recycle Bin                              | WP2–4                           | owned portable fixture → running blocked；confirmed file set走M3 revalidation/recycle；B overhead；N VM；S/R/C                         | WP4/5 / B-M4     |
| C-D6 cache close/rebuild/redownload/excludes                               | WP3/4                           | reviewed cache fixture/UI → consequence/excludes visible，running blocked；B plan；N preview；Q/S/R/C                                  | WP4/5 / B-M4     |
| C-D7 dependency stop after uninstall fail/unconfirmed                      | WP2–4                           | dependency graph property + VM fail/cancel → zero downstream executor calls；B result；N failure；S/R/C                                | WP4/5 / B-M4     |
| C-D8 provenance/injection/replacement/TOCTOU/partial/cancel/log tests      | WP1/2/4                         | threat corpus + mutation + redaction scan → reject/stale/stop且no leak；B revalidate；N isolated cases；S/R/C                          | WP5 / B-M4       |
| C-D9 中英文说明与独立确认                                                  | WP3                             | localization/component/native keyboard → 两语言风险/keep/default/state准确；B UI；N zh/en preview；Q/S/R/C                             | WP5 / B-M4       |
| C-X1 不删除安装目录代替卸载                                                | WP2/4                           | executor inventory + failed VM checksum → directory fallback call count 0；N failure；S/R/C                                            | WP5 / B-M4       |
| C-X2 卸载失败不继续相关删除                                                | WP2/4                           | dependency stop mock+VM → downstream count 0；B result；N fail；S/R/C                                                                  | WP5 / B-M4       |
| C-X3 不默认删除 config/save/project/plugin/user data                       | WP2/3/4                         | planner default + post-uninstall checksum → user data unselected/preserved；N preview/post；Q/S/R/C                                    | WP5 / B-M4       |
| C-X4 无任意 shell 拼接                                                     | CP0/WP2                         | API/symbol/hostile args audit → no cmd/PowerShell/ShellExecute generic route；S/R/C                                                    | WP5 / B-M4       |
| C-X5 low confidence 无 uninstall/cleanup                                   | WP1/3                           | authority/UI tests → no validated operation/affordance；N unsupported；Q/S/R/C                                                         | WP5 / B-M4       |
| C-X6 无 registry clean/system optimize                                     | all                             | command/API/UI denylist → zero capability；N/A B；Q/S/R/C                                                                              | WP6 / B-M4       |
| C-A1 installed app primary action trusted official uninstall               | WP1–3                           | authority-to-preview E2E → installed app只能产生approved official variant，provenance可见；B plan；N preview；Q/S/R/C                  | WP5 / B-M4       |
| C-A2 command structurally parsed/no shell                                  | WP1/2                           | quoting/property/injection + executor inventory → explicit executable/typed API only；B launch；N VM；S/R/C                            | WP5 / B-M4       |
| C-A3 four operation types separate preview/confirm/log                     | WP2/3                           | state/revision/SQLite tests → 独立 IDs/confirmation/results；B plan/log；N preview/results；Q/S/R/C                                    | WP5 / B-M4       |
| C-A4 user data keep；low/shared无自动 action                               | WP2/3                           | default selection/authority tests → keep + no validated op；N UI；Q/S/R/C                                                              | WP5 / B-M4       |
| C-A5 fail/cancel/running/elevation unavailable stops downstream            | WP2–4                           | mock call-count + isolated matrix → dependent executor calls 0；MSIX 已派发时等待真实终态；B cancel/status；N states；S/R/C            | WP5 / B-M4       |
| C-A6 every write through M3 immutable plan/protection/revalidate/log       | WP2/5                           | end-to-end caller trace + M3 regression → no alternate writer；B revalidation；N VM result；S/R/C                                      | WP5 / B-M4       |
| C-A7 design QA + blocking safety + complete source/injection/failure tests | WP4/5/6                         | Skills reports + full gates → applicable PASS、material finding 0、artifact links exist；B/N/Q/S/R/C                                   | WP6 / B-M4       |

### 13.4 M4 总体目标映射

| 总体要求                                          | 证据链                                     | Expected                                           | blocking       |
| ------------------------------------------------- | ------------------------------------------ | -------------------------------------------------- | -------------- |
| 多源、可解释、可追溯地聚合应用/工作流             | WP1–9 domain + F + M4B accuracy/report     | 每项保留 provenance/conflict/Unknown/multi-subject | M4B→M4C        |
| 区分程序、依赖、构建、缓存、配置、用户/项目、共享 | WP5/6 confusion matrix + App Map N         | 分类与归属独立且安全类别无 false-safe              | M4B→M4C        |
| 已安装应用主操作为可信官方卸载                    | CP0–M4C-WP5 + isolated evidence            | 仅 typed trusted authority，no directory fallback  | M4→M5          |
| Unknown/low 保守只读                              | M4B basket bypass + M4C no-authority tests | 无 candidate/operation/affordance                  | M4B→M4C、M4→M5 |

## 14. 阶段门槛和全局停止条件

### 14.1 M4A → M4B

已满足。权威依据是 checkpoint `ae974400daed64627f612caab752c1e238206e35`、[M4A_REPORT.md](./M4A_REPORT.md)、frozen semantic V1 fixture、完整 gate 和已记录原生证据。M4A 的 Cancelled App Map 截图缺口、未覆盖环境和未验证用户价值仍保持限制，不需要重新实现 M4A。

### 14.2 M4B → M4C

必须同时满足：

1. application subject/installation/stable ID 和 discrete evidence 模型已由文档/测试冻结；
2. registry、App Paths、shortcut、current-user MSIX 以及 process/signature 降级均完成；WinGet 可以 Unsupported，但不能影响 core catalog；
3. provenance、source completeness、conflict、Unknown、shared、user data 完整；
4. 归属/分类链路全程 InformOnly；不存在 semantic/app DTO 到 Cleanup Basket 的转换或新 writer；
5. 统一 App Map 使用真实 scan+catalog，M4A workflow 不被压平；M4B 禁止动作全部不存在；
6. WP6 已选择规则全部满足 fixture、precision、隐私和边界门槛，数量不超过 8，类别覆盖理由和高风险额外审查完整；不足 8 条不是失败；
7. labelled schema、safety negative gates、指标方法和实际报告完成；样本不足时产品文案准确收缩；
8. benchmark、Windows 11 原生矩阵、design QA 和只读 safety audit 完成且适用项 PASS；
9. default/feature/all-feature command inventory 与 privacy scan 通过；
10. [MILESTONES.md](./MILESTONES.md) M4B 每行在第 13.2 节有实际 artifact；
11. trusted-source policy 草案已准备，但没有 executor/command；WP11 clean local checkpoint 存在；
12. 维护者明确授权进入 `M4C-CP0`。

任一项失败，M4B 保持 Experimental/Informational，先回到 owner WP 修复。不得把“只有 WinGet 缺失”当成失败，只要降级设计真实通过；不得把 identity、privacy、write boundary 或 accuracy safety gate 缺失当作环境债务。

### 14.3 M4C → 完整 M4

必须同时满足：

1. CP0 的 trusted-source、typed operation、argument/UAC/dependency policy 已由独立 safety checkpoint 冻结；
2. MSI/MSIX/有条件 registry/WinGet authority 来源可审计；任意/缺失/冲突字符串不能构造 operation；
3. 无 shell、无 arbitrary executable search、无 silent elevated helper；执行前 source/object identity 重验；
4. official uninstall/cache/settings/user data/residual 分别 preview、confirm、log；user data 默认 keep；
5. fail/cancel/running/unsupported/elevation/reboot 都停止 dependents，绝不回退删除安装目录；
6. every write 仍通过 M3 immutable plan、Space Guard、confirmation、revalidation、per-item result 和 rescan；
7. mock/adversarial 与隔离 MSI/MSIX 矩阵通过；开发机真实应用未被用于破坏性测试；
8. `slothspace-safety-audit` blocking PASS，完整 `slothspace-design-qa` PASS，material finding 为零；
9. M3 回归、完整工程 gate、benchmark/privacy/artifact/link audit 通过；
10. 第 13.3 节每行已有准确 evidence，完整 `docs/M4_REPORT.md`（计划新增）和 clean local checkpoint。

### 14.4 M4 → M5

严格采用 [MILESTONES.md](./MILESTONES.md) 的更新门槛：

- M4A 只读语义基础稳定；
- Windows installed/portable catalog 与分类可解释、可追溯、可降级；
- official uninstall 可信且所有内容操作边界分离；
- App Map、准确率、benchmark、设计/安全、native evidence 和完整 M4 report 均通过；
- 没有已知严重误卸载、误删或 user-data/shared/system 授权风险；
- 维护者接受完整 M4 checkpoint 后，才可由规划模型生成 M5A/M5B 详细计划。

通过 M4 不自动授权实现 M5。M5 snapshot/Timeline 不得在任何 M4 工作包中“预留实现”。

### 14.5 全局停止条件

在任一 WP 中出现以下情况立即停止该 WP，保留可复现 evidence，回到最近 clean checkpoint：

- 产品/安全文档直接矛盾，无法由既有优先级消解；
- 需要修改用户真实 registry、移动/删除真实文件、卸载真实应用或管理员绕过；
- 需要推送、发布、联网规则更新或新增后端/账号/telemetry；
- 需要破坏 M3 only-writer、公开 path/command authority 或依赖方向；
- 必须使用 shell、PowerShell、任意 command string 或 silent elevated helper；
- fixture/日志/截图包含私人路径、用户名、registry value 或真实 application inventory且无法可靠脱敏；
- correctness/safety/quality gate 失败，或只能通过删测试/放宽规则/伪造证据继续；
- 工作包范围出现 M5/M6、LossMap 或下节排除能力。

## 15. 明确排除

M4 不包含：Timeline、snapshot、M5 database/table、发布包、M6 支持矩阵、云同步、账号、telemetry、AI、MFT、USN、duplicate detection、registry cleanup、permanent delete、自动后台清理、通用电脑优化、cross-platform、插件市场、广泛应用残留深度清除、LossMap、备份管理/验证/灾难恢复。

不得以“接口预留”“顺手迁移”“实验开关”提前实现。Preview Build 或 experimental feature build 不是 M6，也不表示 release readiness。

## 16. 实施纪律、证据和 checkpoint

- 每个实施轮次只处理一个工作包。先写 failing test/fixture 或明确审计断言，再实现并跑定向检查，工作包检查点运行完整门禁。当前工作包和退出条件在 [M4B 交付看板](./M4B_STATUS.md) 登记。
- WP0 和 WP1 必须是两个独立提交。WP0 创建 ADR-007、通过验收并建立 clean local checkpoint 后，才可以开始新的 WP1 实施轮次。
- 每个工作包都使用独立清晰本地提交；不得重写本规划 checkpoint，不得推送。WP2、WP3、WP4 虽可在 WP1 后并行规划，但不得在同一实施轮次或提交中混合；各自仍需独立提交、门禁和验收。
- 任一工作包触发停止条件时，当轮立即停止并保留证据；不得顺便实现、暂存或进入下一工作包。
- 每次 staged audit 分类 source、tests、stable fixtures、docs、selected QA、generated artifacts、DB/WAL/SHM、logs/cache；禁止 `git add .`。
- QA output 默认生成；只提交被报告引用、脱敏、不可被小型 fixture/manifest替代的关键证据。大型可重建 tree 提交 generator+manifest。
- 每个 benchmark/quality/native run 产生 manifest：commit、feature、commands、environment、fixture hashes、started/ended time、result、failure、artifact paths。
- 报告不得写“基本完成”“相关测试通过”“人工确认”。每个结论引用 test name/fixture ID/raw result/screenshot/Skill report/commit。
- 工作区有未知或无关修改时不自动删除、不混入 WP；先记录 owner/来源并隔离。

### 16.1 计划新增文档

这些不是本次规划产物，而是对应 WP 的交付：

- `docs/adr/007-m4-application-ownership.md`：WP0 强制创建的 application identity/evidence/protocol/read-only boundary ADR，必须相对链接到本文；
- `docs/APP_MAP_IPC_V1.md`；
- `docs/M4B_ACCURACY_REPORT.md`、`docs/M4B_DESIGN_QA.md`、`docs/M4B_SAFETY_AUDIT.md`、`docs/M4B_REPORT.md`；
- `docs/M4C_SAFETY_ARCHITECTURE.md`、ADR-008、`docs/M4C_SAFETY_AUDIT.md`、`docs/M4_DESIGN_QA.md`；
- `docs/M4_REPORT.md`。

ADR-007 的路径和职责已经冻结，不得改为可选或并入实施计划。其他计划新增报告的具体文件名可在所属 WP 按仓库风格确认，但职责、内容和 evidence 不得省略。

## 17. 维护者冻结清单

维护者已确认：

1. M4-D01 至 M4-D13 全部接受；
2. M4B 使用独立 `AppMapDtoV1`；
3. feature 名为 `experimental-windows-app-ownership`；
4. current-user MSIX catalog 是 M4B 首轮必做；
5. WinGet 是可缺失增强源；signature adapter 必做但按需、限流；
6. M4B accuracy safety gates 阻塞，样本不足时限制产品声明；
7. M4C 首版不引入 SlothSpace elevated helper；
8. M4C 必须先完成独立 CP0 safety freeze，再实现 executor；
9. WP0 必须创建 ADR-007；未创建、未审查或未形成独立 clean checkpoint 时不得进入 WP1；
10. 首轮 application ownership rules 最多 8 条，没有最低数量；规则质量和安全边界优先。

ADR-007 正文已由 WP0 建立并接受。若维护者未来修改上述任一项，必须先修订本文、相关 ADR、threat table、工作包和验收映射，重新运行文档门禁，再交给实现者。

## 18. 本计划的完成定义

WP0 已达到关闭条件。维护者审查该独立 checkpoint 后，可将 **WP1 单独** 交给 Terra 的条件是：

- checkpoint/HEAD/clean baseline 经核验；
- 所有权威文档和真实 M4A/M3 代码边界已审查；
- M4A 明确已完成且不重做；M4B/M4C 范围、架构、source、identity、evidence、classification、rules、DTO、UI、performance、accuracy 和 safety 已作决策；
- 工作包有限、依赖无环、每包有完成/停止/回滚；
- `MILESTONES.md` M4 全部交付、禁止和验收条目逐项映射；
- M4B 无执行能力，M4C 无绕过 M3 路径，M5/M6 无偷渡；
- Markdown 格式、relative links、diff 和 doc-only scope 检查通过。

固定下一步：

> 维护者审查 WP0 checkpoint 通过后，使用 Terra 单独实施 WP1：只建立纯 Windows 应用领域模型。M4C 必须等待完整 M4B 验收和独立 CP0 安全检查点。
