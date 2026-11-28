<div align="center">
  <img src="./docs/assets/logo.png" alt="SlothSpace Logo" width="108" height="108" />

  <h1>SlothSpace</h1>

  <p><strong>See where your storage went, and reclaim it safely.</strong></p>
  <p>A local-first Windows storage visualization and explainable space-reclamation desktop instrument built with Tauri 2, Rust, and React.</p>

  <p>
    <a href="https://github.com/TreeHey/SlothSpace/actions/workflows/ci.yml"><img src="https://github.com/TreeHey/SlothSpace/actions/workflows/ci.yml/badge.svg" alt="CI Status" /></a>
    <a href="./LICENSE"><img src="https://img.shields.io/badge/license-MIT-3ca675.svg" alt="MIT License" /></a>
    <img src="https://img.shields.io/badge/platform-Windows%2011%20x64%20(NTFS)-0078D4.svg" alt="Windows 11 x64 (NTFS)" />
    <img src="https://img.shields.io/badge/rust-1.88%2B%20%7C%20unsafe%20forbid-DEA584.svg" alt="Rust 1.88+" />
    <a href="./docs/BASIC_RELEASE_CANDIDATE_REPORT.md"><img src="https://img.shields.io/badge/status-0.1.0%20Preview%20(Read--Only)-58b88a.svg" alt="0.1.0 Preview" /></a>
  </p>

  <p>
    <strong>English</strong> ·
    <a href="./README.zh-CN.md">简体中文</a> ·
    <a href="./docs/i18n/README.zh-TW.md">繁體中文</a> ·
    <a href="./docs/i18n/README.ja.md">日本語</a> ·
    <a href="./docs/i18n/README.ko.md">한국어</a>
  </p>

  <p>
    <a href="https://github.com/TreeHey/SlothSpace/releases"><strong>⬇ Download 0.1.0 Preview · Portable ZIP (Windows 11 x64, No Install)</strong></a>
    &nbsp;·&nbsp;
    <a href="./docs/release/RELEASE_NOTES_0.1.0_PREVIEW.md">Release Notes</a>
    &nbsp;·&nbsp;
    <a href="./docs/BASIC_RELEASE_CANDIDATE_REPORT.md">Candidate Verification Report</a>
  </p>
</div>

> [!NOTE]
> **First-Wave `0.1.0 Preview` Distribution (Read-Only, Unsigned Binary)**
>
> - **Recommended Download**: `SlothSpace-0.1.0-portable-x64.zip` — zero-install portable build verified on **Windows 11 x64 (NTFS)** across startup, read-only IPC isolation, and 2.28M-item volume scans (no admin rights required; NSIS installer follows after isolated-VM install/upgrade/uninstall validation).
> - **Integrity & Provenance**: Preview binaries are not yet Authenticode-signed (Windows SmartScreen may prompt). Verify checksums via `SHA256SUMS.txt` and exact source commit provenance via `BUILD_MANIFEST.txt`.

<div align="center">
  <img src="./docs/assets/demo-workflow.gif" alt="SlothSpace native Windows 11 workflow: Select folder, explore Space Map, instant search, verify in Explorer, and rescan" width="100%" />
  <p><sub><em>Real Windows 11 x64 native workflow (~18s): Select folder → Space Map hover resonance → Drill down → Instant <code>Ctrl+K</code> search → Verify in Explorer → Rescan.</em></sub></p>
</div>

<details>
  <summary><strong>View Dark / Light Theme Static Space Map Showcase</strong></summary>
  <br />
  <div align="center">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="./docs/assets/hero-en-dark.png" />
      <source media="(prefers-color-scheme: light)" srcset="./docs/assets/hero-en-light.png" />
      <img src="./docs/assets/hero-en-dark.png" alt="SlothSpace Space Map interface" width="100%" />
    </picture>
    <p><sub><em>Deterministic sample Space Map running in the native Windows 11 Tauri window (adapts to your GitHub dark/light theme).</em></sub></p>
  </div>
