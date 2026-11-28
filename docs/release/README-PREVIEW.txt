SlothSpace 0.1.0 Preview（只读基础分析版 / Read-only analysis build）
====================================================================

SlothSpace 帮助你看清 Windows 本地存储空间去了哪里：选择磁盘或文件夹，
用空间地图、目录树、搜索和筛选找出占用，并在资源管理器中定位。
This Preview only reads file-system metadata. It never moves, deletes, or
uninstalls anything.

使用方法 / Usage
----------------
1. 双击 SlothSpace.exe（免安装，无需管理员权限）。
2. 在启动页选择一个本地卷或点击“选择文件夹”，扫描过程可随时取消。
3. 在空间地图中单击查看详情、双击钻取目录；左侧目录树、顶部搜索 (Ctrl+K)
   与筛选与地图保持同步。按 ? 查看全部快捷键。
4. 在详情面板点击“在资源管理器中显示”定位文件；自行处理后点击“重新扫描”。

系统要求 / Requirements
-----------------------
- Windows 11 x64（仅在此环境验证）。其他 Windows 版本与文件系统未经验证。
- 需要已安装 Microsoft Edge WebView2 Runtime（Windows 11 默认自带）。

隐私 / Privacy
--------------
- 扫描与分析完全在本机完成；没有账号、云同步、遥测或广告。
- 应用的内容安全策略只允许本地 IPC 连接；本预览版尚未做独立的网络行为审计。
- 本版本不写入扫描结果，也不创建清理审计数据库。
- 主题、语言等界面选择在 0.1.0 Preview 中不会被保存，重启后恢复默认。
- 免安装不代表不留痕：WebView2 会在 %LOCALAPPDATA%\com.treehey.slothspace\EBWebView
  保存其运行缓存；删除该目录不会影响你的文件。

已知限制 / Known limitations
----------------------------
- 本 Preview 未经过 Authenticode 代码签名，Windows SmartScreen 可能提示未知发布者。
  请使用发布页提供的 SHA256SUMS.txt 核对哈希，并参考随包 BUILD_MANIFEST.txt 核查构建对应的精确源码提交。
- 0.1.0 Preview 首发优先交付已完成本机启动、只读边界与大卷复验的免安装便携包
  （SlothSpace-0.1.0-portable-x64.zip）；NSIS 安装包待隔离环境完成安装/覆盖/卸载实测后再作为正式推荐渠道。
- 没有清理、卸载、应用归属、快照或时间线功能；这些能力默认不包含在此构建中。
- 取消、部分失败或被拒绝访问的扫描结果会被明确标注为不完整，不能当作整盘数据。
- 未验证：Windows 10、exFAT/FAT/ReFS、多档系统 DPI、屏幕阅读器、超大目录冷缓存性能。
  不对扫描速度做任何承诺。
- 受保护或无权访问的目录不会被提权读取；它们会显示为未读取或不完整。

安全问题反馈 / Security reports
--------------------------------
请勿在公开 Issue 中披露潜在安全问题，请通过 GitHub 私密安全通告报告：
https://github.com/TreeHey/SlothSpace/security/advisories/new

许可证 / License: MIT，见 LICENSE。第三方依赖声明见同目录 THIRD_PARTY_NOTICES.txt；
构建源码提交与工具链溯源信息见同目录 BUILD_MANIFEST.txt。
