# M3 Implementation Report — Scope Accepted, Release Matrix Deferred

Date: 2026-07-19
Baseline: M2 local commit `5c95f5e`
Status: **M3 scope accepted on 2026-07-19; full quality gates and native NTFS/exFAT/ACL evidence complete; ADR-006 defers the release support matrix to M6 RC**

## Delivered implementation

- Rust-owned, bounded and revisioned `CleanupPlan` state machine with preview challenge,
  immutable confirmed operations, independent high-risk acknowledgement, overlap/hard-link
  protection and truthful terminal aggregation.
- Narrow Tauri protocol accepting only completed scan task/node IDs, plan IDs, revisions and
  confirmation IDs. No cleanup command accepts a raw path, executable or argument list.
- Conservative M3 classification: missing M4 evidence is `Unknown` + `High`; Program Files,
  Program Files (x86) and ProgramData are protected until M4.
- No-follow candidate preflight plus execution-only `DELETE`-access handle, object identity,
  canonical path, type, reparse and opened-volume filesystem revalidation before the sole Windows
  adapter. Only explicitly identified NTFS/exFAT targets can become confirmable.
- One-operation `IFileOperation` Recycle Bin adapter on a dedicated STA thread, with no permanent
  delete, generic Shell, PowerShell, command string, uninstall or elevation fallback.
- Local SQLite operation log recording opaque IDs, state transitions and stable result codes but no
  raw/display paths or file content. Interrupted pending/running rows recover as unknown.
- Cooperative cancellation between serialized items, truthful Shell abort/partial result handling,
  process-wide serialization across plans, and a bounded read-only rescan of the narrowest safe
  affected parent. An incomplete source range is never used as a before/after baseline.
- Risk/status filters, risk/size/path sorting, expandable item facts, path copy, and an Explorer
  reveal route that accepts only opaque plan/item IDs and revalidates identity before opening.
- Per-item terminal results, controlled retry through a fresh preview that excludes successful and
  unknown outcomes, and separate source logical, source allocated, and volume-availability deltas.
- Premium, restrained native Cleanup Basket drawer with draft, blocked, acknowledgement,
  confirmation and frozen-plan states; dark/light/reduced-motion support; responsive 900×500
  layout; accessible dialog focus entry and return. Forced-colors CSS maps surfaces, borders,
  actions and focus rings to Windows system colors without removing the Treemap's equivalent list.

## Defects found during native acceptance

- Nested plan-change IPC used mismatched snake_case/camelCase fields; fixed with strict nested Serde
  field renaming plus Rust/TypeScript contract tests.
- Confirmation footer copy was compressed by an overly broad CSS selector; fixed and recaptured.
- Escape did not reliably restore focus to the opener; fixed with explicit focus lifecycle and test.
- Occupied targets were not proven deletable before entering the Shell API; fixed with a held
  DELETE-access no-follow handle and a negative integration test.
- Real fixture cleanup lacked an ownership marker; fixed before adding recursive long-path cleanup.
- The initial plan could defer an unsupported-volume failure to the Shell. Fixed by deriving an
  explicit supported/unsupported/unknown capability from the opened target handle during preview
  and checking it again from the held `DELETE` handle immediately before execution.
- The old deep-tree component test coupled iterative traversal to 2,001 JSDOM buttons and exceeded
  its generic timeout under full-suite contention. It now proves the pure iterative traversal at
  10,000 levels and separately verifies focused-leaf rendering with a bounded component fixture.
- A renderer could attempt to execute two separately confirmed plans at the same time. Execution is
  now serialized across the process; a second plan fails closed before any adapter call, with a
  blocking-adapter regression test.
- A complete post-operation scan could previously be compared with an incomplete source-range
  aggregate. Exact baseline lookup now accepts only `ScanState::Complete`, so unavailable baselines
  render as unknown instead of a false delta.
- The frontend cleanup parser accepted invented result/category/risk strings. The IPC boundary now
  validates every M3 enum and signed byte delta before presentation or retry logic can use it.
- The final native UI execution and partial-cancellation states were then exercised with newly
  created, marker-verified `target/` fixtures. The real result cards now have direct evidence for
  success, source rescan and cancelled-before-start presentation rather than only mocks.
- The exFAT VHDX revealed that `FileAttributeTagInfo` returns `ERROR_INVALID_PARAMETER` for an
  ordinary file on this Windows driver. The adapter now permits a legacy, handle-bound attribute
  fallback only for documented unsupported-information-class errors and only after proving the
  object is not a reparse point.
- The first ACL harness created its fixture under an elevated token, which meant the ordinary app
  token could not reliably remove its test ACE. The final coordinator creates, arms and cleans its
  own marker-verified NTFS fixture under the ordinary test token, preserving real
  scan-to-operation ordering.

## Verification completed

All required project gates were rerun and passed on 2026-07-19:

- `pnpm lint`
- `pnpm typecheck`
- `pnpm test` — 98 workspace tests passed; one explicit desktop benchmark skipped by default
  (desktop: 83 passed, 1 skipped; shared types: 5; rules: 2; treemap engine: 8).