</details>

---

## Why SlothSpace?

Most disk utilities fall into one of two extremes: dense directory trees that tell you _how big_ a folder is without explaining _what_ owns it, or aggressive "one-click PC cleaners" that treat unfamiliar files as "junk" and push irreversible deletion.

**SlothSpace** is designed around calm, verifiable spatial clarity:

- **Local-First & Zero Telemetry**: 100% offline execution. No accounts, no cloud sync, no analytics, no remote rule fetches, and strict Tauri CSP (`default-src 'self'`).
- **Spatial Precision Instrument**: Multi-tone mineral/botanical Bento Treemap with nested sub-directory trays, spring drill-down transitions, and three-way hover resonance across the Directory Tree, Scope Composition Ribbon, and Canvas.
- **Truthful Filesystem Semantics**: Distinguishes logical size from physical NTFS cluster allocation, deduplicates hard-linked file identities once per volume, never follows reparse points/junctions by default, and surfaces access-denied or incomplete branches explicitly instead of treating them as zero bytes.
- **Bounded-Memory Architecture**: Backed by a compact Rust CSR arena index (`ScanTree`) and bounded preview batching so multi-million-entry volumes remain responsive and cancellable without exhausting WebView memory.
- **Safety Before Action**: Every state-changing capability in the roadmap is gated behind `cleanup-engine`, `Space Guard`, explicit preview confirmation, and Windows Recycle Bin recovery—never silent permanent deletion or arbitrary shell execution.

### Explicit Non-Goals

SlothSpace is **not** a general PC optimizer. It will never include registry cleaning, memory/boot/network "boosters", antivirus, permanent file shredding, unverified "health scores", paywalls, or AI-hallucinated cleanup advice.

---

## Current Status & Milestone Roadmap

> [!IMPORTANT]
> **Active Release Channel: `0.1.0 Preview` (Read-Only Storage Analysis)**
> By maintainer decision ([`docs/BASIC_RELEASE_PLAN.md`](./docs/BASIC_RELEASE_PLAN.md)), the initial `0.1.0 Preview` distribution ships strictly as a **read-only storage explorer** (`default = []` Cargo features). In the default release binary, all 16 cleanup and experimental IPC commands are excluded at compile time and no SQLite database is created.

| Milestone | Scope                                                                                                                                    | Repository Implementation                                    | `0.1.0 Preview` Default Build |
| :-------- | :--------------------------------------------------------------------------------------------------------------------------------------- | :----------------------------------------------------------- | :---------------------------- |
| **M0**    | Architecture, safety model & deterministic synthetic Space Map                                                                           | Accepted                                                     | Included (Sample Space)       |
| **M1**    | Native Win32 read-only volume/folder scan, structured progress, cancellation, hard-link & reparse handling                               | Accepted                                                     | **Enabled in Preview**        |
| **M2**    | Interactive Space Map, compact `ScanTree` paging/search, Explorer reveal, current-root rescan, keyboard/a11y list, dark/light & EN/ZH UI | Accepted                                                     | **Enabled in Preview**        |
| **M3**    | `Cleanup Basket` preview, `Space Guard`, Windows Recycle Bin adapter, per-item SQLite audit & post-op rescan                             | Accepted (`--features cleanup-basket`)                       | Disabled at compile time      |
| **M4A**   | Redacted, read-only `pnpm` / `Cargo` workflow Storage Explanation                                                                        | Experimental (`--features experimental-storage-explanation`) | Disabled at compile time      |
| **M4B**   | Windows installed/portable application ownership, MSIX/Registry/Shortcut evidence & on-demand Authenticode inspection                    | In progress ([`docs/M4B_STATUS.md`](./docs/M4B_STATUS.md))   | Planned follow-up             |
| **M4C**   | Trusted official uninstaller invocation & separated cache / settings / user-data confirmation                                            | Planned                                                      | Planned follow-up             |
| **M5**    | Local storage snapshots (`M5A` A/B diff) & interactive `Timeline` (`M5B`)                                                                | Crate skeleton ready                                         | Planned follow-up             |
| **M6**    | Full Windows 10/11, NTFS/exFAT, multi-DPI & native screen-reader release matrix                                                          | In preparation                                               | Target GA                     |

