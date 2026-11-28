# SlothSpace 基础首发竞品调研

日期：2026-11-06。仅采用作者、产品官网及官方仓库的一手资料；未下载或运行竞品。下文“事实”指官方文档记载，未经实机验证；“建议／推断”不代表已获市场验证或发布验收。

**建议：复用成熟 M1/M2/M3，先发 Windows 只读基础版：“选目录 → 扫描 → 找到大项 → 核实路径／资源管理器定位 → 用户自行处理 → 重扫”。首包主要开放 M1/M2，M3 的定位等辅助逻辑按既有边界复用，篮子写能力保留给下一独立版本；M4B、M4C、M5 后置。**这与当前[基础版计划](./BASIC_RELEASE_PLAN.md)一致。

## DiskTree 身份核实

- **事实：目标是 [`tobi/disktree`](https://github.com/tobi/disktree)**，Rust + GPUI 项目。作者的 [GitHub 主页](https://github.com/tobi) 标注 Tobias Lütke、Shopify，并列出该仓库；[Shopify 官方履历](https://www.shopify.com/investors/board-of-directors)确认其为联合创始人。证据支持“Tobi 的项目”，不应称为 Shopify 官方产品。
- **事实：[`www.disktree.org`](https://www.disktree.org/) 展示另一套商业 Mac 产品信息**：macOS 13+、Swift、免费查看、Pro 清理与提醒。该站信息不能替代上述仓库证据；本次未发现两者存在作者或授权关系的一手证明，不把它归于 Tobi。
- **版本口径：**查询官方 latest 发布接口，DiskTree 为 [v0.11.0，2026-10-04](https://github.com/tobi/disktree/releases/tag/v0.11.0)，WinDirStat 为 [2.9.3，2026-10-11](https://github.com/windirstat/windirstat/releases/tag/release/v2.9.3)；WizTree 官网最新条目为 [4.33，2026-09-16](https://diskanalyzer.com/whats-new)。DiskTree 以下依据发布标签 README，避免把 main 分支新增能力当成已发布功能。

## 官方事实对照

| 产品                      | 平台、分发、免费／付费边界                                                                                                                                                                                                                                                     | 初始用户闭环                                                                                                                                                                   | 删除工作流与恢复边界                                                                                                                                                                                                                                                                                                  |
| ------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Tobi DiskTree**         | Linux／Omarchy、macOS、Windows 10/11；官方 Release 提供 x64、ARM64 压缩包，Windows 解压运行；MIT 开源，README 未列付费功能层。[安装与许可](https://github.com/tobi/disktree/blob/v0.11.0/README.md#install)、[发布资产](https://github.com/tobi/disktree/releases/tag/v0.11.0) | 扫描目录／卷 → Treemap 钻取 → 标记多个目标 → Review → 执行 → 重扫并展示实际空间变化。[使用说明](https://github.com/tobi/disktree/blob/v0.11.0/README.md#use)                   | 有可撤回标记与复核清单；可用时默认移入垃圾箱，另有需确认的永久删除。Windows 使用 Shell 回收站，并会对无法回收的销毁操作提示，不能据此推断“永不永久删除”。[删除](https://github.com/tobi/disktree/blob/v0.11.0/README.md#removing)、[Windows 差异](https://github.com/tobi/disktree/blob/v0.11.0/README.md#on-windows) |
| **WizTree**               | Windows 安装器／便携 ZIP；现另有 macOS 12+ 的 WizTreeMac。个人使用免费，商用须购买相应支持码／企业许可；免费版已有核心扫描、Treemap、搜索，付费另去除捐赠提示并提供支持。[下载与版本](https://diskanalyzer.com/download)、[授权](https://diskanalyzer.com/eula)                | 扫描磁盘／目录 → 目录树、Treemap、按大小排列的 File View → 搜索并选择 → 可删除文件／目录。[功能](https://diskanalyzer.com/about)                                               | 官网确认支持删除、多选及检测已删除项目；本次官方文本未充分明确当前默认回收站、永久删除选项及无法回收时的回退行为，**不作恢复保证**。[功能](https://diskanalyzer.com/about)、[变更记录](https://diskanalyzer.com/whats-new)                                                                                            |
| **WinDirStat**            | Windows，免费开源；官网链接官方 GitHub 的 x86／x64／ARM64 MSI、便携包及 Microsoft Store，无收费功能层。[官网](https://windirstat.net/)、[分发](https://windirstat.net/download)                                                                                                | 选择盘／目录 → 按大小、Largest Files 或 Treemap 定位 → Explorer／属性核实 → 处理 → Refresh Selected。[官方清理指南](https://github.com/windirstat/windirstat/wiki/Cleaning-Up) | 普通文件推荐 Delete（回收站）；另有 Shift+Delete 永久删除及可配置确认。指南明确不以删安装目录代替卸载。[操作与边界](https://github.com/windirstat/windirstat/wiki/Cleaning-Up)                                                                                                                                        |
| **DaisyDisk（体验参考）** | macOS；官网独立版及 Mac App Store，商店版高级能力有限制。一次购买，免费试用可扫描、浏览、预览，应用内删除需付费。[官网](https://daisydiskapp.com/)、[试用边界](https://daisydiskapp.com/guide/full-vs-trial)、[版本差异](https://daisydiskapp.com/guide/4/en/Editions/)        | 扫描 → 放射图钻取与预览 → 加入 Collector → 展开复核 → Delete。[官方指南](https://daisydiskapp.com/guide/4/en/DeletingFiles/)                                                   | Collector 中尚未删除；执行有 5 秒取消窗口，随后**永久删除，不经系统垃圾箱**。可借鉴收集与复核交互。[删除说明](https://daisydiskapp.com/guide/4/en/DeletingFiles/)                                                                                                                                                     |

## 对基础首发的判断与最小范围

**推断：**这些官方入口共同突出“找到占用 → 用户核实 → 决定处理”。完整 Windows 应用归属、可信卸载和多时间点历史并非完成这个闭环的必要条件；这支持缩小首发范围，但不能证明用户需求或商业成功。WizTree、DiskTree 已有 NTFS MFT 快速路径，不宜用未经同条件测量的“更快”定位竞争。[WizTree 原理与权限](https://diskanalyzer.com/faq)、[DiskTree Windows 实现](https://github.com/tobi/disktree/blob/v0.11.0/README.md#on-windows)

建议按以下顺序收口，优先复用已验收实现：

1. **M1 扫描：**用户明确选择本地目录；保留后台进度、取消、权限与部分失败、逻辑大小／实际占用说明。操作继续遵守既有完整扫描准入，不把读不到写成零。[M1 证据](./M1_REPORT.md)
2. **M2 定位：**Space Map、目录树／等价列表、面包屑、大小排序、既有搜索筛选与详情联动；保留键盘、主题、减少动画和降级。首页直接服务扫描与查找。[M2 证据](./M2_REPORT.md)
3. **M3 后续复用：**保留现有实现，首包不注册预演／确认／执行命令，不初始化清理审计数据库。下一版开放篮子时，复用 Rust 预演、风险确认、身份重验、系统保护与回收站；Unknown 不自动入篮，用户数据默认保留，无法回收即阻止／报告，禁止永久删除回退或删安装目录代替卸载。[当前首包边界](./BASIC_RELEASE_PLAN.md)、[M3 实现](./M3_REPORT.md)、[安全证据](./M3_SAFETY_AUDIT.md)
4. **闭环反馈：**首包保留重新扫描和真实错误说明；后续篮子版复用逐项结果、日志和局部重扫，区分源目录减少量与卷可用空间变化。移入回收站可能暂不增加卷空闲空间，不能把选中大小或移入量称为“已释放”。[M3 结果语义](./M3_REPORT.md)
5. **交付收口：**先验证受测 Windows 11 x64 安装包与免安装 ZIP，提供固定官方分发来源、校验值、设置位置和已知限制；其他环境按证据扩展。保持本地、免费、无付费墙。基础包关闭应用／工作流解释、卸载、快照与 Timeline，按 Rust 构建能力限制入口，保留开发模式的成熟模块。[交付计划](./BASIC_RELEASE_PLAN.md)、[产品边界](./PRODUCT.md)

**明确后置：**M4B 应用身份／归属、M4C 官方卸载与缓存／设置／用户数据分离、M5A 快照对比、M5B Timeline。M4B 仍在验收中，不应为基础版继续扩展来源或规则；也不引入 MFT／USN、重复文件、AI、云服务或一键清理。[M4B 看板](./M4B_STATUS.md)、[里程碑边界](./MILESTONES.md)

**路线与发布门槛：**当前[基础版计划](./BASIC_RELEASE_PLAN.md)已采用只读 Preview 路线，完整 M4/M5 不再是该窄版前置，完整产品 M6 的要求继续保留。M1/M2/M3 验收不等于发行就绪：首包仍需按实际只读能力和支持范围补齐设计、安全、隐私、原生与安装分发证据；M3 的回收站禁用／配额／超大目标、额外 Windows／DPI／辅助技术缺口继续约束未来清理版，不因首包关闭写能力而算作通过。[现行路线](./MILESTONES.md)、[M3 遗留证据](./M3_REPORT.md#m3-closure-and-m6-rc-blockers)

本次仅调研及核对现有文档，未运行构建、测试或原生验收；竞品性能、删除失败行为与恢复效果未实测。建议的差异点是清楚的占用解释、复核与结果反馈，不能宣传为“最快”“绝对安全”或“保证恢复”。
