# M4B MSIX 包身份语法复核

Windows 的 [Package Identity 规范](https://learn.microsoft.com/en-us/windows/apps/desktop/modernize/package-identity-overview)
对 Name 和 ResourceId 除字符集外，还规定了设备保留名、`xn--` 形式和结尾点等限制。此前
`validated_family_key` 只检查字符集，合成的 `CON` 包名可被接受。虽然当前来源是只读 WinRT API，
不能把 API 所在的信任边界扩展为任意不可信身份也一定有效。

本轮对 Name 和 ResourceId 按该规范增加限制，同时保留空 ResourceId 和 bundle 的 `~` 表示；
当记录声称不是 bundle、身份却使用 `~` 时，拒绝将其映射为普通安装。名称与资源标识仍只用于
身份一致性，不产生卸载、清理或用户数据操作权限。包和应用不是同一概念，本轮没有进行跨来源
身份合并。

## 验证

- 修复前 `cargo test -p windows-integration identity_rejects_windows_reserved_package_strings_without_excluding_valid_names -j 1`
  按预期失败，首个复现为 `CON` 被接受。
- 修复后 `cargo test -p windows-integration application_catalog::msix -j 1`：4 passed，1 ignored；
  覆盖保留名、禁止前缀、结尾点、资源标识、合法近似名称和矛盾 bundle 标记。
- `cargo test -p windows-integration native_current_user_msix_smoke -j 1 -- --ignored --nocapture`：
  Windows 11 build 26200、当前用户只读采样 1 次，访问并保留 207 条记录，其中 100 条满足当前
  普通包映射条件；2 个元数据问题，耗时 1,543 ms。只输出聚合数量，类别可重叠，不能推导应用
  数或准确率，也不构成性能保证。
- `cargo clippy -p windows-integration --all-targets --all-features -j 1 -- -D warnings`：通过。
- `cargo test -p slothspace-desktop --features experimental-windows-app-ownership application_catalog_runtime::msix -j 1`：
  5 passed、1 ignored；MSVC 输出 import library 链接器提示。

本轮未修改真实包、注册表或用户文件，未增加权限、联网、Shell、IPC 或操作入口。完整跨来源融合、
mutable/user-data、系统/共享包、其他 Windows 环境及原生设计/安全矩阵仍未完成；WP4 和 M4B
不因此通过。
