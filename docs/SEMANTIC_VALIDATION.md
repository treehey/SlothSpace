# 核心价值验证：pnpm 与 Cargo 存储语义

> 状态：M4A Experimental、严格只读。规则版本：`dev-workflows-v1`；Collector schema：`scan-tree-context-v1`。

本文件记录 SlothSpace 在 M4A“核心价值验证”阶段的 pnpm / Rust-Cargo 语义边界。它已经接入真实 App Map
作为工作流 Storage Explanation，但不是 M4B Windows 应用索引、M4C 清理/卸载规则库或稳定公开协议；任何
输出都不授予文件操作许可。

## 当前数据管线

```text
Vec<FileSystemNode>
    ↓  ScannedTreeIndex（只建立结构、路径组件和完整性索引）
CollectedObservation + Vec<SemanticObservation>
    ↓  DevelopmentWorkflowRules
Vec<SemanticAssignment>（全部 InformOnly）
```

## M4A 完成态只读旁路（实验性）

核心价值验证支线已作为独立只读旁路接入 M3 的桌面扫描完成流程，并由 M4A 的 feature-gated App Map 消费；
它不是 M4B Windows 应用索引或 M4C 官方卸载实现。接线复用 `apps/desktop/src-tauri/src/scan_service.rs` 中已有的 `ScanRegistry`、task ID、
扫描事件、原始 `FileSystemNode` 保留和 M3 terminal；没有新建扫描 session、前端聚合器或 Tauri 事件协议。

```text
existing M3 ScanEvent::Node
    → ScanEventBatcher → ScanRegistry ActiveScan.candidates
existing M3 terminal
    → ScanRegistry CompletedScan.candidates + unchanged Space Map / Cleanup Basket
    └─ Completed only → background SemanticAnalysisInput clone
                            → ScanTreeSemanticCollector
                            → DevelopmentWorkflowRules
                            → scan-ID-bound SemanticAnalysisOutcome
                            → redacted Summary / subject Details DTO
                            → Experimental App Map (informational only)
```

`CompletedScan.candidates` 本来就为 M3 Cleanup Basket 保留完整原始节点；语义旁路只复制这一当前扫描的节点
集合，完成后即释放副本。`Cancelled`、`Partial` 和 `Failed` 不启动 collector 或规则，而是保留不含 assignment
的 `Unavailable`；collector 结构错误或 InformOnly 边界异常只形成 `Failed`，绝不改变原扫描 terminal、
Space Map 或 Cleanup Basket。

每个 `Ready` 结果保存相同的 scan/task ID、ruleset/collector schema 版本、subjects、observations、
`SemanticAssessment`、Unknown 摘要、无路径的 scan issue count 与 collector/rule 耗时。每一项 assessment 的
`ActionBoundary` 均为 `InformOnly`，写入 `ScanRegistry` 前会再次检查。新扫描在 `ScanRegistry::begin` 时清空
旧 completed result；后台任务只有在 task ID 仍是当前 completed scan 时才能回写，因此 scan A 的结果不能显示
或应用于 scan B。

语义结果没有到 `cleanup-engine`、`CleanupCandidate`、`CleanupPlan`、`ValidatedRecycleOperation` 或 Windows
Recycle Bin 适配器的转换。M3 原有候选项、预演、确认、回收站执行和复扫不读取它。M4A 只注册
feature-gated 的脱敏 Summary/Details 查询，并由手写 TypeScript validator 与 App Map 消费；查询不能接受路径、
规则或操作参数，也不能改变 Cleanup Basket。

实验性 V1 DTO 已形成独立 mapper、脱敏 JSON fixture、序列化测试、开发诊断入口和面向产品验证的分页
Summary/Details 投影。全部接口仍固定为 `experimental / inform_only / redacted`，默认 Release feature 不包含
它们。协议边界、fixture 和当前兼容性决定见[实验性语义 DTO V1](EXPERIMENTAL_SEMANTIC_IPC_V1.md)。

### 当前性能边界

语义只在原扫描 terminal 已发出、M3 完成态已保存后，通过独立 `spawn_blocking` 任务运行；不会阻塞扫描事件
发送或 Tauri 主线程。节点副本是为了不触碰同时服务 Cleanup Basket 的 M3 候选索引；下列内存数值仅是
`FileSystemNode` 结构体数组下界，不包括 `PathBuf`、名称、map 与 collector 索引的堆分配，不能写成产品内存
承诺。

