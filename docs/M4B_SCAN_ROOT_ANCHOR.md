# M4B 扫描根路径与任务绑定（2026-11-01）

扫描源原本在开始时已经从 Windows 句柄获取授权根目录的最终路径，但 App Map 在扫描结束后只保留
用户选择的路径。上一轮改为区分目录大小写后，如果用户选择的大小写与 Windows 返回的真实目录大小写
不同，即便是同一目录也可能无法关联。

最初版本把扫描源的根句柄最终路径和文件身份复制为 Rust-only、不可序列化的内存锚点，不继续持有该句柄。2026-11-04 后续复核发现路径重新打开存在竞态，锚点改为保留扫描时的只读根句柄，供逐级相对检查使用；当前限制与验证见 [WP2 报告](./M4B_REGISTRY_SLICE_REPORT.md#扫描范围内的失效安装记录)。
只有扫描成功结束、无未退出 worker，且记录的唯一扫描根与锚点的原始请求路径、文件身份、类型及完整
状态一致时，扫描服务才将锚点保留到当前完成态任务。App Map 一次取得该任务的节点和锚点，以锚点
中的最终根加扫描节点相对路径构造预期位置，再核对 live no-follow 句柄的最终路径与文件身份。
新扫描开始时旧任务及锚点一起退休，发布结果前仍由原有任务/世代检查阻止旧结果回写。

后续来源佐证也改用该锚点推导的扫描文件最终路径比较 App Paths、快捷方式和进程目标。锚点随当前
Rust 内存 catalog 一同保留并在世代失效时清除，不序列化。来源目标自身若与预期最终路径的目录或文件
大小写不同，仍不关联，以免大小写敏感目录中的相邻文件被当作同一对象。

没有可信锚点、扫描不完整、节点超过现有 100,000 上限或状态不可用时，App Map 不发布归属结果。
锚点的 Debug 输出已脱敏，不进入 DTO、日志或数据库；它不授予清理权限，也不证明规则根来源、文件
内容、归属准确性或文件系统竞态已经完全解决。后续按需签名验证也使用同一任务锚点构造预期最终路径，
见 [签名根锚点验证](./M4B_SIGNATURE_ROOT_ANCHOR.md)。应用归属对于其他路径别名或目录组件变化仍会
保守降级。

## 验证

Windows 11 build 26200 x64，PowerShell，debug 构建：

- `cargo test -p windows-integration --all-targets -j 1 --quiet`：189 passed、15 ignored；
  包含锚点来源、身份不符、越界及失败后清除。部分既有符号链接测试缺权限时自行跳过。
- `cargo test -p windows-integration root_anchor_retains_handle_spelling_when_user_selected_root_differs_in_case -j 1 -- --nocapture`：
  本机自有临时目录的大小写别名正例通过，没有触发跳过；不证明大小写敏感 NTFS 的全部情况。
- `cargo test -p slothspace-desktop --features experimental-app-map --lib source_evidence_uses_handle_root_spelling_for_selected_alias -j 1 -- --nocapture`：
  自有临时目录中的扫描根别名、模拟注册表位置及 App Paths 关联通过；来源目标使用不一致的大小写时
  不调用文件身份复核。本机未触发测试的别名不可用跳过。
- `cargo test -p slothspace-desktop --features experimental-app-map --lib -j 1 --quiet`：
  96 passed、10 ignored；含自有临时根的任务完成、错误任务、未完成状态及新扫描退休测试。
- `cargo test -p slothspace-desktop --lib -j 1 --quiet`：默认功能集 53 passed、2 ignored。
- `cargo clippy -p slothspace-desktop -p windows-integration --all-targets --all-features -j 1 -- -D warnings`：通过。
- 显式只读运行现有 Windows 原生样本：注册表关联 99 节点、1 个根，1,920ms；
  含进程/App Paths/快捷方式的样本 1,954 节点、各 1 条佐证，2,246ms；签名服务链 282 节点、
  1 个本地策略接受结果，2,003ms；MSIX 样本 230 节点、1 个包安装根，1,868ms。样本只输出汇总，
  不代表所有 Windows 版本、设备或应用，且不是通过 UI 完整操作的证据。
- 尝试启动 `computer-use` 的 `@oai/sky` 窗口控制，两次初始化均报告“failed to write kernel assets：
  系统找不到指定的路径 (os error 3)”；备用 `cua.getState()` 同样失败。本轮未启动或操作窗口，
  未获得真实 UI→扫描→App Map 截图或端到端结果，不能将自动化来源测试替代它。

按 `slothspace-safety-audit` 进行局部检查：来源仅为现有只读扫描源，锚点不进入清理/卸载路径；
失败和任务过期不制造归属。尚未完成真实大小写敏感 NTFS、扫描后并发替换、文件系统过滤驱动、完整
UI 流程及跨版本矩阵验证。完整 M4B 设计与安全审查仍未完成，此记录不构成验收 PASS。

## 原生界面定向复验（2026-11-04）

在提交 `1e4887f` 的工作树上，Windows 11 家庭版中文版 10.0.26200 x64，使用 PowerShell 运行
`pnpm.cmd --filter @slothspace/desktop exec tauri dev --features 'experimental-windows-app-ownership,experimental-storage-explanation'`。
实际 Tauri debug 窗口以中文、深色主题运行；截图中窗口约 1442 × 931 像素，DPI 未记录。使用用户先前
选定的 Chrome 安装目录进行只读验证，未执行清理或卸载。

- Windows 文件夹选择器 → 真实扫描 → Space Map：界面显示完成，284 个项目、0 个问题，显示耗时 29 ms；
  该时间只描述当次机器与样本，不是性能承诺。
- 应用分布显示 1 条 Google Chrome 安装记录，列出注册表、App Paths 和开始菜单缓存目标证据；
  安装位置关联逻辑大小为 514.32 MiB，证据为中等、内容类型未知，并明确说明不等于可释放空间。
- 对扫描中的 `chrome.exe` 发起按需签名查询，界面显示“本地策略接受（未检查吊销）”和证书组织
  Google LLC。结果只描述该文件查询时的本地验证，不证明整个应用可信或可以删除。
- 这是对当前普通安装目录的正例回归，不验证根路径大小写别名、并发替换、失败分支或其他 Windows 环境。
  交互主要通过鼠标；未覆盖键盘导航、浅色主题、其他窗口尺寸、DPI 和减少动画。界面截图仅在本次
  自动化会话中检查，未保存到 `output/`，因此不是完整可复现的视觉证据。

本次只是 `slothspace-design-qa` 的定向原生流程检查，完整 M4B 设计与安全门禁仍未通过；WP3/WP4、
规则与融合、准确率和原生矩阵仍须按计划完成。

## Catalog 发布时的世代校验（2026-11-04）

服务此前检查当前任务 ID 与正在运行的世代，但没有验证返回 catalog 自带的世代字段。受控测试构造同一扫描 ID、不同世代的结果时，旧实现会接受并缓存。现在发布时要求结果中的规范十进制世代与活动世代完全相同；不匹配时拒绝并保留空缓存，匹配结果仍可发布。这是边界加固：正常采集器本身已使用活动世代，本测试没有证明真实运行中发生过串线。

Windows 11 10.0.26200 x64：`cargo test -p slothspace-desktop --features experimental-windows-app-ownership --lib application_catalog_service -j 1 --quiet` 为 14 通过、1 忽略；`cargo clippy -p slothspace-desktop --all-targets --all-features -j 1 -- -D warnings` 通过。定向安全复核未发现新增文件或清理操作；完整 M4B 安全与设计验收仍未完成。
