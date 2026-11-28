# 实验性语义 DTO V1

> 状态：M4A Experimental、默认脱敏、严格只读。完整诊断 DTO 与产品验证用 Summary/Details 查询均只在
> 显式 feature 下注册；本文不表示稳定 API、插件协议、M4B Windows 应用归属或完整 M4 已完成。

`apps/desktop/src-tauri/src/semantic_dto.rs` 定义一条独立的单向转换 seam：

```text
SemanticAnalysisOutcome (internal)
    -> ExperimentalSemanticDtoMapperV1 (validate + redact + aggregate)
    -> ExperimentalSemanticResponseV1 (full diagnostic projection)
    -> Storage Explanation Summary / subject Details (product-validation projection)
```

它不向 `ownership-engine`、Collector、规则、`ScanRegistry`、Cleanup Basket 或 `cleanup-engine` 提供反向转换。
完整诊断投影没有 React consumer；M4A 另有只读取 Summary/Details 的手写 TypeScript client 和 App Map 接线。
两种投影在默认 feature 集中都不注册，且都不能生成或接受操作能力。

## Envelope

每个 V1 输出都有固定的 `schemaVersion: 1`、`featureStatus: "experimental"`、`accessMode: "inform_only"` 与 `privacyMode: "redacted"`。这些值由单值 Rust 类型表示，mapper 不能输出 stable、actionable 或 unredacted 状态。

顶层还带有 scan-local `scanId`、由将来 debug-only 调用方显式提供的 RFC 3339 UTC `generatedAt`、ruleset/collector schema version，以及由 tagged enum 一起序列化的 `state` 和 `payload`。当前 mapper 不读时钟、不读文件系统，也不生成或接受操作能力。

`Ready` 只来自内部 `SemanticAnalysisOutcome::Ready`；它包含摘要、subject groups、semantic items、Unknown 摘要和无路径 scan issue count。`Unavailable` 明确携带空的 `semanticItems`，用于取消、partial、失败扫描、缺少节点或不支持 scope。`Failed` 只输出稳定错误码、通用说明、重试提示、可选 diagnostic ID 和 issue count；不输出 Rust debug 文本、backtrace、原始 Collector error 或路径。

## 展示模型与计量

每个 item 保留多个 subject reference、relation、data type、consequence、Unknown reason、shared、user-data、证据状态与 source scope。`actionBoundary` 在每一项仍是 `inform_only`。原始 `NodeId` 被 scan-local opaque item ID 替代；未认可的内部 subject ID 和 display name 也会被 opaque/generic 投影，而不会直接外泄。

`logicalBytes`、`associatedLogicalBytes` 与 `sharedLogicalBytes` 是十进制字符串，避免 JavaScript safe-integer 截断。它们来自已完成扫描的逻辑字节事实；group 的 associated 大小可以重叠，shared 大小也可以出现在多个 group 中。它们不是可释放空间、清理收益或磁盘总占用承诺，前端不得相加后作此类解释。

为支持这一展示级聚合，内部 `SemanticAnalysisReady` 只额外保留 scan-local `node_logical_bytes`。它不保留新的路径或动作信息，也不改变 M3 扫描、Cleanup Basket 或 Recycle Bin 行为。

## 默认路径脱敏

脱敏在 Rust mapper 内发生，前端永远不会先收到原始路径。`RedactedPathDtoV1` 只含：

- `displayPath`：如 `C:\\Users\\<user>\\<private>\\target`；
- `redactionLevel`：`user_segment_redacted`、`scope_redacted` 或 `fully_redacted`；
- `rootKind`：Windows user home、drive、UNC、long path 或 unknown；
- `stableScopeId`：仅对当前 scan 稳定的 opaque ID。

Windows 用户名、私人/公司项目名、UNC server/share、长路径原文、普通文件名和无法安全解释的路径都会隐藏。保留的尾部仅限受控结构标记，例如 `target`、`node_modules`、`Cargo.toml` 或 pnpm marker；没有“显示原始路径”模式，也没有 Release bypass。fixture 特意覆盖大小写、Unicode 用户名、UNC、长路径前缀和不同驱动器。

