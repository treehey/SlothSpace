# 候选：VS Code 默认用户设置文件（未审核、未启用）

状态：**研究候选，不是规则，不在 manifest 中，不产生归属或清理权限**。

## 可公开核对的事实

[VS Code 官方设置文档](https://code.visualstudio.com/docs/configure/settings)将 Windows 默认用户
设置文件列为 `%APPDATA%\Code\User\settings.json`，并区分项目工作区设置和其他 profile 的
设置。它属于用户配置，修改或移除可能丢失用户偏好，不应被称作缓存或自动清理。

这个路径不是完整覆盖：[命令行文档](https://code.visualstudio.com/docs/configure/command-line)
允许自定义用户数据目录；[便携模式文档](https://code.visualstudio.com/docs/setup/portable)
说明便携安装可使用独立数据目录。Insiders、非默认 profile、工作区和远程配置也不能由这条路径
推断为已覆盖。[WinGet 社区清单](https://github.com/microsoft/winget-pkgs/blob/master/manifests/m/Microsoft/VisualStudioCode/1.85.2/Microsoft.VisualStudioCode.installer.yaml)
存在 `Microsoft.VisualStudioCode` 包标识，但仅凭该名称或一个路径不能证明本机安装实例和文件
之间的关系；当前可选 WinGet 来源也尚未提供该关联。

## 待审核规则意图

- 仅在有独立可信应用身份且完成扫描、路径和文件身份复核后，考虑将默认位置的**单个普通文件**
  解释为 `Configuration`、`contains_user_data = Yes`、InformOnly；不推断可释放大小。
- 仅精确匹配该路径，不包含同名目录的后代、`.old` 后缀、Insiders、profile 或 workspace 文件。
  即使路径匹配，目录、链接、身份变更、冲突或不可验证时仍须降级为 Unknown。
- 内存合成测试覆盖目标、ASCII 大小写、子路径、同名前缀、Insiders、profile、Unicode 不确定和
  穿越；它们验证词法行为，不验证真实文件、真实归属或独立标注精度。

准入之前仍需：独立审核精确文件和相邻范围的排除契约；完成经过批准的规则格式与
独立审核、可信安装身份关联、扫描节点类型与 no-follow 身份核验、结构化负例和准确率报告。
不能把本文或合成测试的通过冒充审核结论；没有读取或修改真实用户设置。
