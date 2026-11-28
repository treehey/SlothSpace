# M4B 扫描绑定签名验证器基础切片（2026-10-27）

本轮完成真实 Windows 嵌入式 Authenticode 验证器、扫描文件身份绑定和短期有界缓存。
这是供后续按需查询使用的 Rust adapter，**尚未接入 App Map 生产服务、IPC 或 UI**；应用列表里的
`signatures` 来源继续诚实标记不可用。不是完整 WP4/M4B 验收，也不产生归属、分类或操作权限。
HEAD 仍为 `73bb30b`，沿用既有未提交工作；未修改用户所有的 `fixtures/application-ownership/`，没有提交、推送或发布。

## 接口与验证边界

- 新 `application_catalog/signature_probe.rs` 与旧 `signatures.rs` 夹具接口分开；后者的脱敏路径不是文件定位输入。
  仅为既有 windows-sys 0.61.2 增加 Cryptography/WinTrust feature，没有新增依赖版本或修改 Cargo.lock。
  `ScannedSignatureTarget` 只能通过 Rust `FileSystemNode` 建立，字段不公开、没有 Debug/Serialize。
  必须是 Complete 普通 `.exe` 文件、无 reparse、有 FileIdentity 和 mtime，长度为 1 byte 至 64MiB。
  网络、ADS、参数、变量、遍历、设备路径和不支持的扩展名保守拒绝。扫描/最终路径的 `\\?\C:\` 本地盘前缀
  单独规范化；该处理不接受 UNC 或任意设备路径。最长仍为 1,023 UTF-16 units。
- `raw/signature_probe.rs` 是唯一新增 unsafe 边界。以 `GENERIC_READ`、`OPEN_EXISTING`、
  `FILE_FLAG_OPEN_REPARSE_POINT` 打开文件，仅允许 `FILE_SHARE_READ`，不回退扩大共享或提权。
  这会短暂阻止普通写入/改名，也可能因正在更新/写入而失败；它不修改文件内容或权限。
- 同一个 handle 复核最终路径、卷/文件身份、长度、mtime、ChangeTime、普通文件及非 reparse 状态。
  身份、大小和 mtime 必须与扫描一致；验证/缓存返回前再次复核该版本与最终路径。既有 parent reparse
  若解析到不同最终路径也会拒绝；并不声称消除所有内核/特权写入竞态。
- `WINTRUST_FILE_INFO` 同时提供路径与这个只读 handle。固定 `WINTRUST_ACTION_GENERIC_VERIFY_V2`，
  `WTD_CHOICE_FILE`，窗口参数为 -1，`WTD_UI_NONE`；没有执行目标、Shell、进程或证书导入/信任库写接口。
  每次 VERIFY 都由 RAII 配对 CLOSE，状态、证书/provider 指针不越过函数边界；文件由 File RAII 关闭。
- 策略同时设置 `WTD_REVOKE_NONE`、`WTD_REVOCATION_CHECK_NONE`、`WTD_CACHE_ONLY_URL_RETRIEVAL`
  和 `WTD_DISABLE_MD2_MD4`。修正旧 fixture 接口注释：仅设置 `WTD_REVOKE_NONE` 不足以保证不进行网络检索。
  这里的离线约束由 API flag 提供，本轮没有抓包测量自定义系统 trust provider 的行为。
- 只有返回值**恰好为零**才是 `AcceptedLocalPolicy`。没有吊销检查，不能称为在线吊销已通过、文件安全或发布者身份。
  无嵌入签名、摘要不符、过期、不可信链、拒绝和其他不确定结果分别保留，不使用 HRESULT success 宏吞掉非零值。
  不提取 signer/CA 私人字段、证书串或时间戳；这些仍是后续受限元数据工作的范围。
- 本轮没有 catalog signature 搜索、多签名枚举、便携应用 fingerprint 或 PE 产品元数据融合。
  `NoEmbeddedSignature` 只表示此次文件验证未发现嵌入签名；部分系统文件使用 catalog 签名，不能据此断言“没有数字签名”。

API 依据：[WinVerifyTrust](https://learn.microsoft.com/en-us/windows/win32/api/wintrust/nf-wintrust-winverifytrust)、
[WINTRUST_DATA](https://learn.microsoft.com/en-us/windows/win32/api/wintrust/ns-wintrust-wintrust_data)、
[WINTRUST_FILE_INFO](https://learn.microsoft.com/en-us/windows/win32/api/wintrust/ns-wintrust-wintrust_file_info)。

## 资源、缓存与取消

`SignatureProbeSession` 是同步、Rust-only、进程内对象，不拥有后台线程，也不被首次 catalog 采集调用。
后续应用服务必须在一个有界 worker 上调用，不能在原生调用未返回时反复取消/创建替代 worker。

每个 session 最多 64 次请求、8 次原生验证，准入文件长度累计最多 128MiB，活动调用时间预算 3 秒。
128MiB 是候选文件长度的收费上限，不是已测量或保证的 WinTrust 总磁盘 I/O；系统证书/provider 内部资源未单独计量。
原生调用没有硬超时；前后检查取消/预算，超时返回后丢弃结果，取消和预算终止均清空缓存。
所有错误为固定 enum，不包含路径、证书内容或 Win32 原始错误正文。

LRU 最多 4 条，只缓存本地策略接受结果，TTL 30 秒。key 包含规范化路径、最终文件身份、长度、mtime、
ChangeTime 和 policy version。每次缓存查询仍重新打开并核验当前文件，替换/变化/过期/策略变更均 miss；
错误与无签名不缓存。TTL 内的系统 trust-store/policy 变化不会被主动监听，所以缓存仍是短期历史观察，
不能用于任何操作授权。未来按需服务还必须绑定保留的扫描/generation，防止 renderer 构造路径或任意节点。

## 测试与原生证据

环境：Windows 11 家庭中文版 `10.0.26200` x64，PowerShell，debug，未提高权限或修改执行策略。

新增 7 个正常测试，覆盖合格目标、身份/大小/mtime/ChangeTime/policy/TTL 失效、LRU 提升与逐出、缓存重开、
验证前后文件变化、取消优先级及清空缓存、独立结果分类、非零 WinTrust 返回值、请求/原生调用/长度/时间预算。
慢操作预算使用私有 observer seam，不是实际 WinTrust 卡死注入。

另有 1 个显式 ignored 原生测试，已单独执行：

- 对一个已有 Microsoft Edge executable 所在目录做真实 ScanEngine 扫描，再选择对应文件；
  该文件 5,452,616 bytes。原生验证被本地策略接受，重复查询命中缓存，原生验证调用数仍为 1。
- 单次冷查询 79,032µs，缓存查询 427µs；完整测试含目录扫描和夹具准备/清理共 173ms。
  这些是一个本机样本，不是 median/p95、冷启动保证、准确率或跨平台性能结论。
- 在测试进程创建并带 marker 的临时根里，损坏的 MZ 文本得到 Indeterminate；复制当前测试 runner 的
  无签名 PE 得到 NoEmbeddedSignature。复制带签名样本并只修改副本 DOS stub 的 1 byte，得到 DigestMismatch。
- 持有验证只读 handle 时，副本写入打开和改名均被拒绝；释放后在同一路径放入新副本，旧扫描身份被拒绝。
  原始真实应用只读，不启动或修改；所有写入、改名、删除均只涉及 marker-owned 副本。
  清理前核对绝对临时根及 marker，只逐项删除已知文件并删除空目录，不递归清理。正常和失败路径均有 guard。

测试修正记录：最初使用文件作为 ScanEngine 根被拒绝，改为真实父目录扫描；原生 final-path 的扩展本地盘前缀
最初被路径验证器拒绝，已针对该前缀修复；Windows PowerShell 样本未报告嵌入签名，换用明确具有嵌入签名的
样本验证正例；损坏 MZ 不能冒充有效无签名 PE，已分开验证。不把这些失败改判为成功。
一次早期失败留下的自建临时根已核对 marker 后逐项清理；后续 guard 和最终只读检查确认没有本轮夹具残留。

执行命令：

```text
cargo test -p windows-integration signature_probe -j 1
cargo test -p windows-integration native_signature_probe_scan_binding_local_policy_and_replacement -j 1 -- --ignored --nocapture
cargo clippy --workspace --all-targets --all-features -j 1 -- -D warnings
cargo test --workspace --all-targets --all-features -j 1 --quiet
cargo clippy -p windows-integration --all-targets --all-features -j 1 -- -D warnings
cargo build -p slothspace-desktop --features experimental-windows-app-ownership,experimental-storage-explanation -j 1
```

Rust workspace 全量 **383 通过、19 跳过、0 失败**；严格 workspace Clippy 通过，最终 native 测试和 adapter Clippy
复核通过，实际 desktop debug 构建通过。MSVC import-library 信息 warning 仍存在。本轮没有改动 TS/DTO/UI，不重复执行前端测试或宣称重新通过原生 UI QA。
涉及的新 Rust 文件与模块检查通过；全库既有格式差异保留。

## 设计与安全结论

按 `slothspace-safety-audit` 追踪唯一新增入口 `SignatureProbeSession::probe` → 已完成扫描节点 → 只读 no-follow
handle → WinVerifyTrust → 文件版本复核 → 固定结果/短期内存缓存。没有到 Cleanup Basket、规则建议、卸载、
进程控制或持久化的转换。未发现本轮新增 P0/P1；签名接受绝不等于应用唯一身份或可安全删除。

按 `slothspace-design-qa` 核对影响范围：本轮没有界面/契约接线，原生 UI 流程检查为未运行/不适用，不能据此关闭
M4B 设计门槛。生产 `signatures` 不可用状态保持，未添加展示上的“已验证”假象。
**完整 M4B 安全/设计门槛仍为 FAIL（未完成范围与验证矩阵），不是发布批准。**

剩余项：按需扫描/generation/subject/node IPC、有界单 worker 生命周期与取消、专用文件级签名状态 UI、脱敏 signer 元数据、
真实网络隔离/无 UI/资源峰值与大样本基准、真实权限拒绝/reparse/阻塞/竞态、Win10/其他 Win11/不同 trust-store 矩阵，
以及跨来源融合、便携应用和完整 WP9–WP11 验收。M4C/M5/M6 未开始。

下一步把该验证器接到文件级按需查询，先展示具体文件与验证条件，再决定它在来源融合中的有限作用；首次应用列表不等待全量签名验证。
