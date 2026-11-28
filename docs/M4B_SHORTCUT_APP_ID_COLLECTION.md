# M4B 快捷方式应用 ID 受限采集（2026-10-29）

> 后续优化：目标和 ID 改为单个复核 handle 读取，新基准见 [单句柄报告](./M4B_SHORTCUT_SINGLE_HANDLE_REPORT.md)。下文保留此前两次打开实现及当时的测量记录。

固定的当前用户和公共开始菜单来源现可读取快捷方式中的 AppUserModel.ID，并在同一身份复核的只读句柄上尝试读取该快捷方式的缓存目标。两者是原始来源观察，不证明应用归属；当前应用目录不会消费 ID、不会把它送入 DTO 或日志，也不会据此建立主体、分类或清理权限。ID 和目标仅存于本次 Rust 内存观察中，取消时丢弃；切勿把它们解释为经过验证的应用身份。

不读取参数、图标、其他属性值或无关 ExtraData 内容，仅跳过它们。单个文件上限 1 MiB，属性块上限 64 KiB，数据块、存储和属性均有固定计数限制。源文件由 no-follow 只读 handle、扫描 FileIdentity 和最终路径复核；不允许写/删除共享。两个内容读取共用来源 8 MiB 总字节和 3 秒协作预算、4 KiB 单次读取上限及原有单 worker；两次打开的缓存目标和身份观察各自独立复核，不跨句柄假定它们是同一版本。固定错误分类仅计数，不输出路径或 ID。部分、无属性和错误不产生归属；源状态仍为 Partial。

## 验证

Windows 11 中文版 10.0.26200 x64、debug：

- `cargo test -p windows-integration application_catalog::shortcuts -j 1`：22 通过、2 忽略（随后新增的单独原生采集测试另行通过）；包括取消丢弃观察、恶意长度和不读取参数/其他值。
- `cargo test -p windows-integration native_owned_app_id_collection_keeps_same_handle_target_and_file_unchanged -j 1 -- --nocapture`：通过。仅使用带所有权标记的临时目录和人工构造的二进制快捷方式，验证同句柄 ID/目标、读取前后字节不变和预算。
- `cargo test -p windows-integration native_start_menu_cached_target_smoke -j 1 -- --ignored --nocapture`：通过。本机当前用户/公共来源分别采集 14/25 个可解析 ID，其中 10/21 个包含同句柄缓存目标；仅聚合数据，未输出具体 ID 或路径。119 个缓存目标，耗时 350ms；不是识别准确率或性能保证。
- `cargo test -p windows-integration native_owned_shortcut_collection_benchmark -j 1 -- --ignored --nocapture --test-threads=1`：通过。100 个夹具的 5 次中位数 101899µs；5,000 个夹具 5 次均在约 3 秒协作预算处停止，分别尝试 3086–3159 个链接；来源明确为部分完成。中位数 3001149µs，取消样本在第 2500 次读取触发，返回约 1334µs。样本不含真实应用 ID，进程峰值内存不是独立采集器峰值，不作为普遍性能承诺。
- `cargo test -p slothspace-desktop --features experimental-windows-app-ownership application_catalog_runtime -j 1`：21 通过、5 忽略；`cargo clippy --workspace --all-targets --all-features -j 1 -- -D warnings`：通过。
- `cargo test --workspace --all-targets --all-features -j 1 --quiet`：404 通过、20 忽略、0 失败。

按 `slothspace-safety-audit` 追踪固定来源 → 只读身份复核 → 有界选择性读取 → Rust-only 观察，未新增 Tauri 命令、系统写入或 Cleanup Basket 转换。ID 可能包含个人信息，绝不作为匿名数据；本次不展示、不记录、不持久化。测试使用模拟及进程自有临时根，真实开始菜单只读。完整 M4B 安全与设计门禁仍为 **FAIL（验收范围未完成）**。

剩余：真实 Windows 生成的受控 AUMID fixture 与完整格式/失败矩阵、真实阻塞和其他 Windows 环境、单次打开优化和 5,000 项完整覆盖的评估、完整 WP3 Resolve 与 no-UI 契约。跨来源融合仍受 WP2/WP3/WP4/WP6 完成依赖约束；未执行真实 UI 端到端或完整设计 QA。
