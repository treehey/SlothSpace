# M4B WP6 规则边界停止记录

状态：**FAIL；WP6 未完成，不能作为 WP5/7/9 的已冻结规则输入。**

## 发现与范围

在 `bd7c7de` 的工作树上审查 `crates/rule-engine/src/application.rs`，
`validate_ownership_rule` 对路径只检查 token 是否在白名单、通配符、少量根目录和后缀；
它不要求路径以唯一允许的 token 开头，也不拒绝 `..`、ADS 或正则形式的字符。
因此 `ValidatedOwnershipRule` 当前不能证明其文档声称的安全边界。
直接以合成字符串构造规则，以下 include 均被接受：

| 合成输入                                              | 观察结果 | 缺口                   |
| ----------------------------------------------------- | -------- | ---------------------- |
| `C:/fixture/private/file`                             | ACCEPTED | 不需要已批准的根 token |
| `%LOCALAPPDATA%/Vendor/Cache/../../Documents/fixture` | ACCEPTED | 路径穿越               |
| `%USERPROFILE%/Documents/Project/file`                | ACCEPTED | 用户项目目录的子路径   |
| `%LOCALAPPDATA%/Vendor/Cache/file:stream`             | ACCEPTED | Windows ADS 形式       |
| `%LOCALAPPDATA%/Vendor/Cache/[abc]`                   | ACCEPTED | 正则形式未受约束       |

这些输入没有被展开、访问或用于清理。结果证明验证器接受这些字符串，**不证明**目前产品
会匹配这些路径或执行操作。`rg` 检查 `apps/`、`crates/`、`packages/`，除领域模块、其
测试和 `rule-engine/src/lib.rs` 导出外，未发现 `ApplicationOwnershipRule` 或
`validate_ownership_rule` 的调用；本次没有变更 IPC 或任何 writer。此静态检索不能替代
完整 M4B 安全审计。

当前 `application_parity_tests.rs` 中的 `make_rule_for_id` 和 `expected_manifest` 是
手写副本；读取真实 TOML 的测试只检查 ID 和清单文本，不能证明所有实际规则字段通过
Rust 校验，也不能证明 schema parity。`rules/application/schema.json` 尚不存在。
现有规则中的审核/原生测试声明及可清理措辞，本次未找到独立证据验证；不应把它们作为
审核通过或安全清理的证明。

## 执行记录

- 环境：Windows PowerShell，工作树 `D:\GitHub\SlothSpace`，基线 `bd7c7de`。
- `cargo test -p rule-engine -j 1`：40 passed，0 failed；这一结果不覆盖上表的拒绝要求。
- 合成探针：在忽略目录 `output/m4b-rule-audit/probe.rs` 中以 `#[path]` 引用上述模块，
  构造固定、非私人 `ApplicationOwnershipRule`，逐项将表中字符串设为唯一 include，
  调用 `validate_ownership_rule` 并只输出分类和 `ACCEPTED`/`rejected`；使用
  `rustc --edition 2021 -A dead_code output/m4b-rule-audit/probe.rs -o output/m4b-rule-audit/probe.exe`
  编译并运行，五项均为 `ACCEPTED`。探针未读取规则以外的文件，也未展开路径。
- `rg -n 'rules/application|ApplicationOwnershipRule|validate_ownership_rule' apps crates packages --glob '!application.rs' --glob '!application_parity_tests.rs'`：
  唯一输出为 `crates/rule-engine/src/lib.rs` 的类型和函数导出。

## 停止条件与恢复工作

[M4_PLAN.md](./M4_PLAN.md) 的 WP6 明确规定规则能表达任意路径时停止，且全局停止条件
要求保留证据、回到最近 checkpoint。本轮仅记录发现，不把现有规则声明为合格，也不进入
依赖 WP6 的工作包。原有未跟踪的用户夹具保持不变。

后续独立修复轮次需先建立真实 TOML 输入和单一权威校验、受限 token 根与组件级路径
规则，并以穿越、项目后代、设备路径、ADS、大小写/Unicode、空 exclude 等负例验证。
规则选择还需真实审核来源、每规则四类 fixture、隐私检查和实际 Windows 解释展示；
未获得证据的规则必须推迟。完整设计审查、安全审计、性能和原生门槛仍待完成。
