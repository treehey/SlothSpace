# M4B 快捷方式参数标志

在受限 StringData 观察中，新增 `has_arguments`，只表示头部声明存在参数字段；它不代表参数
安全、可执行或已读取参数正文。参数正文按声明的长度跳过，参数不进入日志、DTO、身份推断或
操作。仅含参数字段的快捷方式也保留这条无内容的 Rust 观察；取消仍丢弃本次结果。恶意文件
可能把私人字节伪装成其他字段，故不承诺从未读入任何伪装内容。

合成 reader 测试对参数正文设置读取禁区，覆盖仅参数、有/无声明和截断；集合测试覆盖仅参数
时保留标志而不虚构工作目录/图标；Windows Shell 自建隔离夹具验证真实序列化结果。结果尚未用于
App Map 或 cleanup，完整 WP3 的 Resolve、原生矩阵和 M4B 安全/设计验收仍未完成。

本机运行 `cargo test -p windows-integration application_catalog::shortcuts -j 1`：32 passed、
2 ignored；`cargo test -p slothspace-desktop --features experimental-windows-app-ownership shortcut -j 1`：
2 passed、1 ignored，链接时出现 MSVC 导入库提示；`cargo clippy -p windows-integration --all-targets --all-features -j 1 -- -D warnings`：通过。
测试环境为 Windows 11。本轮不据此声称完整来源、隐私或性能验收通过。

顺带复核静态依赖返回的 `0x20`：微软文档说明它可作为
[`GetPackageInfo` 的直接依赖查询过滤常量](https://learn.microsoft.com/en-us/windows/win32/appxpkg/package-constants)，
但 [`PACKAGE_INFO.flags`](https://learn.microsoft.com/en-us/windows/win32/api/appmodel/ns-appmodel-package_info)
文档并未明确规定该位在**返回字段**中的含义。单机观测不能替代契约，故仍保持未知位和 Partial。
