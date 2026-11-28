# M4B 当前用户 MSIX 安装目录切片（2026-10-27）

本轮推进 WP4 的真实 current-user MSIX/AppX 采集和扫描关联；不是完整 WP4 或 M4B 验收。HEAD `73bb30b`，
沿用此前未提交的注册表、App Paths、快捷方式与 UI 改动。没有修改用户所有的 `fixtures/application-ownership/`，
没有提交、推送、发布、卸载、提权或修改真实用户文件/注册表。

## 实现范围

- 新 `application_catalog/msix.rs` 保存原始包观察；不从旧 `packages.rs` 的脱敏展示路径反推文件身份。
  `windows` crate 仍为 0.61.3，仅增加 ApplicationModel、Management_Deployment、WinRT feature，版本锁定未变。
- 真实 WinRT 调用仅在 Windows adapter 内，MTA `RoInitialize`/`RoUninitialize` 在同一线程成对管理，
  COM 对象在 apartment guard 之前析构，不进入领域或 IPC。初始化冲突/访问失败保守降级，不切换权限或其他用户。
- 唯一枚举调用是 `PackageManager.FindPackagesByUserSecurityId("")`，空 SID 表示当前用户；没有 AllUsers、
  provisioned/staged fallback、任意 SID、PowerShell、部署/启动/卸载调用或新增 Tauri capability。
- 手动检查 `First/HasCurrent/Current/MoveNext` 的失败，避免便利 iterator 将错误悄悄解释为空列表。
  最多访问/保留 4,096 个包，3 秒协作预算，初始化阶段及每项前后检查取消。阻塞中的原生调用不是硬超时；
  原有单活动 generation worker 会继续占用，直到调用返回，不能反复取消后堆积后台采集。
- 只读 FamilyName、FullName、DisplayName、InstalledPath、MutablePath 和 framework/resource/bundle/system/development
  标记。系统标记来自 Package.SignatureKind 的 OS 分类，不等于本项目已经实现 WinVerifyTrust/签名来源。
  任一关键分类 getter 失败或返回未知签名类别就丢弃该记录，不把未知系统/共享状态默认为普通包。
  该标记不是完整系统组件清单，未覆盖类型保持 Unknown 且无操作权限。
- 字符串严格 UTF-16，不以替换字符掩盖损坏；身份、显示名、路径分别限制到 64/127、256、1,024 UTF-16 units，
  不截断成可用身份/路径。身份对按 Package Identity 约束保守校验，大小写比较，不用名称相似或 publisher 猜身份。
- 原始记录没有 Debug/Serialize。PFN/FullName 只在 Rust 关联，renderer 使用 generation-local opaque ID；
  位置标签固定为“包安装目录”，避免 WindowsApps 目录名泄漏完整包身份。显示名称中的路径/原始身份串保守替换。

