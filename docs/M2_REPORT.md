# SlothSpace M2 验收报告

> 里程碑：M2 — 完整 Space Map
> 日期：2026-07-16
> 基线：`8abe06a`（M1）
> 结论：**PASS；完成本地关闭提交后可以规划 M3，但本报告不启动 M3**

## 1. 产品完成情况

M2 已把 M1 的真实 Windows 只读扫描终态接入完整文件探索体验。用户可以明确选择磁盘或目录，并在
Treemap、目录树、面包屑、搜索结果和详情之间用同一节点身份浏览。逻辑大小与实际占用明确分开；
权限拒绝、未跟随重解析点、取消、部分结果、无效 Unicode 展示和数据变化不会被伪装成完整结果。

真实模式仍严格只读：没有 App Map 归属判断、Cleanup Basket 执行、回收站、删除、移动、卸载、注册表、
快照持久化或提权能力。M0 中相应页面只作为带明确标记的确定性合成预演保留。

## 2. 主要实现

### 2.1 真实完整层级

- 将 M1 增量节点索引校验为唯一根、无重复 ID、父类型有效且无环的完整 `FileNode` 层级；
- 扫描中仅显示最多 512 个非目录项的有界发现预览，终态校验后才替换为完整层级；
- 保存 exact 十进制 `u64` 文本，布局时用 `BigInt` 归一化，避免大小与排序精度回退；
- 保留权限、链接、变化、元数据不可用和部分后代状态，并把不完整性传播到目录汇总。

### 2.2 Space Map 探索

- 目录树、Treemap、面包屑、后退/前进、搜索、筛选、排序与详情共享 `FileNode.id`；
- 支持逻辑/实际占用切换，未知实际占用时禁用并解释，而不是显示虚假 `0 B`；
- 支持类型/时间着色且不改变几何，搜索激活后同步当前范围、选择与详情；
- 支持空间方向键、Enter 钻取、Backspace 返回、框选/多选和分页等价列表；
- 聚合保留确定性 ID 和完整成员 ID；极小、0 B 和聚合成员仍可从辅助列表访问。

### 2.3 Worker 与性能策略

- 布局、索引和搜索进入版本化 Web Worker 协议；过期 revision 结果不会覆盖新状态；
- `ResizeObserver` 更新按动画帧合并，Canvas 按 DPR（上限 2）调整后备缓冲；
- 420 逻辑平方像素以下项目进入确定性聚合；超过 240 个可见区域时关闭渐变与几何动画；
- 等价列表每页 100 项，搜索结果上限 200，完整节点仍保留在索引中。

### 2.4 视觉与无障碍

- 落地 Quiet Studio / Spatial Instrument：石墨深色、暖灰浅色、克制苔藓焦点，Treemap 为视觉核心；
- 原生覆盖深色、浅色、减少动画、键盘、真实异常状态、900×500/1080×680/1440×900 和多档 DPI；
- Canvas 暴露范围、区域数、当前选择和快捷键说明；辅助列表暴露列表、成员、页码与分页按钮；
- 问题样例改为显式 `aria-expanded` / `aria-controls` 按钮，鼠标与 Enter 均可可靠展开。

## 3. 架构与重要决策

| 决策                             | 结果                                                                  |
| -------------------------------- | --------------------------------------------------------------------- |
| Rust 继续拥有扫描与 Windows 边界 | M2 没有新增状态变更命令或任意路径能力。                               |
| React 只表达用户意图和只读探索   | 安全判断没有复制到前端；真实模式隐藏 M3+ 页面与动作。                 |
| 纯引擎 + Worker + Canvas 分层    | 布局/聚合可确定性测试，Worker 可丢弃陈旧结果，Canvas 只绘制展示数据。 |
| exact size 与绘制权重分离        | `u64` 文本不经 JS Number 丢失，几何只使用有限归一化值。               |
| 聚合不成为清理目标               | aggregate 只保存成员身份；选择会展开为真实成员 ID。                   |
| 显式降级而非性能宣传             | 阈值、保留通道和真实基准均可审计，不声称“百万级流畅”。                |

详细设计见 `M2_PLAN.md`、`M2_DESIGN_DIRECTION.md`、`M2_VISUAL_SPEC.md` 和
`M2_DESIGN_QA.md`。

## 4. 主要文件变更

- `apps/desktop/src/store/realScan.ts`：完整真实层级、预览与终态状态；
- `apps/desktop/src/store/appStore.ts`：focus/selection/history/filters/metric 状态；
- `apps/desktop/src/lib/explorerWorkerProtocol.ts`、`explorerWorkerClient.ts`、`workers/explorer.worker.ts`：
  Worker 协议、搜索、布局、revision 与取消；
- `apps/desktop/src/lib/explorerPerformancePolicy.ts`：聚合、渲染和列表阈值；
- `apps/desktop/src/components/Workspace.tsx`、`DirectorySidebar.tsx`、`TreemapCanvas.tsx`、
  `DetailsPanel.tsx`：完整 Space Map 交互与只读边界；
- `packages/treemap-engine/src/index.ts`：exact size、确定性聚合/布局、culling、命中与空间邻接；
- `packages/shared-types/src/index.ts`：M2 DTO 与 exact 字段；
- `apps/desktop/src/styles.css`、`src-tauri/tauri.conf.json`：主题、响应式、最小窗口与动效；
- `benchmarks/scripts/m2-webview2-frame.ps1`、`benchmarks/results/m2/`：可重复引擎与原生记录；
- `docs/M2_*`：计划、视觉规范、设计 QA 与本报告。

