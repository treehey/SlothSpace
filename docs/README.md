# SlothSpace Documentation Hub · 文档导航中心

Welcome to the engineering, design, safety, and governance documentation for **SlothSpace**.

> **Multilingual Project Overviews · 多语言项目主页**
> [English (`README.md`)](../README.md) · [简体中文 (`README.zh-CN.md`)](../README.zh-CN.md)

---

## 1. Core Specifications · 核心产品与架构规范

| Document                                 | Focus / 内容说明                                                                                                          |
| :--------------------------------------- | :------------------------------------------------------------------------------------------------------------------------ |
| [`PRODUCT.md`](./PRODUCT.md)             | Product vision, target users, core workflows, MVP scope, and explicit non-goals · 产品定义与能力边界                      |
| [`BRAND.md`](./BRAND.md)                 | Brand identity, voice & tone, mineral/botanical palette principles, and prohibited patterns · 品牌调性与命名规范          |
| [`ARCHITECTURE.md`](./ARCHITECTURE.md)   | System layering, Rust/React ownership boundaries, concurrency, and IPC data flow · 系统分层与数据流                       |
| [`DATA_MODEL.md`](./DATA_MODEL.md)       | Filesystem node model, hard-link accounting, ownership evidence, and snapshot schemas · 核心数据模型                      |
| [`SAFETY.md`](./SAFETY.md)               | Threat model, `Space Guard`, Recycle Bin invariants, reparse-point safety, and audit guarantees · 安全威胁模型与保护铁律  |
| [`../PRIVACY.md`](../PRIVACY.md)         | Local-first zero-telemetry commitment and exact local storage footprint · 本地优先隐私声明                                |
| [`DESIGN.md`](./DESIGN.md)               | Spatial interaction grammar, motion rules, keyboard shortcuts, accessibility, and responsive specs · 界面交互与无障碍规范 |
| [`TEST_STRATEGY.md`](./TEST_STRATEGY.md) | Unit, fixture, disposable-VHD, ACL, performance, and native WebView2 verification strategy · 测试与验收策略               |
| [`ENVIRONMENT.md`](./ENVIRONMENT.md)     | Local Windows toolchain & build environment checklist · 本机开发环境核查                                                  |

---

## 2. Open-Source Governance & Release · 开源治理与发行准备

| Document                                                                                                                                                                    | Focus / 内容说明                                                                                                   |
| :-------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | :----------------------------------------------------------------------------------------------------------------- |
| [`OPEN_SOURCE.md`](./OPEN_SOURCE.md)                                                                                                                                        | Open-source governance, rule review standards, issue triage, and release controls · 开源治理指南                   |
| [`../CONTRIBUTING.md`](../CONTRIBUTING.md) · [`i18n/CONTRIBUTING.zh-CN.md`](./i18n/CONTRIBUTING.zh-CN.md)                                                                   | Contributor guide, architectural guardrails, and quality gates · 贡献指南（英 / 中）                               |
| [`../SECURITY.md`](../SECURITY.md) · [`i18n/SECURITY.zh-CN.md`](./i18n/SECURITY.zh-CN.md)                                                                                   | Supported versions & private vulnerability reporting · 安全政策与漏洞报告（英 / 中）                               |
| [`../CODE_OF_CONDUCT.md`](../CODE_OF_CONDUCT.md) · [`i18n/CODE_OF_CONDUCT.zh-CN.md`](./i18n/CODE_OF_CONDUCT.zh-CN.md)                                                       | Community Code of Conduct · 社区行为准则（英 / 中）                                                                |
| [`MILESTONES.md`](./MILESTONES.md)                                                                                                                                          | Master `M0`–`M6` milestone definitions and exit criteria · 里程碑路线与验收门槛                                    |
| [`BASIC_RELEASE_PLAN.md`](./BASIC_RELEASE_PLAN.md)                                                                                                                          | `0.1.0 Preview` read-only release scope and work-package tracker (`B0`–`B6`) · 基础预览版交付计划                  |
| [`BASIC_RELEASE_CANDIDATE_REPORT.md`](./BASIC_RELEASE_CANDIDATE_REPORT.md)                                                                                                  | Full gate results, SHA-256 checksums, IPC audit, and native QA evidence for `0.1.0 Preview` · 0.1.0 候选包审阅报告 |
| [`V0_2_PREVIEW_REPORT.md`](./V0_2_PREVIEW_REPORT.md)                                                                                                                        | Safety audit, native Design QA, MCP verification, and full gate results for `0.2.0 Preview` · 0.2.0 审计与验收报告 |
| [`release/RELEASE_NOTES_0.1.0_PREVIEW.md`](./release/RELEASE_NOTES_0.1.0_PREVIEW.md) · [`release/RELEASE_NOTES_0.2.0_PREVIEW.md`](./release/RELEASE_NOTES_0.2.0_PREVIEW.md) | Preview release notes (`0.1.0` & `0.2.0`) · 预览版发行说明                                                         |
| [`release/README-PREVIEW.txt`](./release/README-PREVIEW.txt) · [`release/THIRD_PARTY_NOTICES.txt`](./release/THIRD_PARTY_NOTICES.txt)                                       | Portable bundle user guide & third-party license notices · 便携包说明与第三方许可声明                              |

