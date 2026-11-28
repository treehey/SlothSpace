# M4B Shell Resolve 隔离夹具观察（2026-10-29）

本轮只在 `cfg(test)` 中对进程自有标记临时目录里的 Windows Shell 生成快捷方式调用 `IShellLinkW::Resolve`。固定传入 `SLR_NO_UI | SLR_NOUPDATE | SLR_NOSEARCH | SLR_NOTRACK | SLR_NOLINKINFO`，高位设置 250ms；不传更新、MSI、删除或搜索选项，不调用 `Save`。加载使用 `STGM_READ`。调用前后逐字节比较快捷方式，验证未修改；测试目标是自有目录中的非可执行内容，不启动程序。

Windows 11 中文版 10.0.26200 x64 的单次样本：目标存在时 Resolve 成功，耗时 55123µs；删除自有测试目标并确认不存在后，Resolve **仍返回成功**，耗时 38266µs；两次读取后快捷方式字节均未变。这表明返回成功不能证明目标仍存在，更不能单独证明应用归属。实际扫描关联仍须单独检查完成态扫描文件、无 reparse、文件身份和最终路径。

执行 `cargo test -p windows-integration application_catalog::shortcuts -j 1`：26 通过、2 忽略；`cargo clippy -p windows-integration --all-targets --all-features -j 1 -- -D warnings`：通过。测试只写入并清理自有标记目录，没有对真实快捷方式执行 Resolve。

[Microsoft Resolve 文档](https://learn.microsoft.com/en-us/windows/win32/api/shobjidl_core/nf-shobjidl_core-ishelllinkw-resolve) 说明上述标志与超时参数的含义。此样本只证明调用采用固定标志且夹具字节不变：没有独立监控所有窗口或系统副作用，也没有故障注入阻塞的 Shell 扩展、网络 PIDL、其他账户或其他 Windows 版本。250ms 不是硬抢占保证。生产代码仍不调用 Resolve；安全处理不可信 PIDL、潜在网络/扩展及可控超时之前，不得将该结果用作生产许可或关闭完整 WP3/M4B 门槛。