## 5. 测试与验证

最终工作区运行并保持通过：

```text
pnpm.cmd lint
pnpm.cmd typecheck
pnpm.cmd test
pnpm.cmd build
pnpm.cmd format:check
cargo fmt --all --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-targets
git diff --check
pnpm.cmd exec tauri build --no-bundle
```

最终结果为：TypeScript/React workspace `85 passed`，另有 `1` 个只在显式环境变量下运行的 benchmark
测试正常跳过；Rust workspace `84 passed`；Lint、Typecheck、Build、Prettier、rustfmt、Clippy
`-D warnings`、`git diff --check` 和正式 Tauri release 构建均通过。

M2 新增或扩展的测试面包括：

- 完整层级、深树、精确大小、权限/链接/部分状态与有界预览；
- Treemap 布局、聚合稳定 ID/成员、几何、culling、命中与空间邻接；
- Worker 协议、陈旧结果、索引、Unicode/类型/时间搜索和结果上限；
- 树/画布/面包屑/搜索/详情身份一致性、历史、多选和键盘；
- 实际占用不可用、真实模式负向能力、问题披露与等价列表；
- 深浅主题、减少动画、响应式和 Tauri release 原生启动。

显式性能命令：

```text
$env:M2_BENCHMARK='1'; pnpm.cmd --filter @slothspace/desktop exec vitest run src/lib/explorer.benchmark.test.ts --reporter=verbose
powershell.exe -NoProfile -ExecutionPolicy Bypass -File benchmarks/scripts/m2-webview2-frame.ps1 -Port 9222 -FrameCount 240
```

## 6. Benchmark 摘要

| 场景               | 结果                                                                                       |
| ------------------ | ------------------------------------------------------------------------------------------ |
| 10k 无聚合布局压力 | 10,000 个可见区域；布局 p50/p95 `30.103 / 36.741 ms`。                                     |
| 100k 产品策略      | 100,001 个索引节点；布局 p50/p95 `64.812 / 77.305 ms`；搜索 p50/p95 `22.425 / 30.787 ms`。 |
| 测试进程内存       | 100k 场景采样 RSS 高水位 `190,902,272 bytes`。                                             |
| 原生 WebView2      | 1M 逻辑夹具、129 可见区域、3×240 帧；帧间隔 p95 `4.3–4.5 ms`，键盘分发 p95 `0.2–0.3 ms`。  |
| DPR 2              | 240 帧；帧间隔 p50/p95 `4.2 / 4.3 ms`。                                                    |
| 原生进程树快照     | 7 进程，工作集 `516,169,728 bytes`；包含远程调试、Worker 和 1M 逻辑夹具。                  |

原始记录、硬件、样本和限制见 `benchmarks/results/m2/README.md`。这些结果不能外推为跨设备 FPS、
真实目录扫描速度或峰值内存承诺。

## 7. 设计与安全审查

- Product Design：**PASS**。视觉方向保持克制、现代、以 Treemap 为中心；没有 macOS 外壳仿制、电脑管家
  语言或装饰性动画。
- `slothspace-design-qa`：**PASS**。主题、动效、尺寸、DPI、键盘、异常、等价列表和大规模降级均有证据。
- M2 没有触发状态变更边界，不要求 `slothspace-safety-audit` 作为里程碑门；仍复核了 Tauri 能力与真实模式
  负向 UI，未发现删除、移动、回收站、卸载、注册表或提权入口。

## 8. 截图

- `output/m2-native-docs-scan-complete.png`
- `output/m2-native-docs-search-revealed.png`
- `output/m2-native-docs-reduced-motion-stable.png`
- `output/m2-native-real-900x500.png`
- `output/m2-native-fixture-issues-expanded.png`
- `output/m2-native-accessible-list.png`
- `output/m2-webview2-dpr-200.png`
- `output/product-design-m2-audit/01-start-100.jpg`
- `output/product-design-m2-audit/02-space-map-100.jpg`
- `output/product-design-m2-audit/03-space-map-175.png`

> 开源卫生说明（2026-11-29）：上述原生窗口截图已按应用窗口外框裁除窗口外的宿主机背景与任务栏边缘，窗口内部像素保持 1:1 原样。

## 9. 已知限制

- 当前主机只验证 Windows 11；Windows 10 留到 M6 发布矩阵；
- 当前显示器原生缩放预设最高 175%；200% 使用 WebView2 DPR 2 视觉与帧覆盖，未冒充系统级 200%；
- 未录音验证 Narrator/NVDA 语音；Windows UI Automation 语义树和 keyboard-only 等价列表已通过；
- WebView2 帧结果来自逻辑合成数据和有界可见拓扑，不表示一百万个 Canvas 矩形；
- M2 不包含 Cleanup Basket、真实 App Map、Timeline 持久化或任何清理执行；
- 未生成安装包或便携版，这些属于 M6。

## 10. 验收结论

M2 的功能、测试、原生设计、无障碍等价通道、性能记录、文档和只读安全边界全部满足当前里程碑标准。
本地 M2 关闭提交完成后，可以进入 M3 的独立规划；不得把 M0 合成 Cleanup Basket 当作 M3 已实现能力。
