# SlothSpace Test Strategy

> 原则：测试证明的是已执行的场景，不是营销承诺。合成 100 万节点层级通过，不等于真实机器能“秒扫百万文件”。

## 1. 目标与分层

测试体系回答四类问题：

1. 领域语义是否正确：大小、硬链接、归属、差异、风险和篮子计算；
2. 平台边界是否安全：权限、路径、重解析、回收站、卸载与取消；
3. 交互是否可用：Treemap、键盘、主题、缩放、减少动画和错误状态；
4. 发布是否可复现且诚实：CI、安装包、便携版、签名、隐私与已知限制。

采用测试金字塔：大量无 I/O 的单元测试；较少的 crate/package 集成测试；在隔离临时卷/VM 中的 Windows 平台测试；关键用户流程 E2E；少量视觉回归和人工探索。

测试不得扫描或修改开发者真实用户目录。需要真实文件系统行为的 M1+ 测试只操作测试进程创建并验证归属的临时根、VHD/VHDX 或一次性 VM；清理测试默认使用 mock adapter，真实回收站测试必须有显式测试标签和隔离环境。

## 2. M0 基线与 M1–M4A 当前自动化测试面

M0 的纯领域测试仍覆盖：

- `fs-model`：硬链接每路径计逻辑大小、实际占用只计一次；
- `scan-core`：取消令牌 clone 共享状态；
- `ownership-engine`：精确安装位置为高置信度、重复名称相似不能刷分、系统规则 veto；
- `rule-engine`：窄路径缓存规则通过，整个 AppData 与递归通配符被拒绝；
- `cleanup-engine`：系统目录保护、路径组件边界、父穿越/device path fail closed、卷根精确保护、篮子 selected/retained 计算、重叠去重、应用/缓存操作类型约束、安装应用直接删除阻断、饱和加法；
- `snapshot-store`：新增/删除/增长、扫描不完整时 `Indeterminate`；
- `windows-integration`：M0 能力集仍明确关闭真实扫描/注册表/删除/卸载/提权。

M1 当前新增的仓库测试面包括：

- `fs-model`：目录不完整传播、取消聚合和硬链接实际占用去重；
- `scan-core`：脚本化 `ReadOnlyScanSource`、有界 worker/队列/目录块、稳定事件顺序、背压、取消、worker panic/source failure、单终态与运行时高水位；
- `windows-integration`：进程自建临时根上的真实 Win32 枚举、Unicode、长路径、硬链接身份/实际占用、重解析点不跟随、范围/对象身份复核和目录/中间路径替换；
- Tauri service/protocol：任务/attempt 关联、批次项数/估算字节/时延冲刷、终态最后且可恢复、幂等取消、发送失败替换为连续失败终态、异常任务兜底、`cleanupPending` 和 golden JSON；
- `shared-types`/desktop：精确键与规范十进制解析、命令响应关联、事件失序/缺口/迟到处理、cancel/status 终态竞态、规范化节点表、有界投影以及扫描 UI 状态。

M2 另外覆盖完整层级、Treemap 布局/裁剪、Worker 搜索、搜索身份联动、键盘等价列表、主题和响应式 UI。
M3 另外覆盖 CleanupPlan revision/确认失效、Space Guard、未知高风险确认、重叠/硬链接、卷能力
supported/unsupported/unknown 的确认前阻断、窄 IPC、SQLite 操作日志、取消/部分/未知结果、确认后对象
替换、占用目标 fail-closed，以及显式 opt-in 的真实 Windows 回收站。

M4A 另外覆盖 pnpm/Cargo 扫描树 Collector、证据/冲突/共享/Unknown 与 InformOnly 不变量、真实临时根语义
集成、Completed-only sidecar、任务隔离和过期结果 fail-closed、脱敏 V1 fixture、Summary/Details 分页映射、
Tauri command、TypeScript runtime validator、App Map 组件状态，以及语义查询不改变 Cleanup Basket 的回归。

