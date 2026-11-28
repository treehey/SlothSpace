# M4B 当前用户包内应用入口观察

已增加独立的按需只读来源，查询单个当前用户普通 MSIX/AppX 包的应用入口 AUMID。Windows 区分
包身份与包内应用身份，一个包可能包含多个应用；本切片只观察，不合并主体，也不把标识作为
启动、清理或卸载权限。参见 [Package Identity](https://learn.microsoft.com/en-us/windows/apps/desktop/modernize/package-identity-overview)
和 [AppListEntry.AppUserModelId](https://learn.microsoft.com/en-us/uwp/api/windows.applicationmodel.core.applistentry.appusermodelid)。

Rust 调用方应提供当前 generation 的包记录；适配器以空 SID 查询当前用户，重新比较系统返回的
family/full name，然后调用同步 `GetAppListEntries`。只读 ID，不读取标题、图标、参数，也不调用
启动 API。身份必须与包族一致，保守检查 ASCII PRAID、长度及保留字段；重复、非法、单项错误、
超限均记录为 Partial。原始 ID 只驻留 Rust，不实现 Debug/Serialize，不能写入日志、持久化或 DTO。
函数本身不能证明传入记录的采集世代，调用方仍须负责 generation 绑定和丢弃过期结果。

单次最多 100 个入口；全进程仅一个活动槽位，取消会丢弃本次结果。3 秒预算是协作检查：WinRT
调用已经阻塞时不能硬抢占，槽位一直占用到返回，不能靠反复取消堆积工作。调用方必须在受控后台
worker 执行，首次 catalog/summary 不等待本来源。Windows 10 2004 之前或 API/权限不可用时为
Unavailable，不回退到跨用户、提权、Shell、异步后台任务或猜测结果。这个入口目前没有接入 UI、
IPC 或 WP5 融合；它不能替代应用身份、目录身份或权限审查。

## 验证

- `cargo test -p windows-integration application_catalog::msix -j 1`：7 passed、2 ignored（在最后
  新增一项失败降级测试前）；其他纯测试覆盖族不一致、重复、保留名、取消、上限与单槽位。
- 最终 `cargo test -p windows-integration --all-targets -j 1`：167 passed、12 ignored，包括新增的
  单项失败后保留有效兄弟项测试。
- `cargo test -p windows-integration native_current_user_package_app_entries_smoke -j 1 -- --ignored --nocapture`：
  Windows 11 build 26200，本机只读采样前 10 个符合条件的包，10 Ready、0 Partial/Unavailable、
  合计 4 个入口；不输出名称或 ID。总 1.87 秒包含包目录前置采集，不是逐项速度或准确率。
- `cargo clippy -p windows-integration --all-targets --all-features -j 1 -- -D warnings`：通过。

没有修改真实应用、注册表或用户文件，未增加 Tauri 命令/权限或状态变更入口。单机样本不覆盖
Windows 10、真实 WinRT 阻塞/权限失败、包更新竞态、所有合法 AUMID 形式或全量包；保守检查可能
漏掉不符合当前语法的合法入口。真实应用显示、跨来源关联、用户数据/共享分类及 M4B 设计和安全
验收仍未完成。
