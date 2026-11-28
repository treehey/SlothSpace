# M4B 按需进程实例复核

新增 Rust-only 同步复核接口：输入此前的当前会话进程观察，使用现有有限权限适配器重新检查会话、
PID、创建时间、存活和进程报告的可执行路径。返回固定的 `Observed`、`NotObserved`、`Changed`、
`Unavailable`、`Cancelled`、`Busy` 或 `BudgetExceeded`，不返回 PID、路径或命令行。没有新增
任意 PID 的 IPC、进程控制、提权、内存／token／参数读取或新 Tauri capability。

`Observed` 仅表示该实例在一次检查中仍匹配；进程可能立即退出，同一路径上的磁盘文件也可能不是
进程已加载的映像。`NotObserved` 包括底层返回的退出／无效 PID 观察，不证明整个应用已经停止；
访问拒绝和其他失败为 `Unavailable`，不会当作未运行。仅凭此接口不能建立应用身份、授予操作或
替代 M4C 的操作前检查。调用者未来必须绑定扫描与 catalog 世代、在后台执行、对结果定义刷新和
过期策略，并丢弃迟到结果；此接口本身无法验证传入记录的来源世代。

每次只复核一个已有观察，不枚举全部 PID；全进程最多一个复核调用在途。3 秒为协作预算，原生调用
阻塞时无法硬中断，槽位保持占用直至真正返回。它与原有 catalog 快照 worker 是两个独立有界入口；
未来接线仍需统一审查并发和生命周期。结果尚未接入 DTO、界面或生产运行状态，WP4 和 M4B 仍未验收。

现有 Windows 适配器使用有限查询及同步权限，参见 Microsoft 的
[GetProcessTimes](https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-getprocesstimes)
和 [QueryFullProcessImageNameW](https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-queryfullprocessimagenamew)
文档；本次没有新增 Win32 权限或改变这些原生调用。

## 验证和局部安全复核

Windows 11 10.0.26200 x64，debug 构建。`slothspace-safety-audit` 局部检查覆盖只读来源、原有进程
handle 权限和释放、取消优先、实例复用、错误降级、单槽位、无路径 DTO 与无写入口；该检查不替代
完整 M4B 安全门禁。

- `cargo test -p windows-integration process_snapshot -j 1`：13 passed、2 ignored。
  模拟覆盖 PID／创建时间／会话／路径变化、访问拒绝、缺失、取消、超时、初始化失败及并发占槽。
- `cargo test -p windows-integration native_recheck_owned_child_process -j 1 -- --ignored --nocapture --test-threads=1`：
  通过；测试只启动并结束自身测试可执行文件的子进程，记录存活复核和结束后的聚合状态。
- `cargo clippy -p windows-integration --all-targets --all-features -j 1 -- -D warnings`：通过。

没有进行真实 PID 复用、高权限进程、跨会话、长时间阻塞、其他 Windows 版本或原生 UI 测试。
模拟超时不是硬抢占证明；完整来源融合、运行状态 UX、设计与安全验收仍待完成。
