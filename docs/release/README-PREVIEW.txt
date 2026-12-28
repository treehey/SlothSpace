SlothSpace 0.2.0 Preview（安全清理篮 + 可选本地安全 MCP / Safe Cleanup Basket + Optional Local MCP）
====================================================================================================

SlothSpace 帮助你看清 Windows 本地存储空间去了哪里，再通过预演与 Windows 回收站安全地收回来。
This Preview delivers bounded-memory storage exploration, the reviewed Cleanup Basket
(preview -> Space Guard -> explicit confirmation -> Windows Recycle Bin), and an optional
local-only zero-write stdio MCP server (`slothspace-mcp`) for external coding agents.

使用方法 / Usage
----------------
1. 双击 SlothSpace.exe（免安装，无需管理员权限）。
2. 在启动页选择一个本地卷或点击“选择文件夹”，扫描过程可随时取消。
3. 在空间地图、目录树或全盘搜索 (Ctrl+K) 中选中普通文件或子目录，点击“在资源管理器中查看”
   核对位置，或点击“加入安全预演”加入 Cleanup Basket。
4. 打开右下角 Cleanup Basket：先检查服务端预演、系统保护阻断与高风险独立确认，
   锁定计划后再执行移入 Windows 回收站。不会永久删除，也不会自动卸载应用。
5. （可选）如需对接 Codex / Antigravity / Claude Code，请使用独立免安装压缩包内的
   slothspace-mcp.exe（仅只读查询 + Draft-only 草案提交，绝不直接删除文件）。

系统要求 / Requirements
-----------------------
- Windows 11 x64（NTFS，本版已在此环境验证）。其他 Windows 版本与文件系统未作全面保证。
- 需要已安装 Microsoft Edge WebView2 Runtime（Windows 11 默认自带）。

隐私与本地数据位置 / Privacy & Local Data Footprint
---------------------------------------------------
- 扫描与分析完全在本机完成；没有账号、云同步、遥测或广告。
- 扫描树（ScanTree）仅驻留内存，关闭窗口即释放。
- 清理操作审计保存在 %LOCALAPPDATA%\com.treehey.slothspace\slothspace.sqlite3，
  仅记录不透明计划/项目 ID、状态迁移与汇总字节数，不记录任何路径、文件名或文件内容。
- 如使用外部 MCP Agent 提交草案，待审草案存放在 %LOCALAPPDATA%\com.treehey.slothspace\draft-inbox\。
- WebView2 缓存位于 %LOCALAPPDATA%\com.treehey.slothspace\EBWebView；退出后可随时删除。

已知限制 / Known limitations
----------------------------
- 本 Preview 未经过 Authenticode 代码签名，Windows SmartScreen 可能提示未知发布者。
  请使用 SHA256SUMS.txt 核对哈希，并参考随包 BUILD_MANIFEST.txt 核查精确源码提交。
- 回收站不是备份：卷设置、配额或超大目标可能导致系统拒绝移入回收站；本应用绝不静默
  退化为永久删除。
- 未验证（ADR-006 完整发布矩阵）：Windows 10、回收站禁用/配额/过大策略、原生 125%-200% DPI、
  Windows 高对比度、屏幕阅读器与 NSIS 安装包在隔离 VM 中的安装/覆盖/卸载实操。
- 应用归属（M4B）、官方卸载（M4C）与历史时间线（M5）仍处于后续开发阶段，未包含在默认构建中。

安全问题反馈 / Security reports
--------------------------------
请勿在公开 Issue 中披露潜在安全问题，请通过 GitHub 私密安全通告报告：
https://github.com/TreeHey/SlothSpace/security/advisories/new

许可证 / License: MIT，见 LICENSE。第三方依赖声明见 THIRD_PARTY_NOTICES.txt；
构建源码提交与工具链溯源信息见 BUILD_MANIFEST.txt。
