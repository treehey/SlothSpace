# M3 Safety Audit

Date: 2026-07-19
Result: **PASS — M3 implementation scope; ADR-006 keeps release-policy/platform evidence as an M6 RC blocker**

## Attack surface traced

The only M3 state-changing route is:

```text
completed ScanTaskId + opaque NodeId
  → bounded Rust-only candidate index
  → no-follow candidate preflight + opened-volume capability + centralized Space Guard
  → revisioned CleanupPlan preview + explicit confirmation
  → private ValidatedRecycleOperation
  → DELETE-access no-follow handle + filesystem/identity/final-path/reparse/type revalidation
  → IFileOperation with Recycle Bin-only flags
  → per-item local audit + read-only affected-range rescan
```

The non-destructive Explorer route is separate: opaque plan/item IDs resolve a server-owned path,
then identity/reparse/final-path checks run again before `SHOpenFolderAndSelectItems`. The renderer
cannot supply a path or arbitrary Shell verb.

Tauri requests contain no filesystem path, process command, registry key or elevation flag.
`cleanup-engine` is the mandatory validation boundary, and `RecycleBinPort` accepts only a
private confirmed operation. No uninstall, cache cleanup, registry write, permanent delete,
background cleanup, arbitrary shell string or hidden elevation route is registered.

## Findings and fixes

1. **High — fixed.** M1 nodes without M4 ownership evidence were initially treated as ordinary.
   They are now `Unknown` + `High` risk, default blocked, and require an independent
   acknowledgement before the overall confirmation.
2. **High — fixed.** Program Files and ProgramData were not completely denied while M3 lacks
   explainable ownership. Both Program Files variants and all ProgramData are now protected until
   M4 can route installed applications to official uninstall or approve narrow cache rules.
3. **Medium — fixed.** Metadata-only revalidation could succeed for an exclusively occupied target,
   allowing the Shell call to wait. Execution now obtains a no-follow handle with `DELETE` access
   before the Shell boundary and holds it through the operation. An occupied fixture now fails as
   `TargetUnavailable` before any Shell call.
4. **Medium — fixed.** The real Recycle Bin fixture used a unique directory but no ownership marker.
   Recursive fixture cleanup now requires both a temporary-root boundary and an exact
   `.slothspace-test-owned` marker.
5. **Medium — fixed.** A live frontend acknowledgement could not deserialize nested camelCase
   fields. This failed safe, but made the intended high-risk flow unusable. Exact Rust and
   TypeScript protocol regression tests now cover the payload.
6. **Medium — fixed.** Unsupported or unknown filesystems originally reached the Shell before
   failing. Preview now derives an explicit volume capability from the candidate's opened handle
   and blocks anything except identified NTFS/exFAT. Execution repeats the check from the held
   `DELETE` handle; there is still no permanent-delete fallback.
7. **No known P0/P1 remains after these fixes.** The adapter has no delete fallback; Shell abort,
   persistence failure, cancellation and mixed results remain truthful.
8. **High — fixed.** Two separately confirmed plans could be submitted concurrently, allowing
   overlapping reviewed targets to race in separate STA adapters. Cleanup execution is now
   process-serialized; a second plan fails closed before audit scheduling or any adapter call.
9. **Medium — fixed.** A complete post-operation rescan could be compared with an incomplete source
   aggregate and display a false delta. Source-range lookup now requires a complete observation;
   otherwise all before/after delta fields stay unknown.
10. **Medium — fixed.** The renderer parser accepted arbitrary cleanup category, risk, rescan and
    per-item result strings. All enums and signed decimal deltas are now strictly validated before
    they can influence status copy or retry eligibility.
11. **Medium — fixed.** The reviewed exFAT VHDX rejects `FileAttributeTagInfo` with
    `ERROR_INVALID_PARAMETER` even for an ordinary file. The adapter now uses its existing
    handle-bound legacy attribute query only for documented unsupported-information-class errors
    and only when it proves the object is not a reparse point; every other outcome remains
    fail-closed.

## Positive evidence

- `cargo test -p cleanup-engine`: 21 passed, including unknown/unsupported volume fail-closed
  preview behavior.
- `cargo test -p slothspace-desktop`: 24 passed, including cancellation during one blocked mock
  adapter call and rejection of a second concurrent plan before the adapter.
- Default `cargo test -p windows-integration`: 33 passed; four explicitly authorized real
  Recycle Bin tests are ignored by default.
- Confirmation-to-execution replacement test: a same-path replacement is rejected by file identity
  and remains untouched.
- Occupied-target test: an exclusive process-owned handle causes fail-closed
  `TargetUnavailable` before the Shell call.
- Explicit isolated native commands:
  `cargo test -p windows-integration recycle::tests::reviewed_process_owned_file_moves_to_the_windows_recycle_bin -- --ignored --nocapture`
  and
  `cargo test -p windows-integration recycle::tests::reviewed_process_owned_long_unicode_file_moves_to_the_windows_recycle_bin -- --ignored --nocapture`
  — rerun on 2026-07-19 with `TEMP`/`TMP` pinned to `target/m3-recycle-temp`; both passed in
  0.20 s. They moved only marked process-owned temporary files,
  including one Unicode path longer than 260 UTF-16 units. They did not enumerate or modify user
  data, applications, registry values or existing Recycle Bin contents. The broader ignored-test
  filter is intentionally not used without the exFAT/ACL environment variables, because those
  opt-in platform tests fail closed when their disposable fixture is absent.