Windows debug fixture 的显式测量（2026-07-19，debug test build，普通无 marker 文件、内存输入）为：

| complete nodes | collector |  rules | temporary node-clone struct lower bound |
| -------------: | --------: | -----: | --------------------------------------: |
|         10,000 |    316 ms | 102 ms |                                 2.88 MB |
|        100,000 |  2,582 ms | 483 ms |                                 28.8 MB |

运行该非默认测量：

```powershell
cargo test -p slothspace-desktop semantic_sidecar::tests::records_10k_and_100k_completed_scan_sidecar_costs -- --ignored --nocapture
```

这不是 M3 真实扫描吞吐、完整峰值内存或 UI 响应时间基准。M3 终态前后没有被此支线重新测量为可比较的原生
扫描性能报告；本次能证明的是语义工作发生在 terminal 通知之后，并已记录其独立的内存输入与计算成本。

Collector 与规则是两个不同的职责：

- `FileSystemNode` 是扫描器已给出的路径、`NodeId`、`parent_id`、节点类型、文件身份和 `ScanState` 等事实；`fs-model` 不包含 pnpm/Cargo 语义。
- `CollectedObservation` 是收集器记录的事实，例如 `ProjectManifestObserved`、`LockfileObserved`、`DependencyDirectoryObserved`、`BuildOutputDirectoryObserved`、`KnownRootObserved` 或不完整扫描。它不表示“属于某工具”“可以删除”或“安全缓存”。
- `SemanticObservation` 是传入规则的一项节点事实，加上相关项目上下文、已知根提示、完整性和相关 observation ID。
- 只有规则层输出 subject、relation、data type、consequence、证据状态、Unknown reason 和 `ActionBoundary::InformOnly`。

Collector 的接口只接收节点切片和 `CollectionContext`。其实现没有 `std::fs`、注册表、环境变量、`canonicalize`、符号链接解析或 manifest 内容读取的依赖；它也不会修改节点、目录或其他状态。

## 扫描树索引与路径规则

`ScannedTreeIndex` 在纯内存中构造 `node_by_id`、显式 parent/children 图、归一化路径索引、唯一 scan root 和每个节点的祖先完整性。节点输入顺序不作为语义依据，输出按稳定 ID 和路径顺序组织。

重复 NodeId、缺失 parent、非目录 parent、parent cycle、parent/path 组件冲突、归一化路径冲突、没有唯一 root 或 caller 指定的 scan root 不匹配，都会得到结构化 `ScanTreeCollectionError`，不会 panic 或以字符串前缀猜测祖先关系。

路径比较使用组件边界，不使用 `contains`。`CollectionContext.path_matching_policy` 明确选择 Windows ASCII 大小写不敏感（默认）或大小写敏感测试策略；原始 `PathBuf` 始终保留在观察中。marker 同时要求正确的文件/目录节点类型，因此不会把 `Cargo.toml.bak`、`pnpm-lock.yaml.old`、`my-target` 或 `node_modules_backup` 当作对应 marker。

未跟随的 reparse point 不能作为 parent，Collector 不会解析其目标或跨越它推断内部结构。

## 项目根识别与嵌套策略

### Node / pnpm

- 精确文件名 `package.json` 只产生 Node project candidate，不足以建立 pnpm 关系。
- 精确文件名 `pnpm-lock.yaml` 或 `pnpm-workspace.yaml` 才建立 pnpm 项目上下文；后者同时是 workspace marker。
- 精确目录 `node_modules` 只产生 dependency-directory observation；没有可靠 pnpm 祖先时规则仍返回 Unknown。
- 精确目录 `dist`、`build`、`.next` 只产生 build-output candidate；没有项目上下文时不产生 pnpm 结论。
- `src` 只在已经存在可靠项目根时成为 source-tree candidate；这不是用户数据或清理结论。

### Rust / Cargo

- 精确文件 `Cargo.toml` 建立 Cargo 项目上下文；`Cargo.lock` 会被记录，但单独存在时不会建立根。
- 精确目录 `target` 只在可靠 Cargo 祖先下由规则解释为 build output；项目外同名目录保持 Unknown。
- `Cargo.toml` 内容完全不读取，因此本阶段不能解析 workspace members、package name、target-dir 或任意 manifest 配置。

