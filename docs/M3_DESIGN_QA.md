# M3 Design QA — Native Evidence Recorded

Date: 2026-07-19
Result: **PASS — M3 interaction scope; ADR-006 keeps environmental accessibility matrix as an M6 RC blocker**

The repository `slothspace-design-qa` procedure and Product Design audit workflow were applied to
the actual Tauri application. The implemented draft, blocked preview, independent high-risk
acknowledgement, confirmable preview, frozen plan and focus-return states were reviewed in the
native window rather than a browser mock.

## Environment and fixture

- Baseline: M2 local commit `5c95f5e` plus the current uncommitted M3 implementation.
- Host: Windows 11 Home Chinese, 64-bit, version `10.0.26200`, build `26200`.
- WebView2: `150.0.4078.65`; locale: `zh-CN`; logical DPI: 96 (100%).
- Display/GPU used by the active desktop: 1920×1080, NVIDIA GeForce RTX 4070 Laptop GPU.
- Browser CSS fallback check: Playwright Chromium 150 on Windows, 1440×900, synthetic-only fixture,
  `forced-colors: active` and `prefers-reduced-motion: reduce` both verified through `matchMedia`.
- Build mode: `pnpm --filter @slothspace/desktop dev:tauri`.
- Read-only fixture: `target/m2-native-qa-fixture`; 2,505 observed items, one explicit issue,
  207 ms in the current recorded run. No fixture item was moved by the UI review.
- Input and layouts: pointer, keyboard Escape/focus return, approximately 1456×939, 1080×680
  and 900×500.

## States and screenshots checked

- Final native start screen:
  `output/m3-native-qa/16-final-native-start.png`
- Scan root action safely disabled:
  `output/m3-native-qa/07-scan-root-disabled-dark.png`
- Draft basket:
  `output/m3-native-qa/08-basket-draft-dark.png`
- Unknown/high-risk item blocked before independent acknowledgement:
  `output/m3-native-qa/09-preview-blocked-high-risk-dark.png`
- Acknowledged and confirmable preview:
  `output/m3-native-qa/10-preview-confirmable-dark.png`
- Frozen plan immediately before the real Recycle Bin action:
  `output/m3-native-qa/11-plan-locked-dark.png`
- Escape restores a visible focus ring to the Cleanup Basket trigger:
  `output/m3-native-qa/12-focus-restored-dark.png`
- Light theme with reduced motion:
  `output/m3-native-qa/13-space-map-light-reduced.png`
- Light draft drawer:
  `output/m3-native-qa/14-basket-draft-light-reduced.png`
- Minimum 900×500 layout:
  `output/m3-native-qa/15-basket-light-900x500.png`
- Browser-level forced-colors fallback with the Space Map, equivalent directory list and basket:
  `output/playwright/m3-forced-colors.png`
- Current native start and completed fixture scan:
  `output/m3-native-qa/17-start-recheck.png` and
  `output/m3-native-qa/18-fixture-scan-recheck.png`
- Current selected range and updated draft:
  `output/m3-native-qa/19-ordinary-selected-recheck.png` and
  `output/m3-native-qa/20-basket-draft-updated.png`
- Risk/status filter and sort controls in a blocked preview:
  `output/m3-native-qa/21-preview-tools-updated.png`
- Readability defect before/after evidence:
  `output/m3-native-qa/22-preview-expanded-before-type-fix.png` and
  `output/m3-native-qa/23-preview-expanded-readable.png`
- Updated minimum 900×500 layout:
  `output/m3-native-qa/24-preview-readable-900x500.png`
- Reviewed preview immediately before the opaque-ID Explorer action:
  `output/m3-native-qa/25-preview-before-open-location.png`
- Native Explorer opened the scanned parent and selected the exact reviewed `ordinary` item:
  `output/m3-native-qa/26-open-location-reviewed-item.png`
- Updated 1080×680 preview layout:
  `output/m3-native-qa/27-preview-readable-1080x680.png`
- Marked, process-owned final UI flow: rescan, selected target, draft, blocked high-risk preview,
  independent acknowledgement, reviewed confirmation and frozen plan:
  `output/m3-native-qa/36-final-ui-fixture-rescanned.png` through
  `output/m3-native-qa/43-final-ui-plan-locked.png`
- Real Recycle Bin progress and completed result:
  `output/m3-native-qa/44-final-ui-recycle-result.png` and
  `output/m3-native-qa/45-final-ui-recycle-complete.png`. The completed native result reports
  one success, zero skipped/failed/cancelled/unknown items, and exposes the measured rescan.
- Real native cooperative-cancel result with two independently acknowledged, process-owned
  directories: `output/m3-native-qa/51-native-cancel-fixture-scanned.png` through
  `output/m3-native-qa/57-native-cancel-result.png`. It visibly reports one success and one
  cancelled-before-start item, rather than implying an in-flight Shell operation was aborted.

## Findings and fixes

