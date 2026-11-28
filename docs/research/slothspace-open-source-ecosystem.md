# SlothSpace 开源生态与缺口调研

## 研究范围

- 调研日期：2026-07-19。
- 目标：判断 Windows 本地磁盘理解、空间可视化、快照比较和安全释放方向是否存在值得单独维护的开源缺口。
- 说明：GitHub stars、forks、issues、commits 和 releases 是公开活跃度代理，不是用户数、下载量或贡献者留存率。

## 摘要

1. “磁盘快满但不知道原因”是真实问题；Windows Storage、WinDirStat、WizTree、TreeSize 和各种脚本已经覆盖了大量路径定位任务。
2. 通用 Space Map/Treemap、跨平台可视化、快照比较和现代 Windows UI 都已有开源或商业实现，不能单独构成 SlothSpace 的开源理由。
3. 更有潜力、但尚未被用户验证的切口是：把散落路径解释为应用资产，并给出可审查的证据、置信度、未知状态和保守的行动语义。
4. 本次抽样没有发现多个项目反复提出“跨路径应用归属 + 证据链 + 缓存/用户数据/卸载分离”的高频 Issue；这是证据不足，不是市场空白。
5. 规则、合成夹具、准确率基准、快照/归属交换格式可能形成开源资产，但前提是先证明外部用户真的需要它们。

## 开源项目观察（GitHub 数据查询日期：2026-07-19）

