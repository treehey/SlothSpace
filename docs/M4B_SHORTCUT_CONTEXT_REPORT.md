# M4B 快捷方式工作目录与图标路径观察

本轮补充 WP3 的受限 StringData 读取：在已扫描快捷方式的同一只读、no-follow、身份核验句柄上，
只提取工作目录和图标位置的本地字面路径提示；名称、相对路径和参数正文通过 seek 跳过。Unicode
严格解码，旧格式只接受 ASCII；每个路径最多 1,024 个编码单元，拒绝 UNC、设备路径、变量、ADS、
穿越、非法编码及常见参数形态。原始提示仅保存在 Rust 内存，不实现 Debug/Serialize，不进入 DTO、
日志、匹配、清理或执行；它不能单独证明路径存在、图标可信或应用归属。无法解析的内容只增加
无路径的问题计数，target、AppUserModel.ID 与 context 各自降级；取消时丢弃本次三类观察。

依然只读取当前用户和公共 Start Menu 固定来源，复用现有 8 MiB、4 KiB 单次读取、单 worker 与
协作超时/取消限制。解析第三类数据增加读取量；问题计数按失败字段累计，不是损坏文件数量。
不调用 Shell Resolve、执行目标、读取参数、修改快捷方式或创建新 Tauri capability。
跳过依据的是文件中声明的字段边界；恶意文件可能把敏感字节伪装成路径字段，故不能承诺从未读入
任何被伪装的私人内容。解析结果不进入前端或日志，后续使用仍须隐私和身份审查。

## 证据与限制

- `cargo test -p windows-integration application_catalog::shortcuts -j 1`：30 passed、2 ignored，
  包含合成 reader 阻止参数/名称正文被读取、各种路径与截断负例、取消丢弃、字段独立降级，
  以及 Windows Shell 在带 marker 的进程自有临时目录生成的 working directory/icon/arguments/AUMID
  夹具；采集前后快捷方式文件逐字节相同。
- `cargo clippy -p windows-integration --all-targets --all-features -j 1 -- -D warnings`：修复一次
  Clippy 建议后通过。
- `cargo test -p slothspace-desktop --features experimental-windows-app-ownership shortcut -j 1`：
  2 passed、1 ignored；脱敏测试向 context 注入合成标记，验证 summary/details 不包含该标记。
  MSVC 构建产生 import library 链接器提示。
- `cargo test -p windows-integration native_owned_shortcut_collection_benchmark -j 1 -- --ignored --nocapture`：
  Windows 11 build 26200、AMD Ryzen 9 7940HX、Rust 1.98.1、debug，一台机器各 5 次。100 个夹具的
  中位数 66,291 µs、p95/最大值 71,663 µs；5,000 个的中位数 2,723,892 µs、p95/最大值 2,740,492 µs，
  5 次都尝试全部 5,000 个，单次总内容读取 1,508,000 字节。取消样本请求后返回约 1,398 µs。
  数据见[原始记录](../benchmarks/results/m4b/2026-10-31/shortcut-context-native.txt)。同一批样本为
  连续运行，未测独立冷启动；样本不包含真实用户快捷方式，也不是硬超时或产品性能保证。

此切片没有原生 App Map UI 或辅助技术截图；来源始终 Partial。尚未验证真实慢盘或不可中断调用、
所有 Windows 版本、网络 PIDL/Shell 扩展与完整 Resolve 合同，且提示尚未与已扫描节点重新核对。
因此 WP3、M4B 设计和安全验收仍未完成，不能提前进入依赖其完成的融合工作。