---

## Architecture

Rust owns all filesystem traversal, object identity verification, Windows API integration, safety invariants, and state-changing boundaries. React owns spatial visualization, progressive disclosure, keyboard navigation, and accessible equivalents. Domain crates remain strictly independent of Win32 and UI frameworks.

```mermaid
flowchart TB
  subgraph UI["Frontend · React 19 + TypeScript + Canvas 2D"]
    App["apps/desktop (UI Shell)"]
    Treemap["packages/treemap-engine"]
    Shared["packages/shared-types & packages/ui"]
  end

  subgraph Host["Tauri 2 Host · Narrow Validated IPC"]
    Tauri["apps/desktop/src-tauri (ScanTree, Capability-Gated Commands)"]
  end

  subgraph Domain["Pure Rust Domain Crates (#![forbid(unsafe_code)])"]
    FS["crates/fs-model"]
    Scan["crates/scan-core"]
    Own["crates/ownership-engine"]
    Rule["crates/rule-engine"]
    Clean["crates/cleanup-engine"]
    Snap["crates/snapshot-store"]
    Sem["crates/semantic-validation"]
  end

  subgraph Platform["Windows Adapter Boundary"]
    Win["crates/windows-integration (Win32, Shell, Recycle Bin, Signatures)"]
  end

  App --> Treemap
  App --> Shared
  App <-->|"Opaque taskId / nodeId DTOs"| Tauri
  Tauri --> Scan
  Tauri --> FS
  Tauri --> Clean
  Tauri --> Own
  Tauri --> Sem
  Tauri --> Snap
  Scan --> FS
  Clean --> Rule
  Tauri --> Win
```

### Monorepo Layout

```text
SlothSpace/
├── apps/desktop/          # Tauri 2 native host (src-tauri) & React 19 desktop frontend
├── crates/                # Pure Rust domain crates + isolated windows-integration adapter
│   ├── fs-model/          # Filesystem node model, hard-link deduplication & exact aggregation
│   ├── scan-core/         # Bounded concurrent scan engine, progress & cancellation contracts
│   ├── cleanup-engine/    # Cleanup Basket, Space Guard, risk & recovery invariants
│   ├── ownership-engine/  # Explainable application-ownership evidence & confidence scoring
│   ├── rule-engine/       # Schema-validated cleanup rules & path boundary enforcement
│   ├── semantic-validation/# Deterministic pnpm/Cargo workflow storage explanation
│   ├── snapshot-store/    # Snapshot/diff domain ports & SQLite audit/migration layer
│   └── windows-integration/# All Win32, Shell, Recycle Bin, registry & signature adapters
├── packages/              # Workspace TypeScript packages
│   ├── shared-types/      # Strict frontend/backend IPC contracts (zero `any`)
│   ├── treemap-engine/    # Deterministic squarified layout, spatial neighbor nav & culling
│   ├── ui/                # Optical radius, elevation, motion & botanical palette tokens
│   └── visualizer/        # Spatial rendering primitives
├── rules/                 # Versioned cleanup rule definitions, JSON Schemas & fixture tests
├── benchmarks/            # Reproducible synthetic & component benchmark harnesses
├── scripts/               # Portable/NSIS packaging & isolated VHD/ACL verification scripts
└── docs/                  # Product, architecture, safety, design & milestone evidence hub
```

---

## Getting Started

### Prerequisites

- **OS & Filesystem**: Verified on **Windows 11 x64 (NTFS)** with Microsoft Edge WebView2 Runtime _(Windows 10 x64 and exFAT/ReFS remain unverified target environments for M6)_
- **Node.js**: `>= 20.19.0` and **pnpm**: `>= 10.0.0` (`pnpm@10.13.1` pinned in `packageManager`)
- **Rust**: `>= 1.88` (`stable-x86_64-pc-windows-msvc`) with Microsoft C++ Build Tools

