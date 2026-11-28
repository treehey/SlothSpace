# M4B 未知来源状态降级（2026-10-29）

前端摘要校验原先对未知 catalog/source 状态直接拒绝整个摘要，与 M4B 的未知枚举保守降级要求不一致。本次将有界、非空且不含控制字符的未知 catalog 状态映射为 `unavailable`；未知来源状态映射为 `unavailable`，若原整体状态为 `ready` 则降为 `partial`。已知状态保持原值，输入不被修改。非字符串、空值、超长或含控制字符的状态仍按协议错误拒绝。

该处理只影响只读显示，不增加归属、文件访问、清理或卸载权限，也不变更其他字段的严格校验。来源详情沿用现有“暂不可用”文案，已验证记录仍可显示；不会把未知来源显示为“已读取”。

Windows 11 中文版 x64，本轮检查：

- `pnpm.cmd exec vitest run src/lib/applicationCatalogClient.test.ts src/lib/applicationCatalogClient.invoke.test.ts src/components/AppMapView.test.tsx --maxWorkers=2`（`apps/desktop`）：46 项通过。涵盖未知和畸形状态、整体状态降级、输入不变及组件可见状态。
- `pnpm.cmd typecheck`、`pnpm.cmd lint`、`pnpm.cmd build`：通过；构建包含最终组件测试外的生产代码。

组件验证使用 jsdom 和夹具；本轮未启动真实 Tauri 窗口、未做完整主题/DPI/读屏检查或全仓测试。完整 M4B 设计与安全验收仍未完成；未知状态兼容不代表冻结 DTO 或来源矩阵完成。
