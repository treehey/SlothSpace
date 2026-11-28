# M0 基线与 M1 验证环境

检查时间：2026-07-14（Asia/Shanghai）<br />
工作目录：仓库根（不记录机器专属绝对路径）

## 结果

| 项目                  | 状态   | 记录                                                                                                                     |
| --------------------- | ------ | ------------------------------------------------------------------------------------------------------------------------ |
| Git                   | 可用   | `git 2.46.0.windows.1`；当前分支 `main`，M0 基线 `589e821248ebca60acf0fb077f339a28fb2e2b00`；M1 由独立本地提交关闭       |
| Node.js               | 可用   | `v22.18.0`                                                                                                               |
| npm                   | 可用   | `11.5.2`                                                                                                                 |
| pnpm                  | 可用   | `10.13.1`；PowerShell 会拦截 `pnpm.ps1`，本机命令使用 `pnpm.cmd`，未修改全局执行策略                                     |
| Rust / rustc          | 可用   | exact `1.88.0` 隔离工具链用于 M1 MSRV build/tests；`1.97.0` 只用于 debug benchmark，不修改全局配置                       |
| Cargo                 | 可用   | exact 1.88 workspace fmt/Clippy/test 与 native debug build 已通过；结果见 `M1_REPORT.md`                                 |
| Tauri CLI             | 可用   | 项目级 `@tauri-apps/cli 2.11.4`；M1 已在 Vite dev host 下启动真实 Windows 窗口并保存 3 张原生截图                        |
| Visual C++ 工具       | 可用   | Visual Studio 2022 Community；不记录机器专属安装路径                                                                     |
| MSBuild               | 可用   | Visual Studio 2022 随附版本                                                                                              |
| Windows SDK           | 可用   | 检测到 `10.0.19041.0` 与 `10.0.26100.0`；不记录机器专属安装路径                                                          |
| WebView2 Runtime      | 可用   | `150.0.4078.65`                                                                                                          |
| 当前 Windows 原始版本 | 可读   | `.NET` 返回 `10.0.26200.0`；注册表返回 `DisplayVersion=25H2`、`CurrentBuild=26200`、`UBR=8655`；不据兼容字段推断支持矩阵 |
| 当前文件系统          | 可读   | workspace 与 benchmark/test 临时根均位于本地固定 NTFS                                                                    |
| CMake / Ninja         | 未检出 | 当前 M0/M1 构建不依赖；如后续原生依赖需要，再按需安装                                                                    |

## 本轮处理原则

- 没有修改系统执行策略、`PATH`、Visual Studio 工作负载或任何全局工具。
- Node/pnpm 能力用于 TypeScript、React、规则校验、生产 Web 构建和 M1 原生窗口的 Vite dev host；原生截图
  保存于 `output/m1-start-dark.png`、`output/m1-space-map-dark.png` 和 `output/m1-space-map-light.png`。
- Rust MSRV 验证使用 `%TEMP%\slothspace-rust-validation` 中的 exact 1.88 工具链；benchmark 使用 1.97；
  系统 `PATH`、现有 rustup 目录与执行策略均未修改。
- 后续开发仍应修复或正式安装包含 rustfmt/Clippy 的用户级 Rust 工具链，避免依赖一次性验证环境。

## M1 本轮已执行记录

以下结果来自 2026-07-14 的 M1 验收工作树；workspace 门禁已由根任务关闭：

| 命令                                         | 结果                     | 范围                                                          |
| -------------------------------------------- | ------------------------ | ------------------------------------------------------------- |
| `pnpm.cmd --filter @slothspace/desktop test` | PASS，8 files / 57 tests | desktop store、协议 client、组件与 App 流程；不含原生 Tauri   |
| `pnpm.cmd --filter @slothspace/desktop lint` | PASS                     | desktop `src` ESLint                                          |
| `pnpm.cmd typecheck`                         | PASS                     | desktop TypeScript build graph 与 workspace package typecheck |
| `pnpm.cmd test`                              | PASS，68 tests           | shared-types 5、rules 2、treemap 4、desktop 57                |
| `pnpm.cmd build`                             | PASS                     | Vite 生产 Web build                                           |
| `pnpm.cmd format:check`                      | PASS                     | 包含 M1 文档与 benchmark 说明                                 |

exact Rust 1.88 的 workspace test 84 项、`cargo fmt --all --check`、全 targets/features 严格 Clippy
`-D warnings` 与 native debug build 已通过；debug benchmark 和 Vite dev-host 原生交互也已执行。
`target/debug/SlothSpace.exe` 是 dev 配置产物；没有 Vite dev server 会显示 localhost
`ERR_CONNECTION_REFUSED`，因此不是 installer/portable 验证。

一次全新隔离 target 的离线重建因临时 Cargo 源缓存缺少 WebView2Loader import library 而在第三方
build script 处失败，未运行到项目测试；使用同一 exact 1.88 工具链和已验证、实际启动过的 workspace
target 后，全量测试与 Clippy 再次 PASS。该问题保留为环境缓存/clean-room 可复现性债务。

## M1 平台矩阵状态

| 环境/能力                  | 当前证据                                                                           | 状态                                          |
| -------------------------- | ---------------------------------------------------------------------------------- | --------------------------------------------- |
| 当前开发主机               | 原始 build 信息见上；workspace 与 temp 根均为 NTFS                                 | 仅开发环境，不作为完整 Windows 10/11 支持矩阵 |
| 进程自建临时根             | Windows integration 测试与 benchmark 均只使用带 ownership marker 的临时根          | workspace Rust 门禁 PASS                      |
| Windows 10 x64             | 未在可确认的 Windows 10 机器/VM 留证；注册表 `ProductName` 兼容字段不能替代验证    | 待测                                          |
| 第二个 Windows 11 x64 环境 | 未执行                                                                             | 待测                                          |
| exFAT                      | 未执行受控卷扫描/实际占用/取消矩阵                                                 | 待测                                          |
| FAT/FAT32                  | 未执行；硬链接、文件身份和实际占用能力可能不同                                     | 待测，不作支持承诺                            |
| 目录符号链接/Junction 权限 | 本轮创建链接分支因 Win32 error 1314 明确 `SKIP`；仓库实物 reparse no-follow 已观察 | 部分；待补具备 privilege 的完整矩阵           |
| ACL 拒绝访问/权限变化      | 未在隔离普通用户或 VM 中构造完整原生场景                                           | 待测                                          |
| M1 原生 UI                 | scan/cancel/issues/keyboard/dark/light 已检查；3 张截图；min-resize/DPI/输入法未测 | 受测范围 PASS；发布矩阵待补                   |
