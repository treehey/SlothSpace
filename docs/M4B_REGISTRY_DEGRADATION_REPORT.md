# M4B 注册表来源降级加固（2026-10-28）

本轮针对现有只读注册表映射的防御性缺口：`Unavailable` 视图理论上应为空，但如果适配器返回了状态与记录不一致的结果，旧映射仍会读取记录并可能生成应用归属。本次在映射边界保留来源状态，同时丢弃不可用视图的所有记录；它们不会触发路径复核、创建主体或减少 Unknown 数量。正常的 `Partial` 记录仍需路径和扫描身份复核，结果标记不完整，证据为弱。

任一视图已取消或请求已取消时，映射开始前直接退出；发布前再次检查取消。此检查不替代上层 generation 和 worker 的发布控制。没有新增 DTO、系统权限、写入、卸载、清理或进程控制入口。

## 验证

环境：Windows 11 中文版 10.0.26200 x64、PowerShell、debug，HEAD `73bb30b` 加已有未提交工作。

- `cargo test -p slothspace-desktop --features experimental-windows-app-ownership application_catalog_runtime -j 1`：21 通过、5 忽略；覆盖不可用视图携带记录、可用与不可用混合、部分来源及取消。
- `cargo clippy -p slothspace-desktop --all-targets --all-features -j 1 -- -D warnings`：通过。
- `rustfmt --edition 2021 --config skip_children=true --check apps/desktop/src-tauri/src/application_catalog_runtime.rs`：通过。
- 显式运行只读 `native_registry_to_scan_installed_sample_vertical_slice`：修正样本筛选后通过，101 个扫描节点、1 个匹配记录和 1 个唯一安装根，扫描及采集 871ms；仅为本机单次样本，不是性能或准确率保证。
- 显式运行只读 `native_installed_application_signature_service_chain`：通过，284 个节点、1 个主体、10 个候选、1 个本地策略接受。该测试不是 UI 端到端验证。

旧原生注册表测试连续两次失败：其自动选择的注册表项没有显示名称，而生产映射会跳过这类项。脱敏诊断显示扫描根存在且身份复核通过。测试样本选择已增加非空名称及来源可用条件，失败时仅输出聚合诊断，不输出路径或应用名。测试不修改真实注册表或应用。

## 安全与剩余范围

按 `slothspace-safety-audit` 检查本次来源状态到只读目录结果的边界：更改未增加状态改变入口，也未把归属结果接入 Cleanup Basket 或卸载。上述测试使用内存夹具或只读真实样本。完整 M4B 安全门槛仍为 **FAIL（范围未完成）**；本轮未进行完整原生矩阵、真实来源故障注入、可访问性或界面回归，也未运行全仓测试。完整 WP3/WP4、融合依赖、准确率与其余里程碑门槛不变。

## 四视图完整性传递（2026-11-04）

四个卸载注册表视图是共同的关键来源：如果其中一个视图部分完成或不可用，另一个视图读到的记录也无法证明没有来自缺失视图的冲突。映射现在将整体来源完整性传递给注册表主体和归属，保守标记信息不完整并将证据降为有限；不改变记录的路径验证、冲突判定或其他来源的采集。完整来源仍按既有规则判断。这是保守判断，不表示已经发现具体冲突。

- Rust 回归先在旧实现上失败，再通过修复；`cargo test -p slothspace-desktop --features experimental-windows-app-ownership --lib application_catalog_runtime -j 1 --quiet`：30 通过、7 忽略。
- `cargo clippy -p slothspace-desktop --all-targets --all-features -j 1 -- -D warnings`：通过。
- `pnpm.cmd --filter @slothspace/desktop exec vitest run src/components/AppMapView.test.tsx`：11 通过，覆盖主体的不完整标识和详情中的有限证据提示。
- `pnpm.cmd typecheck`：通过。
- Windows 11 10.0.26200 x64、debug、实验性应用归属特性：原生界面只读扫描已授权的 Chrome 安装目录，286 个节点、0 个扫描问题；HKLM-64 部分读取（3 项问题），Chrome 来源 HKLM-32 已读取。应用列表显示“信息不完整”，详情显示“来源信息不完整”和“证据：有限”。此为单机、单主题、单样本观察；截图未保存，不代表完整视觉或无障碍矩阵。
- 按 `slothspace-safety-audit` 定向复核：仅影响只读结果的完整性与证据强度，没有新增写入、清理或卸载能力。完整 M4B 设计及安全审查仍未完成，本次结果不构成里程碑通过。
