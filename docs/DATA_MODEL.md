# SlothSpace Data Model

> 状态：M0 领域基线、M1/M2 扫描与可视化模型、M3 CleanupPlan/首个 SQLite 操作日志迁移，以及 M4A
> Experimental 工作流语义投影已按当前实现更新。扫描结果仍不持久化；已落地迁移从现在起只向前演进。

## 1. 建模原则

M4B 文件级按需签名查询使用独立 V1 投影（task/generation/subject/node/request 与固定状态），不改变现有
归属 DTO 的强度、字节或操作权限。协议与时间语义见 [签名查询报告](./M4B_SIGNATURE_QUERY_REPORT.md)。
该实验签名结果新增 `publisherOrganization: string | null`，只允许本地策略接受结果携带受限组织标签，
host/frontend 需配套更新；不是应用 ID 或完整证书身份。见 [组织元数据契约](./M4B_SIGNATURE_ORGANIZATION_REPORT.md)。

1. “逻辑大小”和“实际占用”始终是两个字段，不使用含糊的 `size`。
2. 路径是展示属性，不是唯一身份。扫描内使用 `NodeId`，物理文件使用卷内 `FileIdentity`。
3. 未知值使用 `Option`/NULL，而不是用 `0` 伪装已知。
4. 扫描错误和不完整状态是数据的一部分；差异不能把不完整误判为删除。
5. 分类、归属、建议和风险携带来源与解释，不能只存最终标签。
6. 清理计划是预演快照，不是可随意执行的路径数组。
7. 数据只保存在本机；导出需要用户显式操作和隐私提示。

## 2. 标识与时间

- `NodeId(u64)`：M1 一次扫描内稳定的节点 ID，不能使用前端数组下标作为公开 ID。跨快照稳定身份仍需 M5 的持久化方案，不能把当前 scan-local ID 当作已解决。
- `FileIdentity { volume_serial, file_index }`：Windows 文件身份。只有两个字段同时存在时才能用于硬链接去重。
- `ScanId`、`VolumeId`、`ApplicationId`、`SnapshotId`、`CleanupPlanId`、`CleanupItemId`、`OperationRecordId`：强类型 ID；SQLite 初版可映射为 INTEGER 或 TEXT。
- 所有持久化时间使用 UTC Unix 毫秒或 RFC 3339 UTC，schema 内统一为 INTEGER 毫秒。UI 再转换到本地时区。

## 3. FileSystemNode

```rust
struct FileSystemNode {
    id: NodeId,
    parent_id: Option<NodeId>,
    path: PathBuf,
    name: OsString,
    node_type: NodeType,
    logical_size: u64,
    allocated_size: Option<u64>,
    storage_flags: Option<StorageFlags>,
    file_count: u64,
    directory_count: u64,
    modified_at: Option<SystemTime>,
    created_at: Option<SystemTime>,
    file_id: Option<FileIdentity>,
    hard_link_count: Option<u32>,
    reparse_tag: Option<u32>,
    extension: Option<OsString>,
    category: Option<FileCategory>,
    scan_state: ScanState,
}
```

### 字段语义

- 文件的 `logical_size` 是文件长度；目录是已观察后代的逻辑长度总和。
- `allocated_size` 是物理占用估计。文件系统/API 不提供可靠值时为 `None`；目录聚合包含未知唯一文件时也应为 `None`，并可另存已知部分供诊断。
- `storage_flags` 在平台可以确认时保存 `sparse`/`compressed`；`None` 表示适配器没有可靠判断，不等同于两个标志均为 `false`。IPC 为展示方便投影成布尔值，但不能据此恢复“未知”。
- 一个硬链接的每个可见路径都贡献逻辑大小和 `file_count`；同一 `FileIdentity` 只贡献一次实际占用。
- `file_count` 统计目录代表的文件项，不等同于唯一物理文件数。
- `reparse_tag` 非空表示重解析点；默认 `ScanState::LinkNotFollowed`，不创建目标下的子节点。
- `category` 为空/`Unknown` 不代表垃圾。
- 路径保留原始显示形式，同时适配层可生成独立的比较键。比较键不能替代执行前的 handle/身份复核。

当前 `ScanState` 精确区分：

- `Complete`；
- `AccessDenied`；
- `LinkNotFollowed`；
- `Disappeared`；
- `ChangedDuringScan`；
- `DescendantIncomplete`，表示目录本身可观察但至少一个后代不完整；
- `Incomplete(String)`，保存其他结构化、非致命的不完整原因。