Collector 为每个节点保留所有显式祖先项目上下文，按“最近可靠根”优先。规则以最近根确定主要 marker 证据，但 `node_modules` 与 `target` 会对所有可靠的嵌套/外层上下文保留额外关联，不以 workspace 覆盖内层 package。仅凭文件名无法确定所有 monorepo members，因此没有可证明的上下文必须保持 Unknown。

## caller-provided known root

`CollectionContext` 可携带 `known_pnpm_store_roots` 与 `known_cargo_home_roots`。每个 `KnownRootHint` 都带有 `caller_provided` 或 `fixture_provided` 来源，且只在其路径**精确匹配**已扫描目录时覆盖后代节点。

Collector 不读取 `PNPM_HOME`、`CARGO_HOME`、注册表或配置文件，也不会仅根据名为 `pnpm`、`cargo`、`.store` 或 `.cargo` 的目录猜测全局根。共享关系也不是由“同一扫描树出现多个项目”推断：只有 caller/fixture 显式给同一 known root 列出两个可靠项目根关联时，规则才会产生 `shared_by`。

## 不完整扫描的传播

`AccessDenied`、`LinkNotFollowed`、`Disappeared`、`ChangedDuringScan`、`DescendantIncomplete` 与 `Incomplete(_)` 会从节点及其已证明的祖先链传播到 contextual observation。具体导致降级的 NodeId 与 Unknown reason 都被保留。

- 无法访问一个子树不等于 marker 不存在；Collector 不会从缺席得出强否定。
- marker 本身不完整时可以形成不完整上下文，但规则结果必须是 `incomplete_scan` / Unknown，而不是 strong。
- 权限不足、未跟随链接和不完整输入不能产生 strong 语义结果。
- 输入图本身无效时停止收集并返回结构化错误，避免“保守但实际上错误”的路径关联。

## 夹具与质量门

规则层仍保留 23 个 `rules_only` 合成案例，用于验证已经提供的上下文如何被解释。新增的 `pipeline_fixtures` 有 22 个纯内存端到端案例，输入是完整 `Vec<FileSystemNode>`，而非手工构造规则证据，覆盖：

- 单项目 pnpm、workspace 两 package、嵌套 pnpm、Node/Cargo 混合树；
- package.json 无 pnpm marker、项目外 node_modules、相似 lockfile 和相似目录/manifest 名称；
- caller-provided 和 shared pnpm store；
- 单 Cargo 项目、项目内/外 target、Cargo.lock 无 manifest、caller-provided 和 shared Cargo registry；
- 权限拒绝 marker、未跟随链接、乱序节点；
- 缺失 parent、冲突路径和无任何 marker 的普通树。

每个案例声明必需/禁止 observation、必需/禁止 assignment、期望 evidence status 与 Unknown reason、strong 是否允许、是否必须 Unknown 以及 `InformOnly` 边界。收集器还在每个有效案例中比较重复收集与反向输入，验证幂等和输入顺序无关。

添加扫描树 fixture 时：

1. 在 `crates/ownership-engine/src/pipeline_fixtures.rs` 用 `FixtureTree` 构造完整节点、明确 parent 和 scan state；不要预填 `ProjectContext` 或 `SemanticFact`。
2. 给 `ScanTreePipelineTruth` 写出正向**和禁止**观察/assignment，并将不确定布局保持 Unknown。
3. 若需 known root，只能构造来源明确的 `KnownRootHint`；需要共享时显式列出可靠项目根关联。
4. 先让端到端质量门通过，再考虑扩大规则范围；新规则仍必须为 `InformOnly`。

运行：

```powershell
cargo test -p ownership-engine
cargo run -p ownership-engine --bin semantic_quality_report
cargo clippy -p ownership-engine --all-targets --all-features -- -D warnings
```

报告分为 `rules_only` 与 `scan_tree_pipeline`。后者输出案例数、observation/assignment 数、fixture observation coverage、期望 precision、false marker/root、权限/链接/不完整 strong、普通 target/node_modules 误判、乱序失败、重复 observation、可操作的 user/Unknown、禁止建议和失败用例。所有安全计数必须为零，任一门失败会使 binary 以非零状态退出。

