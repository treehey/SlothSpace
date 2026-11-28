# SlothSpace 0.1.0 Preview 发布说明（Release Notes）

> **看清空间去了哪里，再安全地收回来。**
> **See where your storage went, and reclaim it safely.**
>
> **版本范围：只读空间分析预览版（Read-only Storage Analysis Preview）**
> 本版本仅读取本地文件系统元数据以可视化空间分布并支持在资源管理器中定位，**不包含任何文件移动、删除、回收站清理或应用卸载操作**。

---

## 1. 0.1.0 Preview 包含的功能

- **真实只读扫描**：选择本地固定盘/可移动盘或任意文件夹，后台读取文件系统元数据，支持实时阶段与计数进度、随时取消及结构化错误摘要（如无权限、扫描期间消失或变化）。
- **文件系统边界保护**：默认不跟随符号链接、目录联接（Junction）等重解析点，防止循环遍历与越界；识别同一卷硬链接，按文件身份去重计算实际占用。
- **空间地图（Space Map）**：
  - 确定性 Treemap 空间布局，支持块内下一层子结构预览、直接占比徽章、悬停聚光与比例条提示；
  - 目录树、面包屑、双击/回车钻取、返回上级与前进/后退浏览历史（支持 `Alt+←/→` 与鼠标侧键）；
  - 可折叠目录栏（`[` 快捷键）与当前范围辅助列表（支持纯键盘与屏幕阅读器等价访问）。
- **本地搜索与筛选**：
  - 全范围本地文件名/目录名搜索（`Ctrl+K`），支持按类型（全部 / 目录 / 文件 / 链接）、修改时间与排序（按大小 / 名称 / 最近写入）过滤；
  - 逻辑大小（Logical Size）与实际占用（Allocated Size）一键切换。
- **资源管理器安全定位与当前范围重扫**：
  - 在详情面板点击“在资源管理器中显示”（`Show in Explorer`），后端重新以 `no-follow` 方式复核对象身份与最终路径后在 Windows Explorer 中选中目标；
  - 用户在系统或资源管理器中自行处理文件后，可点击顶部“重新扫描”（`Rescan`）直接复核并重扫当前根目录。
- **外观、无障碍与双语**：
  - 石墨深色（Dark）与暖纸浅色（Light）主题、中英双语实时切换、减少动画模式（跟随系统或手动开启）、`?` 键盘快捷键说明与 `Ctrl+L` 快速复制选中路径。

---

## 2. 本版本明确不开放的能力

以下能力属于后续迭代里程碑，在 `0.1.0 Preview` 默认发行构建中**未编译注册**（后端不注册对应 IPC 命令，也不初始化清理审计 SQLite 数据库）：

- Cleanup Basket 清理预演、确认与移入 Windows 回收站（M3 能力，将在独立回收站策略与安全矩阵验收后开放）；
- 工作流存储解释（M4A Experimental）、Windows 已安装/便携应用归属（M4B）与可信官方卸载（M4C）；
- 本地历史快照保存、A/B 差异对比与完整 Timeline（M5）。

---

## 3. 分发产物、首发渠道策略与校验（SHA-256 & 源码提交溯源）

正式候选产物由 [`scripts/build-portable.ps1`](../../scripts/build-portable.ps1) 在**干净已跟踪 Git 工作树**上确定性生成至 `output/release/`（精确源码提交 SHA、工具链版本与文件哈希以同目录 `BUILD_MANIFEST.txt` 及 `SHA256SUMS.txt` 为准）：

- **`SlothSpace-0.1.0-portable-x64.zip`（首发推荐 · 已完成实机启动与大卷复验）**：Windows 11 x64 免安装压缩包，无需管理员权限，内含 `SlothSpace.exe`、`LICENSE`、`README-PREVIEW.txt`、`THIRD_PARTY_NOTICES.txt`（覆盖锁文件解析的全部 8 个前端运行时包与 241 个链接 Rust crate）及 `BUILD_MANIFEST.txt`（精确源码提交溯源清单）。
- **`SlothSpace_0.1.0_x64-setup.exe`（后续补齐 · 待隔离 VM 实测）**：Windows 11 x64 当前用户安装包（NSIS，`currentUser` 模式，无需管理员权限）。已完成 `installer.nsi` 静态安全边界核查，待隔离 VM / Windows Sandbox 完成安装、覆盖升级与卸载实操核验后再作为正式推荐渠道发布。
- **`BUILD_MANIFEST.txt` & `SHA256SUMS.txt`**：精确构建源码提交、工具链信息与 SHA-256 校验清单。

