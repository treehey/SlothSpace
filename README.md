<div align="center">
  <img src="./docs/assets/logo.png" alt="SlothSpace" width="96" height="96" />

  <h1>SlothSpace</h1>

  <p><strong>Find the largest files and folders on Windows, inspect their space usage, and reveal them in File Explorer.</strong></p>

  <p>
    <a href="https://github.com/treehey/SlothSpace/releases/tag/v0.1.0-preview"><img src="https://img.shields.io/github/v/release/treehey/SlothSpace?include_prereleases&style=flat-square&label=preview&color=3ca675" alt="Latest Preview Release" /></a>
    <a href="https://github.com/treehey/SlothSpace/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/treehey/SlothSpace/ci.yml?branch=main&style=flat-square&label=CI" alt="CI Status" /></a>
    <img src="https://img.shields.io/badge/Windows%2011%20x64-NTFS-0078D4?style=flat-square" alt="Windows 11 x64 NTFS" />
    <a href="./LICENSE"><img src="https://img.shields.io/badge/license-MIT-4b5563?style=flat-square" alt="MIT License" /></a>
  </p>

  <p>
    <strong>English</strong> ·
    <a href="./README.zh-CN.md">简体中文</a>
  </p>

  <p>
    <a href="https://github.com/treehey/SlothSpace/releases/download/v0.1.0-preview/SlothSpace-0.1.0-portable-x64.zip"><strong>⬇ Download Portable ZIP (Windows 11 x64)</strong></a>
    &nbsp;·&nbsp;
    <a href="https://github.com/treehey/SlothSpace/releases/tag/v0.1.0-preview">Release Notes &amp; SHA-256</a>
  </p>
</div>

<div align="center">
  <img src="./docs/assets/demo-workflow.gif" alt="SlothSpace workflow: scan folder, inspect Space Map, search with Ctrl+K, reveal in Explorer, and rescan" width="100%" />
  <p><sub><em>Scan a folder, explore nested space usage, jump straight to any file with <code>Ctrl+K</code>, reveal it in File Explorer, and rescan.</em></sub></p>
</div>

---

## Download (`0.1.0 Preview`)

**SlothSpace `0.1.0 Preview`** is a strictly **read-only** Windows storage analyzer built with Rust, Tauri 2, and React. It inspects filesystem metadata and highlights items in File Explorer—it never modifies, moves, deletes, or uninstalls anything.