这些数字只说明**版本化合成夹具**没有回归：不是用户真实目录的准确率、召回率、性能、可恢复性或安全承诺。Unknown 比例不是越低越好；在 marker 缺失、不完整或布局不受支持时，保守 Unknown 正是预期结果。

## Real scan pipeline（Windows 验证层）

`semantic-validation` 是一个 `publish = false` 的轻量 workspace package。它同时依赖 `scan-core`、`windows-integration` 和 `ownership-engine`，但三者都不反向依赖它：

```text
WindowsReadOnlyScanSource → ScanEngine → FileSystemNode events
    → semantic-validation adapter → ScanTreeSemanticCollector → rules
```

这保留了 `scan-core` 不依赖 ownership-engine、ownership-engine 不执行真实扫描、Tauri 不承载验证逻辑的边界。该层的临时目录由当前测试进程在系统临时目录下创建，带随机 nonce 和精确 ownership marker；删除前会重新验证临时根、名称和 marker。它绝不扫描仓库根、Home、AppData、实际 Cargo home、pnpm store 或任何开发者目录。

`SemanticPipelineOutcome` 保留 scan terminal、scan issue、原始节点、collector observation、rule assessment、collector error、三个阶段耗时和 schema/version。原始节点不会被修改；若 terminal 不是 `Completed`，适配层仅向 Collector 传入一个终态降级视图。取消后可能缺少 root 或完整 parent 图，此时 Collector 的结构错误被保留，且不会回退为猜测性语义。

当前 real fixture 使用 Windows 的真实只读扫描器验证：pnpm 项目及构建/源码、普通 Node 项目、pnpm workspace 中的嵌套 package、Cargo 项目、普通 target、同根混合 Node/Cargo、nested Node project、fixture-provided shared pnpm store 与 Cargo registry、十一个文件名/节点类型欺骗项，以及一个 2,048 个生成源文件的中等夹具。所有文件内容均由夹具写入固定字节；语义层不读取或解析它们。

取消使用真实 owned fixture：收到第一个 `Node` 事件后协作取消，不用超大目录、sleep 或竞态。权限不足和未跟随链接使用 `scan-core` 的确定性 `ReadOnlyScanSource` 合成输入，因为本阶段不修改 ACL、不要求管理员权限、也不依赖 symlink 权限。当前没有可靠的“扫描中真实文件变化”注入器；不会用随机删除制造 flaky 测试，该项仍是后续缺口。

终态策略刻意保守：`Partial`、`Cancelled` 和 `Failed` 不保留 strong semantic result，即使个别节点可能在终态前被扫描。已完整但被取消前独立成立的结果在本阶段也不保留为语义结论；这是验证期的 fail-closed 选择，不是未来 UI 策略承诺。

运行三层组合报告：

```powershell
cargo test -p semantic-validation
cargo run -p semantic-validation --bin semantic_quality_report
cargo clippy -p semantic-validation --all-targets --all-features -- -D warnings
```

该报告额外输出 `real_scan_pipeline` 的节点/observation/assignment 数、各阶段耗时、真实输入顺序不变性、重复扫描语义一致性、重复 observation/assignment、取消/权限/链接强结论、普通 target/node_modules 误判、known-root provenance 与所有 `InformOnly` 违规。仅 Windows 运行真实层；非 Windows 组合 binary 会明确标记为平台跳过，不能代表 real scan 覆盖。

新增 real fixture 时，应只在 `crates/semantic-validation/src/real_scan.rs` 的 owned root 下创建目录或固定内容，增加路径和 node-type 真值，并复用 `ScanEngine<WindowsReadOnlyScanSource>`。不得将真实扫描、临时目录写入、环境发现或 manifest 解析加入 `scan-core`、`ownership-engine`、桌面 UI 或 Cleanup Basket。

## 当前不能被理解为

- 自动发现所有 pnpm store、Cargo home、Node/Rust 项目或全部 monorepo；
- 读取真实开发环境、manifest 内容、环境变量、注册表、链接目标或文件内容；
- 对任意 `node_modules`、`target`、`.cargo` 或名称相近路径作可靠归属；
- 可以安全清理、删除、卸载、加入 Cleanup Basket 或授予任何操作许可；
- Docker、WSL、npm、Yarn、Python、Gradle、稳定公开 UI/IPC、SQLite 或 Timeline 支持。
- 已支持真实用户开发环境、全部项目形态、真实准确率 100%、公开发布或安全清理。
