# M4B 快捷方式应用 ID：解析器阶段（2026-10-29）

> 后续进展：受限解析已接入只读固定来源，完整状态与新证据见 [采集报告](./M4B_SHORTCUT_APP_ID_COLLECTION.md)。下文是此前测试阶段的历史记录。

开始补 WP3 的快捷方式 AppUserModel.ID。当前新增的解析代码仅在测试构建中编译，**尚未接入生产采集器、归属或前端**。不得据此认定 WP3/M4B 完成。

解析器使用 `Read + Seek` 只读取 Shell Link 头、必要长度、ExtraData 块头、属性存储结构头和目标属性值；参数、图标、其他属性值和无关 ExtraData 块通过 seek 跳过。范围上限为文件 1 MiB、属性存储 64 KiB、128 个数据块、64 个存储和 256 个属性；错误或重复目标保守失败。身份不实现 Debug/Serialize，不能当作唯一应用身份或操作授权。实际 Windows 快捷方式的属性存储可能包含不同类型或布局，受限解析会拒绝而不是猜测。

设计依据：[Shell Link 结构](https://learn.microsoft.com/en-us/openspecs/windows_protocols/ms-shllink/747629b3-b5be-452a-8101-b9a2ec49978c)、[PropertyStoreDataBlock](https://learn.microsoft.com/en-us/openspecs/windows_protocols/ms-shllink/36463387-0708-40f6-a3a5-452fe42be585)、[Serialized Property Storage](https://learn.microsoft.com/en-us/openspecs/windows_protocols/ms-propstore/1eb58eb3-e7d8-4a09-ac0e-8bcb14b6fa0e)、[Serialized Property Value](https://learn.microsoft.com/en-us/openspecs/windows_protocols/ms-propstore/2af87219-ce09-4ff0-b0bf-65bcc3db5131)、[TypedPropertyValue](https://learn.microsoft.com/en-us/openspecs/windows_protocols/ms-oleps/f122b9d7-e5cf-4484-8466-83f6fd94b3cc) 和 [System.AppUserModel.ID](https://learn.microsoft.com/en-us/windows/win32/properties/props-system-appusermodel-id)。

Windows 11 中文版 x64：`cargo test -p windows-integration application_catalog::shortcuts::app_id -j 1` 5 项通过；`cargo clippy -p windows-integration --all-targets --all-features -j 1 -- -D warnings` 通过。最初 Clippy 因固定分块写法失败，修改后通过。测试夹具检查逐字节截断、错误长度、重复数据块、非法字符串和非目标属性/参数字节不被读取；尚无真实 Windows 生成快捷方式、资源压力或 OS 级阻塞测试。

下一步必须接入现有固定来源、no-follow 句柄身份核验、内容字节/时间/取消预算及脱敏问题分类，补真实隔离 fixture 和现有来源回归；然后再处理跨来源关系，遵守 WP5 依赖。不读取其他属性值不等于属性名或 ID 没有隐私风险；新来源进入生产前必须完成安全审查。
