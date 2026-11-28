# M4B 当前用户包静态依赖观察

## `0x20` 标志复核（2026-11-01）

[Microsoft 包常量文档](https://learn.microsoft.com/en-us/windows/win32/appxpkg/package-constants)
将 `0x20` 定义为 `PACKAGE_FILTER_DIRECT`，用于选择直接依赖；但
[`PACKAGE_INFO` 结构说明](https://learn.microsoft.com/en-us/windows/win32/api/appmodel/ns-appmodel-package_info)
对返回的 `flags` 字段仅描述为包属性，并未在该处明确承诺该输入过滤位在输出字段中的语义。
微软的 [Windows App SDK 调用示例](https://github.com/microsoft/WindowsAppSDK/blob/main/dev/WindowsAppRuntime_BootstrapDLL/MddBootstrap.cpp)
也展示了将该位作为 `GetPackageInfo` 的输入过滤条件，不能单独证明返回字段的对应含义。
因此当前证据不足以把观察到的输出 `0x20` 从未知位改为已理解的依赖属性；本轮保留 Partial，
不把输入常量名称当成输出语义，也不修改产品代码。

已增加单包、按需、只读的静态依赖观察。SlothSpace 是未打包进程；微软对
[`Package.Dependencies`](https://learn.microsoft.com/en-us/uwp/api/windows.applicationmodel.package.dependencies)
的说明要求此场景使用 [`GetPackageInfo`](https://learn.microsoft.com/en-us/windows/win32/api/appmodel/nf-appmodel-getpackageinfo)。
因此这里使用 [`OpenPackageInfoByFullName`](https://learn.microsoft.com/en-us/windows/win32/api/appmodel/nf-appmodel-openpackageinfobyfullname)
和固定的 direct/resource/optional 过滤，不能据此声称完整运行时依赖图。

源包必须先符合当前普通包记录约束；API 的包引用按当前用户打开。读取上限为 640 项、1 MiB 和
3 秒协作预算，释放 package reference；与包内入口来源共享一个全局槽位，系统调用阻塞时槽位
保持占用。取消丢弃本次结果；调用方仍负责当前 generation 绑定，不得把本观察作为文件身份、
独占归属或清理许可。只复制有界 family/full name 和标志，不读取 API 缓冲区中路径指针指向的
内容；原始身份不实现 Debug/Serialize，不进入 DTO 或日志。缓冲区每个字符串指针都检查位于返回
数据范围内、在结构数组之后、对齐且有界终止，再严格解码。

明确保留 framework、resource、optional、bundle、development、static、dynamic、host-runtime 和
related-set 标志。未知标志不猜测含义，保留位值并将来源置为 Partial；自引用、重复、无效身份和
bundle 矛盾也降级。该数据没有接入 App Map、共享大小计算或 WP5，系统组件状态仍不能由它单独推导。

## 验证

- `cargo test -p windows-integration msix -j 1`：18 passed、3 ignored，包括缓冲区越界/空指针、
  无终止符、非法 UTF-16、重复、自引用、未知标志、矛盾 bundle、取消与共享单槽位。
- `cargo test -p windows-integration --all-targets -j 1`：173 passed、13 ignored。
- `cargo clippy -p windows-integration --all-targets --all-features -j 1 -- -D warnings`：通过。
- `cargo test -p windows-integration native_current_user_package_dependencies_smoke -j 1 -- --ignored --nocapture`：
  Windows 11 build 26200、本机当前用户只读采样 10 个普通包，1 Ready、9 Partial、0 Unavailable；
  共 23 条依赖观察，其中 16 条带 framework 标志。16 条含尚未解释的 `0x20` 位，因此保守降级；
  无预算问题。输出仅为汇总，不展示包名、身份或路径。单次 1.40 秒包含前置目录采集，不能作为
  普遍性能或准确率结论。

本轮未修改真实包、注册表或用户文件。未覆盖其他 Windows 版本、真实内核阻塞、包更新竞态、
动态依赖或全量 package graph，也没有原生 UI/辅助技术验收。M4B 设计与安全门槛仍未通过。
