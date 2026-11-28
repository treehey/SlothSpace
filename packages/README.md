# Frontend Workspace Packages · 前端工作区包导览

This directory holds framework-agnostic and shared TypeScript packages consumed by [`apps/desktop`](../apps/desktop).

---

## Packages

| Package                                          | Responsibility / 职责说明                                                                                                                                                                            |
| :----------------------------------------------- | :--------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| [`@slothspace/shared-types`](./shared-types)     | Explicit TypeScript DTO contracts mirroring Rust Tauri IPC payloads (`ScanNodeDto`, `ScanEventEnvelope`, `VolumeSummary`, `CleanupPlan`, etc.). Strict zero-`any` policy.                            |
| [`@slothspace/treemap-engine`](./treemap-engine) | Deterministic squarified Treemap layout algorithm, layout stability ordering (`previousOrder`), spatial adjacency keyboard navigation (`findSpatialNeighbor`), hit-testing, and small-tile culling.  |
| [`@slothspace/ui`](./ui)                         | Shared design tokens (`SPACE_TOKENS`): optical border radii, directional elevation shadows, spring/easing motion curves, minimum window constraints (`900×500`), and mineral/botanical color tokens. |
| [`@slothspace/visualizer`](./visualizer)         | Spatial visualization helpers and rendering primitives.                                                                                                                                              |

---

## Verification Commands

```powershell
pnpm.cmd typecheck
pnpm.cmd lint
pnpm.cmd test
```
