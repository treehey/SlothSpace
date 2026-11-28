# SlothSpace UI 精修与状态复核（2026-10-20）

## 方向与范围

模式：**Operate**。用户确认“专业桌面工具：清晰、紧凑、少装饰”，保留绿灰品牌、Windows 系统字体、
Treemap 中心与现有功能。主要任务仍是选择范围、理解占用和判断依据；不是网站式展示，也不新增清理能力。

使用 `impeccable` 的 distill / polish / harden 原则，以及仓库 `slothspace-design-qa`。
多个 TSX 改动另按 React best-practices 检查 hooks、异步清理、类型与可访问名称；未增加依赖、`any` 或新执行端口。

参考用户指定的两份一手规范：

- [Material Design 3 — States](https://m3.material.io/foundations/interaction/states/overview)：状态表达交互进程，
  选中可与悬停/焦点组合，组件间应一致，不能只靠单一视觉信号。本页通过真实浏览器读取 JavaScript 渲染内容。
- [Apple HIG — Accessibility](https://developer.apple.com/design/human-interface-guidelines/accessibility)：熟悉且一致的交互、
  对比度、多通道状态、键盘访问和减少动画。借用可访问性原则，不把 Windows 应用换成 Apple 平台样式。

基线 HEAD `73bb30b`，工作区包含此前未提交的 M4B 实现。本轮只增加前端样式、呈现、相关测试和本报告；
没有改动 Rust、IPC 协议、清理确认策略、规则或 capability，没有修改用户所有的 `fixtures/application-ownership/`。
未提交、推送或发布。

## 实际改动

- 启动页改为对齐的磁盘行，容量/剩余空间可横向比较；取消首个卷的伪选中样式，仍通过原有 opaque volume ID 启动。
- 移除启动页背景光晕、重复 Logo、玻璃卡片和展示式入场动画；保留只读说明、禁用原因、错误与取消反馈。
- 统一 Windows 字体、等宽数字、绿灰中性色、细分隔线与小圆角；主操作保留强调色，减少装饰性阴影和胶囊。
- 工作区导航使用持续下划线表达当前页；详情中的逻辑/实际占用不再各占一张卡片，减少层层套框。
- App Map 去掉占位字母图标、重复概览和三栏说明卡；将实验/只读/脱敏标记移至标题后的说明行，未隐藏限制。
- 部分来源、Unknown、冲突、内容未分类、关联大小不是可释放空间等信息保留；错误移至主阅读区且只有一个 alert。
- 安装记录的选中边界与 hover 背景区分；标题有完整文本提示和可访问名称，列表状态仍使用 `aria-pressed`。
- 详情区增加键盘焦点和语义区域，必要消息单独用 status/alert；不再将整个应用列表置于 live region 内。
- M4A 保留独立只读结果与数据含义；没有扫描时明确提示，扫描移除时清除旧 loading 状态。
- 修复 900×500 英文工作区详情按钮被挤出窗口：详情改为两列、按钮纵向排列，内容区独立滚动。
- 减少弹跳与位移动效，保留 reduced-motion；高对比模式下选中与键盘焦点仍用不同粗细轮廓表达。
- Cleanup Basket 仅调整标题辅助说明的位置和共享样式，不改变确认、风险或任何执行流程。

## 状态对应

| 状态               | 本轮表达与约束                                                            |
| ------------------ | ------------------------------------------------------------------------- |
| Enabled / Disabled | 使用真实 button disabled 语义；卷不可用、通道未就绪、取消未退出等原因保留 |
| Hover              | 中性背景/前景反馈，不以浮起和发光表达可点击                               |
| Focus              | 独立可见轮廓；summary、详情滚动区和标准控件均可定位                       |
| Pressed            | 短暂表面变化，不覆盖持续选中边界                                          |
| Selected           | 持续边界或导航下划线，并保留 aria-current / aria-pressed                  |
| Loading / Partial  | 播报必要状态；部分来源不伪装成功，不改既有 Unknown 或证据强度             |
| Error / Empty      | 不同标题/说明；错误不阻止空间地图，空态明确需要真实完成扫描               |

## 验证

通过：

```text
pnpm.cmd lint
pnpm.cmd typecheck
pnpm.cmd --filter @slothspace/desktop exec vitest run --maxWorkers=2
pnpm.cmd build
cargo build -p slothspace-desktop --features experimental-windows-app-ownership,experimental-storage-explanation -j 1
git diff --check
```

- Desktop：**127 passed、1 skipped**。新增卷行绑定/未知容量、错误落点/语义区域、M4A 实验只读边界回归。
- 修改文件的定向 Prettier 检查通过；未整理全仓既有格式差异，也不宣称全仓 format gate 已关闭。
- Impeccable detector 按要求只运行一次，对修改目标报告 1 项 advisory：既有弹跳 easing。
  已将该 token 改为不超调的 ease-out；没有反复跑检测器或无界视觉微调。
- 本轮没有 Rust 源码改动，因此未重跑全部 Rust tests 或任何真实回收站/卸载测试；原生 debug build 成功。

原生环境：Windows 11 家庭版中文版 10.0.26200 x64，debug Tauri / WebView2，通过 localhost CDP 连接。
原始 WebView 为 1440×900、DPR 1.25；900×500、reduced-motion 和 forced-colors 是 WebView 仿真，
不是外层原生窗口 resize、Windows 系统 DPI、系统高对比或 Narrator 验收。

执行一轮合并观察、一次修复批次和一次最终确认。最终重新启动的 SlothSpace 宿主中验证：

- 深浅启动页、Space Map、英文 900×500 工作区、合成 Timeline、合成 Cleanup Basket 空态；
- App Map 无扫描、真实 Rust 拒绝伪造前端完成态、UI 夹具的有证据/Partial/Unknown/冲突状态；
- 来源按钮 Tab 顺序正确，选中不因焦点移动而变化；详情区域 PageDown 实际滚动约 233.6 CSS px；
- 键盘焦点、选中、风险文字与 forced-colors 仿真下均可辨认；App Map 未出现删除/卸载/加入清理按钮；
- 受测页面无根级横向溢出，无 pageerror。控制台仅有 Motion 对 reduced-motion 的开发提示。

对比度是读取当前 WebView 的主题 token 后计算的限定组合，不代表整个应用所有文字和图表均已通过：

| 组合                 |    深色 |    浅色 |
| -------------------- | ------: | ------: |
| 正文 / surface       | 13.61:1 | 15.04:1 |
| 次要文字 / surface-2 |  7.01:1 |  5.33:1 |
| 三级文字 / surface-3 |  5.11:1 |  4.65:1 |
| 主按钮文字 / accent  |  6.71:1 |  6.73:1 |

曾有一条合并“关闭旧宿主并重启”的终端命令被策略拒绝。随后只读检查确认没有旧 SlothSpace 进程，
使用不包含终止操作、仅对子进程设置调试环境的独立启动成功，完成最终原生确认；没有终止无关进程或修改全局环境。

### 数据与截图边界

启动页截图使用明示 `UI Fixture` 的内存卷数据；Space Map / Timeline / Basket 使用仓库合成数据。
App Map 正常与冲突画面来自测试 WebView 内的前端模块网络 mock，名称带 `UI 夹具`。
它不修改 Rust scan registry、注册表、文件、IPC capability 或产品源码；不算真实 Windows 归属的端到端正例。
真实 Rust 拒绝伪造扫描的检查在未 mock 时运行。测试结束移除前端 mock 并重新加载。

截图目录：`output/playwright/ui-refinement/`。重点文件：

- `before-start-dark.png`、`before-space-dark.png`：修改前原生界面；
- `start-dark.png`、`start-light-900.png`：磁盘列表；
- `space-dark.png`、`space-light.png`、`space-light-en-900.png`：空间地图与小窗口修复；
- `app-map-empty-dark.png`、`app-map-rejected-light-900.png`：空与错误；
- `app-map-fixture-dark.png`、`app-map-fixture-light-900.png`、`app-map-fixture-conflict-900.png`：明确 UI 夹具；
- `app-map-forced-colors-900.png`：forced-colors 仿真；
- `basket-empty-dark.png`、`timeline-synthetic-dark.png`：合成模式一致性。

## 剩余边界

本轮受测 UI 样本通过；**完整设计验收仍未通过**：Windows 10、实际 100/150/200% DPI、系统文字放大、
Narrator/辅助技术、完整中英文与真实 App Map 正例/运行状态矩阵、真实 Native Basket 全状态尚未补齐。
没有运行 Apple Accessibility Inspector，也不声称符合所有 Material/HIG/WCAG 要求。
M4B/M4C/M5 的既有阶段门槛不变，本轮不能作为 M4B 或发布验收关闭依据。
