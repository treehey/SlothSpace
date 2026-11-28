# 基础 Preview 扫描管道性能记录

日期：2026-11-06（Asia/Shanghai）。基线 `01f2041`，分支 `main`。本轮修复扫描期间的事件放大和重复预览计算，未改变目录枚举、路径保护、大小聚合、取消或清理权限。

## 复现与修复

1. 扫描核心每完成一个目录／chunk 就发送进度。桌面 batcher 原先每次进度都冲刷待发节点，导致小目录密集时文件批次被打碎。固定时钟回归中 1,000 次同阶段进度产生 1,000 个 IPC envelope，修复后为 1 个。同阶段最多每 100 ms 转发一次；阶段变化立即发送，首节点、节点／问题的大小和延迟上限及唯一终态保留。
2. 发现预览最多保留最先发现的 512 项。填满后原先仍对相同的 512 项排序、汇总、重建对象和索引，导致每个后续批次触发无意义的布局输入变化。现在只更新遗漏数量并保留预览对象；所有后续节点仍进入完整索引，终态仍校验并投影完整目录树。未满预览的纯目录批次也不重建预览。

先运行回归观察失败，再修复：Rust 固定时钟断言 `1000 != 1`；前端发现预览对象身份断言失败。新增测试还验证 100 ms 边界、阶段立即切换、节点数量、连续序号、终态位置，以及预览之外节点仍进入完整终态树。

## 测量条件

- Windows 11 x64，NTFS；Rust 1.98.1，Node 22.18.0，Vitest 3.2.7。
- 下表是本机组件基准，基线与修复使用同一生成器、100,000 个模拟文件、4 次迭代。第 0 次作为预热，后 3 次列为样本；常规测试不运行测量项。
- 前端测量实际 `reduceRealScanEvent`，包括 DTO 构造、节点入库与发现预览更新；没有 DOM、React、WebView、JSON 解析、终态排序或物理磁盘 I/O。分别模拟每批 10 项和完整 256 项。
- Rust 测量实际 batcher、扫描 registry 和 JSON 序列化；debug 构建，每 10 个节点附一条进度。没有 Tauri/WebView 投递和文件 I/O，不把它称为端到端扫描基准。
- 测量时未同时运行编译或另一项基准；OS 缓存未清空，没有真实冷缓存或整盘对照。最初与编译重叠的前端样本已排除，下面使用单独重跑的数据。

| 指标                      | 修复前 3 个样本                | 修复后 3 个样本                | 说明                                              |
| ------------------------- | ------------------------------ | ------------------------------ | ------------------------------------------------- |
| 前端接收，10 项／批，ms   | 3971.328 / 3889.791 / 3898.787 | 92.482 / 96.418 / 85.977       | 中位数 3898.787 → 92.482 ms，组件耗时下降约 97.6% |
| 前端接收，256 项／批，ms  | 206.169 / 206.393 / 192.768    | 66.813 / 67.022 / 65.216       | 中位数 206.169 → 66.813 ms                        |
| Rust 管道总时间，ms       | 3976 / 3983 / 3977             | 3715 / 3800 / 4652             | 尾样本波动大，不宣称该管道稳定提速                |
| Rust 管道发出 envelope 数 | 20002 / 20002 / 20002          | 460 / 458 / 470                | 约减少 97.7%；实际数量随 100 ms 时间窗口变化      |
| Rust JSON 总字节数        | 40996188 / 40996188 / 40996188 | 36357568 / 36357504 / 36360714 | 节点保留，主要移除冗余进度和重复批次包装          |

原始预热值：前端 10 项／批为 4067.637 → 93.691 ms，256 项／批为 204.605 → 57.039 ms；Rust 为 3986 → 3761 ms，envelope 为 20002 → 463。原始本机日志在忽略目录 `output/scan-performance/`。

另运行既有原生 Windows 扫描基准：`m1_scan_benchmark --release --profile medium --samples 3 --warmups 1`，进程自建 10,000 项 NTFS 目录、4 workers、256 项 chunk。三个扫描样本为 83.0991 / 78.9529 / 78.3323 ms，中位数 78.9529 ms；0 issues、0 lingering workers、终态唯一，取消响应 0.8372 ms，所有权标记复核后临时根已移除。该程序绕过桌面/UI 管道，**仅用于区分枚举和接收成本；不是这次修改带来的提速结果**。其首次 release 编译 5 分 23 秒与临时数据生成时间均不计入扫描耗时。