这些测试只证明其实际执行环境和夹具。当前主机上的临时目录测试不能替代 Windows 10、exFAT/FAT、
不同 ACL/Developer Mode、替代回收站设置或专用 VM 矩阵；M4B Windows 应用证据、M4C 官方卸载、M5
快照/Timeline 和 M6 安装/便携恢复矩阵仍属后续阶段。ADR-006 将替代回收站设置、Windows 10/第二个
Windows 11 和原生辅助技术矩阵列为 M6 RC 硬门槛，不能因此推断为已验证。

## 3. Rust 单元测试

### 3.1 `fs-model`

- 文件与目录聚合，0 字节、`u64` 边界和饱和策略；
- allocated size 全部已知、部分未知、稀疏/压缩表示；
- 相同/不同 volume 的 file identity；
- 多个 hard link、identity 缺失时保守结果；
- Unicode/超长路径作为值传递时不丢失；
- reparse、access denied、disappeared、changed 状态不被视作 complete。

### 3.2 `scan-core`

- safe default 永不跟随 reparse；
- 进度计数单调，唯一 `Terminal` 最后发出，取消后不发新 node；
- worker 完成顺序不改变公开节点顺序，source panic/契约错误形成结构化失败；
- worker、工作/结果/事件队列和单目录 chunk 均有明确上限，终态报告实际高水位；
- cancellation 在准备、枚举、聚合、worker acknowledgement 和背压等待期间生效；
- 单路径问题不终止其他独立分支；
- 根不可用形成失败终态而非虚假空扫描；无法立即退出的 source worker 被计数，并阻止同一 engine 开始下一任务。

### 3.3 `ownership-engine`

- M4A workflow 与 M4B application subject 使用不同 ID namespace，但可对同一 node 建立非独占 assignment；
- application product identity 与 installation instance 分离，display name、publisher 和目录不作唯一 ID；
- evidence 使用离散 `Strong/Moderate/Weak` 和 `Conflicting/Insufficient/Incomplete/Unsupported` 状态，不使用伪精确百分比分数；
- observation 顺序不改变结果，同 source duplicate 幂等，不同 application evidence 隔离；
- 多个 Strong 证据冲突保持 Conflicting；source 不完整降低结论上限；Unknown 是正常结果；
- 多个同名应用、无 InstallLocation、失效 registry、shared publisher/runtime、升级遗留和 portable deceptive negative；
- assessment 保留 provenance 和全部解释；M4B 所有结果 `InformOnly`，不产生 Cleanup Basket candidate 或自动建议。

### 3.4 `rule-engine`

