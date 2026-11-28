# M4B 快捷方式取消与资源约束（2026-10-27）

续接 [开始菜单缓存目标切片](./M4B_SHORTCUTS_REPORT.md)。本轮只推进 WP3 缓存解析的取消、资源约束与原生基准，
不关闭完整 WP3/M4B。HEAD 仍为 `73bb30b`，保留此前未提交改动；用户所有的 `fixtures/application-ownership/`
没有修改。未提交、推送、发布、写入/移除真实用户文件或修改真实注册表。

## 发现与修正

1. 原先 watchdog 只覆盖枚举，内容读取仅在文件之间检查取消。本轮增加 `ControlledReader`，每次内容读取最多
   4KiB，在 read/seek 前和 read 返回后检查取消/预算；每处来源的累计内容读取最多 8MiB，包含损坏文件已读的字节。
   保留每项 LinkInfo 64KiB、5,000 个待解析链接和 10,000 个扫描观察调度上限，以及 3 秒协作时间预算。
2. 取消使用独立的内部错误，避免 `read_exact` 重试 `Interrupted` 而在已取消状态空转。明确取消会丢弃此前已解析
   目标；预算耗尽保留此前已完成目标，当前未完成项不发布。恰好在字节上限完成的目标可以保留，但不再调度下一项。
3. 失败的枚举、仍有 lingering worker 的来源不继续调度内容读取。缺失文件身份或元数据不完整的 `.lnk` 不打开，
   并记录为来源限制，而不是无声忽略。来源仍为 Partial/Unavailable，不能构造新应用或操作权限。
4. 增加固定大小的问题分类计数：枚举、不支持、损坏、读取失败、预算、取消和来源不可用；总数由分类派生，
   避免两份计数漂移。这是问题事件数，不是唯一文件数。记录观察量、保留量、尝试数、返回内容字节、最大读取请求和
   lingering worker 数。类型没有路径、文件名或原生错误正文；目标/Observation 仍无 Debug/Serialize。
5. 提取私有采集协调层，以同一条采集路径测试脚本化扫描器和原生自有夹具。生产调用仍只取得两个固定 Known Folder；
   没有任意根路径 IPC、公共目录采集端口、测试后门或新增 Tauri capability。

这仍不是硬超时：已经阻塞的 Known Folder/元数据/内容系统调用必须先返回，才能检查预算。
内容读取不创建 detached worker；枚举复用长期保留的单 worker engine，旧 worker 未退出会阻止新枚举。

## 验证用例

- 读取首块后取消：只发生 1 次底层读取、4,096 返回字节，不重试已取消的 `read_exact`。
- 64KiB LinkInfo 遭遇 500 字节来源预算：实际返回字节严格为 500，未完成目标不发布，也不打开下一项。
- 恰好完成最后一项的字节预算边界；链接数与条目数上限；不完整、无身份、reparse、目录不触发内容读取。
- 第二项触发取消：清空第一项结果，第三项不读取；不支持/损坏/权限失败不影响有效兄弟项。
- 20ms 的模拟慢读取配 5ms 预算：返回后丢弃结果，明确不把该模拟当作真实磁盘硬取消。
- 无事件阻塞的扫描源配 60ms 预算：取消后保留 1 个 worker；连续 5 次采集均被拒绝，源调用次数保持 1；
  释放后恢复采集。该用例使用实际 ScanEngine 和模拟阻塞源，不是真实内核故障注入。
- 先发节点再失败的扫描器不能打开该节点的内容。
- 原生隔离文件以 `share_mode(0)` 占用：单项读取失败被计数，其他有效链接继续；目标字节保持原样。

## 原生基准

环境：Windows 11 家庭中文版 `10.0.26200` x64、AMD Ryzen 9 7940HX / 32 logical processors、debug 构建，
进程自建的本地 NTFS 临时根，单枚举 worker、工作/结果队列各 2、事件队列 16。每组 5 次顺序采集。
夹具创建在计时前完成；没有清空 OS 文件缓存，所以“首次”不是冷盘测量。每组为 80% 可解析缓存格式、
10% 不支持标志、10% 截断数据；可解析目标是夹具字符串，不代表真实应用识别。

| `.lnk` 数 | 首次 ms  | 中位 ms  | p95 / 最大 ms | 目标数 | 不支持 / 损坏 | 每次返回内容字节 |
| --------- | -------- | -------- | ------------- | ------ | ------------- | ---------------- |
| 100       | 27.549   | 26.688   | 27.549        | 80     | 10 / 10       | 15,400           |
| 5,000     | 1064.253 | 1116.281 | 1173.830      | 4,000  | 500 / 500     | 770,000          |

