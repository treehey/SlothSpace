# M4B 新扫描时停止旧应用分析（2026-10-29）

此前新扫描开始后，旧 App Map 采集要等到自身返回才能发现扫描已变更，可能继续消耗资源并占用单 worker 槽位。本次在新扫描成功进入活动状态之后、启动扫描线程之前，调用既有 App Map 取消入口：丢弃旧缓存，向旧采集及签名工作发出取消。新扫描没有成功进入活动状态时不触发失效。

取消仍是协作式的；原生调用未返回时，旧 worker 继续占位，新应用采集不会并发启动。已有扫描绑定和 generation 校验继续生效。这不为文件或应用增加修改能力，也不改变 Cleanup Basket 的预演、确认或执行路径。

覆盖测试分别验证：成功开始后旧扫描不再是当前扫描且执行失效回调；忙碌拒绝不调用回调；旧分析收到取消后，在 worker 结束前仍拒绝新的应用采集。测试使用内存扫描夹具，没有实际更改用户数据。

Windows 11 中文版 10.0.26200 x64，debug：

- `cargo test -p slothspace-desktop --features experimental-windows-app-ownership -j 1`：88 通过、8 忽略。第一次运行因新增测试缺少模块路径而编译失败，修复后重跑通过。
- `cargo clippy -p slothspace-desktop --all-targets --all-features -j 1 -- -D warnings`：通过。
- `cargo check -p slothspace-desktop --no-default-features -j 1`：通过。

## 范围限制

未通过真实窗口切换扫描做端到端故障注入；真实原生 I/O 阻塞不可硬中断。完整 M4B 设计与安全门禁仍未完成，M4C/M5/M6 未开始。

## 后续：结果提交与扫描切换的线性化

此前扫描有效性检查与结果提交之间存在并发窗口。现将 App Map 摘要提交、缓存读取、详情和签名响应的最后一次绑定校验，与短暂的内存结果构造放在扫描状态锁内。涉及两把锁时顺序为扫描状态锁 → App Map 状态锁；持锁期间不执行 Windows API、文件或网络 I/O。扫描切换必须等待当前短操作结束；旧扫描失效后相应闭包不执行。客户端仍须按 scan/generation 丢弃构造后才到达的迟到响应，此修改不提供跨 IPC 传输的原子性。

`cargo test -p slothspace-desktop --features experimental-windows-app-ownership -j 1`：89 通过、8 忽略；新增并发测试验证扫描切换不能插入受保护的操作，旧扫描失效后操作不执行。严格桌面 Clippy、无默认 feature 的编译检查和实验 feature 原生 debug 构建通过。显式只读原生 `native_installed_application_signature_service_chain` 通过（286 个节点、1 个主体、10 个候选、1 个本地策略接受）；该测试并非真实窗口 IPC 并发故障注入。首次编译因签名结果的借用/移动冲突失败，修正后重跑通过。