---

## 3. Architecture Decisions, Audits & Research · 架构决策与研究记录

- **ADRs**: [`adr/007-m4-application-ownership.md`](./adr/007-m4-application-ownership.md) · [`adr/009-local-safe-mcp-server.md`](./adr/009-local-safe-mcp-server.md)
- **Performance & Memory Audits**: [`BASIC_SCAN_PERFORMANCE.md`](./BASIC_SCAN_PERFORMANCE.md) · [`audits/o2-path-identity-optimization.md`](./audits/o2-path-identity-optimization.md)
- **Domain Research & Competitor Analysis**: [`COMPETITORS.md`](./COMPETITORS.md) · [`BASIC_RELEASE_COMPETITOR_RESEARCH.md`](./BASIC_RELEASE_COMPETITOR_RESEARCH.md) · [`research/slothspace-demand-research.md`](./research/slothspace-demand-research.md) · [`research/slothspace-open-source-ecosystem.md`](./research/slothspace-open-source-ecosystem.md)

---

## 4. Milestone Verification Archive · 里程碑验收与工程留证索引

Historical engineering reports and work-package evidence are preserved at stable paths for auditability:

- **M0 (Prototype & Contracts)**: [`M0_REPORT.md`](./M0_REPORT.md)
- **M1 (Native Read-Only Scan)**: [`M1_REPORT.md`](./M1_REPORT.md)
- **M2 (Space Map Explorer)**: [`M2_PLAN.md`](./M2_PLAN.md) · [`M2_VISUAL_SPEC.md`](./M2_VISUAL_SPEC.md) · [`M2_DESIGN_DIRECTION.md`](./M2_DESIGN_DIRECTION.md) · [`M2_DESIGN_QA.md`](./M2_DESIGN_QA.md) · [`M2_REPORT.md`](./M2_REPORT.md) · [`BASIC_REVEAL_REPORT.md`](./BASIC_REVEAL_REPORT.md) · [`BASIC_RESCAN_REPORT.md`](./BASIC_RESCAN_REPORT.md)
- **M3 (Cleanup Basket & Recycle Bin — Feature-Gated)**: [`M3_PLAN.md`](./M3_PLAN.md) · [`M3_DESIGN_BRIEF.md`](./M3_DESIGN_BRIEF.md) · [`M3_SAFETY_AUDIT.md`](./M3_SAFETY_AUDIT.md) · [`M3_DESIGN_QA.md`](./M3_DESIGN_QA.md) · [`M3_REPORT.md`](./M3_REPORT.md)
- **M4A (Experimental Workflow Storage Explanation)**: [`SEMANTIC_VALIDATION.md`](./SEMANTIC_VALIDATION.md) · [`EXPERIMENTAL_SEMANTIC_IPC_V1.md`](./EXPERIMENTAL_SEMANTIC_IPC_V1.md) · [`M4A_REPORT.md`](./M4A_REPORT.md)
- **M4B (Windows Application Ownership — In Progress)**: [`M4_PLAN.md`](./M4_PLAN.md) · **[`M4B_STATUS.md`](./M4B_STATUS.md)** (active delivery board indexing all `M4B_*.md` work-package reports) · [`evidence/M4B_EVIDENCE_MANIFEST.md`](./evidence/M4B_EVIDENCE_MANIFEST.md)