## 4. Scan

```text
Scan
├─ id: ScanId
├─ volume_id: VolumeId
├─ root_path
├─ requested_at / started_at / finished_at?
├─ status: queued | running | completed | partial | cancelled | failed
├─ files_seen / directories_seen
├─ logical_bytes_seen / allocated_bytes_seen?
├─ issue_count
├─ scanner_version
└─ snapshot_id?
```

上图是未来持久化记录。M1 当前运行时还没有 `ScanId` 或快照写入，而是使用以下边界：

- `ScanRequest { root: PathBuf, reparse_policy: RecordOnly }`；
- `ScanEvent::Progress | Node | Issue | Terminal`，其中 `Terminal` 唯一且最后；
- `ScanTerminalSummary` 保存 `Completed | Partial | Cancelled | Failed`、可选根 ID、条目/文件/目录/逻辑字节计数、可选聚合实际占用、节点/问题计数、仍在退出的 worker 数和运行时队列高水位；
- `ScanRuntimeMetrics` 保存 queued/outstanding directory jobs、buffered worker chunks/outcomes 与 public event queue 的峰值，用于证明有界性和基准记录，不是容量承诺。

`completed` 可以包含“按策略未跟随重解析点”这类不影响完整性的 issue，但不能吞掉 issue count。权限拒绝、目录读取失败或变化等影响完整性的情况应形成 `partial`；`cancelled` 的部分节点不是完整快照。

M1 `ScanIssue` 当前包含路径、稳定类别、可选 Win32 code 和经过处理的 detail；关联由外层 task/attempt envelope 提供，当前没有 issue 级 scan ID/node ID。类别覆盖拒绝访问、消失、扫描中变化、重解析点未跟随、元数据/子名称无效、目录读取失败、平台错误和内部契约错误。文件内容永不进入 issue。

### 4.1 M1 IPC 表示

Tauri 扫描协议与 Rust 内部模型分离：

- envelope 版本为 1，包含 `attemptId`、`taskId`、`sequence` 和判别联合事件；
- `u64` 字节数、计数、节点 ID、时间戳和运行时高水位以规范十进制字符串传输；`sequence` 和 `elapsedMs` 为有界 `u32` 数值；
- 节点只发送 `displayName`/`displayPath`。无法解码的 UTF-16 code unit 显式转成 `\u{XXXX}`，并用 `displayPathEscaped` 标记；该展示字符串不是可授权的操作路径；
- `node-batch`/`issue-batch` 降低 IPC 次数；严格 TypeScript 运行时解析器拒绝未知键、非规范十进制、非法枚举和错误的任务关联；
- status/cancel 命令保存的 terminal envelope 用于恢复终态，不能跳过缺失的连续事件。

前端将完整增量 DTO 保存在 `Map<nodeId, node>` 中，并在成功/partial 终态检查唯一根、父节点存在且为目录、重复 ID 和父链循环；验证通过后一次性投影完整 M2 层级。`FileNode.logicalSizeExact` 与 `allocatedSizeExact` 保留十进制精度，布局只在内部转换为有界权重。枚举期间的 `livePreviewRoot` 最多含 512 个已经接受的文件或链接，`livePreviewOmittedCount` 只统计因该上限未展示的新增非目录项；它不伪造父子关系，并且不会被持久化为扫描快照。

Treemap 小节点聚合使用稳定的合成 ID 与 `aggregateMemberIds`。聚合的逻辑/实际大小、计数来自成员，但聚合 ID 不进入 `nodeIndex`，不能当作路径、文件身份或后续操作目标；成员仍保留真实 ID 并可通过辅助列表选择。

## 5. Volume

```text
LocalVolume
├─ id: opaque String
├─ root: PathBuf (仅 Rust 内)
├─ serial_number?
├─ display_name
├─ filesystem?
├─ total_bytes?
├─ available_bytes?
├─ is_ready
├─ supports_hard_links
└─ platform_error?
```

M1 卷目录只枚举 Windows 报告的固定盘和可移动盘；网络盘/UNC 被策略拒绝。前端只拿到不透明 ID 和展示/容量/就绪能力，`start_volume_scan` 会重新列举并匹配 ID，而不是信任前端路径。当前 `supports_hard_links` 仅在文件系统名为 NTFS 时为真；exFAT/FAT 的行为尚未完成验证，不能从目录字段推导支持承诺。盘符可能变化，因此当前 ID 也不能直接充当 M5 跨快照身份。

