# Rust Workspace Crates · Rust 核心模块导览

This directory contains SlothSpace's Rust domain and platform crates. Workspace-wide lints enforce `#![forbid(unsafe_code)]` across all pure domain crates, isolating OS FFI strictly inside `windows-integration`.

---

## Crate Ownership & Dependency Boundaries

| Crate                                          | Layer            | Responsibility / 职责边界                                                                                                                                                                                                                                                      |
| :--------------------------------------------- | :--------------- | :----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| [`fs-model`](./fs-model)                       | Pure Domain      | File/directory node model, `FileIdentity` NTFS hard-link deduplication, and exact 64-bit logical vs. allocated size aggregation. Zero Win32/UI dependencies.                                                                                                                   |
| [`scan-core`](./scan-core)                     | Pure Domain      | Concurrent directory scan orchestration, bounded worker queues, structured progress stages, responsive cancellation, and typed scan issues.                                                                                                                                    |
| [`ownership-engine`](./ownership-engine)       | Pure Domain      | Explainable application-ownership evidence modeling, non-exclusive relationships (`associated_with`, `generated_by`, `shared_by`), and conservative `Unknown` handling.                                                                                                        |
| [`rule-engine`](./rule-engine)                 | Pure Domain      | Cleanup rule schema parsing, allowlisted variable expansion, wildcard/root-path safety rejection, and risk validation.                                                                                                                                                         |
| [`cleanup-engine`](./cleanup-engine)           | Pure Domain      | `Cleanup Basket` draft/preview/confirmation state machine, `Space Guard` central path protection, dependency ordering, and per-item execution invariants.                                                                                                                      |
| [`semantic-validation`](./semantic-validation) | Pure Domain      | Deterministic, read-only `pnpm` and Rust/Cargo workflow storage explanation over scanned node trees (`inform_only`).                                                                                                                                                           |
| [`snapshot-store`](./snapshot-store)           | Domain + SQLite  | Snapshot/diff domain ports, cleanup execution audit persistence, and SQLite schema migrations.                                                                                                                                                                                 |
| [`windows-integration`](./windows-integration) | Platform Adapter | **Sole OS adapter boundary**: Win32 volume/file enumeration, `FileIdentity` handle revalidation, Explorer `SHOpenFolderAndSelectItems`, Recycle Bin `IFileOperation`, registry/shortcut/MSIX readers, and Authenticode signature queries. Contains no domain policy decisions. |

---

## Verification Commands

```powershell
cargo fmt --all --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-targets
```