1. **Medium — fixed.** A generic footer selector compressed confirmation copy beside the action.
   The native confirmation controls now use a full-width one-column layout.
2. **Medium — fixed.** Escape closed the dialog without reliable focus restoration. The drawer now
   records its opener, focuses the close control on entry, exposes dialog semantics and restores the
   opener on close. A React integration test verifies the complete focus cycle.
3. **High integration defect — fixed.** The live high-risk acknowledgement failed because nested
   Rust enum fields expected snake_case while the frontend sent camelCase. The request boundary now
   uses `rename_all_fields = "camelCase"`, with Rust deserialization and frontend payload tests.
4. No observed clipping, unexpected scrollbar, panel overlap or color-only risk signal in the
   recorded wide/minimum layouts. Treemap remains the visual center behind the calm review drawer.
5. The visual language stays restrained and local-first: no PC-cleaner dashboard, fear copy,
   permanent-delete affordance, decorative glass layer or gratuitous animation was introduced.
6. Result copy now distinguishes completed, cancelled, failed, partial and unknown plans and
   always discloses succeeded/skipped/failed/cancelled/unknown item counts. A non-success result no
   longer reuses the completed-state icon.
7. **Medium — fixed at the CSS boundary.** No dedicated forced-colors fallback existed. Surfaces,
   text, separators, blocked items, buttons and focus outlines now use system colors under
   `forced-colors: active`; decorative shadows/backdrop blur are removed. Chromium 150 visual
   evidence shows the Treemap alongside its readable equivalent directory list. This does not
   substitute for toggling Windows High Contrast in the native WebView2 host.
8. **Medium — fixed.** Expanded facts, path actions, safety copy and result labels were technically
   visible but too small at the native 1440×900 scale. The current drawer raises supporting labels,
   paths, controls and result rows to a more legible hierarchy while retaining the same compact,
   restrained layout. The 900×500 rerun shows no horizontal overflow or footer overlap.
9. Presentation filters and sorting do not mutate the plan; copy and Explorer actions are separate
   from selection; retry creates a fresh preview for failed/skipped/cancelled items and never folds
   successful or unknown outcomes back into a destructive action.
10. **Native integration checked.** The opaque-ID "open location" action opened the reviewed
    fixture parent in Windows Explorer and selected the exact `ordinary` directory. No path was
    supplied by the renderer and no state-changing action was invoked.
11. **Native execution/cancellation/result states checked.** On an action-time-authorized,
    marker-verified fixture under `target/`, the final UI path moved only `ordinary-to-recycle`
    through Windows Recycle Bin. Source disappearance was observed after 199 ms; the marker and
    manifest remained. A second two-item fixture proved that “停止剩余项目” leaves the first
    completed Shell operation intact and never schedules the second item. The result drawer’s
    partial-state copy, counts, rescan cards and retry affordance remained readable without
    clipping or overlap.

## Verification

- On 2026-07-19, all JavaScript/Rust gates were rerun after the acceptance-boundary documentation
  update. No M3 UI source changed after the recorded native launch and screenshots; this closure
  review therefore reuses the existing native evidence rather than representing a browser-only
  check as a native rerun.
- Native flow rerun through final execution, completed result and cooperative cancellation result
  using only marker-verified process-owned fixtures under `target/`.
- `pnpm lint`, `pnpm typecheck`, `pnpm test`, `pnpm build` and
  `pnpm format:check` passed.
- Desktop tests: 83 passed; one explicit performance benchmark remained skipped by default. Five
  safe mocked component flows cover completed + measured rescan, filters/path actions, controlled
  retry, cancel + mixed result, and execution rejection while retaining the frozen plan.

## Deferred release matrix

- 125%, 150% and 200% native DPI, the native Windows High Contrast toggle, screen-reader narration,
  and a long Unicode path inside the drawer were not run on this host. ADR-006 requires all of
  them as M6 Release Candidate evidence; none is represented as covered by the native screenshots.
- 2026-07-17 isolation-environment check found no Windows Sandbox executable and no running VMware
  VM. The optional-feature query requires elevation, which was not used to change the host; a
  disposable Windows test environment is still needed for the missing visual/accessibility matrix.
- VMware Workstation was then inspected with user authorization and contained only an existing
  Ubuntu VM. It was not started or modified and cannot provide the required Windows native UI
  evidence.
- A dedicated, unbooted Windows 10 x64 VMware configuration was then created only under
  `D:\GitHub\SlothSpace\target\m3-windows-sandbox` (4 GB RAM, 2 cores and split 60 GB
  grow-on-demand disk). It has no attached ISO and is not yet a usable native visual test
  environment.

All M3-specific visual states now have native evidence. The covered visuals are polished and
internally consistent. The explicit M3-scope pass does not substitute for the release accessibility
matrix: ADR-006 prevents `v0.1.0 Release Candidate` from passing until the untested combinations
are exercised and recorded in an isolated Windows environment.