## 重跑命令

```powershell
# 定向回归
cargo test -p slothspace-desktop --lib --no-default-features batcher_ -- --nocapture
pnpm.cmd --filter @slothspace/desktop exec vitest run src/store/realScan.test.ts

# 显式测量，按顺序单独运行；首轮作为预热
cargo test -p slothspace-desktop --lib --no-default-features scan_event_pipeline_benchmark -- --ignored --nocapture
$env:SLOTHSPACE_SCAN_BENCHMARK='1'
pnpm.cmd --filter @slothspace/desktop exec vitest run src/store/realScan.test.ts -t 'measures scan ingestion'
Remove-Item Env:SLOTHSPACE_SCAN_BENCHMARK

# 进程自建临时根，只读原生枚举与取消基准
cargo run -p slothspace-desktop --example m1_scan_benchmark --release -- --profile medium --samples 3 --warmups 1
```

## 检查与剩余范围

- 定向 batcher 测试 4 项通过；前端 reducer（含显式基准）18 项通过。
- 全仓前端测试：桌面 158 项通过、2 项基准默认跳过；其他包 16 项通过。
- `cargo test -p slothspace-desktop --all-targets --all-features -j 1 --quiet`：114 通过、13 忽略；`--no-default-features --all-targets`：46 通过、3 忽略。两种构建的桌面 Clippy（`-D warnings`）均通过。前端 lint/typecheck/build、`pnpm.cmd format:check`、`cargo fmt --all --check` 和 `git diff --check` 通过。lint 首次发现显式基准输出的 `no-console` 警告，给该单行测量输出加说明后重跑通过。
- 安全边界代码审阅：未增加命令、特权、路径输入或文件写能力；节点与问题不被采样丢弃，终态仍带最终计数。未修改 Windows no-follow、身份和路径复核。该窄修改不替代发行安全审查。
- 本轮未复测完整原生 UI、整盘扫描、不同磁盘／冷缓存、DPI／主题／辅助技术矩阵；未完成发行设计 QA。不能由组件数据推出“整盘快 42 倍”，也不能宣称扫描耗时或发行验收已达标。
- 下一步在 B2 原生体验验收中测量真实目录的扫描至可交互时间；如仍慢，再区分物理 I/O、事件解析和终态投影成本。继续使用[基础版交付清单](./BASIC_RELEASE_PLAN.md)，不引入 MFT/USN 或新的 M4 功能。

---

## 第二轮：大卷内存爆炸与 UI 卡顿根因修复（2026-11-19）

日期：2026-11-19（Asia/Shanghai）。基线 `2f49bcf`，分支 `main`。在 0.1.0 Preview Release 便携包实测扫描本机 618 GiB 真实 `D:` 卷（约 228.7 万项）时，发现 P0 发行阻断问题：17.6 s（约 69.9 万项）时总工作集内存飙升至 **~6.9 GB**（`SlothSpace.exe 2,974.2 MB + msedgewebview2.exe 3,903.8 MB`），触发 Windows `RADAR_PRE_LEAK_64` 事件，且 WebView2 主线程完全卡死（截图 20s 超时、取消按钮 5s 超时、稳态占用 4.8–5.8 GB 不释放）。

### 根因与架构修复

1. **消除百万节点无背压 IPC 洪泛与渲染端多副本膨胀**：
   - 新增紧凑无损只读树索引 `[scan_tree.rs](../apps/desktop/src-tauri/src/scan_tree.rs)`，在 Rust 侧使用连续 `Vec<CompactNode>` + 连续 UTF-16 `Vec<u16>` 名称缓冲区 + 预排序 CSR 子节点数组保留全量节点（按需沿父链重建路径，彻底消除每节点重复存储完整 `PathBuf` 及 `BTreeMap` 锁争用）。
   - `ScanEventBatcher::new_indexed` 仅流式推送前 `512` 个预览文件（最多 2 批）与前 `256` 条问题样例，以及 `100 ms` 节流的进度事件；扫描期对 `ScanRegistry` 零逐节点加锁，确保 `cancel_scan` 与 `get_scan_status` 始终瞬时响应。
   - 终态（`treeMode: "indexed"`）后，前端立即清空预览 `nodeIndex`，通过两条严格只读、禁止路径入参（`deny_unknown_fields`）的内存查询命令 `get_scan_scope`（按需分页子项、祖先链、次级嵌套预览与省略项精确汇总）与 `search_scan_nodes`（全量 Rust 索引搜索，返回前 200 项）驱动空间地图、目录树与搜索，不再将百万节点 `structuredClone` 至 Web Worker。
