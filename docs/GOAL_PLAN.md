# v0.1.0 implementation plan

Status: active engineering plan toward the local v0.1.0 Release Candidate. The code,
tests, native validation records, milestone reports, and current Git worktree remain
authoritative; checking a box in this document is never sufficient evidence by itself.

M1, M2, and M3 are accepted. M4A completed technical implementation and native QA
as an experimental read-only vertical slice. M4B is active. See the
[M4B delivery board](./M4B_STATUS.md) for current work and evidence.

## Scope and delivery order

SlothSpace will advance in order through M1, M2, M3, M4, M5, and M6. M4 and M5 use
explicit internal sub-stages to reduce implementation risk without changing the milestone
order:

- M4A — workflow Storage Explanation;
- M4B — Windows application ownership;
- M4C — trusted official uninstall and content-operation boundaries;
- M5A — snapshots and A/B differences;
- M5B — complete Timeline.

A parent milestone is complete only after all of its sub-stages pass. Each milestone must
finish its implementation, automated checks, native Windows validation, applicable
repository Skill reviews, screenshots, performance evidence, documentation, and a local
Git commit before the next milestone begins. Internal Preview Builds or experimental
installers may be produced for testing during M4/M5, but they do not constitute entry into
M6. No remote push or public release is part of this plan.

The product boundary in `PRODUCT.md`, `SAFETY.md`, and `CONTRIBUTING.md` is fixed. In
particular, this work does not include LossMap, backup management or verification,
permanent deletion, MFT/USN access, duplicate detection, a backend, accounts, cloud
services, AI, telemetry, registry cleaning, general PC optimization, or cross-platform
scope.

## Current implementation state

| Stage   | Status                                          | Authoritative interpretation                                                                                                                                                                                                   |
| ------- | ----------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| M1      | accepted                                        | Real read-only scanner closed in `8abe06a`.                                                                                                                                                                                    |
| M2      | accepted                                        | Complete real Space Map closed in `5c95f5e`.                                                                                                                                                                                   |
| M3      | accepted                                        | Cleanup Basket, preview, protection, audit, and Recycle Bin boundary closed in `47f4586`.                                                                                                                                      |
| M4A     | technical implementation complete, experimental | pnpm/Cargo semantic sidecar, redacted/versioned DTOs, Summary/Details IPC, and real Storage Explanation UI closed in checkpoint `ae97440`. Real user value is not yet proven, and this is not a complete M4 acceptance commit. |
| M4B     | in progress                                     | Experimental Windows application ownership. Work packages and acceptance evidence are tracked in the [M4B delivery board](./M4B_STATUS.md).                                                                                    |
| M4C     | planned                                         | Add only trusted official-uninstall execution and independently confirmed cache/settings/user-data handling.                                                                                                                   |
| M5A/M5B | not started                                     | Snapshot comparison and complete Timeline remain core product requirements.                                                                                                                                                    |
| M6      | not started                                     | Packaging, support matrix, documentation, and local release-candidate evidence remain last.                                                                                                                                    |

The long-term product remains for all Windows users. The developer workflow slice is the
first M4 implementation slice, not a permanent restriction of the product audience.

## Planning and implementation handoff

The master plan defines stable product boundaries, milestone order, and release evidence;
it is not by itself an implementation-ready task list. Detailed planning is just in time:
after milestone `M(n-1)` is accepted, the planning role creates or refreshes
`docs/Mn_PLAN.md` from the actual worktree before implementation of `Mn` starts. For a
split milestone, the same plan records the accepted prior sub-stage and freezes the next
sub-stage before implementation. The immediate planning task is therefore to refresh
`docs/M4_PLAN.md` from checkpoint `ae97440`, record M4A as the completed experimental
vertical slice, and create implementation-ready work packages for M4B and the M4C safety
checkpoint. Later milestones remain deliberately high level until their predecessors have
fixed the contracts they depend on.

The preferred role split is:

1. **Planning and acceptance — GPT-5.6 Sol.** Inspect the current code, tests, Git state,
   prior milestone report, applicable Skills, and authoritative documentation. Produce a
   milestone plan that resolves important decisions and maps every acceptance criterion
   to evidence. After implementation, audit the real result rather than trusting the plan
   or an implementation summary.