## 6. ApplicationSubject 与 ApplicationInstallation

M4A 当前只产生 [CONTEXT.md](../CONTEXT.md) 与 [SEMANTIC_VALIDATION.md](./SEMANTIC_VALIDATION.md) 定义的工作流主体、
非独占 assignment、证据、冲突、共享和 Unknown，并通过脱敏 InformOnly DTO 投影到 App Map；它不写入本节
模型。以下模型是 [M4_PLAN.md](./M4_PLAN.md) 为 M4B 冻结的 Windows 应用主体目标。应用产品身份与一次安装观察
必须分离；M4B 只保存进程内、可重新生成的 catalog，不将其写入 SQLite。官方卸载 authority 和执行属于 M4C。

```text
ApplicationSubject
├─ id: ApplicationSubjectId
├─ display_name
├─ publisher?
├─ kind: installed | packaged | portable
├─ technologies[]: win32 | msi | msix | portable | unknown
└─ identity_stability: stable_across_upgrade | installation_bound | location_bound

ApplicationInstallation
├─ id: ApplicationInstallationId
├─ application_id
├─ scope: current_user | all_users | unknown
├─ display_version?
├─ registry_or_package_view?
├─ install_locations[]
├─ observed_state: installed | missing_location | stale | incomplete
├─ observed_at / catalog_generation
└─ provenance[]
```

稳定 ID 优先使用 MSIX package family、MSI UpgradeCode/ProductCode 的正确层级或 reviewed manifest ID；WinGet ID
只在独立本地证据一致后作关联。registry key、受控 publisher/product/location composite 和 portable fingerprint 是
较弱或安装实例级身份。display name、publisher、目录、图标或单个 executable 都不能作为唯一身份。多个注册表视图
可能描述同一应用；合并过程保留 hive/view/source，不因同名直接合并。

## 7. ApplicationArtifact

```text
ApplicationArtifact
├─ id
├─ subject_ids[]
├─ node_id / snapshot_node_id
├─ redacted_path_reference
├─ content_class: program | cache | configuration | user_data | project_data |
│                 dependency | generated_output | temporary | shared_component |
│                 runtime | installer_package_cache | suspected_residual |
│                 system_component | ordinary_file | unknown
├─ logical_size
├─ allocated_size?
├─ confidence: strong | moderate | weak | conflicting | insufficient |
│              incomplete_scan | unsupported_variant
├─ action_boundary: inform_only
├─ consequence
├─ risk_explanation
└─ evidence_ids[]
```

归属与内容分类是两个独立维度；“属于某应用”不代表“可以删除”，cache 也不是自动安全许可。应用聚合是 artifact
的求和视图，不覆盖底层节点。共享 artifact 可以有多个 assignment；实际占用只计一次并明确 shared。M4B 所有
artifact 都是 `inform_only`。

## 8. ApplicationEvidence

```text
ApplicationEvidence
├─ id: EvidenceId
├─ kind
├─ source_kind / source_record_id
├─ catalog_generation / observed_at
├─ subject_id
├─ node_id? / redacted_path_reference?
├─ strength: strong | moderate | weak
├─ status: supporting | conflicting | incomplete | stale | unsupported
├─ explanation_code + bounded_args
├─ provenance
├─ schema_version
└─ ruleset_version?
```

证据 kind 包括 registry identity、install location、executable path、App Paths、shortcut target、package identity、running
process、digital signature、reviewed rule、workflow marker、parent/child path 和 shared component relation。

M4B 继续使用 M4A 的离散 evidence strength/status，不建立看似精确但无法校准的数值分数。多个 Strong 证据冲突时
结论是 `conflicting`，不是选择最高分；source 不完整会降低结论上限；Unknown 是正常结果。仓库仍存在的旧
`OwnershipEvidence.score` 与 `OwnershipAssessment` 是 M0 遗留 API，不得进入 M4B DTO、规则、App Map 或 M4C
authority。WP0 已确认 `cleanup-engine` 仍用其 `Confidence` 保护 M3 规则建议；WP1 只隔离新的 M4B 路径，任何
删除或迁移遗留 API 都必须另有 caller 审计、M3 安全回归证据和明确决定。

## 9. Snapshot

```text
Snapshot
├─ id: SnapshotId
├─ source_scan_id
├─ volume_id
├─ captured_at
├─ total_bytes / available_bytes
├─ policy_version
├─ complete
├─ nodes[]
├─ extension_aggregates[]
├─ age_aggregates[]
├─ application_aggregates[]
└─ issue_summary
```

