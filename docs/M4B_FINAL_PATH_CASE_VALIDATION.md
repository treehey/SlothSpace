# M4B 最终路径大小写校验（2026-11-01）

应用目录与文件的生产复核此前把句柄最终路径和扫描路径都折叠为小写后比较。Windows 的目录可启用
大小写敏感，因此即使卷和文件身份相同，大小写不同的最终路径也不能仅凭折叠结果视为原扫描位置。
按需签名验证在打开文件及验证后复核时也有同样的弱比较。

现在，注册表、MSIX、App Paths、快捷方式及进程佐证共用的文件身份复核，要求句柄最终路径与扫描
路径的每个目录/文件组件精确一致，只对盘符大小写、DOS 扩展前缀及分隔符格式做有限兼容。签名
验证也在打开和复核时采用相同的组件大小写原则；文件身份、大小和时间复核仍然保留。目标与扫描的
路径无法确认时不生成对应归属或签名结果。没有新增文件写入、IPC、提权或清理权限。

这是保守修复：普通大小写不敏感目录中的不同书写、短路径别名或扫描根的书写与系统规范大小写不同时，
合法结果也可能被拒绝。扫描时保存可信根最终路径并绑定当前扫描世代仍待生产接线；本次不能证明所有
重解析点、扫描后移动、过滤驱动或 Windows 竞态均已解决，也不能把路径复核当成操作授权。

## 验证

Windows 11 build 26200 x64，PowerShell，debug 构建：

- `cargo test -p windows-integration --all-targets -j 1 --quiet`：187 passed、15 ignored；
  新增目标路径的盘符、扩展前缀、目录与文件名大小写及非本地路径测试。部分既有符号链接测试在
  缺少权限时自行跳过，不计为已覆盖。
- `cargo test -p slothspace-desktop --features experimental-app-map --lib -j 1 --quiet`：
  94 passed、10 ignored；包含同一文件身份但最终路径大小写不同不得生成注册表归属、路径/身份缺失、
  重解析点和正常路径正例。
- `cargo test -p slothspace-desktop --features experimental-app-map --lib native_registry_to_scan_installed_sample_vertical_slice -j 1 -- --ignored --nocapture`：
  本机已安装应用只读样例，98 节点、1 条匹配、1 个根，2,012ms。
- `cargo test -p slothspace-desktop --features experimental-app-map --lib native_process_snapshot_to_scan_installed_sample_vertical_slice -j 1 -- --ignored --nocapture`：
  本机只读样例，1,954 节点、1 条应用匹配、App Paths/快捷方式/进程各 1 条佐证，2,137ms。
- `cargo test -p slothspace-desktop --features experimental-app-map --lib native_installed_application_signature_service_chain -j 1 -- --ignored --nocapture`：
  本机只读签名链路，282 节点、10 个候选、1 个本地策略接受结果，取消和过期世代均被拒绝，2,078ms。

上述真实样例不公开应用路径或身份，不代表所有机器、文件系统或签名均可用。按
`slothspace-safety-audit` 进行局部检查，修改不触及 Cleanup Basket、回收站、卸载、写入或前端
权限；实际大小写敏感 NTFS 和扫描后路径替换的原生组合尚未覆盖。完整 M4B 设计、安全与来源融合
验收仍未完成，本记录不构成 PASS。