API 依据：[FindPackagesForUser](https://learn.microsoft.com/en-us/uwp/api/windows.management.deployment.packagemanager.findpackagesforuser)、
[Package Identity](https://learn.microsoft.com/en-us/windows/apps/desktop/modernize/package-identity-overview)、
[InstalledPath](https://learn.microsoft.com/en-us/uwp/api/windows.applicationmodel.package.installedpath)、
[MutablePath](https://learn.microsoft.com/en-us/uwp/api/windows.applicationmodel.package.mutablepath)、
[PackageSignatureKind](https://learn.microsoft.com/en-us/uwp/api/windows.applicationmodel.packagesignaturekind)。

## 归属与数据边界

- 首轮只关联非 system/framework/resource/bundle/development 的保守普通包子集；其他类型保留原始分类标记，
  不显示成普通可处理应用。包是部署单位，不保证与用户理解的应用一一对应。
- 只接受 API 的原始 InstalledPath，不拼接/猜测 WindowsApps 路径，不使用 EffectivePath 替换安装位置。
  MutablePath 单独保存，本轮不映射；未生成或访问包用户数据根，不使用 `ApplicationData.Current`。
- 目标必须已是本次完成扫描里的普通 Complete 目录、无 reparse、有 FileIdentity，再用 no-follow handle 复核最终路径
  和身份。扫描外、缺失、变化、网络/设备/变量路径不探测，不将路径解释为命令，也不绕过 WindowsApps ACL。
- 安装位置映射策略额外排除 Known Folder 下整个 WindowsApps/ModifiableWindowsApps 共享根；包子目录仍需逐项核验。
  真实应用目录的现有系统/宽根保护继续有效。
- 同 PFN 的重复相同实例折叠；版本/路径不一致先跳过该族并发出脱敏歧义诊断，不选择一个“最新”实例。
  不按显示名合并注册表与包记录。MSIX 与其他安装来源同根/嵌套时保留两个主体、标记 Weak/冲突，后续需完整融合解决。
  没有 MSIX 关联时，不因“读过包来源”而重判无关注册表记录。
- 大小来自扫描节点，Unknown allocated 保持 null，内容仍 Unknown；证据上限 Moderate，部分元数据降为 Weak。
  统一根计数与 Unknown 计数会刷新，但跨主体/重叠范围的展示大小不能相加为可释放量。
- `msix` 能力状态仍 Partial，因为仅完成原始安装目录切片；`msix-current-user` 的 ready/partial 只描述该次元数据枚举。
  任何结果都保留 Experimental / Informational only / Redacted，没有到 Cleanup Basket、规则建议或卸载的转换。

## 测试与本机样本

环境：Windows 11 家庭中文版 `10.0.26200` x64，PowerShell，debug，未增加权限或变更执行策略。

原生只读采样：访问 206、保留 206 条包记录，100 条符合本轮普通包映射条件；framework 63、system 48、
resource/bundle/development 各 0。这些类别可重叠，不是独立应用数量或识别准确率。MutablePath 非空数为 0，
有 2 项元数据问题，来源 Partial。单次采集 838ms，仅输出聚合计数。

原生安装目录垂直样本：从当前用户包 API 选择一个可读普通包，真实扫描 230 nodes，形成 1 个包族主体和
1 个已核验安装根。该测试刻意从空注册表关联开始，证明包来源实际创建扫描关联，而不只是改变“来源可用”标签。
最初单来源扫描/映射采样为 14ms；最终复跑另调用生产多来源采集入口，确认返回同一个包安装根，扫描及完整多来源
采集/映射共 885ms。两者都不含测试前置 API 采集和样本选择，计时区间不同，不能混作性能对比。
没有打开程序或修改其文件。

自动负例覆盖：身份不匹配、版本/架构/编码/长度异常、路径命令/变量/UNC/ADS/穿越、所有非普通标记、
重复观察/版本歧义、扫描外/无身份/reparse/不完整/文件节点、失败复核/策略拒绝、注册表重叠、
部分/不可用/取消来源、取消后不提交、大小/Unknown/置信度上限、Summary/Details 无原始包身份/路径。
初始化检查点的预算/取消状态也有纯逻辑测试；不是实际 WinRT 服务阻塞注入。

执行命令：

```text
cargo test -p windows-integration application_catalog::msix -j 1
cargo test -p windows-integration native_current_user_msix_smoke -j 1 -- --ignored --nocapture
cargo test -p slothspace-desktop --features experimental-windows-app-ownership application_catalog_runtime::msix -j 1
cargo test -p slothspace-desktop --features experimental-windows-app-ownership native_msix_installation_to_completed_scan_vertical_slice -j 1 -- --ignored --nocapture
cargo test --workspace --all-targets --all-features -j 1 --quiet
cargo clippy --workspace --all-targets --all-features -j 1 -- -D warnings
cargo build -p slothspace-desktop --features experimental-windows-app-ownership,experimental-storage-explanation -j 1
pnpm.cmd lint
pnpm.cmd typecheck
pnpm.cmd -r --if-present test --maxWorkers=2
pnpm.cmd build
```

专项与原生正例通过。前端全量 144 通过、1 跳过（desktop 129 通过），lint/typecheck/build 通过；
Rust 全量 **364 通过、16 跳过、0 失败**，严格 Clippy 与原生 debug 构建通过。
MSVC import library 创建信息仍以 linker warning 输出，非 Clippy 失败。
没有运行被忽略的破坏性测试；全库既有格式差异按前次报告保留，只检查/格式化本轮涉及文件。

## 设计与安全复核

沿用用户确认的 Impeccable Operate 方向，按 `slothspace-design-qa` 检查实际 Tauri/WebView2：中文，
1440×900 深色、1100×700 与 900×500 浅色；CDP DPR 1.25，普通/减少动画、键盘滚动、forced-colors 模拟。
包证据说明与注册表说明分开，明确没有单独关联 mutable/user data；冲突、有限证据和来源不完整均有文字信号。
修正来源说明重复文字与列表状态间距，重建后复跑受影响原生流程。
三种尺寸均无横向溢出，焦点轮廓约 1.6 CSS px；中/窄窗口 PageDown 分别滚动约 20.8/206.4 CSS px。

正向界面数据是明确标“UI 夹具”的前端模块 mock，没有替换 Rust 函数或添加生产后门。真实包归属由前面的
原生 Rust 垂直测试分别验证；同时实际 Rust IPC 拒绝了夹具伪造的 scan ID。截图不能当作真实归属准确率证据。
临时调试参数仅用于本轮子进程，复核后撤销模块 mock 并关闭本轮窗口/服务。

截图在 `output/playwright/m4b-msix/`：`install-dark-1440.png`、`install-light-1100.png`、
`install-light-900.png`、`conflict-light-900.png`、`conflict-forced-colors-900.png`。

本切片受影响界面的本机复核 PASS；没有重跑全部页面/OS DPI/Narrator/NVDA/真实系统高对比矩阵。
按 `slothspace-safety-audit` 追踪单 generation worker → current-user WinRT → Rust-only 身份 → 扫描内复核 →
脱敏 DTO；没有新增状态改变入口，M3 预演/确认/回收站边界不变。未发现本轮新增 P0/P1 缺陷。

完整 M4B 安全/设计验收仍未完成，不批准发布。阻断项包括：

- Windows 10/其他 Win11 环境、包 API 被拒绝/服务故障/真实原生阻塞与大样本计时矩阵；3 秒仅是协作预算。
- InstalledPath/MutablePath 依赖 Win10 2004+ 接口；旧系统无法取得路径时保守 Partial，不提供猜测路径的 fallback。
- mutable/user-data 的完整关联、系统/共享包在 App Map 的完整表达、多活版本融合、跨来源应用身份与冻结契约。
- 完整 WP3、process/signature/WinGet、便携应用及 WP9–WP11 的真值、准确率和原生矩阵。

M4C/M5/M6 仍未开始。下一步继续补剩余 Windows 来源与证据融合，不能把此切片当作完整应用占用或卸载权限。
