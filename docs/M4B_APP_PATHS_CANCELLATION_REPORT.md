# M4B App Paths 取消竞态修复

## 发现与修复

App Paths 的单视图读取在每次枚举前检查取消，但取消可能在注册表调用期间发生；调用恰好结束时，
读取器可能返回 `Complete` 及此前记录。原采集器只在下一视图之前检查令牌，也不清除已完成视图的
记录。桌面端 `corroborate_app_paths` 已检查令牌和 `Cancelled` 状态并拒绝下游归属，因此这是来源
端取消和数据生命周期缺口；没有证据表明该竞态绕过了当前桌面端检查。

Windows reader 在原生读取返回后复查令牌；四视图采集器在每次返回和最终返回前检查令牌或来源
`Cancelled`。观察到取消时，已返回视图的记录和问题详情均丢弃，状态标记为 `Cancelled`，不再
读取后续视图。清除容器不是内存安全擦除；协作取消也不能抢占已阻塞的系统调用，调用者仍须检查
自己的取消令牌，包含最终检查之后发生取消的情况。

## 局部安全审查

按 `slothspace-safety-audit` 跟踪现有链路：完成态扫描 → 固定四视图只读注册表采集 →
`corroborate_app_paths` 的取消检查和扫描内身份复核 → 脱敏 DTO。本轮没有修改 Tauri 命令或
capability，没有新增文件、注册表、进程或清理写入路径，也不改变 Cleanup Basket。测试只使用
内存 fake 和现有只读原生 smoke，不创建或修改真实注册表项。

内存 fake 覆盖第 1、2、4 视图读取中令牌被设置，或 reader 直接返回 `Cancelled` 两种情况；
断言不读取后续视图、先前记录与问题均不可消费，以及所有返回视图状态。正常四视图记录保留。
首次运行新测试在修复前失败，失败断言是先前记录未丢弃。

Windows 11 10.0.26200 x64，本机验证：

- `cargo test -p windows-integration app_paths -j 1`：17 passed、1 ignored。
- `cargo test -p slothspace-desktop --features experimental-windows-app-ownership app_paths -j 1`：
  6 passed、1 ignored；链接时输出 MSVC 导入库提示。
- `cargo clippy -p windows-integration --all-targets --all-features -j 1 -- -D warnings`：通过。
- `cargo test -p windows-integration native_app_paths_smoke_is_read_only_and_bounded -j 1 -- --ignored --nocapture`：
  通过，四视图 90 条记录、42 项问题、0 个完整视图，单次 17 ms；只输出聚合值，不是性能保证。

这是针对本次取消边界的审查，不是完整 M4B 安全 PASS。未证明原生系统调用硬超时、全部 Windows
版本或完整应用归属；WP3、跨来源融合、准确率、原生矩阵及 M4B 设计／安全验收仍未完成。