在 PowerShell 中核对哈希示例：

```powershell
Get-FileHash .\SlothSpace-0.1.0-portable-x64.zip -Algorithm SHA256
Get-FileHash .\SlothSpace_0.1.0_x64-setup.exe -Algorithm SHA256
```

---

## 4. 安装、卸载与本地数据位置说明

1. **网络与隐私边界**：
   - SlothSpace 完全在本地运行，无账号、无云同步、无远程遥测、无广告、无自动更新后台请求。
   - 应用 CSP 仅允许 `self` 与本地 `ipc:` / `http://ipc.localhost` 通信。
2. **默认构建不落盘扫描数据**：
   - `0.1.0 Preview` 扫描结果仅保存在当前进程内存中，关闭窗口即释放；不会创建或写入 `slothspace.sqlite3`。
   - 界面主题、语言与减少动画开关在 `0.1.0 Preview` 中仅对当前会话生效，重启后恢复默认值。
3. **WebView2 运行时缓存位置（免安装版同样适用）**：
   - 免安装版**不代表零本机痕迹**：Windows WebView2 运行时会在 `%LOCALAPPDATA%\com.treehey.slothspace\EBWebView` 下维护浏览器引擎运行缓存。
   - 关闭应用后，你可以随时手动删除 `%LOCALAPPDATA%\com.treehey.slothspace` 目录，不会影响你的任何个人文件。
4. **安装包默认路径（NSIS `currentUser`）**：
   - 默认安装位置：`%LOCALAPPDATA%\SlothSpace`（无需管理员提权）；
   - 卸载登记位置：`HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\SlothSpace`；
   - 可通过“Windows 设置 → 应用 → 已安装的应用”或安装目录下的 `uninstall.exe` 卸载。

---

## 5. 已知限制与支持范围

- **受测环境**：当前仅在 **Windows 11 x64（NTFS 本地卷，已安装 Microsoft Edge WebView2 Runtime）** 完成实机验证。Windows 10、exFAT/FAT/ReFS、网络驱动器、125%–200% 多档系统级 DPI 与原生屏幕阅读器（Narrator/NVDA）尚未完成完整发布矩阵验证。
- **未代码签名提示**：`0.1.0 Preview` 产物尚未进行 Authenticode 代码签名，首次运行或安装时 Windows SmartScreen 可能提示“未知发布者”；请务必通过 `SHA256SUMS.txt` 校验文件哈希后再运行。
- **部分结果与权限边界**：应用以当前普通用户权限运行，不会主动请求管理员提权。遇到拒绝访问（`Win32 5`）或用户中途取消时，界面会明确标注为部分/取消结果；不完整结果不可用于推断整盘空间分布，且仅完整完成的扫描支持直接点击“重新扫描”与“在资源管理器中显示”。
- **性能声明边界**：扫描耗时取决于磁盘介质、文件数量、目录深度、系统缓存与并发负载；本项目不对整盘扫描速度作任何未经测量的承诺。

---

## 6. 安全反馈与许可证

- **许可证**：MIT License（详见 `LICENSE`），第三方依赖许可证声明详见 `THIRD_PARTY_NOTICES.txt`。
- **问题与安全漏洞反馈**：发现普通 Bug 请通过 GitHub Issues 提交；如发现涉及路径越界、命令执行或隐私泄漏的安全隐患，**请勿提交公开 Issue**，请通过 [GitHub 私密安全通告（Security Advisories）](https://github.com/TreeHey/SlothSpace/security/advisories/new) 私下联系维护者。
