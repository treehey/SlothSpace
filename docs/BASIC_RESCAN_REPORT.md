# 基础版当前范围重扫

2026-11-06，分支 `main`（预览版收口基线 `684bbdf`）。范围：当前完整完成扫描的根目录重扫，不扩展 M4 或清理能力。

## 实现

- 工作区显示“重新扫描”／`Rescan`。只在真实、完整完成的扫描中显示；扫描事件通道未就绪时禁用。新扫描沿用既有进度、取消、部分失败、终态恢复与结果投影。
- 前端请求只发送旧 `taskId` 与新 `attemptId`；原生 `RescanRequest` 拒绝多余字段。没有路径、卷或节点范围输入。启动前同步准备新尝试并清空旧投影、选择和清理篮子，避免新旧结果混用。调用失败不恢复旧数据冒充新结果，显示固定的重新选择范围提示。
- Rust 仅从当前完整扫描的私有候选索引和 handle 根锚点取得原根，no-follow 复核文件身份、重解析标记和最终位置。根发生变化、路径不可用、缺失身份、部分／取消／失败结果、旧任务或遗留 worker 均不能直接重扫，需要重新选择范围。
- 最多一个根预检 worker。许可随 worker 返回至请求处理函数，直到启动或失败才释放；请求等待被放弃时，仍在运行的 worker 持有许可直到退出。
- 预检返回后，在同一 registry 锁内核对来源任务并开始新扫描，拒绝复用旧 attempt ID；其他扫描若已替换原结果，旧请求失败。开始成功才退休旧扫描并失效实验 App Map 缓存。重复请求不能启动两个扫描。
- 预检通过后仍由现有扫描器重新授权和固定 no-follow 根句柄，不跳过扫描器的路径／身份／重解析保护。预检与重新授权之间存在读取时序窗口，因此不承诺文件系统快照一致性；也不从扫描结果生成文件修改授权。

## 设计与安全审阅

按 `slothspace-design-qa`、`slothspace-safety-audit` 与 React 组件检查核对本轮修改：按钮使用既有次要按钮样式和原生键盘行为；不增加动画、依赖、高频计算或独立全局监听。组件只订阅原始模式、状态、任务、语言与通道状态，交互时才读取其余 store；新尝试同步建立，可拒绝重复启动。

命令路径为工作区按钮 → 窄 IPC → 原扫描根观察 → 只读 Win32 元数据复核 → 现有 start_scan。无通用 Shell、注册表、提权、删除、移动或内容写接口。预检失败不会启动扫描；旧任务失效由原子 registry 接受检查保障。只复用完整扫描是当前保守限制，未假称部分扫描也支持重扫。

## 验证

- 真实 Windows 进程自建临时根测试覆盖原根身份／最终位置可用，错误身份与错误最终位置拒绝；旧来源、复用尝试和并发请求拒绝；成功后旧定位／重扫入口失效。
- 请求 JSON 拒绝 path 字段；前端测试覆盖仅发送 task/attempt、响应关联不一致拒绝、启动清空旧投影、新任务绑定、失败提示和非就绪通道。
- 默认桌面 Rust：49 通过、3 忽略；全功能桌面 Rust：116 通过、13 忽略；全功能 Clippy（`-D warnings`）通过。全仓前端：桌面 166 通过、2 项基准默认跳过，其他包 16 项通过。lint、typecheck、build、Prettier、Rust fmt、差异空白检查通过。Vite 主 chunk 501.70 kB，gzip 160.62 kB 的现存体积告警保留，没有调高阈值。

## 原生复验

- 实际默认 Tauri/WebView2 dev 应用，Windows 11 x64，1440×900 WebView；截图使用设备像素输出。原生窗口控制故障沿用前轮记录，维护者重新选择 `crates/fs-model` 建立首次扫描；未伪造扫描或路径授权。
- 初始 `scan-00000001` 完整完成，7 项、0 问题、逻辑大小 34,276 B。连续点击 3 次“重新扫描”，每次断言新 task/attempt、7 项、0 问题和相同逻辑大小；逐次调用上一任务的定位命令均被拒绝。无需再打开选择框。
- 重扫后选中 `Cargo.toml` 并定位，Windows Shell COM 只读查询确认 Explorer 的 SelectedItems 为该文件。随后浅色英文、减少动画开启，用 Tab 找到 `Rescan` 并 Enter 再次重扫；最终 `scan-00000005` 完整完成，7 项、0 问题、34,276 B。1440×900 无横向溢出，按钮未见裁切／重叠。截图 `output/basic-rescan-native-dark.png` 和 `output/basic-rescan-native-light-en.png` 已检查。
- 小目录的首次取消探测未建立取消状态：扫描在命令往返期间已经完成，测试据实失败，不把它记为取消通过。
- 为验证取消，在已选根的忽略目录 `output/` 下新建唯一进程自有目录，先写所有权标记，再生成 100 组、10,000 个零长度文件。通过真实扫描事件监听，在 preparing 事件时调用现有 cancelScan；点击重扫仍走实际 UI。最终截图显示 `Scan Cancelled`、615 项已观察、0 问题、65 ms，明确当前结果不完整且保留有界发现预览；没有伪装为完整树。该脚本验证原生命令取消，未声称已人工点击 UI 取消按钮。
- 临时事件监听在 finally 释放。截图 `output/basic-rescan-native-cancelled.png` 已检查；后续 CDP 会话不可用，未额外读取该轮 lingering worker 终态指标，不推断其值。原扫描引擎取消自动化继续通过。
- 自动审批以 `blocked by policy` 拦截递归清理。改为核对固定仓库范围、根目录属性、所有权标记、100 个组及每组 100 个预期零长度普通文件，再逐项非递归删除文件和空目录。确认 `ownershipVerified=true`、`verifiedFiles=10000`、`fixtureRemoved=true`。未删除真实用户内容，未绕过执行策略或寻求提权。
- 本轮定位／重扫受测链路通过，取消结果真实；B2 仍需补齐其他尺寸／DPI、完整语言与错误矩阵，不代表整盘性能、发行设计／安全门禁或安装包验收完成。取消／部分／失败结果当前需要重新选择范围，不提供直接重扫按钮。

## 重跑

```powershell
cargo test -p slothspace-desktop --no-default-features --lib -j 1 --quiet
cargo test -p slothspace-desktop --all-targets --all-features -j 1 --quiet
cargo clippy -p slothspace-desktop --all-targets --all-features -j 1 -- -D warnings
pnpm.cmd test
pnpm.cmd lint
pnpm.cmd typecheck
pnpm.cmd build
```