MVP 保存所有目录、超过阈值的文件和各目录聚合，不承诺保存所有小文件。`policy_version` 与阈值使两个快照是否可比变得可解释。

## 10. SnapshotNode 与差异

```text
SnapshotNode
├─ snapshot_id + node_id
├─ parent_node_id?
├─ path / name
├─ node_type
├─ logical_size
├─ allocated_size?
├─ file_count / directory_count
├─ modified_at?
├─ category?
├─ application_id?
└─ observation_complete
```

比较结果为 `Added`、`Removed`、`Grown`、`Shrunk`、`Unchanged`、`Indeterminate`。只有两侧观察都完整时才给出确定的 signed delta。稳定节点 ID 优先；路径移动/重命名检测如果没有可靠身份应保守地表现为删除+新增，并说明限制。

## 11. CleanupPlan

```text
CleanupPlan
├─ id: CleanupPlanId
├─ created_at / recalculated_at
├─ source_scan_id
├─ status: draft | previewed | confirmed | executing | completed | partial | cancelled | failed
├─ policy_version / rule_set_version
├─ estimated_reclaimable_bytes
├─ retained_bytes
├─ requires_admin
├─ confirmation_nonce?
└─ items[]
```

计划必须绑定创建它的扫描/策略版本。确认后修改任何 item 都使旧确认失效并重新预演。`confirmation_nonce` 只用于防止 UI 重放，不是权限凭据。

M0 只有内存 Cleanup Basket 和 preview，不持久化、确认或执行状态。M3 的 draft/confirmation 仍只驻留
内存并在重启后失效；确认生成私有 `ValidatedRecycleOperation`，只有它能跨入回收站适配器。

## 12. CleanupItem

```text
CleanupItem
├─ id: CleanupItemId
├─ plan_id
├─ target_path
├─ expected_file_identity?
├─ operation: recycle_bin | clear_cache | official_uninstall | remove_portable_app
├─ application_id?
├─ category
├─ ownership_confidence?
├─ proposal_origin
├─ risk
├─ estimated_reclaimable_bytes
├─ retained_bytes
├─ recoverability
├─ requires_app_closed
├─ requires_admin
├─ recycle_bin_capability: supported | unsupported | unknown
├─ user_data_confirmed
├─ dependencies[]
└─ explanation
```

没有 `permanent_delete` operation。`recycle_bin_capability` 来自目标自身已打开 handle 所在卷，而不是前端
或路径字符串；M3 只有明确识别的 NTFS/exFAT 为 `supported`，其余和查询失败均在确认前 fail closed，执行
前再从 `DELETE` handle 复核。路径重叠的 selected item 不重复计算。系统路径、Blocked 风险、直接删除已
安装应用、未单独确认的用户数据和低置信度规则建议不能进入 executable preview。

## 13. OperationRecord

```text
OperationRecord
├─ id: OperationRecordId
├─ plan_id / item_id
├─ operation
├─ target_path (按隐私策略保存)
├─ started_at / finished_at?
├─ status: pending | running | succeeded | skipped | cancelled | partial | failed
├─ estimated_bytes
├─ observed_reclaimed_bytes?
├─ recoverability
├─ platform_error_code?
├─ error_category?
├─ sanitized_message?
├─ rescan_id?
└─ previous_record_id? (重试链)
```

日志逐项记录，计划状态由 item 结果汇总。一个失败不能把其他未执行项目写成成功。M3 实现只保存 opaque
plan/item ID、状态、稳定 outcome code、时间和复扫聚合；它刻意不保存 target path、文件名、文件内容、签名
私钥、完整环境或未经处理的命令行机密。

## 14. CleanupRule

```text
CleanupRule
├─ id / name
├─ schema_version
├─ category
├─ risk
├─ match.paths[]
├─ match.exclude_paths[]
├─ cleanup.requires_app_closed
├─ cleanup.send_to_recycle_bin
├─ cleanup.contains_user_data
├─ cleanup.requires_admin
├─ explanation.zh_CN / en_US
├─ impact.zh_CN / en_US
├─ tested_application_versions?
└─ provenance (repository commit / reviewer)
```

校验器拒绝未知路径变量、整个 AppData/UserProfile、递归或尾部宽泛通配符、已知项目目录、缺少双语解释/影响的规则。用户数据必须至少 High 风险并默认保留。解析、变量展开和匹配分阶段进行，每阶段都返回结构化错误。

