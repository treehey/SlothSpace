# 扫描目录范围与身份竞态修复

状态：已修复本机隔离夹具复现的问题；**完整 M1/M4B 安全与设计门禁未在本轮重新验收**。
本次修复扫描基础设施，是规则根绑定的前置安全工作；没有启用规则或改变清理权限。

## 已复现的问题

此前 O2 优化对已记录身份的目录跳过最终路径检查。Windows 11 本机、两个带 marker 的自有临时
根中，先枚举 `parent/queued`，将 `parent` 移到另一根，再以 junction 将原 `parent` 指向移动后
位置；`queued` 的 volume/file identity 不变，旧代码仍接受目录。原生回归在修复前失败。
把目标移到**同一个扫描根内的另一位置**再经 junction 指回，也能通过仅检查“仍在根内”的第一版
修复，回归再次失败。两种情况都没有访问或修改真实用户文件。

另一个隔离实验表明：旧枚举句柄允许删除共享时，已打开的目录本身可被移动到其他自有根，随后
添加的文件名仍能被枚举。此前符号链接测试在本机因 Win32 1314 而跳过；本次使用仅编译到测试
目标的受限 junction helper 完成了上述原生复现，并不把符号链接组合标为已覆盖。

## 改动与用户影响

- 每次打开目录都核对已记录身份、卷、handle 最终路径以及由授权根和扫描相对路径构成的预期路径；
  最终路径的目录组件按精确拼写比较，避免大小写敏感目录中的同名兄弟被混同。核验失败产生结构化
  扫描问题，不能当作完整扫描。
- 活动目录枚举句柄只共享读／写，不共享删除权限；已有删除权限句柄会导致打开失败，新重命名或
  删除该目录也可能暂时失败。读取器释放后该限制解除；根授权 handle 本身仍共享删除。测试在自有
  夹具验证已有 DELETE handle 冲突、枚举期间重命名失败和释放后重命名成功。Windows 共享语义见
  [CreateFileW](https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-createfilew)。
- 每次原生目录批次读取前后复查同一 handle 的最终路径；异常时丢弃本批、发出 `ChangedDuringScan`
  或元数据问题并停止枚举。额外原生调用仍可能阻塞；取消保持协作式，未退出 worker 继续占位。
- 原 [O2 审计 PASS](./audits/o2-path-identity-optimization.md) 已明确撤回。原有目录身份复核仍
  保留，不能仅靠身份证明位置。

## 验证

Windows 11 家庭中文版 10.0.26200 x64，Rust 1.98.1，debug，NTFS，自有临时根：

- `cargo test -p windows-integration --all-targets -j 1 --quiet`：185 passed、15 ignored；其中新的
  junction、重命名共享和批次复查测试通过。若干既有符号链接用例在本机因权限打印 SKIP 后返回，
  不算实际符号链接验证；15 个 ignored 包括明确需另行授权的回收站测试。
- `cargo test -p scan-core -j 1`：15 passed；包含取消、阻塞 worker 和部分失败。
- `cargo clippy -p windows-integration --all-targets --all-features -j 1 -- -D warnings`：通过。
- `cargo test -p windows-integration directory_batch_recheck_reports_an_unpinned_handle_moved_outside -j 1 -- --nocapture`：
  通过；测试故意使用旧的共享句柄模拟打开后迁移，确认返回变化问题而不输出新目录项。
- `cargo run -p slothspace-desktop --example m1_scan_benchmark -j 1 --quiet -- --profile medium --samples 3 --warmups 1`：
  自有 10,000 条目夹具，3 次测量均完成、0 问题；总耗时中位数 183.124ms、最大／nearest-rank p95
  183.757ms，取消请求到返回 1.502ms。原始数据见 [JSONL](../benchmarks/results/m4b/2026-10-31/scan-scope-fix-medium.jsonl)；
  已验证 marker 并移除夹具。这是修复后的单机 debug 样本，缓存未控制，非前后对照、硬取消保证或产品承诺。

首次全文件系统测试有一项因错误文案变化而失败；保留既有文案后全量通过。原生目标不会运行
被忽略的破坏性回收站用例。测试 helper 的 `FSCTL_SET_REPARSE_POINT` 仅作用于校验过标记、类型和
位置的自有临时夹具，生产构建不包含它；其结构依据 [Microsoft 协议说明](https://learn.microsoft.com/en-us/openspecs/windows_protocols/ms-fscc/ca069dad-ed16-42aa-b057-b6b207f447cc)。

本轮涉及的 Rust 文件 rustfmt 检查和新报告、架构、安全文档的 Prettier 检查通过。历史 O2 审计文件
的 Prettier 检查仍失败；`git show HEAD:docs/audits/o2-path-identity-optimization.md` 经同一检查也
失败，因此本轮保留历史格式，仅加入撤回说明。

## 尚未证明

没有测试所有文件系统、Windows 版本、真正的驱动阻塞或有权限创建的符号链接；不同文件系统的
规范化大小写和共享行为可能导致保守失败。批次检查不是原子事务：恶意快速迁移再移回、特殊过滤
驱动及检查点之间的变化仍需更强隔离／验证，不能宣称彻底消除所有路径竞态。本轮没有原生 UI
截图或完整辅助技术矩阵。规则绑定、其他来源、准确率及 M4B 设计／安全验收继续未完成。