- `pnpm build` — production web assets built successfully.
- `pnpm format:check`
- `cargo fmt --all --check`
- `cargo clippy --workspace --all-targets --all-features -- -D warnings`
- `cargo test --workspace --all-targets` — 113 executed tests passed; four explicitly authorized
  real Recycle Bin tests are intentionally ignored by default.
- 2026-07-19 explicit NTFS Recycle Bin reruns with `TEMP` and `TMP` pinned to
  `target/m3-recycle-temp`: ordinary marker-owned path passed in 0.20 s and the >260-unit Unicode
  path passed in 0.20 s. Both fixtures self-removed under the D: repository target; they did not
  enumerate or alter user content.
- Final native Tauri launch succeeded on Windows 11 build 26200 / WebView2 150.
- Screenshot set:
  `output/m3-native-qa/07-scan-root-disabled-dark.png` through
  `output/m3-native-qa/16-final-native-start.png`, plus the current visual rerun
  `output/m3-native-qa/17-start-recheck.png` through
  `output/m3-native-qa/27-preview-readable-1080x680.png`. The rerun includes 900×500 and
  1080×680 layouts plus positive native Explorer evidence selecting the exact reviewed item.
- Chromium 150 browser-level `forced-colors: active` + reduced-motion visual check:
  `output/playwright/m3-forced-colors.png` (local QA artifact; not native Windows High Contrast
  evidence).
- Final native Recycle Bin success on a marker-verified `target/` fixture: the selected
  `ordinary-to-recycle` source disappeared after 199 ms; its marker and manifest remained. The
  completion/result-rescan evidence is
  `output/m3-native-qa/44-final-ui-recycle-result.png` and
  `output/m3-native-qa/45-final-ui-recycle-complete.png`.
- Final native cancellation on a second marker-verified two-item fixture: `first-to-recycle` was
  recycled; explicit “停止剩余项目” left `second-must-stay` present and the native result honestly
  reports one success plus one cancellation. Evidence:
  `output/m3-native-qa/57-native-cancel-result.png`.
- The opt-in Recycle Bin test module now contains four ignored real-platform cases: existing NTFS
  ordinary/long-Unicode coverage plus explicit exFAT and ACL-denied environment-variable fixtures.
  `cargo test -p windows-integration --lib recycle::tests --no-fail-fast` compiles all four and
  leaves all real-platform tests ignored by default. The two NTFS cases were then run by their
  exact names and passed (0.16 s and 0.21 s); the exFAT and ACL cases were then run through their
  respective marker-guarded disposable harnesses as recorded below.
- `scripts/m3-disposable-vhd.ps1` created a 256 MB, marker-verified exFAT VHDX under `target/`;
  the exact exFAT Recycle Bin test passed in 0.14 s. The VHDX and its state file were detached and
  removed immediately after the test.
- `scripts/run-m3-acl-integration.ps1` coordinated a process-owned, marker-verified NTFS fixture:
  it captured the reviewed operation before applying `DENY DELETE`, the exact ACL fail-closed test
  passed in 0.08 s, and the ACE/root were removed before the script returned.
- `pnpm install --frozen-lockfile` passed after synchronizing the tracked lockfile with the
  shared-types Vitest catalog importer.
- The 2026-07-19 ACL harness rerun was not executed because the host PowerShell execution policy
  rejects local `.ps1` invocation. The policy was not changed or bypassed; the recorded isolated
  2026-07-16 pass remains the applicable evidence. ADR-006 does not weaken that fixture boundary.

## M3 closure and M6 RC blockers

On 2026-07-19 the project maintainer explicitly authorized separating M3's verified mechanism
boundary from the product release-support matrix. ADR-006 records the decision. The two required
Skills therefore pass the M3 scope: all state-changing routes are traced, no known P0/P1 safety
defect remains, and the actual native M3 flow is covered in its supported host/fixture condition.

The following are **not** claimed as M3 evidence and remain hard blockers for `v0.1.0 Release
Candidate`: Recycle Bin disabled/quota/oversize behavior; Windows 10 and a second Windows 11
build; native 125%/150%/200% DPI; Windows High Contrast; screen-reader narration; and a long
Unicode path inside the native drawer. The M6 release check must record every result in an isolated
environment. Failure or absence prevents RC acceptance, not merely a documentation update.

On 2026-07-17, the requested isolation-first check found no Windows Sandbox executable and zero
running VMware VMs. Reading Windows optional-feature state requires elevation; no host feature,
policy, registry, display setting or personal VM was changed. A user-supplied disposable Windows
environment is required to complete the remaining policy and accessibility acceptance evidence.
VMware Workstation was subsequently inspected with authorization and contained only an existing
Ubuntu VM, which was neither started nor altered; it cannot run the required Windows validation.
The user then authorized a dedicated, unbooted Windows 10 x64 VM configuration under
`D:\GitHub\SlothSpace\target\m3-windows-sandbox` (4 GB RAM, 2 cores and split 60 GB
grow-on-demand disk). No ISO is attached. This prepares the isolation boundary but does not
replace the required Windows test evidence until a licensed or explicitly authorized evaluation
image is available.

No installer, portable bundle or public release was produced; those remain M6 scope.