## 15. SQLite 表设计草案

以下是逻辑表，不是 M0 已执行的 SQL：

| 表                              | 主键                                  | 关键外键/字段                                                 |
| ------------------------------- | ------------------------------------- | ------------------------------------------------------------- |
| `schema_migrations`             | `version`                             | `applied_at`, `checksum`                                      |
| `volumes`                       | `id` TEXT                             | guid, serial, fs, capacity, observed_at                       |
| `scans`                         | `id` INTEGER                          | `volume_id`, root, status, counters, timestamps               |
| `scan_issues`                   | `id` INTEGER                          | `scan_id`, node_id?, category, platform_code                  |
| `snapshots`                     | `id` INTEGER                          | `scan_id`, `volume_id`, captured_at, policy_version, complete |
| `snapshot_nodes`                | `(snapshot_id, node_id)`              | parent_id, path, sizes, counts, category, complete            |
| `snapshot_extension_aggregates` | `(snapshot_id, parent_id, extension)` | bytes, count                                                  |
| `cleanup_plans`                 | `id` TEXT                             | scan_id, status, versions, totals                             |
| `cleanup_items`                 | `id` TEXT                             | plan_id, path, operation, risk, confirmation flags            |
| `cleanup_dependencies`          | `(plan_id, item_id, depends_on_id)`   | dependency kind                                               |
| `operation_records`             | `id` TEXT                             | plan_id, item_id, status, times, result                       |
| `settings`                      | `key` TEXT                            | versioned JSON/value                                          |

路径可能不是合法 UTF-8。SQLite 层需要在 Windows 原生路径与展示/比较形式之间定义无损编码；在该方案验证前，不应把 lossy UTF-8 文本用于真实操作。SQLite INTEGER 是 signed 64-bit，`u64` 字节计数超过 `i64::MAX` 时必须验证范围、使用受控编码或拒绝持久化，不能静默溢出。

M4B application catalog、evidence 和 path mapping 是可重新生成的只读观察，只驻留在有界内存，不在 M4 新建
`installed_applications`、`application_artifacts` 或 `ownership_evidence` 表。若 M5 需要保存应用聚合，必须在完整
M4 验收后依据稳定协议另行规划 forward migration、隐私、retention 和离散 evidence 状态，不能沿用数值 score。

## 16. 索引草案

只为已定义查询建立索引：

- `scans(volume_id, started_at DESC)`：卷的最近扫描；
- `scan_issues(scan_id, category)`：错误摘要；
- `snapshots(volume_id, captured_at DESC)`：Timeline 列表；
- `snapshot_nodes(snapshot_id, parent_node_id)`：层级展开；
- `snapshot_nodes(snapshot_id, logical_size DESC)`：大节点阈值/排行；
- `snapshot_nodes(snapshot_id, category)`：类别过滤；
- `cleanup_items(plan_id)` 与 `operation_records(plan_id, started_at)`：预演和日志。

路径前缀查询不依赖朴素 `LIKE 'C:\foo%'`，因为边界、转义和大小写语义容易错误。层级查询优先 parent ID；搜索可在真实需求确认后评估 FTS，不在 M0 预建复杂索引。

## 17. 迁移策略

1. 数据库创建先建立 `schema_migrations(version, applied_at, checksum)`。
2. 每个发布版本包含顺序、不可变、带校验和的向前迁移。
3. 启动时在独占迁移事务中检查版本；失败回滚并保留原数据库。
4. 迁移前为用户提供可恢复备份策略；便携版同样适用。
5. 应用遇到更高 schema version 时只读/拒绝并给出清晰提示，不自动降级。
6. 大表变更使用新表复制、校验行数/约束、原子交换；不能假定迁移瞬时完成。
7. 领域算法版本（证据融合、快照策略、规则集）与 schema version 分开存储。算法变更可以触发可重算标记，而不伪装成磁盘变化。
8. 测试覆盖空库、逐版本升级、失败回滚、重复运行幂等性、磁盘满、损坏库和新版本库。

## 18. 保留与导出

默认保留策略在实现前由产品文档确认。删除快照只影响本地历史记录，不触发真实文件操作。导出内容需列出可能包含的路径、应用名和时间，并由用户选择目标；不自动上传。操作日志允许用户清除，但安全调查所需的信息与隐私之间需要透明说明。
