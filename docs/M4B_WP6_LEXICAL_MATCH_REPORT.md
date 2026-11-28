# M4B WP6 词法筛选与合成测量

`compile_lexical_rule` 只编译经过清单与词法检查的输入；`classify_tokenized` 只比较受限 token
路径的组件。返回 `Potential`、`Excluded`、`Outside` 或 `Indeterminate`，其中 `Potential` 不代表
实际归属、通过审核或可以处理文件。候选包含非法语法，或比较依赖非 ASCII 的不同写法时，返回
`Indeterminate`；大小写或重定向目录的实际行为仍需 Windows 适配器与身份验证。编译后的
`LexicalRule` 不实现 `Debug` 或序列化，也未接入 App Map、文件系统或清理流程。

自动测试使用纯合成输入，覆盖窄路径和子路径、大小写、排除子树、同前缀兄弟目录、穿越、绝对
路径、Unicode 排除和 Unicode 比较不确定性。测试不能证明 Windows 完整大小写规则、重解析点、
最终文件身份、实际目录所有权或已审核规则质量。规则根 token 的等价关系也必须在绑定实际根时
独立判断；这里的 `Outside` 仅表示相对输入 token 的词法结果。M4B 设计及安全验收仍为 FAIL。
`cargo test -p rule-engine -j 1` 为 44 passed；
`cargo clippy -p rule-engine --all-targets --all-features -j 1 -- -D warnings` 通过。

## 合成测量

- 命令：`cargo run -p rule-engine -j 1 --quiet --example lexical_rule_benchmark`。
- 时间：2026-10-31 00:01:03–00:01:09，中国标准时间；基线 `f3980aeb421f89443a11dbfdf231a71e2075a413`，
  含本次未提交的筛选与 benchmark 实现。输入和源码 SHA-256 见下方。
- 环境：Windows 11 build 26200，AMD Ryzen 9 7940HX，Rust 1.98.1，debug profile；同机、单进程、
  同一合成 TOML 和 token 路径。没有访问真实用户文件或应用。未测冷缓存、其他硬件、真实磁盘、
  内存峰值或并发；连续样本不是独立冷启动。
- 每个规模 5 次，每次逐条编译相应数量的合成规则，然后对每条筛选同一候选一次；100 和 1000 条
  按每个清单最多 8 条分批，**不是**允许实际规则集超过 8 条。compile 包含 TOML 解析和词法验证；
  match 只包含已编译规则的纯字符串筛选。p95 为 nearest-rank，在样本量 5 时等于最大值，不能
  推断稳定尾延迟。

| 合成规则数 | 编译中位数 / p95 / 最大值（微秒） | 筛选中位数 / p95 / 最大值（微秒） |
| ---------: | --------------------------------: | --------------------------------: |
|          8 |             4,445 / 5,014 / 5,014 |                   108 / 110 / 110 |
|        100 |          54,933 / 55,088 / 55,088 |             1,361 / 1,439 / 1,439 |
|      1,000 |       546,192 / 550,383 / 550,383 |          13,610 / 13,707 / 13,707 |

原始数据：[lexical-rules.jsonl](../benchmarks/results/m4b/2026-10-31/lexical-rules.jsonl)。这不是
产品速度承诺，也不能替代 WP6 完整 benchmark、实际 Windows 根绑定或 M4B 的端到端测量。

| 输入                        | SHA-256                                                            |
| --------------------------- | ------------------------------------------------------------------ |
| `lexical_rule_benchmark.rs` | `64c982cc9966a38d3174a0b7c5a5282d4d0858753c67166e3220854779f81ca8` |
| `lexical_match.rs`          | `7571a5f0be1c6e5c8e6b07766e1e2fca5756c86c52c1a3139d4f77ff20c06560` |
| `validation.rs`             | `90fdd98de27f8ed2cc39d283981770c3cb396379d25b44f4195ea086b2bee5aa` |
| `contract-only.toml`        | `9aaf0daa020bc2ae0fcb49e1183132235bd6534252838cfd0223abc3bfb00658` |
