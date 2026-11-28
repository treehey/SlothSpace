# M4B 当前用户 MSIX 数据根候选

当前用户包采集现在从 Windows 的 `FOLDERID_LocalAppData` 和同次 PackageManager 返回并验证一致的
family/full name，构造 `<LocalAppData>\Packages\<family>` 字面候选。采用 `KF_FLAG_DONT_VERIFY`；
不读取环境变量、不枚举或探测候选目录、不创建路径。已有限制的包数量、路径长度和协作取消仍然
适用；Known Folder 不可用或候选不符合保守本地路径规则时记录 `user_data` 问题并降级来源。

候选不证明目录存在、文件身份不变、独占归属或内容类别，也不能作为操作目标。它与 API 提供的
`InstalledPath`、`MutablePath` 分开，只驻留 Rust 内存；包记录不实现 Debug/Serialize，候选不进入日志、
IPC、App Map、规则或 Cleanup Basket。当前没有把候选用于归属。后续若要关联，必须先在本次完成
扫描中找到完全匹配的普通目录，检查身份、重解析点、最终路径、冲突和保护策略；保守归类
`UserData/Unknown`，不能仅凭包族推断可清理缓存或排除共享容器。

[Microsoft Known Folder 文档](https://learn.microsoft.com/en-us/windows/win32/shell/knownfolderid)
说明 LocalAppData 的当前用户位置；[MSIX 运行问题文档](https://learn.microsoft.com/en-us/windows/msix/msix-troubleshooting-guide)
给出 `LocalAppData\Packages\<PFN>` 下的包数据示例；[包身份文档](https://learn.microsoft.com/en-us/windows/apps/desktop/modernize/package-identity-overview)
说明数据通常按包族作用域组织，而包和应用并非一一对应。该布局不是所有应用数据位置的完整清单。

## 验证

Windows 11 10.0.26200 x64，debug 构建：

- `cargo test -p windows-integration msix -j 1`：19 passed、3 ignored；覆盖合法身份、非法根、
  穿越、身份不匹配、超长、现有取消和来源降级。
- `cargo test -p windows-integration native_current_user_msix_smoke -j 1 -- --ignored --nocapture`：
  通过；本机 207 条包记录均得到有界字面候选，`user_data` 问题 0，其他元数据问题 2，单次 1,412ms。
  仅检查语法和数量，没有访问候选目录；该耗时不是性能保证或覆盖率。
- `cargo test -p slothspace-desktop --features experimental-windows-app-ownership application_catalog_runtime::msix -j 1`：
  5 passed、1 ignored；测试包含候选与扫描节点完全匹配时仍不映射、不额外复核或泄漏的负例。
  链接时输出 MSVC 导入库提示。
- `cargo clippy -p windows-integration --all-targets --all-features -j 1 -- -D warnings`：通过。

首次添加纯逻辑测试时因候选函数尚不存在而编译失败；补上实现后通过。

## 局部安全审查与限制

按 `slothspace-safety-audit` 检查：新增路径只来自系统 Known Folder 与已校验包身份，拒绝 UNC、
设备路径、变量、穿越、ADS、身份不一致和超长输入；没有新 Tauri command/capability、文件内容
读取、写入或操作授权。桌面映射脱敏测试注入私有路径标记，确认 summary/details 不包含该标记。
取消仍为协作式，原生 Known Folder 或 WinRT 调用阻塞时不能硬中断。

此切片尚未验证其他 Windows 版本、重定向、共享包容器、原生调用故障或大规模环境；不代表完整
WP4、数据归属、设计或安全验收通过。WP5 融合仍须等待仓库计划规定的来源前置工作完成。
