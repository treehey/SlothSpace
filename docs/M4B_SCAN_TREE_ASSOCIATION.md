# M4B App Map 扫描树计数修复（2026-11-01）

## 问题和修复

实验版 App Map 原先通过忽略大小写的路径前缀计算“未知路径”。Windows 支持目录级大小写敏感，
因此一个应用的 `App` 目录不能据此覆盖独立的 `app` 目录。另外，注册表和 MSIX 的扫描目录
索引此前在折叠键碰撞时保留最后一项，可能依赖扫描节点顺序选择身份。

本次修改现有生产映射，不新增 IPC：

- 应用安装根的折叠键只是查找线索；多个扫描节点（包括文件、链接或缺少身份的目录）折叠为同一键时，
  不选择任何安装根，也不调用后续身份验证。原来的 no-follow 文件身份验证仍然必需。
- 注册表汇总和 MSIX 重新汇总共用扫描节点 `parent_id` 及实际父子路径的覆盖计数。缺失父节点、
  重复节点 ID、错误父子路径、重解析点、不完整状态和环不会被当作有效归属；重复 ID 或取消时
  整个映射不发布。输入上限为 100,000 节点。
- 被安装根覆盖只表示统计口径内有关联，**不证明每个后代的所有权或内容类别**；Unknown 内容、
  用户数据、共享、冲突和清理权限的边界不因这项计数变化而改变。碰撞或不完整树可能使未知数增加。

## 验证

Windows 11 build 26200 x64、PowerShell、debug 构建：

- `cargo test -p slothspace-desktop --features experimental-app-map --lib application_catalog_runtime -j 1 --quiet`：
  24 passed、6 ignored。包括大小写碰撞及顺序、文件/无身份目录碰撞、真实父子链、伪造父链、链接、
  取消、重复 ID，以及注册表和 MSIX 两个映射路径。
- `cargo test -p slothspace-desktop --features experimental-app-map --lib -j 1 --quiet`：
  92 passed、9 ignored。
- `cargo clippy -p slothspace-desktop --all-targets --features experimental-app-map -j 1 -- -D warnings`：通过。
- `cargo test -p slothspace-desktop --features experimental-app-map --lib native_registry_to_scan_installed_sample_vertical_slice -j 1 -- --ignored --nocapture`：
  本机一个已安装应用的只读扫描通过：98 个节点、1 个匹配记录、1 个根，耗时 1,995ms。
  这是单个样本，不代表其他应用或系统；没有修改用户文件或注册表。
- `cargo test -p slothspace-desktop --features experimental-app-map --lib synthetic_scan_tree_association_cost -j 1 -- --ignored --nocapture`：
  单个根加 99,999 个直接子文件，三次依次为 887、886、895ms；计时包括目录键索引与未知节点计数，
  不含扫描、来源采集、窗口渲染及编译。该样本未测深树、峰值内存或不同硬件，不能作为端到端承诺。

依据 `slothspace-safety-audit` 做局部检查：修改只影响只读 App Map 的扫描节点索引和计数；没有增加
清理、文件写入、注册表写入、进程执行或 Tauri 命令。测试使用内存合成节点及既有只读原生样本。
未在实际大小写敏感 NTFS 目录、其他 Windows 版本和辅助技术组合中验证；大小写碰撞仍可能在其他
按路径折叠的来源佐证中出现，需继续审查。完整 M4B 设计与安全验收仍未完成，此次不作 PASS 声明。