- schema 必填、ID、风险、双语解释和 impact；
- 变量 whitelist，缺少/未闭合变量，变量展开为空；
- `/` 与 `\`、大小写、尾斜杠；
- 拒绝 `**`、尾 `*`、AppData/UserProfile/ProgramData 整体；
- 拒绝 Documents/Desktop/Pictures/Videos/Projects 根；
- include/exclude 冲突、exclude 越界；
- user data 必须 high risk、cache 必须回收站；
- 每个仓库规则都有正向夹具和至少一个“不应匹配”夹具。

### 3.5 `cleanup-engine`

- Space Guard 的系统盘不固定、大小写/分隔符/扩展路径；
- `Windows.old` 等相似前缀不误伤；Windows/System32 等后代全部阻断；
- relative、UNC（首版）、device、parent traversal、空/NUL 等畸形路径 fail closed；
- InstalledApplication 非 OfficialUninstall 阻断；
- UserData 没有独立确认阻断；SystemOrShared 永远阻断；
- low-confidence rule suggestion 阻断；
- nested/duplicate path 不重复估算；selected/retained/recoverable/admin/app-close 汇总；
- 多操作依赖拓扑排序、循环依赖拒绝（执行模型引入时）；
- 每个预演变更使确认失效；取消和部分结果状态机。

### 3.6 `snapshot-store`

- added/removed/grown/shrunk/unchanged/indeterminate；
- `u64` 最大值 signed delta；
- 稳定排序，不依赖 HashMap 顺序；
- 节点移动/身份缺失的保守策略；
- volume/policy version 不兼容时拒绝直接比较；
- 目录、扩展、应用聚合 diff 的守恒检查。

## 4. TypeScript 单元与组件测试

使用 Vitest 与 Testing Library：

- shared DTO runtime validation 拒绝未知键、非法枚举、非规范/越界十进制、错误 terminal/status 关联，64-bit bytes 无精度损失；
- formatter 覆盖 B/KiB/MiB/GiB/TiB、0、未知和中英文；
- scan client 在 invoke 前验证 attempt/task/volume token，并验证命令响应与请求关联；
- store 在 attempt 创建早于 invoke 的条件下接收极快事件，忽略外部 attempt、旧 task、重复/迟到事件，序号缺口 fail closed；
- cancel-requested 状态不被后续进度覆盖；cancel/status 先于 live listener 收到连续 Completed/Partial 终态时仍建立投影并进入 workspace；
- terminal 前缺失事件允许有限状态轮询观察窗口，缺口不消失则失败，不把终态当完整结果；
- 完成投影验证唯一根、父节点、父类型、重复 ID 和循环；节点索引增量更新，终态建立完整层级；扫描中预览最多 512 个非目录项，重复批次不重复累计未展示数；
- M2 Worker 协议覆盖深树迭代索引、Unicode/类型/时间筛选、结果上限与 exact-size 布局；breadcrumb、search、filter、selection、多选、导航历史和返回上级共享节点 ID；
- Cleanup Basket 每个风险不只靠颜色，键盘可添加/移除/展开；
- 详情面板对 unknown、access denied、link-not-followed、low confidence 显示保守文案；
- reduced motion 关闭/简化过渡但不丢最终状态；
- error boundary、空状态、扫描取消和 partial 状态。

避免只断言 snapshot 大文本。关键组件断言角色、名称、状态与可访问描述。

## 5. 集成测试

### 5.1 Rust crate 集成

- 合成 scanner → aggregate → ownership → snapshot diff 的完整只读管线；
- reviewed rule → candidate → basket preview，确保保护策略仍可 veto；
- mock snapshot repository 的事务成功/失败与应用服务映射；
- mock Windows catalog 的 32/64、HKLM/HKCU 合并与 provenance；
- Rust protocol golden JSON 验证关联字段、十进制 `u64`、终态与运行时指标；TypeScript 对同一 wire shape 做严格 runtime parsing。当前是两侧契约测试，不把它表述为已运行的跨进程端到端 round trip。
- M4A 的脱敏语义 DTO fixture、Summary/Details command 和 TypeScript client 分层验证任务/主体隔离、分页、
  未来字段兼容与非法 envelope 拒绝；原生 App Map 流程只证明受测 feature 构建，不代表稳定发布协议。

### 5.2 SQLite（M5 前落地，存储可提前实现）

每个测试使用新的临时数据库：

- 空库建立 v1；逐版本迁移到 current；迁移重复运行；
- 更高版本库拒绝；迁移中断/失败回滚；
- 外键、唯一约束和事务原子性；
- 批量 snapshot 保存/读取 round trip；
- Unicode、超长路径编码和大字节数边界；
- 数据库 locked、disk full 模拟、损坏库、WAL 恢复；
- 删除 snapshot 不影响其他 snapshot 或真实文件；
- 查询计划确认关键索引被使用。

## 6. 合成文件系统夹具

夹具由确定性 seed 生成，期望值与树一起保存。基础集合：

| fixture           | 规模/目的                                    |
| ----------------- | -------------------------------------------- |
| `small`           | 约 100 文件，开发与语义测试                  |
| `medium`          | 约 10,000 文件，交互与批次                   |
| `large`           | 约 100,000 文件，容量与渲染降级              |
| `pathological`    | 约 1,000,000 合成节点、极深/极宽、异常元数据 |
| `snapshot-before` | 稳定节点和初始应用/缓存聚合                  |
| `snapshot-after`  | 新增、删除、增长、缩小、indeterminate        |

内容覆盖：中英文、Emoji、组合字符、超长路径、0 字节、大文件、大量小文件、应用/缓存/用户数据/系统目录、拒绝访问节点、Junction 与循环、符号链接、硬链接、稀疏/压缩、占用文件、扫描时增删、共享目录、同名应用、无安装位置、失效卸载器、便携应用、疑似残留和不可用卷。

“100 万”可以是内存生成的紧凑层级，不应在普通 CI 创建 100 万真实文件。真实文件夹夹具按测试所需最小化，并在 finally/drop 中验证只删除自己创建的临时根。

## 7. Windows API mock 与平台测试

### 7.1 Mock 端口

Mock 使用结构化脚本而不是 mock 任意 Shell：

- directory enumerator：按批次返回 node/error，可在指定序号取消；
- metadata provider：allocated size、identity、reparse tag、权限/消失/变化；
- app catalog：registry view/source、快捷方式、进程和签名；
- recycle adapter：逐项成功、失败、取消、部分完成；
- uninstall adapter：成功、nonzero、UAC cancelled、timeout/reboot required；
- operation log：写入失败、事务失败和 crash recovery。

Mock 断言调用顺序、不允许的方法和未发生的副作用。例如卸载失败测试必须断言 recycle/delete adapter 从未收到应用目录。

### 7.2 真实 Windows 隔离测试

M1 当前会在 Windows 主机运行进程自建且带归属 marker 的临时根测试：

- 真实 handle 枚举保持 Unicode、长路径、文件身份、硬链接计数和可用的实际占用；
- 小/中/大 CI 友好夹具扫描前后 fingerprint 一致；病理夹具覆盖 Unicode、组合字符、零字节、深长路径、硬链接和可创建时的目录符号链接；
- 根外路径、UNC/映射网络根、普通目录身份替换、目录/中间路径替换成 reparse 时 fail closed；
- reparse child 只记录、不调度目录任务；创建目录符号链接需要 Developer Mode 或相应权限，Windows error 1314 时测试明确输出 `SKIP`，因此一次绿色运行不等于该重解析场景已执行。

M3 已在本机 NTFS 临时根补充：

- 确认后同名替换必须在 Shell 前因 identity 改变而拒绝；
- 独占占用目标必须在 `DELETE` 权限预检时拒绝；
- 文件系统名从目标 handle 查询；NTFS/exFAT 显式允许，FAT32/ReFS/未知在确认前阻断且执行前复核；
- 带 marker 的普通文件和超过 260 UTF-16 units 的 Unicode 文件通过真实回收站；
- 256 MB、marker-guarded exFAT VHDX 上的真实 Recycle Bin 操作已通过；其不支持
  `FileAttributeTagInfo` 的兼容路径也由同一测试覆盖；
- 进程自建、marker-guarded NTFS 根上的协调测试在捕获 reviewed identity 后施加 `DENY DELETE`，证明
  Shell 前 fail-closed，并在结束时移除 ACE 和根目录；
- mock adapter 被阻塞时，取消只停止后续未开始项，不伪造当前系统调用回滚。

仍需在专用 Windows CI runner/VM 或测试卷完成：

- 不同普通用户/ACL 的拒绝访问、扫描中权限变化和占用组合；
- 测试 VHD(X) 上 NTFS/exFAT 的 allocated size、hard link（支持时）、稀疏、压缩；
- Junction、symlink、loop 与 Developer Mode/无 symlink privilege 的完整矩阵；
- 回收站禁用/配额/过大目标以及 Windows 10/第二个 Windows 11 的支持矩阵；
- 注册表读取只使用测试 hive/临时测试 key 或隔离 VM；
- 官方卸载流程使用自建无害 MSI/测试程序，不调用 runner 真实应用。

测试开始前验证目标根带随机 marker 且位于允许的 temp/VHD；验证失败立即终止。清理代码不得枚举 PowerShell 路径再交给另一 shell 删除。

## 8. Treemap 算法测试

### 正确性不变量

- 每个 child rectangle 有限、非负且位于 parent 内；
- 无可见重叠（允许明确 epsilon）；
- 面积与权重在容差内成比例；
- 0/负/NaN 输入被 schema 拒绝或聚合；
- 相同输入和 seed/配置得到确定结果；
- 小节点聚合总权重守恒；搜索提升节点不改变总计；
- drill-down/breadcrumb 的节点 ID 连续；
- 两快照相同节点的稳定性指标在基线内，不随机换位。

使用 property-based test 生成深、宽、偏斜和均匀树，检查几何不变量。为已知小树保存可读 golden coordinates；浮点断言使用明确 epsilon，不用像素截图替代算法测试。

### 交互

- hit test 在边界有确定归属；
- 框选、缩放、平移、搜索定位和返回上级；
- resize 后 selection 保持；
- snapshot morph 中新增/删除节点正确；反向拖动同样稳定；
- 可见节点阈值降级不隐藏选中/聚焦节点。

## 9. 性能测试

性能测试独立于 correctness CI，记录硬件、OS、构建 profile、fixture seed 和重复次数。至少预热一次，报告 median、p95/范围而非单次最好值。

测量：

- 文件数量、扫描总耗时、首次可见结果、取消延迟；
- 峰值内存、事件队列峰值、UI 主线程 long task；
- Treemap 布局、可见节点数、帧时间/FPS、搜索；
- snapshot 保存/加载/比较、数据库大小；
- ownership fixture precision/recall 与 unknown 比例；
- cleanup 估算与操作后重扫差异（仅隔离数据）。

M1 已有 `apps/desktop/src-tauri/examples/m1_scan_benchmark.rs`：它不接受外部路径，只创建带 marker 的进程自有临时根，提供准确 100/10,000/100,000 项及 10,000 项病理 profile，输出 JSONL，记录 warmup/sample、扫描/取消样本、进程内存和队列高水位。fixture 创建会预热元数据，因此输出必须标注缓存条件，不能称为严格 cold-cache。

M1 已保存 small/medium/large/pathological 四份 debug 单样本 JSONL、环境字段和 checksum。该 coverage run
使用 Rust 1.97、0 warm-up、未刷新 Windows file cache，不能作为 release baseline。扫描期间的键盘与
取消交互由原生窗口人工确认未冻结，但没有可比较的 UI input-latency/long-task 数值；建立多次 release
基线和 UI 测量后再定义 regression budget，在此之前不设未经数据支持的硬性能承诺。

M2 关闭记录位于 [`benchmarks/results/m2/`](../benchmarks/results/m2/README.md)：纯引擎 v2 覆盖 10k
无聚合压力和 100k 产品聚合策略，并记录 layout/search/culling 与测试进程采样内存；原生记录通过
localhost DevTools 协议驱动正式 Tauri WebView2，在 1M 逻辑夹具、129 个可见区域下重复采样帧间隔、
方向键分发、DPR 2 和进程树内存。两类结果严格分开，且均不作为跨设备性能宣传。

## 10. 安全测试

- Space Guard table test：所有系统/共享根、不同系统盘、大小写和相似前缀；
- 路径 fuzz/property test：分隔符、点段、device/UNC/extended、NUL、Unicode 等价、短路径；
- rule fuzz：解析不 panic，宽匹配和未知变量 fail closed；
- symlink/reparse swap：预演后替换目标，执行必须拒绝；
- TOCTOU：identity、volume、category、policy version 改变；
- command injection：引号、反斜杠、`&|<>$()`、换行、超长参数只作为参数或被拒绝，从不启动 shell；
- IPC authorization：前端不能构造任意 path/delete/process 命令；
- low confidence、unknown、user data、system/shared 永不进入错误自动建议；
- operation log 不含文件内容、环境全集或敏感参数；
- dependency audit、license allowlist、Tauri capability review。

破坏性能力的 PR 必须包含“证明没有调用”的负向测试，而不仅是 happy path。

M1 的具体负向能力证据是：Tauri capability 只包含 `core:default`；目录路径来自 Rust 原生选择器，卷启动只接受重新验证的不透明 ID；`M1Capabilities` 的注册表、回收站、卸载和提权均为 `false`。这证明当前命令面，不替代未来破坏性能力的安全审查。

## 11. E2E 测试

Playwright 驱动浏览器原型；Tauri 桌面关键流程在 Windows runner 使用适合的驱动/测试桥，不能用 production 任意命令作为测试后门。

M0 合成流程：

1. 启动页选择合成卷并开始模拟扫描；
2. 观察渐进结果、取消/重新开始；
3. Space Map drill、breadcrumb、hover、selection、search、type/age；
4. 切到 App Map，查看 evidence/confidence；
5. 比较 before/after Timeline 并反向拖动；
6. 把缓存/普通文件加入 basket；
7. 展开 preview，验证系统/用户数据保护和预计/保留空间；
8. 确认 M0 没有真实执行入口。

M1 已在 Windows 11 的 Vite dev-host Tauri 窗口留证原生选择文件夹、真实结果/问题、取消、键盘和深浅
主题，并保存启动页及深/浅真实结果截图；执行细节见 [M1_REPORT.md](./M1_REPORT.md)。尚未单独保存
进度/取消终态截图，也未覆盖 ACL root failure、窗口关闭取消、min-resize/DPI 或全部 Partial/Failed
组合。当前单元/组件测试不能替代这些剩余原生流程。

M2 在正式 Tauri release 窗口补充了受控真实完整结果、搜索身份、扫描中语义、ACL 权限拒绝、
reparse-point-not-followed、问题披露、键盘 Canvas、等价列表、深浅主题、减少动画、900×500 最小窗口、
原生 100/125/150/175% 与 WebView2 DPR 2 覆盖。结果见 [M2_REPORT.md](./M2_REPORT.md) 和
[M2_DESIGN_QA.md](./M2_DESIGN_QA.md)。Windows 10、系统级 200%、实际 Narrator/NVDA 语音和跨显示器
DPI 切换仍属于 M6 发布矩阵。

M3 已在原生 Tauri dev 窗口留证真实扫描节点加入 Cleanup Basket、扫描根阻断、未知高风险独立确认、
冻结计划、Escape 焦点返回、深浅主题、减少动画、900×500，以及最终“移入 Windows 回收站”成功、
停止未开始项目的取消和复扫结果。安全 mock 组件测试覆盖完成+复扫、执行中取消+混合结果和执行拒绝；
平台错误结果仍以 mock/adapter 测试覆盖。Playwright Chromium 150 已仿真 `forced-colors: active` +
减少动画并留存浏览器截图，但不替代 Windows 原生 High Contrast/WebView2/读屏测试；ADR-006 将这些状态
继续作为 M6 Release Candidate 的阻断项。详情见
[M3_DESIGN_QA.md](./M3_DESIGN_QA.md)。

M4A 已在原生 feature 构建中留证真实受控扫描、Space Map、pnpm/Cargo/Unknown 详情、路径脱敏、第二次扫描
隔离和无操作入口，位于 `output/storage-explanation-native-qa/20260729/`。此前的 Cancelled 截图被 Cleanup
Basket 遮挡，未选为 App Map unavailable 的视觉通过证据；该状态仍由自动测试和既有 M3 原生取消证据覆盖。
这组证据不证明 M4B、M4C、真实用户价值或公开发布。

矩阵至少覆盖中/英文、深/浅主题、reduced motion、键盘-only、最小窗口、常用 100%/150%/200% 缩放和大 fixture 降级路径。

## 12. 视觉回归

固定 viewport、DPR、字体、locale、fixture seed 和动画时间，截图：启动页、Space Map 深/浅、App Map、Timeline、Cleanup Basket、详情面板。

视觉回归用于发现溢出、错误滚动条、截断、遮挡、低对比和非预期布局变化；不能证明可访问性或动画质量。对 Canvas 可同时比较结构化布局 JSON，避免 GPU 抗锯齿噪音造成假失败。允许阈值必须有基线解释，不能用过大阈值隐藏真实偏移。

每个发布候选还需人工检查：窗口连续缩放、hover/focus、动画抖动/闪烁、反向 Timeline、低端降级和系统高对比/文字缩放。

## 13. 可访问性测试

- ESLint/axe 自动检查作为基础，不替代人工；
- 所有控制可 Tab/Shift+Tab，focus 可见且顺序合理；
- Treemap 提供键盘导航或等价层级列表，Canvas 不是唯一信息渠道；
- 状态用图标/文本/形状补充颜色；
- 深浅主题文本/控件/焦点满足 WCAG 2.2 AA 目标；
- 屏幕阅读器检查名称、role、live scan progress 和 dialog focus trap/return；
- reduced motion 和 Windows animation setting；
- 200% 文字与 200% DPI、最小窗口不丢关键动作。

## 14. CI 流水线

每个 PR 的基础门：

```text
pnpm install --frozen-lockfile
pnpm lint
pnpm typecheck
pnpm test
pnpm build
pnpm format:check
cargo fmt --all --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-targets
```

另加规则 schema/fixtures、TypeScript typecheck、许可证/依赖审计和快速 E2E。Windows 特有集成、视觉和基准可以按变更路径或 nightly 运行，但发布候选必须运行完整矩阵。

失败项不可用“flaky”标签永久忽略。隔离后记录 owner、issue 和到期时间；影响破坏性操作正确性的 flaky test 仍阻断发布。

## 15. 发布前检查

### 自动

- clean checkout 可安装、lint、test、build；
- Rust fmt/clippy/test 与 JS lint/type/test/build 通过；
- migration 从所有支持版本升级并回滚失败；
- 内置规则 schema、正/负夹具全部通过；
- E2E/视觉矩阵通过或差异经人工批准；
- installer/portable smoke test、卸载 SlothSpace 本身不删除其外用户数据；
- SBOM/依赖与许可证报告生成；产物 hash 和签名验证（M6）。

### 人工

- 两台以上 Windows 10/11 x64 真实机器或 VM；NTFS 与 exFAT 支持范围；
- 普通用户启动，不默认 UAC；WebView2 缺失/异常提示；
- 中英文、深浅、高 DPI、最小窗口、reduced motion；
- 取消、权限拒绝、占用文件、不可用卷、数据库损坏/磁盘满；
- 回收站恢复、官方卸载取消/失败和部分结果（相应里程碑）；
- ADR-006：回收站禁用/配额/过大目标、Windows 10/两个 Windows 11 构建、125%/150%/200% DPI、
  原生 High Contrast、读屏器和长 Unicode Cleanup Basket 路径；
- 隐私、Safety、已知限制、benchmark 环境和 release notes 与实际一致；
- 没有“一键优化”“绝对安全”“极速/百万级”等无证据表述。

## 16. 测试结果记录

每次里程碑报告列出：命令、commit、环境、通过/失败/未运行、失败链接和未覆盖限制。工具缺失时明确写“未运行”，不得从静态检查推断为通过。性能结果保存原始数据与生成脚本，截图保存对应 fixture/viewport/commit 元数据。M1/M2 的关闭文档分别为 [M1_REPORT.md](./M1_REPORT.md) 和 [M2_REPORT.md](./M2_REPORT.md)；未覆盖平台矩阵被明确登记为后续验证债务，而不是隐去或误报为通过。
