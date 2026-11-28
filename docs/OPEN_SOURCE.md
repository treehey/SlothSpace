# SlothSpace Open Source Guide

> 本文定义 SlothSpace 的开源协作、规则审查与发行治理准则。仓库根目录已落地 [`LICENSE`](../LICENSE)、[`CONTRIBUTING.md`](../CONTRIBUTING.md)、[`CODE_OF_CONDUCT.md`](../CODE_OF_CONDUCT.md)、[`SECURITY.md`](../SECURITY.md)、[`PRIVACY.md`](../PRIVACY.md) 与 [`CHANGELOG.md`](../CHANGELOG.md)（中文对照位于 [`docs/i18n/`](./i18n/)）；本文不替代正式法律意见。

## 1. 开源目标

SlothSpace 公开开发的目的不是用功能数量竞赛，而是让存储归属、风险判断和清理规则可审查。核心扫描、归属、规则、预演、可视化和本地存储应保持开源；不通过闭源云服务、付费墙或远程账户隐藏关键能力。

社区参与的底线：安全优先于规则数量，证据优先于绝对断言，用户数据默认保留，讨论尊重用户与竞品。

## 2. 许可证建议

### 长期建议：MIT OR Apache-2.0 双许可证

Rust 生态普遍接受该组合，贡献者和下游可以任选其一：

- MIT 简短、宽松、易理解；
- Apache-2.0 提供明确专利授权与终止条款；
- 双许可证便于 Rust/JS 下游复用领域 crate 或可视化 package。

当前 M0 骨架已经放入 MIT 许可证，Cargo metadata 也按 `MIT` 保持一致。若维护者采纳长期双许可证建议，应在首次外部贡献前完成：仓库根改为 `LICENSE-MIT`、`LICENSE-APACHE`，Cargo 包改用 `license = "MIT OR Apache-2.0"`，并同步 README/CONTRIBUTING。贡献默认采用当时仓库的同一许可证，并在 CONTRIBUTING 中明确。

需要在公开前完成的法律/来源检查：

- 所有代码、图标、字体、截图和合成数据来源明确；
- 第三方依赖许可证与分发义务兼容；
- 不复制竞品 UI、资产、规则或专有数据库；
- Windows、WinGet、WebView2、应用商标仅用于事实描述；
- 应用识别规则不包含从受限来源抓取的专有内容；
- 安装包包含必要 notices。

若维护者保留当前单 MIT 许可证，优点是简洁；Apache-2.0/双许可证则有更明确的专利条款。变更需在首次外部贡献前决定，不要在已有贡献后随意重新许可。

## 3. 仓库行为与沟通

公开前增加 `CODE_OF_CONDUCT.md`（建议 Contributor Covenant）、`CONTRIBUTING.md`、`SECURITY.md`、支持范围和隐私说明。

沟通原则：

- 不用“垃圾”“危险”“净化”等恐吓语气描述用户文件；
- 不贬低 WinDirStat、WizTree、TreeSize 等竞品；
- 对贡献给出具体技术反馈，不攻击作者；
- 安全问题先私下协调，不要求报告者公开 PoC；
- 维护者清楚说明容量，允许说“现在无法承诺时间”。

## 4. 贡献流程

1. 搜索已有 issue/discussion，避免重复。
2. 小型 bug、文档和测试可直接提交 PR；较大功能、数据模型变更、依赖替换和新清理能力先开 design issue。
3. Fork/branch，保持变更单一目的；不要夹带全仓格式化。
4. 添加或更新测试、用户文案、文档和 changeset/release note（达到相应阶段后）。
5. 本地运行与 CI 相同的 lint/test/build；无法运行的平台测试要在 PR 里说明。
6. PR 填写风险、测试证据、截图（UI）、性能数据（声称性能时）和安全影响。
7. 至少一名维护者批准；涉及真实文件操作、卸载、提权、规则或迁移需要安全/code-owner 额外批准。
8. CI 通过、讨论解决后由维护者 squash/rebase/merge，仓库统一一种策略并记录在 CONTRIBUTING。