## 不公开的内部细节

DTO 不直接序列化 `SemanticAnalysisOutcome`、`SemanticObservation`、`SemanticAssignment`、`OwnershipEvidence`、`CollectedObservation`、`FileSystemNode` 或 `ScanRegistry`。它也不会暴露原始 evidence path、rule implementation/weight/score、内部 evidence ID、debug explanation、Collector error 或 `NodeId`。

证据 DTO 只保留稳定的状态、Unknown reason、公开 source scope、冲突/不完整标记和泛化说明。新增内部 enum member 需要显式 mapper 分支，因此不会无意改变 V1 JSON。

## 兼容性与 TypeScript 决定

当前 workspace 的 scan 协议是 Rust DTO + 手写 TypeScript 类型/运行时校验；没有稳定 schema generator，因此
M4A 沿用这一模式，没有建立第二套生成链。完整诊断 V1 fixture 仍是 Rust/JSON 契约来源；产品验证用
Summary/Details 则由 `storageExplanationClient.ts` 严格校验固定 envelope、state、ID 与分页字段，允许未知未来
字段并拒绝缺失或类型错误的必填字段。

V1 fixture 内字段名、enum JSON 字面量和语义不可重命名或复用。实验性状态不承诺未来 stable API；任何 schema 变更需要新版本而不是静默修改 V1。

## 开发专用诊断 command

Cargo feature `experimental-semantic-debug` 默认关闭。只有显式开启它的 debug/development 构建才会在 Tauri `invoke_handler` 注册：

```text
debug_get_experimental_semantic_v1
```

Release 默认 features 不包含它，因此 Release 二进制中既没有该函数模块，也没有 handler 注册。开发验证可使用：

```powershell
pnpm.cmd --filter @slothspace/desktop exec tauri dev --features experimental-semantic-debug
cargo test -p slothspace-desktop --features experimental-semantic-debug
```

关闭该入口只需不传 `--features experimental-semantic-debug`；它不是普通用户功能或稳定产品 API。

输入仅为 Tauri 的 `taskId` 字符串。它不接受路径、NodeId、规则 ID、privacy mode、原始路径开关、查询表达式或任何清理/操作参数。成功时输出严格就是本页定义的 `ExperimentalSemanticResponseV1`，不加内部 envelope；Tauri command error 则是独立的稳定 `{ code, message, retryable }`，绝不伪装成 semantic `failed` 状态。

调用流程固定为：

```text
validated taskId
  -> ScanRegistry short lock (exact task lookup + clone)
  -> lock released
  -> spawn_blocking(V1 mapper)
  -> Tauri serialization of redacted V1 response
```

它不会重新扫描、重新运行 Collector/规则、等待 sidecar、读取文件系统/注册表/环境变量、写入 SQLite、修改 registry、读取 Cleanup Basket、创建清理计划或执行任何操作。`generatedAt` 是 command 在内存中生成的 UTC 时间；mapper 本身仍不读时钟。

状态策略如下：

- 当前 completed scan 的 `Ready`、`Unavailable`、`Failed` 直接交给 V1 mapper；command 不补算。
- completed scan 尚在等待 background sidecar 时，registry 已保存 `Unavailable(NotStarted)`，因此返回 V1 `state: "unavailable"` 与 `reason: "analysis_not_started"`，不等待或轮询。
- 当前 active scan 返回 command error `semantic-scan-not-complete`；尚不存在的合法 ID 返回 `semantic-task-not-found`。
- 新 scan 开始会使前一个 completed task 进入 feature-gated、最多 32 个 ID 的无内容 stale 记录。请求这些 ID 返回 `semantic-task-stale`，不会返回当前 scan 数据；超过该有界记录窗口的旧 ID 安全地按 not-found 处理。
- mapper 前再次确认 `requested taskId == outcome.scan_id`；任何不一致返回 `semantic-task-id-mismatch`，不暴露结果。