2. **修复前端每批次重复触发 Worker 索引/布局与 O(N) 悬停查找**：
   - 将 `Workspace.tsx` 的 `searchSourceKey` 改为跟随 `livePreviewRevision` / `treeRevision`，预览满 512 项后不再反复重建 Worker 索引与 Treemap 布局。
   - `appStore.ts`（`realScanStoreUpdate`）、`Workspace.tsx` 与 `DirectorySidebar.tsx` 全面切换至 O(1) `nodeMap` 与 O(depth) `findPathByIdFromMap`。
3. **优化 `fs-model` 聚合与 `scan-core` 枚举峰值内存**：
   - `[crates/fs-model/src/aggregate.rs](../crates/fs-model/src/aggregate.rs)` 预先识别出现 ≥ 2 次的 `FileIdentity` 硬链接候选，单次出现的普通文件直接折叠至父目录累加器，消除百万级每文件 `HashMap` 分配。
   - `[crates/scan-core/src/engine.rs](../crates/scan-core/src/engine.rs)` 将全局 `observed_paths: HashSet<PathBuf>` 替换为按活跃目录释放的 `seen_children`，取消全节点 `index_by_id` 哈希表，并在发出叶子文件/重解析点后即时移交其 `path`/`name`/`extension` 所有权。

### 实测对照

1. **Release 便携版真实 `D:` 卷端到端实测**（Windows 11 x64，NTFS，`2,287,352` 观察项、`11,249` 条权限/重解析问题、`618.54 GiB`；原始日志 `output/release/verify/scan-d-fixed.log`，不清空 OS 缓存，不做跨机器或冷缓存速度承诺）：
   - **扫描 17.6–17.8 s 对比**：修复前约 69.9 万项时 `SlothSpace.exe 2,974.2 MB + WebView2 3,903.8 MB`（总 `6,878 MB`，UI 冻结）；修复后约 102.2 万项时 `SlothSpace.exe 576.4 MB + WebView2 554.2 MB`（总 `1,130.7 MB`，`54 帧 / 400 ms`，最大帧间隔 `9 ms`）。
   - **中途取消（约 34 万项时点击模态框「取消扫描」）**：修复前 5s 超时失败；修复后 **`469.4 ms`** 切换至「扫描已取消」，`SlothSpace.exe` 工作集立即从 `256.8 MB` 回落至 `44.7 MB`。
   - **完整 228.7 万项扫描完成**：总耗时 `49,159 ms`；扫描期峰值 `SlothSpace.exe 1,161.0 MB`、汇总完成后立降至稳态 **`476.2 MB`**；`WebView2` 全程恒定在 `548–599 MB` 不随文件数增长；扫描期 UI 稳态保持 `53–54 帧 / 400 ms`（最大帧间隔 `8–9 ms`）。
   - **交互与搜索**：钻取 `D:\ > <workspace>`（`105.25 GiB`）即时响应；`Ctrl+K` 搜索 `package.json` 跨 228.7 万项命中 `17,770` 条（返回前 200 条）耗时 `803.5 ms`，点击结果成功跨层跳转至目标子项目目录（名称已脱敏）并展示详情。
   - **泄漏事件核查**：Windows Application 日志近 15 分钟内 `RADAR_PRE_LEAK` 计数为 **`0`**；`pageErrors` 为空。
2. **进程自建隔离 NTFS 基准重跑**（`cargo run -p slothspace-desktop --example m1_scan_benchmark --release -- --profile medium --samples 3 --warmups 1`，10,000 项、4 workers、256 chunk，未清空 OS 缓存）：
   - 3 个样本：`37.5271 / 39.0819 / 38.3202 ms`（中位数 **`38.3202 ms`**，较此前 `78.9529 ms` 显著下降）；采样峰值工作集 `10.5 MB`（中位数）；取消响应 `0.7771 ms`（至终态 `0.6202 ms`）；`0` issues、`0` lingering workers，所有权标记校验后临时夹具已清理。
