# SlothSpace 外部需求验证：Windows 个人用户的磁盘理解与安全释放

## 研究问题与结论摘要

**研究问题：** Windows 个人用户是否有“理解磁盘占用 / 按应用归属 / 跟踪增长 / 安全释放”的真实且未被充分满足的需求？

**调研快照：** 2026-07-19。以下“访问日期”均指本次调研访问日期；网页会继续更新。

**结论（外部证据支持，但不是市场规模结论）：**

1. **真实需求成立。** Windows 官方 Q&A 中有连续的个人用户案例：应用总占用与逐应用汇总不一致、隐藏的 AppData/缓存难以解释、更新后空间突然减少、空间每天增长却找不到源头。[Storage issue](https://learn.microsoft.com/en-us/answers/questions/2282813/storage-issue)（提问 2025-06-11；访问 2026-07-19）、[AppData 增长案例](https://learn.microsoft.com/en-us/answers/questions/4378726/accumulating-15k-files-in-appdata-%29-local-%29-temp)（提问 2025-07-19；访问 2026-07-19）、[Windows 11 增长案例](https://learn.microsoft.com/en-ie/answers/questions/5821271/windows-11-keeps-on-hogging-up-my-disk-space)（提问 2026-03-13；访问 2026-07-19）证明问题真实发生，但不能推导出用户比例或市场规模。
2. **“理解”比“删除”更未满足。** Windows Storage/Storage Sense 已经能按类别显示并清理临时文件、回收站、部分下载/云内容；[WinDirStat](https://windirstat.net/)、[WizTree](https://diskanalyzer.com/)、[SpaceSniffer](https://www.uderzo.it/main_products/space_sniffer/download.html) 和 [TreeSize](https://www.jam-software.com/treesize) 已经能定位大目录/大文件（均访问 2026-07-19）。仍缺少一个面向个人用户、能够把分散路径解释成“某个应用的程序文件 + 缓存 + 配置 + 用户数据”，并说明证据强弱与下一步动作的统一视图；这是推测，不是来源直接宣称。
3. **“按应用归属”是最有潜力的空档，但不是已证实的唯一刚需。** 官方 [Installed apps](https://support.microsoft.com/en-us/windows/uninstall-or-remove-apps-and-programs-in-windows-4b55f974-2cc6-2d2b-d092-5905080eaf98) 入口回答“如何卸载一个应用”，磁盘分析器回答“哪个路径/文件最大”；公开资料没有显示它们普遍把跨路径的 app-owned data 聚合成可审查的应用资产账本。这里是基于公开功能页的缺口判断，不是对所有产品实现的绝对断言（来源访问 2026-07-19）。
4. **“跟踪增长”有真实触发场景，但已有专业替代方案。** [TreeSize 的公开功能](https://www.jam-software.com/treesize/features.shtml) 明确包含索引保存、增长比较和历史分析（访问 2026-07-19）；而 Microsoft Q&A 说明 Windows 不保留过去峰值的具体组件分解（答复 2026-03-21；访问 2026-07-19）。因此 SlothSpace 不能把“快照比较”本身当作空白市场。更可信的差异化是：把增长变化关联到应用、证据和安全动作，并降低普通个人用户使用专业工具的认知负担。
5. **“安全释放”需求真实且具有信任风险。** Windows 的官方路径区分 [Installed apps 卸载](https://support.microsoft.com/en-us/windows/uninstall-or-remove-apps-and-programs-in-windows-4b55f974-2cc6-2d2b-d092-5905080eaf98)、[Storage Sense](https://learn.microsoft.com/en-us/windows/configuration/storage/storage-sense)、[回收站](https://support.microsoft.com/en-us/windows/find-the-recycle-bin-in-windows-885cf298-0f98-a548-9427-a1248fce4315) 和 [永久删除/恢复](https://support.microsoft.com/en-US/Windows/Experience/Backup-Recovery/windows-file-recovery)（访问 2026-07-19）；社区案例显示用户仍会担心自动清理、回收站为空、或不知道某次增长/删除来自哪里。机会不是再做一个“一键清理”，而是用预演、风险、可恢复性、官方卸载和默认保留用户数据来降低决策风险。
6. **尚不能证明大众市场规模或付费意愿。** GitHub stars、issues、release 次数和第三方下载页数字只能作为公开兴趣/活动代理，不等于用户量、活跃用户、下载量或收入。本笔记不编造这些数字，也没有找到可比且可靠的官方总下载量数据。

## 证据等级与阅读方式

- **事实：** 来源直接陈述的产品能力、用户原话、日期或公开指标。
- **社区信号：** 用户在 Microsoft Q&A / GitHub issue 中报告的具体场景；它证明“有人遇到”，不证明普遍性或根因已经被确认。
- **推测：** 基于多个事实作出的产品判断，不能当作用户研究结论。
- **待验证假设：** 需要用 SlothSpace 原型测试、任务观察或访谈验证的命题。

## 一、Windows 官方能力：已有覆盖与边界

### 1. Windows 已经提供类别化占用视图，但不是完整的归属解释

**事实：** Windows Storage 设置按 `Installed apps`、`Temporary files`、`System & reserved` 等类别展示存储使用，并支持选择具体磁盘查看分类；官方页面还说明 `Storage used on other drives` 位于 Advanced storage settings 下。页面适用 Windows 10/11；页面未显示明确发布日期，本次访问日期为 2026-07-19。

来源：[Storage settings in Windows](https://support.microsoft.com/en-us/windows/experience/storage-filemanagement/storage-settings-in-windows)（页面发布日期/更新时间未显示；访问 2026-07-19）。

**事实：** Windows 的 Cleanup recommendations 能列出 Temporary files、Large or unused files、Files synced to the cloud、Unused apps，并在清理前显示预计释放的空间。页面未显示明确发布日期，本次访问日期为 2026-07-19。

来源：[Free up drive space in Windows](https://support.microsoft.com/en-us/windows/free-up-drive-space-in-windows-85529ccb-c365-490d-b548-831022bc9b32)（页面发布日期/更新时间未显示；访问 2026-07-19）。

**推测：** Windows 已经解决了“我大概属于哪个类别、哪些项目可能可清理”的第一层问题；但类别并不等于归属解释，尤其不能自动回答“某个应用分散在 Program Files、AppData、缓存目录和用户数据中的总占用是多少”。

### 2. Storage Sense 解决自动维护，不等于可追溯的增长监控

**事实：** Microsoft Learn 的 Storage Sense 文档说明它可以自动删除临时文件、回收站项目和 OneDrive 离线内容；可配置下载目录、回收站保留天数，以及低空间/每天/每周/每月运行频率。该文档标注 **Last updated on 2025-07-14**，访问 2026-07-19。

来源：[Configure Storage Sense](https://learn.microsoft.com/en-us/windows/configuration/storage/storage-sense)（更新时间 2025-07-14；访问 2026-07-19）。

**事实：** Microsoft Support 的说明强调 Storage Sense 默认只在系统盘运行；要处理其他磁盘，应进入 `Storage used on other drives`。其默认行为会处理临时文件和一段时间后的回收站内容，Downloads 和 OneDrive 是否处理取决于设置。页面未显示明确发布日期，本次访问日期为 2026-07-19。

来源：[Manage drive space with Storage Sense](https://support.microsoft.com/en-au/windows/manage-drive-space-with-storage-sense-654f6ada-7bfc-45e5-966b-e24aded96ad5)（页面发布日期/更新时间未显示；访问 2026-07-19）。

**事实：** Storage Sense/系统维护文档描述的是“按规则清理”，不是面向个人的变更审计日志。Microsoft Q&A 在 2026-03 的一个案例中明确答复：原始存储峰值一旦被移动或清理，Windows 不保留当时具体由哪个组件消耗空间的历史分解。

来源：[Windows 11 keeps on hogging up my disk space](https://learn.microsoft.com/en-ie/answers/questions/5821271/windows-11-keeps-on-hogging-up-my-disk-space)（提问 2026-03-13；相关答复/跟进 2026-03-15 至 2026-03-21；访问 2026-07-19）。

**推测：** 对“为什么这周空间少了 20 GB”这种事后问题，Windows 内置能力存在可追溯性缺口；但这并不表示它应该自动记录所有文件变化，隐私、性能和系统噪声都需要验证。

### 3. Windows 对 Installed apps 和 Recycle Bin 的动作边界是分开的

**事实：** Microsoft 的卸载文档提供 Start 菜单、Settings > Apps > Installed apps 和 Control Panel 三条路径，并说明部分内置应用不能卸载，部分应用当前不能从 Settings 卸载。

来源：[Uninstall or remove apps and programs in Windows](https://support.microsoft.com/en-us/windows/uninstall-or-remove-apps-and-programs-in-windows-4b55f974-2cc6-2d2b-d092-5905080eaf98)（页面发布日期/更新时间未显示；访问 2026-07-19）。

**事实：** Microsoft 的 Recycle Bin 文档说明回收站是桌面系统中的可见入口；Windows File Recovery 文档说明，无法从回收站恢复的本地删除文件可以尝试用命令行恢复，但应尽量减少继续使用磁盘，且 SSD 覆盖可能使恢复失败。

来源：[Find the Recycle Bin in Windows](https://support.microsoft.com/en-us/windows/find-the-recycle-bin-in-windows-885cf298-0f98-a548-9427-a1248fce4315)（页面发布日期/更新时间未显示；访问 2026-07-19）；[Windows File Recovery](https://support.microsoft.com/en-US/Windows/Experience/Backup-Recovery/windows-file-recovery)（页面发布日期/更新时间未显示；访问 2026-07-19）。

**推测：** 对应用目录直接删除、清缓存、官方卸载、回收站删除和永久删除，用户需要的是不同的行动语义，而不是统一的“清理”按钮。SlothSpace 的产品边界与 Windows 官方入口应互补，而不能替代官方卸载器。

## 二、2024-2026 的个人用户/社区信号

这些材料是需求信号，不是代表性调查；回答者包含 Microsoft 支持人员、独立顾问和社区用户，需区分用户原话与回答者推测。

### 1. 应用总占用与逐应用汇总对不上

**事实 / 社区信号：** 2025-06-11，一位用户报告 Windows 显示 Installed apps 使用 64 GB，但把各个应用相加只有约 40 GB。Microsoft 外部员工答复说差异可能来自系统/隐藏文件、AppData 中的 app data 与 caches，以及用户文件，并建议用 Storage Sense 进一步理解占用。

来源：[Storage issue](https://learn.microsoft.com/en-us/answers/questions/2282813/storage-issue)（提问和答复 2025-06-11；访问 2026-07-19）。

**事实 / 社区信号：** 2024-08-22，Microsoft Community Support 的答复说明，“Apps”部分也可能包含账户中的 AppData；NTFS 的 slack space、OneDrive junctions、hard links、sparse files 会使磁盘使用量不等于文件大小简单求和；没有访问权限的文件也可能不计入该对话框。

来源：[Weird Storage Usage](https://learn.microsoft.com/en-us/answers/questions/3978124/weird-storage-usage)（答复 2024-08-22；访问 2026-07-19）。

**推测：** “按应用归属”不是简单地把 `Program Files\AppName` 加总；它需要处理隐藏路径、共享组件、硬链接、权限、缓存与用户数据的分类，否则应用总数会产生虚假的确定感。

### 2. 多磁盘入口存在发现成本

**事实 / 社区信号：** 2025-05-24，一位 Windows 11 用户说多个磁盘在磁盘管理和 File Explorer 中可见，但 Settings > System > Storage 只看到 C:；回答者指出需要继续滚动到 Advanced storage settings > Storage used on other drives。用户随后回复自己之前没有找到这个入口。

来源：[Windows 11 System -> Storage not displaying drives other than C](https://learn.microsoft.com/en-us/answers/questions/3867696/windows-11-system-%29-storage-not-displaying-drives)（提问/答复 2025-05-24；访问 2026-07-19）。

**推测：** 即使能力存在，个人用户仍可能无法形成“全盘空间地图”；统一列出磁盘、权限边界和扫描状态可能比增加更多清理选项更有价值。

### 3. 用户会主动记录增长，但系统无法事后解释

**事实 / 社区信号：** 2025-07-19，一位 Windows 10 用户报告 AppData\Local\Temp 累积到 1,128,925 个文件、39,905 个目录、约 186 GB，平均每天新增 15,000 个文件；用户自己用 spreadsheet 追踪每日增减，并试图用 Process Monitor 找到创建进程。该页面显示 33 条评论，说明这是持续排查而非一次性的“清理按钮”问题。

来源：[Accumulating +/- 15K per day in AppData > Local > Temp due to some problem with DismHost.exe](https://learn.microsoft.com/en-us/answers/questions/4378726/accumulating-15k-per-day-in-appdata-%29-local-%29-temp)（提问 2025-07-19；访问 2026-07-19）。

**事实 / 社区信号：** 2026-03-13，一位 Windows 11 用户说自己两次手动扩展 C:，每次超过 10 GiB；清理缓存、Temp、还原点、应用、Storage settings 和 Disk Cleanup 后，仍然“不感兴趣于释放空间，而是想知道什么在吃掉空间”。该问题标注有 10+ 个“我也有同样问题”。用户在 2026-03-18 进一步表示最终释放了空间，但仍不知道原始增长峰值是什么；Microsoft 外部员工随后说明 Windows 不保留过去峰值的具体组件分解。

来源：[Windows 11 keeps on hogging up my disk space](https://learn.microsoft.com/en-ie/answers/questions/5821271/windows-11-keeps-on-hogging-up-my-disk-space)（提问 2026-03-13；跟进 2026-03-18 至 2026-03-21；访问 2026-07-19）。

**事实 / 社区信号：** 2025-06-08，另一位用户报告 Windows 更新后约 25 GB 磁盘空间消失；回答者列出 Windows.old、更新缓存、临时文件和系统还原点等可能因素，但该回答不是对该机器的诊断结论。

来源：[After the last windows update (6/6/2025) I lost about 25Gb of hard drive space](https://learn.microsoft.com/en-us/answers/questions/3865180/after-the-last-windows-update-%286-6-2025%29-i-lost-ab)（提问/答复 2025-06-08；访问 2026-07-19）。

**推测：** “增长跟踪”应优先回答变化和归因链：哪个目录/应用在增长、增长发生在哪个时间窗、它是可重建缓存还是用户数据、是否能安全行动；单纯保存两个树状图还不够。

### 4. 删除后的信任与可恢复性焦虑是真实场景

**事实 / 社区信号：** Microsoft Q&A 中，用户会询问 Storage Sense 删除了什么、回收站为何为空、清空回收站后如何恢复文件；这些帖子的用户报告不能证明 Windows 真的越权删除，但证明“清理后我是否还能恢复、谁删除了它”是用户关心的问题。

来源：[What did Windows Storage Sense delete?](https://learn.microsoft.com/en-us/answers/questions/3196884/what-did-windows-storage-sense-delete)（提问 2019-03-22，超出本次时间窗，仅作背景；访问 2026-07-19）；[Why is my Recycle Bin Empty](https://learn.microsoft.com/en-us/answers/questions/5649648/why-is-my-recycle-bin-empty)（提问 2025-12-06；访问 2026-07-19）；[how to recover file from my deleted recycle bin](https://learn.microsoft.com/en-us/answers/questions/5921098/how-to-recover-file-from-my-deleted-recycle-bin)（提问 2026-06-15；访问 2026-07-19）。

**事实 / 社区信号：** 2025-01-24 的一个 Windows 11 问题报告称本地文件被移动到 OneDrive 回收站而用户没有意识到动作；页面内容未确认根因，且应把用户描述与后续建议分开看。

来源：[Why do random files saved to my computer get deleted in Windows 11?](https://learn.microsoft.com/en-us/answers/questions/3917772/why-do-random-files-saved-to-my-computer-get-delet)（提问 2025-01-24；跟进 2025-04-23；访问 2026-07-19）。

**推测：** 安全释放的核心体验是“我知道将要发生什么、为什么这样分类、是否可撤回、失败后发生什么”，而不是承诺任何删除都可恢复。

## 三、公开竞品能力：哪些已经成熟，哪些仍分散

### WinDirStat：路径定位和 Treemap 是行业基线

**事实：** WinDirStat 官方页面说明它扫描选定磁盘/目录，并提供按子树大小排序的树、Largest Files、Duplicate Files、Search Results、File Watcher、Treemap 和扩展名统计；Treemap 面积与文件大小/子树大小相关。页面未显示明确发布日期，本次访问 2026-07-19。

来源：[WinDirStat official site](https://windirstat.net/)（页面发布日期/更新时间未显示；访问 2026-07-19）。

**事实：** WinDirStat GitHub README 还列出保存/加载扫描、逻辑/物理大小、硬链接、搜索过滤、文件监视、CSV、移动/删除文件、清空回收站和 Windows 维护入口等能力；该仓库页面在访问时显示约 3.7k stars、39 issues，并有 2026-07-01 的 2.7.0 release。

来源：[WinDirStat GitHub repository](https://github.com/windirstat/windirstat)（公开指标与 README 观测 2026-07-19）；[WinDirStat releases](https://github.com/windirstat/windirstat/releases)（2.7.0 发布 2026-07-01；访问 2026-07-19）。

**社区信号：** 2024-11-28，一位 WinDirStat 用户请求图像预览，因为检查数千个文件夹很烦；其后说明有应用在多个文件夹生成图片，需要优先查看包含多个文件的文件夹。

来源：[Image preview · WinDirStat Discussion #139](https://github.com/windirstat/windirstat/discussions/139)（创建 2024-11-28；访问 2026-07-19）。

**社区信号：** 2026-06-28，一位用户请求 WinDirStat 集成 InstallerClean；这反映“找到空间消费者后还想理解/处理安装器残留”的场景，但只是单个功能请求。

来源：[Feature Request: Integrate with InstallerClean](https://github.com/windirstat/windirstat/issues/588)（创建 2026-06-28；访问 2026-07-19）。

**判断：** WinDirStat 已经把“哪里最大”做得很完整，SlothSpace 不应把基础 Treemap 当作核心创新；应用归属、证据、变化和安全动作才可能形成区别。

### WizTree：速度、MFT、过滤和文件级分析已经很强

**事实：** WizTree 官方页面强调 NTFS 上直接读取 MFT、Treemap、大文件、重复文件和 CSV 导出，并声称个人使用免费；“46x faster”等是厂商营销口径，不应作为本研究的统一性能结论。页面未显示明确发布日期，本次访问 2026-07-19。

来源：[WizTree official site](https://diskanalyzer.com/)（页面发布日期/更新时间未显示；访问 2026-07-19）。

**事实：** WizTree 官方 changelog 显示 2024-2026 持续增加或修复与空间理解有关的功能：2024-07 的文件夹 MFT 扫描选项、2024-10 的 Reserved Space、2025-08 的按时间过滤、2025-11 的扫描进度和 OneDrive 修复、2026-03 的更新与文件重命名/安全修复。

来源：[What's New in WizTree](https://diskanalyzer.com/whats-new)（版本日期见页面：2024-07-29、2024-10-24、2025-08-26、2025-11-24、2026-03-04/23；访问 2026-07-19）。

**判断：** WizTree 证明个人用户愿意使用高性能、文件级、可过滤的工具；但公开功能叙事仍以文件/路径/大小/分配空间为中心，没有看到“应用资产账本 + 风险分类 + 官方卸载”作为主模型。

### TreeSize：增长跟踪已存在，且部分能力面向付费/专业用户

**事实：** TreeSize 官方功能页列出保存索引、再次加载、比较两个扫描结果、显示哪些文件夹增长，以及用 Windows snapshots 查找空间增长；它还提供文件类型、文件所有者和文件年龄等统计。

来源：[TreeSize Main Features](https://www.jam-software.com/treesize/features.shtml)（页面发布日期/更新时间未显示；访问 2026-07-19）。

**事实：** TreeSize 官方产品页把“Compare your Disk Space Usage over Time”列为 TreeSize Personal 的能力，并把定期扫描、比较报告和阈值告警列为 Professional 能力；TreeSize Free 主要是个人非商业用途的可视化与文件级定位。

来源：[TreeSize official product page](https://www.jam-software.com/treesize)（页面发布日期/更新时间未显示；访问 2026-07-19）。

**事实：** TreeSize 变化记录显示 9.7 版本于 2026-02-17 发布，包含扫描性能和搜索目标输入改进；页面还记录了多个历史版本。

来源：[TreeSize Last Changes](https://www.jam-software.com/treesize/changes.shtml)（版本 9.7 日期 2026-02-17；访问 2026-07-19）。

**判断：** “历史比较”不是未被满足的空白。SlothSpace 若实现 Timeline，应聚焦个人设备的低门槛、解释性和应用归因，而不是复制企业报告、定时任务或服务器审计。

### SpaceSniffer：视觉探索和轻量便携仍有吸引力

**事实：** Uderzo 官方下载页把 SpaceSniffer 定义为用于 Windows 的磁盘空间可视化工具，并提供 x64 版本；官方 alternative download 页面列出 2025-2026 的 2.0.1.4、2.0.2.5、2.0.3.12、2.0.5.18、2.1.0.21 和 2.2.0.27，最新列出的 2.2.0.27 发布说明日期为 2026-03-25。

来源：[SpaceSniffer official download](https://www.uderzo.it/main_products/space_sniffer/download.html)（页面发布日期/更新时间未显示；访问 2026-07-19）；[SpaceSniffer alternative download](https://www.uderzo.it/main_products/space_sniffer/download_alt.html)（版本日期见页面，最新 2026-03-25；访问 2026-07-19）。

**事实：** 官方 release notes 记录过高 DPI、Unicode、Alternate Data Streams、快照/导出、删除视图行为和稳定性等更新；这表明视觉地图、文件系统细节和长时间维护仍是产品关注点。

来源：[SpaceSniffer release notes](https://www.uderzo.it/main_products/space_sniffer/release_notes.html)（页面未显示统一发布日期；各版本日期见官方下载页；访问 2026-07-19）。

**判断：** SpaceSniffer 的价值是“快速看到一张空间地图”，但公开资料没有显示应用归属或按应用安全决策模型。它进一步说明“好看的 Treemap”本身不足以回答 SlothSpace 的全部研究问题。

### Czkawka / dupeGuru：相邻的重复项需求很强，但不等于应用归属

**事实：** Czkawka 官方 GitHub README 列出重复文件、空目录、大文件、临时文件、相似图片/视频、坏文件、缓存等多个工具；仓库在访问时显示约 32.2k stars、286 issues、41 releases，12.0.0 于 2026-06-28 发布，并说明 Czkawka GTK 12.0 是最后一个 GTK 发布版，用户被建议迁移到 Krokiet。

来源：[Czkawka GitHub repository](https://github.com/qarmin/czkawka)（公开指标与 README 观测 2026-07-19）；[Czkawka releases](https://github.com/qarmin/czkawka/releases)（12.0.0 发布 2026-06-28；访问 2026-07-19）。

**社区信号：** 2026-03-22，一位 Windows 用户报告在外置盘运行 Czkawka 四小时没有结果，连桌面测试目录中明确复制的两个 TXT 文件也没有找到；这反映扫描配置、模式选择和反馈状态会成为普通用户的障碍，不代表 Czkawka 在所有环境中都失败。

来源：[Czkawka issue #1845](https://github.com/qarmin/czkawka/issues/1845)（创建 2026-03-22；访问 2026-07-19）。

**社区信号：** 2025-12-04，一位 Krokiet 用户报告 GUI 没找到明确重复文件，但 CLI 找到了；用户担心 GUI 漏掉更多匹配。

来源：[Czkawka issue #1699](https://github.com/qarmin/czkawka/issues/1699)（创建 2025-12-04；访问 2026-07-19）。

**社区信号：** 2024-10-25，一位 Czkawka 用户询问多个 Windows GUI/console 压缩包的差异，并直接问“如何知道该下载哪个版本”。

来源：[Czkawka issue #1379](https://github.com/qarmin/czkawka/issues/1379)（创建 2024-10-25；访问 2026-07-19）。

**事实 / 社区信号：** dupeGuru 官方仓库将其定义为跨平台重复文件 GUI；2024-05-13 的 issue 报告 Windows 11 250% 缩放下 UI 和菜单小到不可用。

来源：[dupeGuru GitHub repository](https://github.com/arsenetar/dupeguru)（README/公开指标观测 2026-07-19）；[dupeGuru issue #1230](https://github.com/arsenetar/dupeguru/issues/1230)（创建 2024-05-13；访问 2026-07-19）。

**判断：** 重复项工具的公开活跃度支持“用户会为释放空间投入时间”，但重复检测是 SlothSpace 明确不纳入的边界；它们的误报、配置和可访问性问题也提醒 SlothSpace 必须保持保守与可解释。

## 四、公开活跃度指标：只能作代理，不能当用户量

| 项目         | 2026-07-19 公开观测                                                       | 可支持的判断                            | 不能支持的判断                                            |
| ------------ | ------------------------------------------------------------------------- | --------------------------------------- | --------------------------------------------------------- |
| WinDirStat   | GitHub 约 3.7k stars、39 issues；2.7.0 于 2026-07-01 发布                 | 项目有公开兴趣并持续维护                | 不能推导安装量、活跃用户或市场规模                        |
| Czkawka      | GitHub 约 32.2k stars、286 issues、41 releases；12.0.0 于 2026-06-28 发布 | 重复/空间清理相邻问题有明显开源关注度   | stars 不等于 Windows 用户，更不等于日活                   |
| dupeGuru     | GitHub 约 7.7k stars、530 issues、14 pull requests                        | 老牌重复文件项目仍有可见社区资产        | issue 数量不能代表需求强度或产品质量                      |
| WizTree      | 官方 changelog 有 2024-2026 多次版本记录，4.31 于 2026-03-23              | 商业项目仍在持续迭代                    | 官网没有可核验的个人下载总数                              |
| TreeSize     | 官方 change log 显示 9.7 于 2026-02-17                                    | 专业/个人版持续维护，增长比较是现有能力 | “millions of users”等厂商营销表述未作为本研究的用户量证据 |
| SpaceSniffer | 官方下载页列出 2.2.0.27，日期 2026-03-25                                  | 项目仍有 2025-2026 发布活动             | 没有可靠的官方累计下载量或活跃用户数                      |

**方法限制：** 本次没有把第三方下载站的下载数、厂商 testimonial、GitHub stars 或 release asset 反应数转译成用户量。它们最多说明公开可见度、维护活动或兴趣信号。

## 五、需求是否“未被充分满足”的判断矩阵

| 需求         | 外部证据强度                                                         | 已被满足的部分                                                       | 未充分满足的部分                                                         | SlothSpace 可验证的切入点                                                      |
| ------------ | -------------------------------------------------------------------- | -------------------------------------------------------------------- | ------------------------------------------------------------------------ | ------------------------------------------------------------------------------ |
| 理解磁盘占用 | **中高**：Windows Q&A 多个 2024-2026 具体案例                        | Windows 类别、Cleanup recommendations；竞品路径树、Treemap、大小排序 | 隐藏 AppData、权限、NTFS allocation、更新/云同步导致的“类别和文件对不上” | 展示逻辑大小/实际占用、未知/权限原因，并把类别与具体路径对齐                   |
| 按应用归属   | **中高，但规模待证**：64 GB vs 40 GB、AppData 解释、找不到增长源     | Installed apps 可卸载；路径工具可定位目录                            | 公开功能页未见普遍的跨路径应用聚合、归属证据、低置信度状态               | 用安装位置、卸载器、签名/进程/快捷方式等证据生成应用资产视图；不确定时明确未知 |
| 跟踪增长     | **高触发、非普遍性证据**：用户自己做 spreadsheet，Q&A 明确无历史分解 | TreeSize 已有索引/比较/历史；WizTree 有实时文件变化和时间过滤        | 普通用户不一定知道如何建立基线；增长很少直接关联应用和行动               | 本地快照、稳定布局、增长/缩小/新增/删除分类，并显示“证据不足”                  |
| 安全释放     | **中高**：Storage Sense、回收站、恢复和误解/担忧案例                 | Windows 回收站、官方卸载、Storage Sense 配置与 File Recovery         | 清理器常把“删除、卸载、缓存、用户数据”放在相近语境；用户难判断可恢复性   | Cleanup Basket 预演、默认回收站、官方卸载、用户数据默认保留、逐项结果和重扫    |

**总体判断：** 这不是“没有竞品”的空白，而是“需求链被不同产品分割”的机会。Windows 负责系统分类和维护，路径分析器负责找大项，TreeSize 负责专业历史/报告，重复工具负责另一类清理；没有充分证据表明个人用户已有一个低门槛、端到端的“占用解释 → 应用归属 → 增长追踪 → 安全释放”闭环。

## 六、推测、反证与待验证假设

### 当前最可信的推测

- **推测 P1：** 用户在空间告急时首先需要“找出原因”，不是立即删除；2026-03 Q&A 的用户明确说自己更想知道什么在吃空间，而不是继续清理。
- **推测 P2：** 应用归属的价值来自减少跨路径猜测，尤其是程序文件、缓存、配置和用户数据分散时；但应用归属错误会比不归属更危险。
- **推测 P3：** 时间线的价值在于把“空间变化”转化为“可行动的归因”，而不是单独展示历史图表；TreeSize 已经证明比较本身是成熟能力。
- **推测 P4：** 可信的安全边界可能是产品采用的关键理由之一，但“回收站”不是所有删除场景的万能恢复保证，必须在 UI 中明确限制。

### 反证与需要保持克制的地方

- 公开社区材料有明显选择偏差：遇到问题的人更可能发帖；不能估算普通 Windows 用户中有多少人需要该产品。
- WinDirStat、WizTree、TreeSize、SpaceSniffer 已经解决了大量“找大文件/目录”的问题；SlothSpace 若只做更现代的 Treemap，需求验证不足以支持进入。
- TreeSize 已经覆盖增长比较、报告和快照；“时间变化”必须与应用解释和安全动作结合，不能单独包装为原创空档。
- “应用归属”不是天然可判定事实。共享运行库、游戏库、浏览器 profile、云同步、便携应用和用户自己创建的目录都会产生歧义。
- Microsoft Q&A 的部分回答包含独立顾问或 AI-generated answer；本笔记把用户问题和微软官方文档当作主要事实，把回答中的未验证根因仅作背景，不当作产品承诺。

### 待验证假设

1. **H1：** 在同一磁盘任务中，带“应用聚合 + 证据链”的视图比纯目录树更能让用户正确决定“保留、清缓存、官方卸载或回收站删除”。
2. **H2：** 用户能理解“置信度/未知”与“安全概率”不同；如果不能，置信度 UI 反而会增加误操作风险。
3. **H3：** 用户愿意先建立本地快照并等待后续比较；若不愿意，Timeline 需要在首次扫描后就提供可理解的基线价值。
4. **H4：** Cleanup Basket 的预演、预计释放量、可恢复性和执行结果能提高撤回/修改质量，而不只是增加步骤。
5. **H5：** 个人用户真正愿意为“应用归属 + 安全动作”切换工具，而不是继续使用 WizTree/WinDirStat 找到大目录后手动处理。

## 七、建议的下一步验证，不是本次研究的事实结论

- 做 6-10 个 Windows 个人用户任务测试：给定“C: 快满”“某应用疑似增长”“更新后少了 20 GB”“只想清缓存不碰用户数据”四类任务，比较纯路径树、Windows Storage 和 SlothSpace 概念原型。
- 对同一设备建立人工基准：应用安装目录、AppData、缓存、用户数据、共享组件、回收站、系统/未知空间分别标注，测试归属证据的准确率和低置信度覆盖率；不要先用未经验证的准确率宣称。
- 对 Timeline 设定可量化任务：用户能否找出两个快照间最大的增长项、指出增长应用、判断是否可行动；记录完成时间、错误归因和撤回行为。
- 对 Cleanup Basket 做安全可用性测试：用户是否能区分官方卸载、缓存清理、回收站删除、永久删除和保留用户数据；所有状态使用合成目录、临时根和可恢复测试环境。
- 后续若需要规模证据，应单独做问卷/日志/下载漏斗研究；本次公开来源不足以回答用户量、频率、付费意愿或市场规模。

## 来源范围与完整性说明

本次优先使用 Microsoft 官方文档、Microsoft Q&A、竞品官方站点、官方 GitHub 仓库/issue/discussion。所有关键事实在正文附了直接 URL、发布日期/更新时间（可得时）和访问日期。没有修改任何代码或既有文档；本文件是本次研究唯一新增文件。