- `scripts/m3-disposable-vhd.ps1` created a marker-guarded 256 MB exFAT VHDX only below
  repository `target/`; after schema, marker and mounted-volume validation,
  `reviewed_process_owned_exfat_file_moves_to_the_windows_recycle_bin` passed in 0.14 s. The
  script then detached and removed the VHDX and state file; no test volume or VHDX remained.
- `scripts/run-m3-acl-integration.ps1` created a marker-guarded, process-owned NTFS root below
  `target/`, captured the reviewed identity first, applied a `DELETE` deny ACE only to its exact
  fixture target, and coordinated the opt-in Rust test. The test passed in 0.08 s, returned exit
  code 0, removed the ACE, and removed the whole marked root. This proves the denied target fails
  before the Shell call without touching user data.
- The ACL harness was not rerun on 2026-07-19 because local PowerShell script execution is disabled
  by host policy. The policy was neither changed nor bypassed; the prior recorded isolated pass is
  retained as evidence, and its fixture contract remains covered by the default Rust test suite.
- Full lint, typecheck, format, build, Clippy and workspace tests passed; exact gates are recorded in
  `M3_REPORT.md`.
- Filesystem support classification has a case-insensitive unit matrix for NTFS/exFAT versus
  FAT32/ReFS, and the domain refuses unsupported or unknown capability before confirmation.
- Explorer reveal accepts no renderer path; a same-path replacement is rejected by identity before
  Explorer can open. A native positive-path check opened the scanned fixture parent and selected
  the exact reviewed `ordinary` directory; screenshot evidence is
  `output/m3-native-qa/26-open-location-reviewed-item.png`. The Tauri capability manifest
  documents only the narrow M3 command surface.
- Native UI reached the frozen-plan boundary without invoking the final Recycle Bin action.
- Action-time-authorized native UI success: a new marker-verified fixture at
  `target/slothspace-m3-ui-dbbb77ca03e3421a907322f693cc2355` moved only its
  `ordinary-to-recycle` directory through Windows Recycle Bin. The source disappeared in 199 ms;
  its ownership marker and manifest remained. The completed result and measured affected-range
  rescan are recorded at `output/m3-native-qa/45-final-ui-recycle-complete.png`.
- Action-time-authorized native UI cancellation: a second marker-verified two-directory fixture
  moved `first-to-recycle`, then the explicit “停止剩余项目” control cancelled
  `second-must-stay` before scheduling. Filesystem checks prove the first source is absent and the
  second source remains; the native result reports one success and one cancellation at
  `output/m3-native-qa/57-native-cancel-result.png`.

## Deferred release evidence and residual risk

- Recycle Bin disabled/quota/oversize policies, Windows 10, and a second Windows 11 build remain
  untested. The DELETE-access preflight and no-fallback error path cover their expected
  fail-closed behavior in code, but do not replace platform evidence. ADR-006 makes every one of
  these M6 Release Candidate blockers; no user-facing support or recoverability claim may cover
  them until isolated validation is recorded.
- 2026-07-17 isolation-environment check: `WindowsSandbox.exe` is absent, Windows optional-feature
  state cannot be read without elevation, and VMware Workstation reports zero running VMs. No
  personal VM, host policy, registry value, display setting or Sandbox/Hyper-V feature was opened,
  enabled or changed. A disposable Windows VM or Windows Sandbox supplied by the user is therefore
  still required to exercise alternate Recycle Bin policies without changing the host.
- Later that day, the user authorized inspection of VMware Workstation. Its library showed only an
  existing Ubuntu VM, not a Windows 10/11 guest. It was neither started nor altered; it is not a
  suitable substitute for the required Windows integration evidence.
- The user then authorized a dedicated disposable VM. VMware created an unbooted Windows 10 x64
  configuration at `D:\GitHub\SlothSpace\target\m3-windows-sandbox`, with 4 GB RAM, 2 CPU cores
  and a split, grow-on-demand 60 GB disk. No ISO is attached and no guest OS has started.
  Microsoft’s prebuilt VMware evaluation-download page reports its downloads as temporarily
  unavailable; the ordinary Windows 10 ISO path requires matching licensing. The VM therefore
  remains a prepared test boundary, not platform-test evidence, until a licensed or clearly
  authorized evaluation image is available.
- `IFileOperation` ultimately resolves a path. Holding and revalidating the no-follow DELETE
  handle narrows the race but cannot make the Shell's path resolution handle-atomic against a
  malicious same-user process.
  This is a documented same-user TOCTOU residual risk; M3's identity/reparse/type/volume checks,
  held DELETE handle and no-fallback adapter keep its outcome fail-closed where those checks can
  observe a change. No real user file, application, registry entry or system permission was changed
  during this audit; the only ACL mutation was on an automatically removed, marker-verified test
  file below repository `target/`.