2. **Implementation — Terra.** Execute the frozen work packages in dependency order,
   preserve the product and safety boundaries, add the specified tests and evidence, and
   report any required deviation before changing a frozen contract or expanding scope.
3. **Review loop.** Material deviations, failed invariants, or newly discovered product,
   safety, migration, packaging, or licensing decisions return to the planning role for a
   documented amendment. Ordinary local implementation details do not require replanning.

An `Mn_PLAN.md` is ready for implementation only when it contains all of the following:

- the authoritative baseline commit/worktree state and proof that `M(n-1)` passed;
- the milestone's in-scope and explicitly excluded behavior, traced to
  `MILESTONES.md`;
- architecture decisions and affected Rust crates, frontend packages, Tauri commands,
  DTOs, capabilities, migrations, fixtures, and documentation;
- ordered, bounded work packages with dependencies, expected files, invariants, and a
  verifiable done condition for each package;
- unit, property, integration, component, IPC, E2E, and native Windows test matrices,
  including negative and partial-failure cases;
- deterministic benchmark method, dataset construction, build/cache/sample conditions,
  raw-result location, and the claims that the evidence does and does not support;
- required design/safety/release Skill checkpoints, screenshot states, accessibility,
  DPI/theme/reduced-motion, and supported-platform checks;
- documentation and ADR updates, artifact/privacy checks, the local commit boundary,
  rollback or fail-closed behavior, residual risks, and explicit stop conditions;
- an acceptance table mapping every requirement to the exact command, test, artifact,
  screenshot, benchmark record, or native observation that must prove it.

The implementation handback must list the actual files changed, commands and environments
used, test counts, benchmark raw data, screenshots/artifacts, Skill findings and fixes,
untested combinations, deviations from the plan, and remaining risk. A planning-role audit
must independently confirm those claims before the milestone report is closed and the
local milestone commit is created.

M3, M4, and M6 require intermediate planning checkpoints because they introduce,
respectively, state-changing operations, provenance-sensitive application attribution and
trusted uninstaller execution, and distributable artifacts. M4 requires explicit M4A,
M4B, and M4C acceptance checkpoints; M5 requires explicit M5A and M5B checkpoints. Their
plans must not defer safety, provenance, migration, installer, or support-matrix decisions
to a final cleanup pass.

## Decisions that remove specification ambiguity

1. **M1 lifecycle:** pause/resume remains deferred. M1 implements a bounded background
   task, truthful progress, idempotent cancellation, partial results, and terminal-state
   ordering. The UI will not imply that pause exists.
2. **M1 scan authorization:** local volumes are selected from a Rust-produced volume
   catalog. Folder scans are initiated by a native folder picker owned by the Tauri host.
   There is no public IPC command that accepts an arbitrary path supplied by React.
3. **IPC integers:** byte counts and other potentially unsafe `u64` values cross JSON as
   validated base-10 strings. Counts that are proven to stay within JavaScript's safe
   integer range may remain numbers.
4. **IPC paths:** Rust retains the native `PathBuf` and maps operations by task/node ID.
   UI DTOs contain display text plus an explicit flag when invalid UTF-16 units were
   escaped. Lossy display text is never reused to authorize an operation.
5. **First-release license:** the existing MIT license remains the candidate license.
   A dual-license change is a maintainer/legal choice and will not be inferred during
   implementation. Dependency obligations and notices still block M6.
6. **Signing:** lack of a private code-signing identity does not authorize creating one or
   signing a public artifact. M6 must record the exact signing state and Windows warning
   behavior; an unresolved requirement in the release policy remains a release-candidate
   limitation, not a hidden claim.
7. **Database backup wording:** M5 may use an internal, local migration rollback copy for
   SlothSpace's own SQLite database. This is not user-file backup, backup verification, or
   a disaster-recovery feature.
8. **Keyboard search:** `Ctrl+K` is the product-wide search shortcut.

## Milestone evidence gates

### M1 — real read-only scanner

- Explicit local volume or native-picked directory; no scan-to-write capability.
- Bounded traversal, backpressure, structured issues, monotonic sequenced batches,
  cancellation, and terminal-state ordering.
