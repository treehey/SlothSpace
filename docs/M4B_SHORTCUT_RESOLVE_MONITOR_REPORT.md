# M4B Shell Resolve 窗口与超时隔离样本

本轮只增加 Windows 测试代码，不向生产采集接入 Shell Resolve。测试由父进程建立带 marker 的
自有临时夹具，启动同一个测试可执行文件的固定测试入口，在子进程中只对该夹具调用现有固定标志的
`IShellLinkW::Resolve`。父进程约每 2ms 枚举顶层窗口，只记录子进程是否拥有可见窗口；不记录
窗口标题、句柄或其他进程信息。每个 Resolve 子进程的外层观察限额为 5 秒，触发时只终止并回收
该测试子进程。目标和快捷方式属于自有夹具，快捷方式逐字节复核，清理前检查根身份和 marker。

监控对照包括：一个已进入测试体并写入自有 marker 的子进程故意休眠，2 秒后由父进程终止并回收；
另一个测试子进程创建零尺寸、不可激活的可见状态窗口，父进程检测后终止并回收该子进程。该窗口
是监控器正对照，不来自 Resolve，也不进入产品。窗口 API 仅编译进测试目标。

## 本机结果

Windows 11 10.0.26200 x64，debug 构建，单次运行：

```text
cargo test -p windows-integration native_owned_resolve_window_and_deadline_sample -j 1 -- --ignored --nocapture --test-threads=1
```

测试通过。目标存在时子进程约 287ms、111 次采样，目标缺失时约 283ms、112 次采样；均未观察到
可见顶层窗口且未触及 5 秒外层限额。缺失目标时子进程正常退出不代表 Resolve 证明了目标存在，
也不表示此次记录了 HRESULT。模拟阻塞约 2,004ms 后被终止；零尺寸窗口在 13 次采样内被检测到。
耗时包含测试进程启动，不等于 Resolve 本身耗时。监控对照只验证该测试监控器在这次运行中的行为。

`cargo test -p windows-integration application_catalog::shortcuts -j 1`：32 passed、3 ignored；
`cargo clippy -p windows-integration --all-targets --all-features -j 1 -- -D warnings`：通过。
开发中首次构建因测试 helper 未从内部模块导出而失败，修正后通过。

## 限制和未关闭项

[Microsoft Resolve 文档](https://learn.microsoft.com/en-us/windows/win32/api/shobjidl_core/nf-shobjidl_core-ishelllinkw-resolve)
说明 `SLR_NO_UI`、`SLR_NOSEARCH`、`SLR_NOTRACK`、`SLR_NOUPDATE` 和超时参数；
[IResolveShellLink 文档](https://learn.microsoft.com/en-us/windows/win32/api/shobjidl_core/nn-shobjidl_core-iresolveshelllink)
说明命名空间扩展可能参与解析。两项隔离样本不证明所有扩展都安全：轮询可能漏掉短暂窗口，不能
观察其他进程窗口或证明无网络、无磁盘搜索，也没有注入阻塞 Shell 扩展。外层 5 秒限制仅存在于
这个测试进程，**不是产品的硬超时或取消机制**；终止调用进程亦不能保证撤销系统或其他进程的
副作用。该测试没有监测所有副作用，不构成通用 no-UI/no-search 保证。

生产来源继续使用有界缓存解析且保持 Partial，不调用 Resolve。完整 WP3、M4B 的来源融合、原生
矩阵及安全／设计验收仍未通过；不能据此进入 M4C。
