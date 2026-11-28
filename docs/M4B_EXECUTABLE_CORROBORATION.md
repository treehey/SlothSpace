# M4B 可执行文件佐证与扫描树绑定（2026-11-01）

实验版 App Map 原先使用大小写折叠的路径键寻找可执行文件，再以折叠后的路径前缀寻找应用根。
在大小写敏感目录里，来源指向的文件和被验证的扫描文件可能不同；同键节点也可能按输入顺序被选中。
这会给错误应用增加快捷方式、App Paths 或进程快照的弱佐证。

本次修改三个来源共用的现有产品路径：候选文件的折叠键必须在本次扫描中无碰撞；来源中的字面目标
与扫描文件的大小写必须一致（盘符除外）；扫描节点必须通过连续、完整、无重解析点的父子链关联到
唯一应用安装根，且仍须通过原来的只读文件身份复核。碰撞、身份缺失、父链不完整或多应用根均不增加
证据。严格大小写可能漏掉普通不区分大小写目录中的合法佐证；这些情况保守保持未知，不增加错误归属。

快捷方式缓存解析现在在 Rust 临时观察中保留原始目标的大小写，以便验证；该类型没有 Debug 或
序列化实现，原始目标不进入 DTO、日志或持久化，关联完成后随采集结果释放。同句柄 AppUserModel.ID
和上下文提示仍使用受限比较键，未因此获得身份或执行权限。未新增 Tauri command、文件写入、进程
执行、Shell Resolve、卸载或清理能力。来源提示不增加扫描大小或证据强度，也不证明实时运行状态。

## 验证

Windows 11 build 26200 x64，PowerShell，debug 构建：

- `cargo test -p slothspace-desktop --features experimental-app-map --lib -j 1 --quiet`：
  93 passed、10 ignored。包含源路径大小写、折叠键碰撞及顺序、缺失或伪造父子关系、去重、隐私和取消。
- `cargo test -p windows-integration --all-targets -j 1 --quiet`：186 passed、15 ignored；
  部分原有符号链接测试遇权限不足会自行跳过，不能记为该环境下已覆盖。
- 显式只读运行现有三个 `native_*_to_scan_installed_sample_vertical_slice` 桌面测试，均通过：
  快捷方式样本 54 个节点、1 条佐证、1,966ms；App Paths 样本 282 个节点、1 条佐证、1,833ms；
  当前会话进程样本 1,954 个节点、1 条佐证、2,042ms。样本来自本机，不包含应用名或路径，
  不代表跨系统准确率、完整 Shell 行为或所有应用的表现。
- `cargo test -p slothspace-desktop --features experimental-app-map --lib synthetic_executable_corroboration_cost -j 1 -- --ignored --nocapture`：
  一个应用根、99,999 个直接子文件、一个来源目标；三次关联分别为 715、713、717ms。计时不含扫描、
  来源采集、UI 渲染或编译，未测深树、峰值内存与其他硬件，不能视作端到端性能承诺。
- `cargo clippy -p slothspace-desktop -p windows-integration --all-targets --features slothspace-desktop/experimental-app-map -j 1 -- -D warnings`：通过。

按 `slothspace-safety-audit` 进行局部检查：源路径仅供本地只读关联，不转换为 Cleanup Basket
候选或卸载 authority；取消后的整体结果不发布，新增负例未调用身份验证。仍需核实扫描期间捕获的
根最终路径与世代绑定、扫描后祖先被替换的竞态、真实大小写敏感 NTFS 目录、其他 Windows 版本、
性能矩阵以及完整设计和安全审查。此记录不构成 M4B PASS 或进入 M4C 的依据。
