# M4B 应用归属查询重试取消（2026-10-29）

App Map 查询遇到后台忙碌时最多重试 100 次、每次间隔 100ms。此前取消必须等待重试间隔结束，且最后一次间隔中取消会错误显示超时。本次等待支持 AbortSignal：取消时清除定时器、移除监听并返回 `AbortError`；已发出的 IPC 调用返回失败时也优先报告已发生的取消。未取消时仍保留原来的重试次数、间隔和超时提示。

这不为 Tauri IPC 增加硬中断能力：请求已经发出时，客户端仍需等待该调用返回才能结束。后台取消和单 worker 限制仍由原有服务管理，本次不修改协议、来源、清理能力或界面样式。

Windows 11 中文版 x64，本轮验证：

- `pnpm.cmd exec vitest run src/lib/applicationCatalogClient.invoke.test.ts src/lib/applicationCatalogClient.test.ts --maxWorkers=2`（`apps/desktop`）：35 通过。包括首次和最后一次重试等待取消、已发出调用取消后返回失败、未取消的正常超时。
- `pnpm.cmd typecheck`、`pnpm.cmd lint`、`pnpm.cmd build`：通过；最后一次测试文件编辑后另对两个受影响文件运行 ESLint，通过。
- 最初误运行了一次未限制 worker 的 Vitest 命令，已中断，不计为通过。

测试使用模拟 IPC 和计时器；没有运行真实窗口关闭或原生调用阻塞故障注入，没有重跑全仓测试及完整设计/安全验收。M4B 仍未验收。
