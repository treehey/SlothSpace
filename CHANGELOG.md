# Changelog

All notable changes to **SlothSpace** are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html) (`0.x` pre-1.0 conventions).

---

## [0.1.0-preview] - 2026-11-29

### Summary

Initial public **Read-Only Storage Analysis Preview** (`default = []` Cargo features), verified on **Windows 11 x64 (NTFS)**. Delivers end-to-end local volume and folder metadata scanning, bounded-memory multi-million-node exploration, interactive Space Map visualization, verified File Explorer reveal, and current-root rescan—with all state-modifying and experimental IPC endpoints excluded at compile time.

> **Distribution & Signing Note**: Preview binaries are currently **unsigned** (Windows SmartScreen may prompt; verify checksums via `SHA256SUMS.txt` and exact source commit provenance via `BUILD_MANIFEST.txt`). The initial `0.1.0 Preview` release prioritizes the verified zero-install portable archive (`SlothSpace-0.1.0-portable-x64.zip`); the current-user NSIS installer (`SlothSpace_0.1.0_x64-setup.exe`) awaits isolated-VM install/upgrade/uninstall verification.

### Added

- **Native Read-Only Scan Pipeline (`M1`)**:
  - Enumerate ready local volumes (`list_scan_roots`) or select any folder via the native Windows picker (`pick_and_start_scan`, `start_volume_scan`).
  - Concurrent Win32 metadata traversal with structured progress stages, responsive cancellation (`cancel_scan`), NTFS hard-link physical allocation deduplication, default `no-follow` reparse-point safety, and structured Win32 issue reporting.
- **Bounded-Memory `ScanTree` & Instant Scope Paging (`M2`)**:
  - Compact Rust CSR node arena + UTF-16 name arena (`scan_tree.rs`) with bounded live discovery streaming and read-only paging/search commands (`get_scan_scope`, `search_scan_nodes`).
- **Apple-Grade Spatial UI & Three-Way Resonance**:
  - Storage Studio Launchpad with cursor-tracked radial spotlight volume cards, segmented optical capacity meters, and sculpted superellipse Sloth+Treemap brand emblem.
  - Multi-tone mineral/botanical Bento Treemap with recessed nested sub-directory preview trays, diagonal hatch patterns for incomplete/skipped items, spring-animated segmented pills, and live hover resonance across Directory Sidebar, Scope Composition Ribbon, and Canvas.
  - Full Dark & Light themes, English & Simplified Chinese (`en`/`zh`) parity, keyboard spatial navigation, `?` shortcuts sheet, `Ctrl+K` search, `Ctrl+L` path copy, Accessible List equivalent, `900×500` responsive support, `prefers-reduced-motion`, and Windows `forced-colors` support.
- **Verified Explorer Reveal & Current-Root Rescan**:
  - `open_scanned_item_location` and `rescan_current_root` gated by opaque `taskId` / `nodeId` handles and `no-follow` `FileIdentity` revalidation.
- **Reproducible Distribution & Open-Source Governance**:
  - Clean-tree commit-bound build script (`scripts/build-portable.ps1`) producing the verified portable ZIP (`SlothSpace-0.1.0-portable-x64.zip`), current-user NSIS installer (`SlothSpace_0.1.0_x64-setup.exe`), `BUILD_MANIFEST.txt` (exact Git commit SHA & toolchain provenance), and `SHA256SUMS.txt`.
  - Complete lockfile-resolved third-party license inventory (`docs/release/THIRD_PARTY_NOTICES.txt`), multilingual `README` suite (`EN`, `zh-CN`, `zh-TW`, `ja`, `ko`) with native workflow demo, `CONTRIBUTING.md`, `SECURITY.md`, `PRIVACY.md`, `CODE_OF_CONDUCT.md`, `.github/CODEOWNERS`, and automated `pnpm repo:check` hygiene gate.

### Disabled by Default in `0.1.0 Preview`

- `cleanup-basket` (`M3` Cleanup Basket, `Space Guard` execution preview, Windows Recycle Bin adapter, and SQLite audit store) and `experimental-*` (`M4A` workflow Storage Explanation & `M4B` application catalog slices) remain preserved in the repository behind explicit Cargo feature flags for ongoing milestone verification.
