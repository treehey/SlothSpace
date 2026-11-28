# M4B 快捷方式单句柄采集（2026-10-29）

开始菜单快捷方式的缓存目标与应用 ID 原先由两个独立的只读 handle 采集，身份路径上还重复解析目标，导致 5,000 项样本触及 3 秒协作预算。本轮每个快捷方式只打开、复核一次：从同一 handle 分别解析缓存目标和 ID，并分别记录结果。目标不可用时 ID 仍可观察；ID 畸形时不丢弃已经读取的有效缓存目标。该 ID 仍仅在 Rust 侧作为未信任来源观察，不参与归属、DTO、日志或清理。

固定的 3 秒协作、8 MiB 来源字节、4 KiB 单次读取和单 worker 约束不变；失败和取消仍保守处理，不读取参数及其他属性值。同一文件独占写/删除共享限制与 no-follow、FileIdentity、最终路径核验不变。由于打开失败现在只报告一次，来源问题事件数可能与旧实现不同；事件数不是唯一文件数。

## 验证

Windows 11 中文版 10.0.26200 x64、debug：

- `cargo test -p windows-integration application_catalog::shortcuts -j 1`：23 通过、2 忽略；随后新增的 `native_target_and_app_id_fail_independently_on_the_same_handle` 单独通过。使用有标记的进程自有临时根，检查字段独立失败、ID 和目标绑定及文件未改变。
- `cargo test -p windows-integration native_start_menu_cached_target_smoke -j 1 -- --ignored --nocapture`：真实开始菜单只读样本通过，119 个目标、39 个 ID、31 个带同句柄目标，来源仍为 Partial；耗时 124ms，仅为一次本机样本。
- `cargo test -p windows-integration native_owned_shortcut_collection_benchmark -j 1 -- --ignored --nocapture --test-threads=1`：100 个夹具 5 次中位数 60301µs；5,000 个夹具 5 次均完成全部尝试，中位数 2548056µs、最大 2573335µs、内容读取 1148000 字节，最大请求 119 字节；第 2500 次请求取消后的返回样本为 1946µs。夹具包含不支持和损坏的链接，源仍 Partial；不代表真实环境或未来设备的性能保证，也不是身份准确率。
- `cargo test -p slothspace-desktop --features experimental-windows-app-ownership native_shortcuts_to_scan_installed_sample_vertical_slice -j 1 -- --ignored --nocapture`：通过，真实扫描 54 节点、1 个关联根、1 条快捷方式佐证；只输出聚合信息，不是 UI 端到端验证。
- `cargo clippy --workspace --all-targets --all-features -j 1 -- -D warnings`：通过。

安全范围复核沿用 `slothspace-safety-audit`：未新增写入口、进程启动、提权或清理授权；采集仅访问固定来源和扫描内已核验文件。未覆盖真实 Windows 生成的受控 AUMID fixture、真实系统调用阻塞、跨 Windows 环境和完整 UI/设计矩阵。完整 M4B 安全及设计门禁仍 FAIL，后续按 WP3/WP4 与 WP5 依赖继续。