首阶段建议使用 Developer Certificate of Origin（DCO）`Signed-off-by`，避免复杂 CLA。是否启用 bot 在公开前确定；自动检查不能替代清晰说明。

### 开发约束

- 不引入后端、账户、遥测或插件市场；
- 不加入永久删除、注册表清理、一键优化或自动清理；
- 领域 crate 不依赖 Win32，注册表读取集中在 `windows-integration`；
- 破坏性能力必须经过 Cleanup Basket、Space Guard、确认、日志和重扫；
- 长任务支持取消和结构化进度；
- 公共模块有文档，错误是结构化类型；
- TypeScript 不用 `any` 掩盖协议问题；
- 不以未测量的“极速”“百万级”作为 PR 理由。

## 5. 清理规则贡献

规则不是普通内容数据，而是可能影响用户文件的安全敏感贡献。每条规则提交需包含：

- 稳定 kebab-case ID、英文 name、category 和 risk；
- 窄且可解释的 include path；明确 exclude path；
- 只用白名单变量；不使用递归/宽泛通配符；
- `requires_app_closed`、`send_to_recycle_bin`、`contains_user_data`、`requires_admin`；
- 中英文解释与清理后影响；
- 关联应用、验证过的版本/Windows 版本和信息来源；
- 正向 fixture（应匹配）与负向 fixture（项目/profile/相似目录不应匹配）；
- 预计重新生成行为的证据；不能只写“网上说可以删”；
- 作者确认未包含真实用户名、绝对私人路径、文件清单或专有数据。

自动校验拒绝：

- 整个 AppData、LocalAppData、UserProfile、ProgramData；
- Documents、Desktop、Pictures、Videos、Projects 等用户根；
- `**` 或目录尾 `*`；
- 未知环境变量或变量为空后扩大到根；
- 缺少解释/impact；
- 缓存不进入回收站；
- 用户数据未标 High 风险；
- 系统/共享组件的直接删除建议。

审查者还要人工判断路径是否随版本变化、是否跨应用共享、关闭应用是否足够、是否包含登录态/离线内容/下载、是否真的可再生。通过 schema 不等于规则安全。

规则目录按产品域分组，不以厂商优先级排序。规则修改和删除也要解释兼容性；发现风险时可以先禁用规则再发布修复，不为保持数量而继续启用。

## 6. Issue 分类

建议 labels：

| 类别                                                                      | 用途                                        |
| ------------------------------------------------------------------------- | ------------------------------------------- |
| `bug`                                                                     | 可复现的错误行为                            |
| `safety`                                                                  | 非机密安全/保护模型问题；疑似漏洞转私密渠道 |
| `data-loss-risk`                                                          | 最高优先级的潜在数据损失，限制公开细节      |
| `accessibility`                                                           | 键盘、屏幕阅读器、对比度、motion、DPI       |
| `performance`                                                             | 带环境和测量的性能问题                      |
| `scan` / `ownership` / `rules` / `cleanup` / `snapshot` / `visualization` | 模块范围                                    |
| `windows-10` / `windows-11` / `ntfs` / `exfat`                            | 平台范围                                    |
| `rule-proposal`                                                           | 新规则或规则修订                            |
| `design-proposal`                                                         | 较大架构/交互讨论                           |
| `documentation`                                                           | 文档、示例和本地化                          |
| `good-first-issue`                                                        | 边界明确、无破坏性风险的入门项              |
| `help-wanted`                                                             | 维护者已确认方向并需要协助                  |
| `needs-reproduction`                                                      | 缺少最小复现                                |
| `blocked`                                                                 | 有具体外部依赖/决定，不等同于“难”           |
| `m0`…`m6`                                                                 | 路线图里程碑                                |

Issue 模板要求 SlothSpace/Windows 版本、安装/便携、文件系统、是否 reduced motion、高 DPI、复现步骤和经过脱敏的日志。不要默认要求用户上传目录树、用户名路径、注册表导出或私人截图。