| 项目                                                                            | 公开状态观察                                                       | 主要覆盖                                                          | 对 SlothSpace 的含义                                                             |
| ------------------------------------------------------------------------------- | ------------------------------------------------------------------ | ----------------------------------------------------------------- | -------------------------------------------------------------------------------- |
| [WinDirStat](https://github.com/windirstat/windirstat)                          | 约 3.7k stars、39 issues；2.7.0 于 2026-07-01 发布；GPL-2.0        | Windows 目录树、Treemap、搜索、重复项、文件监视、清理入口         | 已是开源 Windows 路径分析基线；基础地图不应重复造轮子                            |
| [Czkawka](https://github.com/qarmin/czkawka)                                    | 约 32.2k stars、286 issues、732 commits；MIT/GPL 组件组合          | 重复、相似、临时、空目录、坏文件等多种清理任务                    | 证明相邻释放空间需求有开源兴趣，但不是应用资产归属工具                           |
| [Filelight](https://github.com/KDE/filelight)                                   | KDE 项目，约 278 stars、2,002 commits、304 tags                    | 环形图空间可视化，跨平台桌面集成                                  | 可视化本身已有成熟社区归属；其模型不是 Windows 应用账本                          |
| [dua-cli](https://github.com/Byron/dua-cli)                                     | 约 6k stars、1,127 commits；MIT；v2.38.0 于 2026-07-14 发布        | 高性能 CLI/TUI 扫描，可选删除                                     | 性能和 CLI 生态已有强实现；SlothSpace 不应以扫描速度竞争                         |
| [SpaceMan](https://github.com/salihgerdan/spaceman)                             | 约 69 stars；GPL-3.0；v0.2.1 于 2026-06-23 发布                    | Rust、Treemap、实时扫描，Linux-first                              | 小型 Rust 可视化项目容易长期停留在个人维护规模                                   |
| [Delta](https://github.com/chuunibian/delta)                                    | 约 66 stars；MIT；v0.1.8 于 2026-05-31 发布                        | Rust/Tauri/React/SQLite，手动保存快照并比较增长                   | Timeline 已有相近开源实现；SlothSpace 必须把变化和应用归因绑定                   |
| [PowerToys DiskAnalyzer](https://github.com/valley-soft/powertoys-diskanalyzer) | 约 6 stars、113 commits；MIT；v1.3.3 于 2026-06-26 发布            | PowerToys/Command Palette 插件与独立 WinUI 应用，读目录大小且只读 | 新的 Windows 原生入口正在覆盖“快速查看空间”；插件/集成可能比独立通用工具更易分发 |
| [dupeGuru](https://github.com/arsenetar/dupeguru)                               | 约 7.7k stars、530 issues；GPL-3.0；最新 release 显示为 2022-07-09 | 跨平台重复文件 GUI                                                | 高 stars 不代表维护健康；README 明确列出平台、翻译和文档维护缺口                 |
| [Winapp2](https://github.com/MoscaDotTo/Winapp2)                                | 约 1k stars、2,826 commits；CC-BY-SA-4.0                           | 社区维护的 Windows 清理规则数据库                                 | 规则数据确实可以形成社区资产，但规则安全、来源和许可证会成为持续维护责任         |

GitHub 的 [disk-usage-analyzer topic](https://github.com/topics/disk-usage-analyzer) 当前列出多个 Rust、Python、C++、C# 等项目，说明“再做一个磁盘分析器”不是低竞争方向。Topic 列表不代表质量或用户量，只能证明重复项目持续出现。

## 平台与商业替代

- [Windows Storage settings](https://support.microsoft.com/en-us/windows/experience/storage-filemanagement/storage-settings-in-windows) 已提供 Installed apps、Temporary files、System & reserved 等类别，并提供 Storage Sense、Cleanup recommendations 和其他磁盘入口。
- [Windows free-up guidance](https://support.microsoft.com/en-us/windows/experience/storage-filemanagement/free-up-drive-space-in-windows) 已覆盖临时文件、大文件/未使用文件、云同步文件和未使用应用，并在清理前显示预计释放量。
- [WizTree](https://diskanalyzer.com/) 以 NTFS MFT 读取、Treemap、大文件、重复项和 CSV 为卖点，个人使用免费且持续更新；社区用户常把它与 WinDirStat 比较，并偏好其速度。
- [TreeSize](https://www.jam-software.com/treesize/features.shtml) 已提供文件类型/所有者分析、索引保存、扫描比较、增长跟踪、报告和专业版调度能力。历史比较不是空白。
- [FreeSize](https://freesize.ch/en/) 已提供本地只读 Treemap/Sunburst，并把监控和历史作为另一路能力；[ClearSweep](https://clearsweep.app/) 则把现代 Windows UI、离线、保护路径和延迟删除作为独立产品卖点。现代 UI 与本地优先容易被复制。

## 用户与 Issue 信号

- [Reddit：Computer storage not adding up](https://www.reddit.com/r/techsupport/comments/1u02ofa/computer_storage_not_adding_up/) 中的用户无法解释 Steam 相关目录占用与游戏总大小的差异；回答首先推荐 WizTree/WinDirStat，并提醒不要随机删除。它证明排查场景真实，但也证明现有工具是默认答案。
- [Reddit：Storage is almost full](https://www.reddit.com/r/techsupport/comments/1t6kitb/storage_is_almost_full_and_i_dont_know_why/) 中用户用 WinDirStat 找到并释放大量空间，评论继续在 WizTree、TreeSize 和 WinDirStat 之间比较速度与可读性。单个成功案例不能证明需要新工具。
- [Czkawka issue #1845](https://github.com/qarmin/czkawka/issues/1845) 反映普通用户可能无法判断扫描模式、配置和等待状态；这是可用性问题，不是应用归属需求的证据。
- [WinDirStat issue #105](https://github.com/windirstat/windirstat/issues/105) 反映用户想要命令行/定期扫描能力；采样的 WinDirStat 请求更多集中在自动化、预览和安装器残留等局部功能，而非跨路径应用资产账本。

Windows 的 [ApplicationData 语义](https://learn.microsoft.com/en-us/uwp/api/windows.storage.applicationdata?view=winrt-26100) 也说明 Local、LocalCache、Roaming、SharedLocal、Temporary 的持久性和可恢复性不同；因此“看到 AppData 就能归类为可清理缓存”是错误的简化。

## 判断

### 已有充分覆盖的能力

- 目录/文件大小、Treemap、最大文件、扩展名、重复项、CSV、基本删除。
- 纯本地和无账号并不稀缺；WizTree、TreeSize、FreeSize、ClearSweep 等都强调本地处理或离线特性。
- 快照比较和增长追踪已有 TreeSize 与 Delta；它们不能自动证明应用归因，但足以否定“Timeline 本身是空白”。

### 值得验证的可能缺口

1. 以应用/工作流为中心，把 Program Files、AppData、缓存、项目和共享路径聚合，同时保留路径级证据。
2. 把“未知”作为有效结果，而不是强行归属；用安装位置、签名、规则、文件语义等证据解释置信度。
3. 将发现和行动分开：官方卸载、缓存处理、用户数据保留、普通回收站删除不共享同一个“清理”语义。
4. 建立可匿名化的 Windows 规则夹具、错误案例和准确率基准，让贡献者能够新增规则而不是提交真实磁盘数据。

这些缺口可能长期存在的原因，不一定是现有项目忽视：应用数据分散且共享、版本和安装方式变化大、错误归属有数据损失风险，而用户通常只在磁盘告急时偶尔使用工具。实现和维护成本可能高于普通用户收益。

## 对 SlothSpace 的建议

- 首先验证“应用归属解释”是否改善任务结果，不要先完成全量 App Map、官方卸载、Timeline 和清理闭环。
- 首个外部验证版本应保持只读，覆盖很小的受支持应用/开发工作流集合，并展示证据与 unknown；静态规则可以接受，但必须有正/负夹具和来源。
- 将最可能形成长期资产的部分独立看待：规则 schema、匿名夹具、基准、归属/风险 DTO、贡献指南。当前仓库中的内部 crate 只有在真实使用中稳定后，才有资格成为公共库。
- 不复制 WinDirStat GPL 代码、Czkawka 的规则/资产或 Winapp2 数据；首次外部贡献前完成第三方依赖和数据许可证审计。
- 公开发布前补齐实际的 `CONTRIBUTING.md`、`SECURITY.md`、行为准则、支持范围、安装产物和已知限制。仓库现有 [OPEN_SOURCE.md](../OPEN_SOURCE.md) 仍将这些列为待办。

## 结论

截至 2026-07-19，开源生态支持“问题存在”和“工程挑战有价值”，但不支持“SlothSpace 的独特差异已经被证明”。当前最合理的决策不是继续扩大功能，而是用小型只读原型验证：应用归属证据能否让真实 Windows 用户比 WizTree/WinDirStat/TreeSize 更快、更准确地回答“谁占了空间、我能否安全处理”。
