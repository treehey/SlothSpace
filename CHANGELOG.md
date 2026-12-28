# Changelog

All notable changes to **SlothSpace** are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html) (`0.x` pre-1.0 conventions).

---

## [0.2.0-preview] - 2026-12-28

### Summary

Unlocks the audited **Safe Cleanup Basket (`M3`)** hardened for multi-million-node `ScanTree` volumes, and introduces the opt-in **Local Safe `stdio` MCP Server (`slothspace-mcp`, ADR-009)** with read-only storage queries and Draft-only cleanup collaboration.

> **Support Scope Note**: Verified on **Windows 11 x64 (NTFS)** with isolated `target/` Recycle Bin fixtures. Alternate Recycle Bin policies (disabled/quota/oversize), Windows 10, native 125%–200% DPI, Windows High Contrast, and screen readers remain tracked as `ADR-006` Release Candidate blockers rather than claimed as verified.

### Added

- **Shared Read-Only Compact Index (`crates/scan-index`)**:
  - Extracted `ScanTree` / `ScanTreeBuilder` from `apps/desktop/src-tauri` into a pure domain crate shared by desktop and `slothspace-mcp`, adding `O(depth)` CSR path lookup (`find_complete_node_by_path`), single-pass batch hard-link counting (`observed_hard_link_counts`), and bounded Top-K consumer queries (`top_consumers`).
- **Safe Cleanup Basket Enabled by Default (`default = ["cleanup-basket"]`)**:
  - Unlocked server-side preview, `Space Guard` path protection, independent high-risk acknowledgement, immutable confirmation, `IFileOperation` Windows Recycle Bin execution, cooperative cancellation, and zero-path SQLite audit logging (`slothspace.sqlite3`).
  - Hardened for large `ScanTree` volumes: lock-free candidate assembly with single-link fast-path, `async` `create_cleanup_draft` preflight, bounded automatic post-cleanup rescan (`<= 25,000` estimated entries; larger ranges guide users to explicit progress-tracked rescan), window-close active cancellation, stale-scan expiration checks, and bounded retained plan memory.
  - Full `zh`/`en` localization across Cleanup Basket and Details Panel, removal of internal `M3` labels, live `cleanup-progress` subscription, and snapshot-backed candidate retention so items added from search results or other pages never vanish in indexed mode.
  - Strictly read-only desktop builds remain verifiable at compile time via `--no-default-features`; all `experimental-*` application-ownership features remain excluded from defaults.
- **Local Safe `stdio` MCP Server (`apps/mcp-server` / `slothspace-mcp`) & Draft-Only Bridge (`crates/cleanup-proposal`, ADR-009)**:
  - Standalone zero-network, `#![forbid(unsafe_code)]`, compile-time zero-write `stdio` JSON-RPC 2.0 binary (`windows-integration` compiled with `default-features = false`, excluding `cleanup-engine` and Recycle Bin adapters).
  - Phase 1 read-only tools under explicit `--allow-root` `no-follow` anchored roots: `slothspace_list_authorized_roots`, `slothspace_scan_root`, `slothspace_get_scope`, `slothspace_get_top_consumers`, `slothspace_search_nodes`, `slothspace_get_scan_issues_summary`, and `slothspace_explain_rules` (with `--redact-paths` privacy option and untrusted-data sanitization).
  - Phase 2 Draft-only collaboration (`slothspace_submit_cleanup_draft`, `slothspace_list_draft_statuses`, disableable via `--disable-draft-submit`): submits bounded sanitized proposals into `%LOCALAPPDATA%\com.treehey.slothspace\draft-inbox\`; SlothSpace Desktop re-verifies every item's `FileIdentity` against the live `ScanTree` and enforces full manual preview, `Space Guard`, and confirmation before any Recycle Bin call.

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
  - Complete lockfile-resolved third-party license inventory (`docs/release/THIRD_PARTY_NOTICES.txt`), bilingual `README` (`EN`, `zh-CN`) with native workflow demo, `CONTRIBUTING.md`, `SECURITY.md`, `PRIVACY.md`, `CODE_OF_CONDUCT.md`, `.github/CODEOWNERS`, and automated `pnpm repo:check` hygiene gate.

### Disabled by Default in `0.1.0 Preview`

- `cleanup-basket` (`M3` Cleanup Basket, `Space Guard` execution preview, Windows Recycle Bin adapter, and SQLite audit store) and `experimental-*` (`M4A` workflow Storage Explanation & `M4B` application catalog slices) remain preserved in the repository behind explicit Cargo feature flags for ongoing milestone verification.