功能请求模板询问用户问题、期望结果、安全/隐私影响和非目标；避免只收集“请加一键清理”。

## 7. Pull Request 要求

每个 PR 描述：

- 问题与范围；
- 方案和被刻意排除的内容；
- 相关 issue/ADR；
- 测试命令与真实结果（通过、失败、未运行）；
- UI 前后截图/录像、主题/窗口/locale；
- 性能声称的 fixture、硬件、原始数据；
- safety checklist：是否接触路径、规则、权限、process、registry、数据库迁移、日志；
- breaking change 和迁移/回退；
- 第三方代码/资产来源与许可证。

Review checklist：

- 模块依赖方向正确，无巨型组件/通用平台工具箱；
- 用户输入、IPC 和平台数据都在可信边界重新验证；
- 错误、取消、部分失败有可见状态；
- 路径/字节/时间/Unicode 不发生静默截断；
- 危险操作负向测试证明不该调用时确实未调用；
- 新依赖必要、维护活跃、许可证可接受、未扩大 Tauri capability；
- 中英文和可访问性同步；
- 文档没有超出测试证据的性能/安全断言。

机器人生成或 AI 辅助的贡献不因来源自动拒绝，但提交者必须理解、测试并对代码负责，披露仓库政策要求的辅助方式；不能用生成内容绕过来源/许可证义务。

## 8. 安全漏洞报告

公开前启用 GitHub Private Vulnerability Reporting，并在 `SECURITY.md` 写明支持版本、响应目标和备用安全邮箱。不要要求报告者先开公开 issue。

报告应包含：受影响版本/commit、影响、最小复现、前置条件和建议缓解。报告者不要附真实用户数据或对第三方系统执行测试。

维护流程：

1. 自动确认收到，不承诺未验证结论；
2. 私下复现并确定严重度、受影响版本与临时缓解；
3. 指定 owner，准备修复、回归测试与公告；
4. 数据损失/命令执行/保护绕过优先于普通 release；必要时禁用规则或撤回产物；
5. 与报告者协调披露时间和 credit；
6. 发布修复与安全公告，说明实际影响、升级方式和恢复限制；
7. 复盘测试/设计缺口，不公开用户敏感信息。

建议响应目标（非 SLA）：3 个工作日内确认，7 天内给出初步分级；关键数据损失风险尽快提供禁用/缓解。维护能力变化时更新目标，不制造虚假保证。

## 9. Release 流程

M0 不发布 GitHub Release。M6 建立正式流程：

1. 从 roadmap 选择内容，冻结范围并更新 changelog/known limitations；
2. clean Windows runner 执行完整 CI、平台/E2E/visual/a11y/migration/规则矩阵；
3. 在 Windows 10/11 x64 对安装版和便携版做 smoke test；
4. 构建版本号、Cargo/npm/Tauri metadata 和 bundle identifier 一致的产物；
5. 生成 SBOM、第三方 notices、hash；签名方案落地后验证签名；
6. 草拟 GitHub Release，列出功能、安全变化、迁移、已知限制、benchmark 环境；
7. 先发布候选给自愿测试者，不自动扫描/上传；
8. maintainer 批准后发布，验证下载、安装、启动、卸载和 portable；
9. 监控公开 issue（不是遥测），出现数据损失风险立即评估撤回/禁用；
10. 保存 release checklist 和测试证据。

采用 Semantic Versioning：0.x 阶段仍要在 release notes 明确 breaking schema/规则/CLI/数据变化。不要仅凭 commit 数量发布。补丁版本不能悄悄增加破坏性能力。

## 10. 路线图治理

产品路线固定 M0–M6 方向：

- M0：产品/架构/安全文档、工程骨架、合成 Treemap 原型；
- M1：真实只读扫描、取消、错误、重解析和硬链接模型；
- M2：完整 Space Map；
- M3：Cleanup Basket 与回收站操作；
- M4：应用与工作流归属、官方卸载；内部顺序为 M4A 工作流 Storage Explanation、M4B Windows 应用归属、
  M4C 官方卸载与内容处理边界；