> [!TIP]
> If Windows PowerShell execution policy blocks `pnpm.ps1`, invoke `pnpm.cmd` instead (e.g., `pnpm.cmd install`). You do not need to weaken your system execution policy.

### Local Development

```powershell
# 1. Install workspace dependencies
pnpm.cmd install --frozen-lockfile

# 2. Launch web UI prototype (deterministic synthetic Sample Space only)
pnpm.cmd dev

# 3. Launch native Tauri desktop app (default read-only 0.1.0 Preview capability set)
pnpm.cmd dev:tauri
```

To develop or verify feature-gated modules locally (not enabled in `0.1.0 Preview` release builds):

```powershell
# Opt into M3 Cleanup Basket & Recycle Bin preview workflow
pnpm.cmd --filter @slothspace/desktop exec tauri dev -- --features cleanup-basket
```

### Build Portable ZIP & NSIS Installer

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\build-portable.ps1
```

Outputs are written to `output/release/` (`SlothSpace-0.1.0-portable-x64.zip`, `SlothSpace_0.1.0_x64-setup.exe`, `BUILD_MANIFEST.txt`, and `SHA256SUMS.txt`). The script requires a clean tracked Git working tree by default so binary artifacts remain strictly bound to an exact source commit.

### Quality Gates

Every pull request must pass the full frontend and Rust verification suite:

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

## Documentation Hub

Browse the complete engineering and governance index in **[`docs/README.md`](./docs/README.md)**:

- **Product & Boundaries**: [`docs/PRODUCT.md`](./docs/PRODUCT.md) · [`docs/BRAND.md`](./docs/BRAND.md) · [`docs/MILESTONES.md`](./docs/MILESTONES.md)
- **Architecture & Data**: [`docs/ARCHITECTURE.md`](./docs/ARCHITECTURE.md) · [`docs/DATA_MODEL.md`](./docs/DATA_MODEL.md) · [`CONTEXT.md`](./CONTEXT.md)
- **Safety & Privacy**: [`docs/SAFETY.md`](./docs/SAFETY.md) · [`PRIVACY.md`](./PRIVACY.md) · [`SECURITY.md`](./SECURITY.md)
- **Design & QA**: [`docs/DESIGN.md`](./docs/DESIGN.md) · [`docs/TEST_STRATEGY.md`](./docs/TEST_STRATEGY.md) · [`docs/BASIC_RELEASE_CANDIDATE_REPORT.md`](./docs/BASIC_RELEASE_CANDIDATE_REPORT.md)

---

## Security & Privacy

- **Zero Network Exfiltration**: SlothSpace makes zero outbound HTTP/WebSocket calls. File paths, volume names, and scan trees never leave your machine.
- **Verified Object Identity**: Native actions never accept raw path strings from the webview. Rust validates opaque `taskId` / `nodeId` handles against the anchored scan root using `no-follow` file identity checks.
- **Vulnerability Disclosure**: Please **do not** open public issues for suspected Space Guard bypasses, path traversal bugs, or data-loss risks. Report them privately via [GitHub Security Advisories](https://github.com/TreeHey/SlothSpace/security/advisories/new) as detailed in [`SECURITY.md`](./SECURITY.md).

---

## Contributing

Contributions to documentation, accessibility, localization, deterministic tests, and reviewed architecture work are welcome! Please read **[`CONTRIBUTING.md`](./CONTRIBUTING.md)** and **[`CODE_OF_CONDUCT.md`](./CODE_OF_CONDUCT.md)** before opening an issue or pull request.

## License

Licensed under the **[MIT License](./LICENSE)**. Third-party dependency notices for binary distributions are documented in [`docs/release/THIRD_PARTY_NOTICES.txt`](./docs/release/THIRD_PARTY_NOTICES.txt).
