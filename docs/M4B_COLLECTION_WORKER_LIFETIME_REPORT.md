# M4B App Map 采集线程生命周期修复（2026-10-29）

App Map 采集保留单 worker：取消或切换任务后，如果原生读取尚未返回，仍拒绝启动第二个采集。此前完成槽位由等待 IPC 的 future 释放；当 future 被丢弃时，后台线程结束后可能永久保留活动槽位，后续查询一直忙碌。

本次将世代限定的 RAII 槽位保护放入后台线程，并随结果一起返回等待者。等待者丢弃、线程 panic 或返回结果未被接收时，保护对象在工作停止后释放相同世代的槽位。正常完成仍通过原有的当前扫描检查、取消检查与 `finish` 发布；旧保护对象不能清除后续世代。线程仍不可硬中断，真实阻塞时槽位继续占用。未添加新的 Tauri 命令、权限、持久化、文件写入或操作入口。

## 验证

Windows 11 10.0.26200 x64、debug；基于 HEAD `73bb30b` 和已有未提交工作。

- `cargo test -p slothspace-desktop --features experimental-windows-app-ownership application_catalog_service -j 1`：11 通过、1 忽略。包括活动线程期间拒绝并发、接收方丢弃、panic、旧世代不能释放新槽位，以及实际 Tauri `spawn_blocking` 句柄丢弃后释放。
- `cargo clippy -p slothspace-desktop --all-targets --all-features -j 1 -- -D warnings`：通过。
- `cargo build -p slothspace-desktop --features experimental-windows-app-ownership,experimental-storage-explanation -j 1`：通过；MSVC 输出既有 import-library 信息 warning。

测试使用受控线程与内存状态；没有模拟真实内核调用永久阻塞，也没有通过真实窗口关闭进行端到端故障注入。本轮没有改动 UI，未重新进行完整原生设计矩阵或全仓测试。M4B 设计与安全验收仍未完成；M4C/M5/M6 门槛不变。