- Native Windows metadata for reparse detection, file identity, hard links, allocated
  size when available, Unicode, and long paths.
- Mock and process-owned temporary-root tests, Tauri contract tests, native scan states,
  and measurements for total/first-result time, cancellation, memory, and queue depth.
- Run `slothspace-design-qa`; because path and capability boundaries change, also run
  `slothspace-safety-audit` as a read-only boundary review.

### M2 — complete Space Map

- Real scan results drive one coherent node identity across Treemap, tree, breadcrumb,
  search, filters, details, keyboard navigation, and accessible list.
- Deterministic aggregation/layout, worker execution, culling, cache, logical/allocated
  toggle, progressive and incomplete states, DPI/theme/reduced-motion behavior.
- Layout, hit-test, property, component, E2E, visual, FPS, search, memory, and degradation
  evidence. Run `slothspace-design-qa` and close its findings.

### M3 — Cleanup Basket and Recycle Bin

- Immutable server-side plans, preview/confirmation versions, Space Guard, user-data
  defaults, identity/reparse/TOCTOU revalidation, typed Recycle Bin adapter, per-item log,
  cancellation, retry rules, and affected-root rescan.
- No permanent-delete or arbitrary path/process/shell command. Establish the first
  compatible SQLite migration chain for operation records.
- Mock negative tests and isolated Windows filesystem/Recycling tests. Run both design QA
  and blocking `slothspace-safety-audit` and close every material finding.

### M4 — application/workflow ownership, App Map, and official uninstall

M4 is complete only after all three sub-stages pass.

#### M4A — workflow Storage Explanation — technical implementation complete, experimental

- Provenance-preserving pnpm/Cargo workflow subjects, relations, data types, consequences,
  evidence, conflicts, shared state, user/project data, and Unknown.
- Completed-only semantic sidecar, redacted/versioned `experimental / inform_only` DTOs,
  summary/details IPC, strict task isolation, and a real App Map/Storage Explanation UI.
- No semantic-to-cleanup conversion, no deletion/uninstall recommendation, and no new
  filesystem or SQLite write capability.
- Automated and native evidence must remain authoritative; accepted evidence gaps are
  recorded without being misrepresented as product failures.

#### M4B — Windows application ownership

- Provenance-preserving installed-application catalog from HKLM/HKCU 32/64-bit uninstall
  views, App Paths, shortcuts, running-process paths, signatures, and an explicit WinGet
  availability/degradation policy.
- Conservative portable/unregistered application identification; application, workflow,
  and shared-component subjects use one conflict/Unknown-capable model.
- Reviewed rules, content classification, and an App Map that separates program,
  dependency, cache, settings, user data, project data, residual, system/shared, ordinary,
  and unknown content.
- Accuracy report from a documented labelled fixture set, including category and
  confidence/error boundaries. M4A workflow results must not be flattened or overwritten.

#### M4C — trusted official uninstall and content-operation boundaries

- Only trusted, provenance-preserving, structurally parsed official-uninstall metadata can
  reach the adapter; no generic shell or arbitrary command path exists.
- Official uninstall, cache, settings, and user-data plans remain independent; dependent
  work stops on failure, cancellation, running-app, unsupported, or unavailable-elevation
  states.
- Portable removal reuses M3 Recycle Bin protection and revalidation; low-confidence,
  shared, and user-data results have no automatic action.
- Injection, provenance, failure-stop, TOCTOU, partial-failure, cancellation, and native
  Windows evidence are required. Run both repository Skills; safety is blocking.

### M5 — snapshots, A/B differences, and Timeline

M5 is complete only after both sub-stages pass, and it does not start until complete M4 is
accepted.

#### M5A — snapshots and A/B differences

- Versioned SQLite migrations, atomic compact snapshots, retention/privacy boundaries,
  compatible scan-range semantics, and application/workflow/content aggregates that retain
  evidence provenance and Unknown.
- Directory, application, workflow, type, and total-space A/B differences with
  added/removed/grown/shrunk/unchanged/indeterminate states.
- Migration/failure/round-trip/diff/UI tests and measured save/load/compare time and
  database size.

#### M5B — complete Timeline

- Multi-snapshot Timeline, stable geometry, accessible static reduced-motion view,
  retention/export privacy, identity/move/rename uncertainty, and documented degradation.