该入口仍固定为 `experimental` / `inform_only` / `redacted`。即使只在本地开发使用，仍不能获得原始路径或内部 evidence。完整诊断 command 没有 React consumer、正式 TypeScript client 或稳定 DevTools API 承诺；M4A App Map 只消费下节更窄的 Summary/Details 投影。

受控 10k semantic-item 测量（debug test，2026-07-29）记录：registry lookup `<1 ms`、outcome clone `15 ms`、mapper `101 ms`、JSON serialization `290 ms`、JSON `9,181,870 bytes`。完整诊断结果仍没有分页，不适合作为产品 UI 载荷；M4A 因此使用摘要加按 subject 分页详情，而不是放宽脱敏或延长锁持有时间。

## 产品验证用 Summary/Details command

Cargo feature `experimental-storage-explanation` 默认关闭。显式开启时注册：

```text
get_experimental_storage_explanation_summary_v1
get_experimental_storage_explanation_subject_details_v1
```

Summary 只返回当前完成态扫描的主体聚合、状态和边界信息；Details 必须同时携带当前 `taskId`、合法
`subjectId` 以及有界 `offset`/`limit`，只返回该主体的分页脱敏项。两者复用诊断入口的短锁快照、任务隔离、
stale/not-found/active fail-closed 和后台 mapper 原则，不重新扫描、不运行操作、不访问注册表或 SQLite。

`apps/desktop/src/lib/storageExplanationClient.ts` 对未知 IPC 值执行运行时校验；
`apps/desktop/src/components/AppMapView.tsx` 只在 capability 明确可用且当前扫描完成时查询，并将结果标记为
`Experimental / Informational only / Redacted`。语义 unavailable/failed 不改变 Space Map，切换页面或查询详情
也不能改变 Cleanup Basket 的候选、草稿、计划或执行状态。

开发验证可显式运行：

```powershell
pnpm.cmd --filter @slothspace/desktop exec tauri dev --features experimental-storage-explanation
cargo test -p slothspace-desktop --features experimental-storage-explanation
```

该 feature 是 M4A 产品价值验证面，不是默认 Release 功能承诺。它不包含 Windows 应用证据、官方卸载、
清理建议、可释放空间或任何动作字段。

## Fixtures 与验证

固定 JSON 位于 `fixtures/ipc/semantic/v1/`，目前覆盖 pnpm、Cargo、mixed、shared、user data、Unknown、conflicting、incomplete、cancelled/partial/unsupported unavailable、collector failure、路径脱敏、`u64::MAX` byte 值、empty Ready 与 multi-subject assignment。它们由测试中的真实 internal outcome 经 `ExperimentalSemanticDtoMapperV1` 生成，并以反序列化后的 JSON 结构严格比较 mapper 输出；这样 Prettier 的空白格式化不会掩盖或制造协议变化。

```powershell
cargo test -p slothspace-desktop semantic_dto::tests
cargo test -p slothspace-desktop semantic_dto::tests::prints_real_mapper_json_for_fixture_review -- --ignored --nocapture
cargo test -p slothspace-desktop --features experimental-semantic-debug
cargo test -p slothspace-desktop --features experimental-semantic-debug reports_debug_semantic_mapping_and_serialization_cost_for_10k_items -- --ignored --nocapture
```

第二条仅为维护者审查 fixture 时的 test-only 输出工具，不写入真实文件系统，也不构成生产 command。测试还验证 round-trip、未知未来字段、默认 experimental/inform-only/redacted、不存在 delete/cleanup/uninstall/execute/confirm 字段、路径和内部规则细节不泄漏，以及 mapper 在 subject reference 或 InformOnly 不变量不满足时 fail closed。

## 明确不提供的能力

本协议不包含 `recommended_action`、`can_delete`、`safe_to_clean`、`cleanup_candidate`、`estimated_reclaimable_bytes`、删除、卸载、确认、执行或 Cleanup Basket ID。它可以说明 `requires_rebuild`、`requires_redownload`、`contains_user_data` 或 `unknown`，但这些解释始终是 `inform_only`，不能授权任何操作。