- M5：快照与 Timeline；内部顺序为 M5A 快照/A-B 差异、M5B 完整 Timeline；
- M6：公开发布。

路线图是方向，不是日期承诺。安全依赖决定顺序：M4A 不等于完整 M4，必须完成 M4B/M4C 后才能进入 M5；
必须完成 M5A/M5B 后才能进入 M6。不得为展示 App Map 跳过计划/日志/保护边界，也不得在早期阶段偷渡真实
文件操作。新功能需说明属于哪个里程碑、依赖和不做什么。

公开 project board 可用 `proposed → accepted → in progress → review → done`。只有有 maintainer owner 和验收标准的 issue 进入 accepted；“done”要求代码、测试、文档和真实验证完成。

## 11. 初步社区治理

### M0–首次发布：维护者主导

- 创始维护者负责产品范围、架构和 release；
- 重要决定写入 issue/ADR，不依赖私聊；
- PR 至少一名 maintainer 批准；安全敏感变更要求另一名熟悉该边界的 reviewer（团队规模不足时等待，不降低门槛）；
- 规则贡献由规则 owner 与安全 reviewer 双重审查；
- 管理员权限最小化，发布 token/签名密钥不共享给不需要的人。

### 稳定社区后：职责制

根据持续、可靠贡献授予 triager、reviewer、module maintainer，而不是按提交数量自动升级。权限范围限于模块；release/security 权限单独授予。每半年审查不活跃权限。

决策优先 rough consensus；无法一致时对应 module maintainer 记录决定、反对意见和可逆条件。跨模块、安全/隐私、产品边界由核心维护者裁决并公开理由。

治理变更通过公开 proposal，给合理评论期。行为准则执行由至少两名无利益冲突的维护者处理；申诉路径在团队扩大后补齐。

## 12. 贡献者友好性

- `good-first-issue` 选择文档、纯函数、夹具和无障碍问题，不把危险规则交给新人独立处理；
- 提供架构图、运行命令、测试 fixture 和明确验收；
- review 指向不变量和证据，尽量给可执行建议；
- 中文和英文贡献都可接受，公共 API/代码标识使用英文；用户文案同步本地化；
- 感谢测试、设计、文档、翻译和安全报告，不只统计代码。

## 13. 公开发布前待办

- [x] 确认当前阶段使用 MIT 许可证（[`LICENSE`](../LICENSE) 与 Cargo/npm 元数据一致）；
- [x] 添加 [`CONTRIBUTING.md`](../CONTRIBUTING.md)、[`CODE_OF_CONDUCT.md`](../CODE_OF_CONDUCT.md)、[`SECURITY.md`](../SECURITY.md)、[`PRIVACY.md`](../PRIVACY.md)、[`.github/CODEOWNERS`](../.github/CODEOWNERS) 及 PR/Issue 模板；
- [ ] 在远端 GitHub 仓库设置中启用 Private Vulnerability Reporting、Branch Protection 与 Required Reviews；
- [x] 建立第三方依赖声明（[`docs/release/THIRD_PARTY_NOTICES.txt`](./release/THIRD_PARTY_NOTICES.txt)）；
- [x] 明确版本与变更记录策略（[`CHANGELOG.md`](../CHANGELOG.md) 与 [`docs/BASIC_RELEASE_PLAN.md`](./BASIC_RELEASE_PLAN.md)）；
- [ ] 保护远端 Release Environment 与代码签名凭据；
- [x] 发布隐私说明（[`PRIVACY.md`](../PRIVACY.md)）、`0.1.0 Preview` 支持范围、已知限制（[`docs/BASIC_RELEASE_CANDIDATE_REPORT.md`](./BASIC_RELEASE_CANDIDATE_REPORT.md)）和基准方法（[`benchmarks/README.md`](../benchmarks/README.md)）；
- [ ] 首个完整清理能力公开版本须达到 M6 验收后再创建；当前 `0.1.0 Preview` 严格按只读空间分析范围发布。
