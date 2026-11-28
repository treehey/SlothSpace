# M2 Design QA — 原生关闭记录

> 结论：**PASS**
> 日期：2026-07-16
> 基线：`8abe06a`（M1）；M2 在本地关闭提交前完成本记录
> 设计方向：Quiet Studio / Spatial Instrument

## 环境与真实性边界

- Windows 11 家庭中文版 `10.0.26200`，x64；
- AMD Ryzen 9 7940HX（16C/32T），16,340,414,464 bytes RAM；
- NVIDIA RTX 4070 Laptop GPU + AMD Radeon 610M；
- WebView2 `150.0.4078.65`；
- 正式 Tauri release：
  `target-tauri-qa/release/SlothSpace.exe`，通过
  `pnpm.cmd exec tauri build --no-bundle` 构建并真实启动；
- 原生窗口主要为 `1440 × 900`，另覆盖 `1080 × 680` 和项目声明的
  `900 × 500` 最小窗口；
- 真实文件系统只读取用户明确选择的仓库 `docs/` 和
  `target/m2-native-qa-fixture`。测试夹具中的拒绝 ACL 只在证据捕获期间存在，完成后已移除并验证；
- 未删除、移动、回收、卸载、清理、提权或修改真实用户文件、应用、注册表。

## 设计方向比对

本轮按 Product Design 与仓库 `slothspace-design-qa` 复核，视觉目标不是复刻 macOS，而是把“苹果高级软件风”
转译为安静、精确、克制和连续的空间仪器：Treemap 占据最大连续区域，左右面板只承担导航与事实解释；
石墨深色与暖灰浅色共享同一几何和信息层级；苔藓绿只用于选择、焦点和本地可信状态；树懒标记退居导航层。
未引入玻璃卡片堆叠、传统电脑管家仪表盘、恐吓文案、卡通吉祥物或装饰性性能开销。

## 原生矩阵

| 页面 / 状态     | 主题 / 动效 | 尺寸 / DPI                      | 输入与结果                                                                                                     |
| --------------- | ----------- | ------------------------------- | -------------------------------------------------------------------------------------------------------------- |
| 启动页          | 深色、浅色  | 1440×900，900×500               | 品牌与只读边界清晰；最小窗口使用纵向滚动，无横向溢出。                                                         |
| 真实 Space Map  | 深色、浅色  | 1440×900                        | Treemap、树、面包屑、搜索、详情共享同一节点；逻辑/实际占用可区分。                                             |
| 真实 Space Map  | 深色        | 1080×680                        | 三栏重排、内部滚动、图例、状态栏和详情动作均可达。                                                             |
| 真实 Space Map  | 深色        | 900×500                         | 画布缩短但仍可操作；详情下置并可滚动；无横向溢出或 M3 写入口。                                                 |
| DPI             | 深色        | 原生 100/125/150/175%           | 布局、文本、Canvas 命中和焦点保持；175% 使用紧凑重排。                                                         |
| DPI 2 覆盖      | 深色        | WebView2 DPR 2，1440×900 CSS px | Canvas 后备缓冲和布局通过；截图 `m2-webview2-dpr-200.png`。当前显示器没有原生 200% 预设，故不伪称系统级 200%。 |
| 减少动画        | 深色、浅色  | 1440×900                        | 信息与焦点无损；空间形变和问题披露动效归零。                                                                   |
| 真实扫描中      | 深色        | 1440×900                        | UI Automation 捕获到“正在发现文件”、有界发现预览和取消入口；快速夹具在视觉截图前已终态。                       |
| 完整结果        | 浅色        | `docs/`                         | 19 项、0 问题、6 ms；文件选择与搜索定位保持身份一致。该值只描述受控观察。                                      |
| 链接未跟随      | 深色        | 1440×900、900×500               | 2,505 项、1 个重解析点问题；问题可用鼠标与 Enter 展开。                                                        |
| 权限拒绝 + 链接 | 深色        | 1440×900                        | 2,504 项、2 个问题、部分结果、实际占用不可用；未把不可读范围当成 0 B 或完整结果。                              |
| 等价列表        | 深色        | 1440×900                        | Canvas 可访问名称包含当前选择与键盘说明；等价列表可用 Enter 打开，暴露列表、页码、成员及分页按钮。             |
| 合成回归        | 深色        | 1440×900                        | App Map、Timeline、空 Cleanup Basket 与详情面板在正式 Tauri 中无新增溢出、遮挡或焦点阻塞；明确为 M0 合成预演。 |

## 发现并修复

1. 原生 `1080 × 680` 下外层 grid 会被内容最小高度撑开。已让工作区、侧栏和详情成为可收缩 grid 项，
   各自内部滚动，状态栏与图例不再被推出视口。
2. `900 × 500` 和高缩放下顶部工具、三栏和详情需要重排。已移除全局固定最小宽度，加入按宽度与高度
   共同触发的紧凑布局，并把 Tauri 最小窗口固定为经过原生验证的 `900 × 500`。
3. 辅助文字和元数据原先过密。已在既有 token 内提高桌面字号、面板留白与边界辨识度，没有用装饰阴影
   或玻璃效果换取层级。