100 项的 5 次耗时（µs）：27,549 / 26,688 / 26,617 / 26,388 / 27,103。
5,000 项的 5 次耗时（µs）：1,064,253 / 1,169,275 / 1,106,563 / 1,173,830 / 1,116,281。
这 10 次均无预算、读取、枚举问题或 lingering worker；最大实际读取请求为 119 字节。
p95 用 nearest-rank，5 个样本时与最大值相同，不据此推断总体尾延迟。
本表记录最终代码的复跑；没有隔离系统后台负载，不把它与开发过程中的前一组计时差异解释为性能结论。

| 夹具  | 读取调度到第几项时取消 | 请求取消到返回 µs | 返回目标数 | 取消前后累计内容字节 |
| ----- | ---------------------- | ----------------- | ---------- | -------------------- |
| 100   | 50                     | 26                | 0          | 7,688                |
| 5,000 | 2,500                  | 856               | 0          | 384,988              |

取消点位于原生文件之间；块内取消另由上面的模拟 reader 覆盖。该计时不是“任意原生 I/O 都能在此时限终止”的保证。

进程 working set（bytes）：100 项前/后为 8,982,528 / 10,231,808，Windows 报告的进程历史峰值为 10,715,136；
5,000 项前/后为 11,460,608 / 11,493,376，历史峰值为 19,955,712。这包含测试运行器、夹具内存与既往运行，
不是单独采集器的精确峰值。两组夹具在测量/取消后逐文件比对字节，清理前核对 marker、根 FileIdentity、
无 reparse 和 canonical 临时父目录边界；随后仅移除该进程自建根。

## 真实来源回归

本机开始菜单复测：119 targets、80 issues、99ms。没有输出私人文件名或路径。

| 固定来源      | 观察条目 | 保留/尝试链接 | 可解析目标 | 枚举 / 不支持 / 读取失败 | 内容 bytes | 最大请求 bytes |
| ------------- | -------- | ------------- | ---------- | ------------------------ | ---------- | -------------- |
| User cached   | 94       | 49 / 49       | 27         | 1 / 21 / 1               | 6,865      | 124            |
| Public cached | 231      | 148 / 148     | 92         | 1 / 56 / 0               | 21,465     | 131            |

两个来源均无损坏、预算或 lingering worker；枚举限制保持可见，来源仍为 Partial。
真实安装样本垂直回归：51 nodes、1 matched record、1 root、1 shortcut corroboration，扫描/关联阶段 154ms；
测试前置的来源采集与样本选择不含在该 154ms 内。大小、Unknown、证据强度与清理隔离策略保持原样。

## 命令与门禁

执行：

```text
cargo test -p windows-integration application_catalog::shortcuts -j 1
cargo test -p windows-integration native_owned_shortcut_collection_benchmark -j 1 -- --ignored --nocapture --test-threads=1
cargo test -p windows-integration native_start_menu_cached_target_smoke -j 1 -- --ignored --nocapture
cargo test -p slothspace-desktop --features experimental-windows-app-ownership native_shortcuts_to_scan_installed_sample_vertical_slice -j 1 -- --ignored --nocapture
cargo test --workspace --all-targets --all-features -j 1 --quiet
cargo clippy --workspace --all-targets --all-features -j 1 -- -D warnings
cargo build -p slothspace-desktop --features experimental-windows-app-ownership,experimental-storage-explanation -j 1
```

结果：原生基准、真实来源与垂直回归通过；最终全量 **353 通过、14 跳过、0 失败**，严格 Clippy 通过。
原生 debug 构建通过（MSVC 的 import library 创建信息仍作为 linker warning 输出）。没有运行破坏性集成测试。
本轮修改文件的 rustfmt、Prettier 与 `git diff --check` 通过；全库既有格式差异沿用首次切片报告，未改写无关文件。
本轮未改前端、DTO schema、capability 或清理流程，不重复运行前端测试或 UI QA；上轮原生设计证据保留在
[首次切片报告](./M4B_SHORTCUTS_REPORT.md)，不把历史截图冒充本轮新验证。

按 `slothspace-safety-audit` 复核读取入口、任务生命周期、no-follow/身份核验、错误脱敏、读取预算和测试清理边界。
未发现本轮新增 P0/P1 问题，新增约束与负例通过；**完整 M4B 安全门禁仍 FAIL（证据未齐），未批准验收或发布**。
完整 Resolve/AUMID 契约、真实慢盘/内核故障条件、其他 Windows 来源、完整融合和 WP9–WP11 仍未完成。
本轮 100/5,000 规模与协作取消证据只覆盖缓存目标切片，不替代完整 WP3 或完整应用归属验收。
