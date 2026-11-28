# 参与贡献指南（Contributing to SlothSpace）

[English](../../CONTRIBUTING.md) · **简体中文**

感谢你关注并参与 **SlothSpace** 的开源共建！我们的目标是打造一款透明、可解释、安全边界可审计的本地优先 Windows 存储空间分析与治理工具。

在提交 Issue 或 Pull Request 之前，请先阅读 [行为准则](./CODE_OF_CONDUCT.zh-CN.md) 与开源治理规范 [`docs/OPEN_SOURCE.md`](../OPEN_SOURCE.md)。

---

## 1. 产品与架构红线

所有贡献均必须严格遵守以下不可妥协的工程边界：

1. **产品边界**：SlothSpace 专注于存储空间可视化与安全回收——不是通用电脑管家。严禁引入注册表清理、内存/开机/网络加速、永久粉碎删除、遥测统计、账号体系、云同步、付费墙或 AI 猜测式清理建议。
2. **架构分层与职责**：
   - **Rust** 独占扫描遍历、对象身份核验、持久化、Windows 平台集成、安全策略与一切状态变更。
   - **核心领域 Crate**（`fs-model`、`scan-core`、`ownership-engine`、`cleanup-engine`、`rule-engine`、`snapshot-store`、`semantic-validation`）必须保持纯 Rust（`#![forbid(unsafe_code)]`），不得依赖 Win32 或前端框架类型。
   - **`crates/windows-integration`** 是唯一允许调用 Win32、Shell、回收站、注册表或数字签名 API 的平台适配层。
   - **React / TypeScript** 仅负责空间呈现、导航交互与无障碍等价视图；严禁在 `packages/shared-types` 中使用 `any` 掩盖协议缺口，严禁由前端直接传入原始路径触发原生操作。
3. **安全铁律**：
   - 严禁直接删除已安装程序目录来替代官方卸载器；
   - 普通文件清理（在启用 `cleanup-basket` 的里程碑中）默认进入 Windows 回收站，不提供静默永久删除；
   - 应用卸载、可再生缓存清理与用户数据处理严格分离，用户数据默认保留；
   - 涉及状态变更的测试必须使用 Mock、进程独占临时目录、一次性 VHD 或隔离虚拟机，严禁触碰宿主机真实用户文件、应用或注册表。
4. **诚实声明**：未经记录测试环境与实测数据，不得宣称扫描速度、规模上限、恢复保证或未测系统兼容性。

---

## 2. 本地开发环境

- Windows 11（x64，NTFS —— `0.1.0 Preview` 已实测基线；Windows 10 x64 列入 M6 矩阵）+ Microsoft Edge WebView2 Runtime
- Node.js `>= 20.19.0` 与 `pnpm >= 10.0.0`（锁定 `pnpm@10.13.1`）
- Rust `>= 1.88`（`stable-x86_64-pc-windows-msvc`）+ Microsoft C++ Build Tools

```powershell
pnpm.cmd install --frozen-lockfile
pnpm.cmd dev          # 启动纯 Web 合成空间原型
pnpm.cmd dev:tauri    # 启动原生 Tauri 桌面端（默认只读能力集）
```

---

## 3. 提交流程与规范

1. **先检索后动手**：查阅已有 Issue 与 [`docs/MILESTONES.md`](../MILESTONES.md)，确认改动符合当前里程碑顺序（`0.1.0 Preview` → `M4B` → `M4C` → `M5` → `M6`）。
2. **重大变更先讨论**：文档完善、翻译、无障碍修复、小型缺陷与确定性测试可直接提 PR；架构调整、IPC 协议变更或新增清理规则请先发起讨论 Issue。
3. **单一职责与本地化同步**：每个 PR 聚焦单一主题；凡涉及用户可见文案，需在 [`apps/desktop/src/lib/i18n.ts`](../../apps/desktop/src/lib/i18n.ts) 中同步维护简体中文（`zh`）与英文（`en`），并兼顾深浅双主题对比度、`prefers-reduced-motion` 与全键盘可达性。
4. **隐私脱敏**：提交截图、日志与测试夹具前必须剔除个人用户名、真实私人目录结构与本地 `.db`/`.sqlite` 文件。

---

## 4. 清理规则贡献要求（`rules/`）

[`rules/`](../../rules/README.md) 下的规则属于**安全敏感代码**，每条规则 PR 必须包含：

- 稳定的 `kebab-case` 规则 ID、分类与明确风险等级；
- 窄边界且可解释的 `include` / `exclude` 路径（仅限白名单变量，严禁 `**`、目录尾 `*` 或覆盖整个 `AppData` / `UserProfile` / `Documents`）；
- 显式声明 `requires_app_closed`、`send_to_recycle_bin`、`contains_user_data`、`requires_admin`；
- 中英双语归属说明与清理后重建影响说明，附验证过的应用版本、系统版本与官方资料依据；
- 完整的**正向匹配夹具**与**负向排他夹具**（确保绝不误伤用户项目、配置或相邻目录）。

---

## 5. 必过质量门禁

提交 PR 前请在本机顺序执行并通过以下全部检查（16 GB 及以下内存主机请勿并发同跑 `vitest` 与 `cargo`）：

```powershell
pnpm.cmd format:check
pnpm.cmd lint
pnpm.cmd typecheck
pnpm.cmd test
pnpm.cmd build

cargo fmt --all --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-targets
cargo test -p slothspace-desktop --all-targets --all-features
```

---

## 6. 开源许可与 AI 辅助声明

提交贡献即表示你同意将所提交内容按仓库的 [MIT License](../../LICENSE) 授权发布。使用 AI 辅助编程工具的贡献者须亲自理解、测试、核实来源许可并对所提交代码的安全性与正确性负全部责任。