4. Canvas resize 原先可能连续触发布局。已使用 `ResizeObserver` 与每帧合并；超过 240 个可见区域时关闭
   几何动画和渐变，420 逻辑平方像素以下项目确定性聚合。
5. 原生 `<details>/<summary>` 问题样例在 UI Automation 中无法可靠触发。已改为带
   `aria-expanded` / `aria-controls` 的显式按钮，保留 140 ms 克制展开，并在减少动画时立即切换；组件测试
   与正式 Tauri 鼠标/Enter 路径均通过。
6. 一次即时自动化截图出现黑色差分捕获伪影。该图未作为证据；所有最终截图均等待窗口稳定并用完整窗口
   捕获重新生成。

## 性能与降级证据

纯引擎 100k 产品策略基准：100,001 个可搜索节点、100,000 个布局输入，在 420 px² 聚合阈值下形成
1 个可见区域；布局 p50/p95 `64.812 / 77.305 ms`，本地搜索 p50/p95
`22.425 / 30.787 ms`，测试进程采样 RSS 高水位 `190,902,272 bytes`。

真实 WebView2 在 `Pathological · 1M` 逻辑夹具的 `Synthetic Scale Lab` 中绘制 129 个可见区域，连续运行
3 × 240 帧，并每三帧发送一次方向键：

- 帧间隔 p50 均为 `4.2 ms`，p95 为 `4.3–4.5 ms`，三轮均无 `>20 ms` 帧；
- 键盘事件同步分发 p95 为 `0.2–0.3 ms`；
- WebView2 DPR 2 的 240 帧覆盖为 p50/p95 `4.2 / 4.3 ms`；
- 含远程调试、Worker 与 1M 逻辑夹具的 7 进程树快照工作集为 `516,169,728 bytes`。

这些是当前 240 Hz 主机的观察值，不是跨设备 FPS 或内存承诺。原始数据与限制见：

- `benchmarks/results/m2/windows-vitest-engine-v2-20260716.json`
- `benchmarks/results/m2/windows-webview2-frame-v1-20260716.json`

## 无障碍与交互结论

- Canvas 暴露为有名称的图像，名称包含范围、可见区域数、当前选择与方向键/Enter/Backspace 说明；
- 等价列表与目录树使用真实按钮、列表和分页语义，不要求屏幕阅读器解析像素；
- 搜索、颜色模式、大小指标、筛选、减少动画、问题披露和辅助列表均有可访问名称与可见焦点；
- 选择状态同时使用轮廓、文字、详情和树选中状态，不只依靠颜色；
- 实际 Narrator 语音输出没有在自动化环境中录音验证；M2 以 Windows UI Automation 语义树和 keyboard-only
  实操关闭等价列表标准，M6 仍需在发布矩阵中进行人工听读抽查。

## 截图证据

- `output/product-design-m2-audit/01-start-100.jpg`
- `output/product-design-m2-audit/02-space-map-100.jpg`
- `output/product-design-m2-audit/03-space-map-175.png`
- `output/m2-native-dpi-125.png`
- `output/m2-native-dpi-150.png`
- `output/m2-webview2-dpr-200.png`
- `output/m2-native-space-map-1080x680-fixed.png`
- `output/m2-native-real-900x500.png`
- `output/m2-native-docs-scan-complete.png`
- `output/m2-native-docs-search-revealed.png`
- `output/m2-native-docs-reduced-motion-stable.png`
- `output/m2-native-fixture-issues-expanded.png`
- `output/m2-native-accessible-list.png`

> 开源卫生说明（2026-11-29）：上述原生窗口截图仅按像素边界裁除了窗口矩形外部的 Windows DWM 阴影边缘、宿主机设置背景与系统任务栏区域，应用标题栏、客户区与状态栏像素保持 1:1 原样未作任何修改。

## 未覆盖但不阻塞 M2 的组合

- Windows 10、原生系统 200% 缩放、不同显卡/显示器和高对比模式未在当前主机验证；
- 实际 Narrator/NVDA 语音、IME 组合与跨显示器实时 DPI 切换留给 M6 发布矩阵；
- 帧结果来自合成、进程自有数据；不外推为任意真实用户目录的“百万级流畅”承诺。

## 最终工程门

```text
pnpm.cmd lint                     PASS
pnpm.cmd typecheck                PASS
pnpm.cmd test                     PASS · 85 passed / 1 explicit benchmark skipped
pnpm.cmd build                    PASS
pnpm.cmd format:check             PASS
cargo fmt --all --check           PASS
cargo clippy ... -D warnings      PASS
cargo test --workspace --all-targets PASS · 84 passed
git diff --check                  PASS
Tauri release build/start         PASS
```

## 结论

M2 受影响的真实只读流程、深浅主题、减少动画、键盘、等价列表、异常披露、最小窗口、原生多档 DPI、
WebView2 DPR 2 和大规模降级均有可复现证据。真实模式没有 M3 状态变更能力。Product Design 与
`slothspace-design-qa` 结论均为 **PASS**。
