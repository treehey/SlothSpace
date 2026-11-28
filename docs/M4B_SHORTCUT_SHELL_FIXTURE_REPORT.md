# M4B Windows Shell 生成的快捷方式夹具（2026-10-29）

为验证 AppUserModel.ID 解析器不只适用于手工构造的字节，本轮在进程自有、带标记的临时目录中，通过 Windows Shell 的 `IShellLinkW`、`IPropertyStore` 和 `IPersistFile` 生成一个带应用 ID 与测试参数的快捷方式，随后通过现有扫描、只读 no-follow 句柄和采集器读取。目标是临时目录中的非可执行内容文件，测试不会启动它。采集到预期 ID 和同句柄目标，快捷方式字节在读取前后相同；测试清理前核验目录标记、身份、无 reparse 和临时父目录边界。

夹具生成器及其 COM 写接口仅在 `cfg(test)` 构建中存在；额外 Windows 功能声明放在 Windows 专用 dev-dependencies 中，不新增生产 Tauri 命令、生产 Shell 写入口或卸载能力。解析器本身仍不读取参数值，也不将 ID 用于归属、DTO、日志或操作授权。

## 验证与故障记录

Windows 11 中文版 10.0.26200 x64、debug：

- `cargo test -p windows-integration native_windows_shell_generated_app_id_link_is_read_without_mutation -j 1 -- --nocapture`：通过，验证 Windows 生成的一个受控应用 ID、同句柄目标及文件不变。
- `cargo test -p windows-integration application_catalog::shortcuts -j 1`：25 通过、2 忽略。
- `cargo clippy -p windows-integration --all-targets --all-features -j 1 -- -D warnings`：通过。

最初测试两次在 `IShellLink::SetPath` 返回参数错误，原因是测试生成器传入了扩展 Win32 路径；改为有限长度的普通 Shell 路径。随后一次测试进程发生 `STATUS_HEAP_CORRUPTION`：测试生成器错误地让 `PROPVARIANT` 管理 Rust 分配的字符串。已改用 `CoTaskMemAlloc`，由 `PROPVARIANT` 析构释放，重跑通过。三个失败进程留下的测试目录均核验路径、标记、文件清单和固定目标内容后逐文件清理。上述问题均位于测试专用生成器，未出现在生产只读解析器；不能因此宣称其他原生内存问题已全部排除。

参考：[IPropertyStore::SetValue](https://learn.microsoft.com/en-us/windows/win32/api/propsys/nf-propsys-ipropertystore-setvalue)、[通过应用 ID 创建快捷方式](https://learn.microsoft.com/en-us/windows/win32/shell/enable-desktop-toast-with-appusermodelid)。

这只是一个真实 Shell 生成的正例，未覆盖其他 Windows 版本、PIDL-only、不同包或所有应用 ID 格式，也未完成 WP3 Resolve/no-UI、完整 M4B 安全/设计验收。M4B 继续进行。
