# M2 Space Map benchmark records

These records use deterministic, process-owned fixtures. They contain no user filesystem inventory and do not make a
cross-device performance promise.

## Closing records — 2026-07-16

- [`windows-vitest-engine-v2-20260716.json`](./windows-vitest-engine-v2-20260716.json) measures the pure
  layout/search/culling path at 10,001 unaggregated nodes and the product degradation policy at 100,001 indexed nodes.
  The 100k scenario records layout p50/p95 of `64.812 / 77.305 ms`, local-search p50/p95 of
  `22.425 / 30.787 ms`, and sampled test-process RSS high water of `190,902,272 bytes`.
- [`windows-webview2-frame-v1-20260716.json`](./windows-webview2-frame-v1-20260716.json) drives the actual Tauri
  release WebView2 through the localhost DevTools protocol. At 129 visible regions in the `Pathological · 1M` logical
  fixture, three 240-frame keyboard-interaction runs recorded frame-interval p95 of `4.3–4.5 ms`. A WebView2 DPR 2
  coverage run and process-tree memory snapshot are included.

Run the engine benchmark explicitly; normal test runs skip it:

```powershell
$env:M2_BENCHMARK = "1"
pnpm.cmd --filter @slothspace/desktop exec vitest run src/lib/explorer.benchmark.test.ts --reporter=verbose
```

Run the native measurement against a release app started with localhost WebView2 debugging:

```powershell
$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = "--remote-debugging-port=9222 --remote-allow-origins=*"
Start-Process target-tauri-qa/release/SlothSpace.exe
powershell.exe -NoProfile -ExecutionPolicy Bypass -File benchmarks/scripts/m2-webview2-frame.ps1 -Port 9222 -FrameCount 240
```

The script only controls the deterministic sample surface. It does not add a production test command, read arbitrary
filesystem paths, or contact an external service.

## Earlier coverage records

The `v1` JSON files from 2026-07-14 and 2026-07-15 use a 10,001-node pure-engine fixture. They remain for historical
comparison, but they do not cover 100k degradation, WebView2 frames, keyboard dispatch, DPR 2, or process-tree memory.

## Interpretation limits

- The 1M value is a logical synthetic count represented by a bounded visible topology; it is not one million DOM or
  Canvas rectangles.
- FPS is estimated from `requestAnimationFrame` intervals on the recorded 240 Hz host and is not a universal target.
- DPR 2 was emulated inside WebView2 because the attached display exposed a maximum native preset of 175%; it is not
  labelled as a native Windows 200% session.
- The memory values are sampled observations. Summed per-process peaks need not have occurred at the same instant.