- UI/visual/keyboard tests and measured layout/render/database performance. Run design QA
  and rerun safety audit if cleanup history or sensitive logging changed.

### M6 — local v0.1.0 release candidate

- Performance and resource hardening, complete UI states/localization/accessibility,
  critical E2E, Windows support-matrix evidence, installer and portable artifacts with
  launch/install/upgrade/uninstall/data-location checks.
- README/screenshots, benchmark, release notes, privacy/safety/known limitations,
  CONTRIBUTING, SECURITY, Code of Conduct, issue/PR templates, rule contribution guide,
  license/notices/SBOM and artifact hashes.
- Run `slothspace-release-check`, which must reproduce current design and safety workflows.
  Stop at local release-candidate evidence; do not push, upload, or publish.

## Risk register

| ID  | Risk                                                                   | Control and required evidence                                                                                           | Gate            |
| --- | ---------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------- | --------------- |
| R1  | Reparse traversal escapes the selected root or loops                   | Default no-follow, attribute/tag observation, bounded loop fixture, identity checks                                     | M1/M3           |
| R2  | Hard links inflate physical usage                                      | Volume/file identity and deterministic fixture proving logical-per-path but allocated-once totals                       | M1              |
| R3  | Concurrency floods memory/UI or emits stale state                      | Bounded queues, batch/sequence protocol, cancellation checks, queue/memory measurements, stale-event tests              | M1/M2           |
| R4  | Native path text is truncated or silently changed                      | Native Rust path retention, escaped display protocol, Unicode/long-path tests, node-ID operations                       | M1/M3           |
| R5  | Scan metadata races produce false completeness                         | Structured disappeared/changed/unavailable states and partial-result UI/tests                                           | M1              |
| R6  | Treemap becomes unstable or inaccessible at scale                      | Deterministic layout/property tests, worker/culling thresholds, equivalent tree/list, native visual and keyboard review | M2              |
| R7  | UI or IPC bypasses Cleanup Basket                                      | Narrow command inventory and end-to-end caller trace; every write accepts a frozen plan/item identity                   | M3+             |
| R8  | Path normalization, links, or TOCTOU targets protected/user data       | Central fail-closed policy plus handle/identity revalidation and negative mutation tests                                | M3              |
| R9  | Recycle Bin is unavailable and code falls back to permanent deletion   | Typed unsupported result; no permanent adapter/API; isolated NTFS/exFAT evidence                                        | M3              |
| R10 | Untrusted uninstall metadata becomes command execution                 | Trusted-source provenance, executable/argument parsing, no shell, limits, injection tests, dependency stop              | M4C             |
| R11 | Ownership/rules misclassify user data                                  | Conservative thresholds, conflict/unknown states, narrow rules, labelled-set metrics, default keep                      | M4A/M4B         |
| R12 | SQLite migration or snapshot growth loses/corrupts local history       | Transactional forward migrations, failure fixtures, retention policy, size benchmarks, newer-schema refusal             | M3/M5           |
| R13 | Benchmarks become unsupported marketing claims                         | Versioned scripts/raw data with hardware, OS, filesystem, build, cache, scale, samples, and limitations                 | Every milestone |
| R14 | Packaging leaks paths, data, secrets, or network behavior              | Clean-build artifact inspection, string/network audit, dependency/license report, release Skill                         | M6              |
| R15 | Windows 10/11, NTFS/exFAT, DPI, and packaging matrix exceeds this host | Automate what is safe locally; record VM/host combinations exactly and block broad claims when evidence is missing      | M1–M6           |
| R16 | Scope expands into a generic cleaner or backup product                 | Requirement-by-requirement diff review against `PRODUCT.md` / `SAFETY.md` and prohibited-term/API searches              | Every milestone |

## Required continuous checks

The repository checks remain:

```text
pnpm lint
pnpm typecheck
pnpm test
pnpm build
pnpm format:check
cargo fmt --all --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-targets
```

Milestone reports must record the exact commit, OS/build mode, filesystem, dataset or
temporary-root construction, command result, screenshots, performance method, failures,
untested combinations, and residual risk. A later milestone cannot retroactively replace
missing evidence for an earlier safety gate.