- **Portable ZIP (No Install, No Admin Rights)**: [Download `SlothSpace-0.1.0-portable-x64.zip`](https://github.com/treehey/SlothSpace/releases/tag/v0.1.0-preview)
  1. Unzip to any folder and run `SlothSpace.exe`.
  2. Pick a local drive or folder to scan (cancellable at any time).
  3. Double-click folders to drill down, press `Ctrl+K` to search, and click **Show in Explorer** to inspect files yourself.

> **Requirements & Verification**: Tested on **Windows 11 x64 (NTFS)** with WebView2 Runtime (built into Windows 11). Preview binaries are currently **unsigned**, so Windows SmartScreen may show a warning on first launch—verify the download against `SHA256SUMS.txt` and `BUILD_MANIFEST.txt` on the [release page](https://github.com/treehey/SlothSpace/releases/tag/v0.1.0-preview):
>
> ```powershell
> Get-FileHash .\SlothSpace-0.1.0-portable-x64.zip -Algorithm SHA256
> ```
>
> _An NSIS installer will be added after isolated install/upgrade/uninstall testing completes._

---

## Features

- **Interactive Space Map**: Squarified treemap with nested sub-directory previews, synchronized directory tree, top composition bar, and hover details.
- **Accurate NTFS Accounting**: Switch between **Logical Size** and **Allocated Size**, count hard-linked files once per volume, skip reparse points/junctions by default to prevent traversal loops, and surface access-denied paths honestly instead of hiding them as `0 B`.
- **Verified on Large Volumes**: Compact Rust arena index (`ScanTree`) with bounded live preview streaming — verified across full scan, search, and cancellation on a ~2.29M-item NTFS volume ([test conditions & measurements](./docs/BASIC_RELEASE_CANDIDATE_REPORT.md#22-真实大卷端到端扫描取消下钻与搜索复验本机-d-618-gib--2287-万项)).
- **Fast Local Search & Filters**: Full-scope search (`Ctrl+K`) with filters for type, modified time, and sort order.
- **Verified Explorer Reveal & Rescan**: Revalidates file identity (`no-follow`) before selecting an item in Windows File Explorer, plus one-click rescan of the current root.
- **Offline & Zero Telemetry**: No accounts, no cloud sync, no analytics, no outbound network requests (`default-src 'self'`).
- **Accessible & Bilingual**: Dark / Light themes, English / Simplified Chinese (`EN` / `中文`), `prefers-reduced-motion`, full keyboard navigation, and an Accessible List view.

<details>
  <summary><strong>Screenshots (Dark & Light Themes)</strong></summary>
  <br />
  <div align="center">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="./docs/assets/hero-en-dark.png" />
      <source media="(prefers-color-scheme: light)" srcset="./docs/assets/hero-en-light.png" />
      <img src="./docs/assets/hero-en-dark.png" alt="SlothSpace Space Map screenshot" width="100%" />
    </picture>
    <p><sub><em>Automatically switches between Dark and Light captures to match your GitHub theme.</em></sub></p>
  </div>
</details>

---

## Keyboard Shortcuts

| Shortcut          | Action                           |
| :---------------- | :------------------------------- |
| `Ctrl+K`          | Focus full-scope search          |
| `Arrow Keys`      | Move selection on the Space Map  |
| `Enter`           | Drill into the selected folder   |
| `Backspace`       | Go up one directory              |
| `Alt+←` / `Alt+→` | Navigate back / forward          |
| `[`               | Toggle the directory sidebar     |
| `Ctrl+L`          | Copy the selected item's path    |
| `?`               | Open keyboard shortcuts overview |

---

## Roadmap

SlothSpace is being released incrementally with safety boundaries audited before any state-changing feature is enabled:

- [x] **Read-only Space Map (`0.1.0 Preview`)**: Native Win32 scanning, treemap & directory exploration, search, verified Explorer reveal, and rescan.
- [ ] **Safe Cleanup Basket**: Explicit preview, system-path protection (`Space Guard`), Windows Recycle Bin removal (never silent permanent delete), and audit logs.
- [ ] **Application Ownership & Official Uninstall**: Explainable attribution across installed/portable apps with separated cache, settings, and user-data confirmation.
- [ ] **Storage Timeline**: Local snapshots and A/B diff view to see what grew over time.
- [ ] **Broader Platform Matrix**: Verified Windows 10 x64, exFAT/ReFS, multi-DPI scaling, screen-reader voice testing, and signed installers.

SlothSpace will **never** add registry cleaners, one-click "boosters", permanent shredding, ads, paywalls, or telemetry.

---

## Build from Source

### Prerequisites

- **OS**: Windows 11 x64 (NTFS) with Microsoft Edge WebView2 Runtime
- **Node.js** `>= 20.19.0` & **pnpm** `>= 10.0.0` (`pnpm@10.13.1`)
- **Rust** `>= 1.88` (`stable-x86_64-pc-windows-msvc`) + Microsoft C++ Build Tools

```powershell
# Install dependencies (use pnpm.cmd if PowerShell blocks pnpm.ps1)
pnpm.cmd install --frozen-lockfile

# Run the desktop app (default read-only build)
pnpm.cmd dev:tauri

# Run the browser-only UI with synthetic sample data (no disk access)
pnpm.cmd dev

# Package Portable ZIP, NSIS installer, BUILD_MANIFEST.txt, and SHA256SUMS.txt
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\build-portable.ps1
```

<details>
  <summary><strong>Architecture, Workspace Layout & Verification Commands</strong></summary>

Rust owns filesystem traversal, object identity checks, Win32 integration, and safety boundaries (`#![forbid(unsafe_code)]` across pure domain crates). React owns rendering, navigation, and accessibility.

```text
SlothSpace/
├── apps/desktop/              # Tauri 2 native host (src-tauri) & React 19 UI
├── crates/
│   ├── fs-model/              # Node model, hard-link dedup & aggregation
│   ├── scan-core/             # Bounded concurrent scanner & cancellation
│   ├── cleanup-engine/        # Cleanup Basket, Space Guard & safety invariants
│   ├── ownership-engine/      # Explainable app-ownership evidence model
│   ├── rule-engine/           # Schema-validated rules & path boundaries
│   ├── semantic-validation/   # Read-only workflow storage explanation
│   ├── snapshot-store/        # Snapshot diff model & SQLite audit store
│   └── windows-integration/   # Isolated Win32, Shell, Recycle Bin & signature FFI
├── packages/                  # shared-types, treemap-engine, ui, visualizer
├── rules/                     # Versioned rule definitions & schema tests
├── benchmarks/                # Reproducible synthetic & component benchmarks
├── scripts/                   # Packaging & isolated VHD/ACL test scripts
└── docs/                      # Architecture, safety & verification reports
```

Run the full verification suite before opening a PR:

```powershell
pnpm.cmd repo:check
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

</details>

---

## Documentation, Security & Contributing

- **Documentation**: [`docs/README.md`](./docs/README.md) · [`docs/ARCHITECTURE.md`](./docs/ARCHITECTURE.md) · [`docs/SAFETY.md`](./docs/SAFETY.md) · [`docs/BASIC_RELEASE_CANDIDATE_REPORT.md`](./docs/BASIC_RELEASE_CANDIDATE_REPORT.md)
- **Privacy & Security**: Zero network exfiltration ([`PRIVACY.md`](./PRIVACY.md)). Please report security or boundary issues privately via [GitHub Security Advisories](https://github.com/treehey/SlothSpace/security/advisories/new) ([`SECURITY.md`](./SECURITY.md)).
- **Contributing**: See [`CONTRIBUTING.md`](./CONTRIBUTING.md) and [`CODE_OF_CONDUCT.md`](./CODE_OF_CONDUCT.md).
- **License**: [MIT](./LICENSE) · Third-party notices: [`docs/release/THIRD_PARTY_NOTICES.txt`](./docs/release/THIRD_PARTY_NOTICES.txt).
