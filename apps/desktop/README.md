# SlothSpace Desktop (`@slothspace/desktop`)

Tauri 2 native Windows host (`src-tauri/`) and React 19 + TypeScript spatial user interface (`src/`).

---

## Structure

- **`src/`** — React 19 frontend:
  - `components/StartScreen.tsx` — Storage Studio Launchpad (local volume cards, folder picker, Sample Space entry)
  - `components/Workspace.tsx` — Top navigation, spring segmented controls, Scope Composition Ribbon, search, and status bar
  - `components/TreemapCanvas.tsx` — High-DPI Canvas 2D Bento Treemap renderer, nested directory trays, spotlight transitions, and keyboard Accessible List
  - `components/DirectorySidebar.tsx` — Iterative O(depth) directory tree & instant search results with cross-view hover resonance
  - `components/DetailsPanel.tsx` — Node inspector, exact byte/share metrics, path copy, and verified Explorer reveal
  - `lib/i18n.ts` — Synchronized Simplified Chinese (`zh`) and English (`en`) translations
  - `lib/spatialPalette.ts` — Perceptual mineral/botanical palette shared across Treemap and Composition Ribbon
- **`src-tauri/`** — Tauri 2 Rust host:
  - `src/scan_service.rs` — Read-only scan lifecycle, root handle anchoring, Explorer reveal & rescan verification
  - `src/scan_tree.rs` — Compact CSR node arena + UTF-16 name arena (`ScanTree`) for bounded-memory paging and full-volume search
  - `capabilities/default.json` — Minimal WebView capability boundary (`core:default` only)
  - `Cargo.toml` — Default `features = []` (strictly read-only for `0.1.0 Preview`; `cleanup-basket` and `experimental-*` are explicit opt-in features)

---

## Common Commands

```powershell
# Web UI dev server (synthetic Sample Space only)
pnpm.cmd --filter @slothspace/desktop dev

# Native Tauri desktop dev window (read-only default features)
pnpm.cmd --filter @slothspace/desktop dev:tauri

# Frontend unit tests & lint
pnpm.cmd --filter @slothspace/desktop test
pnpm.cmd --filter @slothspace/desktop lint

# Rust host tests (default read-only & all features)
cargo test -p slothspace-desktop --no-default-features --all-targets
cargo test -p slothspace-desktop --all-targets --all-features
```
