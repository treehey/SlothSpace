# M4B 签名查询绑定扫描根（2026-11-01）

扫描根锚点已用于 App Map 归属，但签名查询此前仍将用户输入的扫描路径与 Windows 最终路径逐组件
比较。在普通不区分大小写的目录中，两者指向同一可执行文件但根目录拼写不同时，签名查询会错误地
返回 Changed。

按需签名查询现在与扫描节点一起取得当前完成态任务的锚点，用锚点构造预期最终路径，并在打开句柄及
签名验证后复核该路径、文件身份和版本。最终发布仍检查当前扫描与 catalog 世代；不接受前端路径，
不新增文件写入或操作权限。原有不带锚点的 Rust 内部构造器保留严格路径校验，供其他受控调用使用。

## 验证

Windows 11 build 26200 x64，PowerShell，debug 构建：

- `cargo test -p windows-integration root_anchor_retains_handle_spelling_when_user_selected_root_differs_in_case -j 1 -- --nocapture`：
  自有临时目录的大小写别名正例通过，未触发跳过。无锚点时返回 Changed；绑定扫描锚点后打开同一
  夹具文件成功；范围外节点拒绝。只打开自有夹具，没有执行该文件。
- `cargo test -p windows-integration --all-targets -j 1 --quiet`：189 passed、15 ignored；
  部分既有符号链接测试缺权限时自行跳过。
- `cargo test -p slothspace-desktop --features experimental-app-map --lib -j 1 --quiet`：
  95 passed、10 ignored。
- `cargo test -p slothspace-desktop --features experimental-app-map --lib native_installed_application_signature_service_chain -j 1 -- --ignored --nocapture`：
  本机只读签名服务链通过：282 节点、10 个候选、1 个本地策略接受结果，取消和过期世代被拒绝，
  2,295ms。单机样本不代表跨系统签名准确率或所有文件均可用。

按 `slothspace-safety-audit` 进行局部检查：锚点和文件路径只保留在 Rust 内存，不进入 DTO 或日志；
结果不是应用身份、恶意软件判断或清理许可。实际大小写敏感 NTFS、扫描后并发替换、过滤驱动和
完整窗口 UI 流程尚未覆盖。完整 M4B 设计、安全及来源融合验收仍未完成，此记录不构成 PASS。
