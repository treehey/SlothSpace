# ADR-007: M4 Windows Application Ownership Architecture

- Status: Accepted
- Date: 2026-08-01
- Stage: M4B WP0 — baseline audit and decision freeze

## Context

M4A closed a redacted, read-only pnpm/Cargo workflow Storage Explanation slice. It did not establish
Windows application identity, and its frozen `semantic/v1` DTO and golden fixtures remain unchanged.

M4B must explain Windows installed and portable applications without treating a directory or a display
name as an application. Windows sources can be incomplete, stale, conflicting, malformed, unavailable
through permissions, or absent on a particular machine. M4B is therefore InformOnly: it has no cleanup,
uninstall, cache-clearing, user-data, process-control, elevation, or other write authority. M4C authority
is a separate future decision.

This decision freezes the implementation seam described by [M4_PLAN.md](../M4_PLAN.md), and is read with
[ARCHITECTURE.md](../ARCHITECTURE.md), [DATA_MODEL.md](../DATA_MODEL.md), [SAFETY.md](../SAFETY.md), and
[M4A_REPORT.md](../M4A_REPORT.md). It authorizes neither implementation nor elevation, and it does not
authorize any M4C execution.

## Decisions

### D01 — Subjects are not directories

An application is a subject with non-exclusive assignments. The same path can be associated with an
application, a workflow, or a shared component. M4B does not introduce a general knowledge graph, and an
application is never inferred to be identical to one directory.

### D02 — Product identity and installation identity are separate

`ApplicationSubjectId` identifies a product; `ApplicationInstallationId` identifies one observed install
instance. Provenance keeps source, HKLM/HKCU hive, registry view, version, scope, and installation
technology. Display name, publisher, folder, and icon are evidence, never stable identifiers.

### D03 — Evidence is discrete and conservative

New M4B assessments use discrete evidence and conclusion states, not a 0–100 score. `Conflicting` is not
a highest-score winner; `Unknown` and `Insufficient` are normal results. The existing numeric
`OwnershipEvidence`/`OwnershipAssessment` remains a legacy M0/M3 compatibility surface: it is not used by
M4B, and may not be removed until a separately reviewed caller migration and M3 safety regression prove it
safe.

### D04 — Windows observation has one directed seam

The dependency direction is:

```text
apps/desktop
    → windows-integration::application_catalog
    → platform-neutral observations
    → ownership-engine::application
```

`ownership-engine` must not depend on `windows-integration`, Tauri, or `cleanup-engine`.
`windows-integration` must not depend on React. React must not access registry, process, or shell APIs.
The Windows layer observes; the domain layer decides only from platform-neutral observations.

### D05 — Application IPC is independent and redacted

M4A `semantic/v1` and its golden fixtures are frozen. M4B uses a separate `AppMapDtoV1` under the exact
feature name `experimental-windows-app-ownership`; it must not directly serialize internal domain objects.
The DTO is redacted, paged, generation-safe, and InformOnly.

### D06 — M4B catalog is bounded memory, not M5 persistence

The current catalog generation and its mapping live in bounded memory. M4B adds no SQLite migration;
M5 owns snapshots. A future persistence change requires a new ADR, migration plan, and privacy review.

### D07 — WinGet is optional enhancement evidence

WinGet may be missing. When available, it is accepted only as version/schema-validated JSON; localized table
output is not parsed. It corroborates local sources and cannot override a local conflict or become the sole
catalog source.

### D08 — Current-user MSIX catalog is required

M4B collects the current user's package catalog without cross-user enumeration. PFN is product identity;
package full name is an installation instance. System, framework, and resource packages remain conservatively
classified as system or shared rather than ordinary uninstallable applications.

### D09 — Signatures are corroborative and bounded

A signature adapter is required, but runs only on demand and is rate-limited. M4B does not hash every file by
default. Signers corroborate identity and never uniquely identify it; unsigned, invalid, or offline results
are structured and conservative.

### D10 — M4B is InformOnly with a provable zero-write boundary

No generic M4B assessment may convert to `CleanupCandidate` or a cleanup plan. M4B has no write IPC, uninstall,
cache/user-data deletion, process close, or elevation. Hiding a button is not proof: type, dependency, and
command inventories must demonstrate that no writer exists.

## Source task and issue taxonomy

Each source task reports one state: `Ready`, `Partial`, `Unavailable`, `Failed`, or `Cancelled`. Per-source
issues are separate: `AccessDenied`, `Unsupported`, `TimedOut`, `Malformed`, `Stale`, `Missing`,
`Conflicting`, `Truncated`, `SourceChanged`, `SchemaMismatch`, `ProcessExited`, and `SignatureUnavailable`.

`AccessDenied` must leave a nonempty issue record. `Unsupported` is not `Failed`. A `Cancelled` task exposes
no consumed partial result unless an explicit `Partial` plan says exactly what was safely retained. Logs and
DTOs may not expose sensitive raw registry values, commands, or full paths. Exact Rust enum layout is deferred
to WP1/WP2.

## M4C boundary recorded, not implemented

M4C will prioritize structured MSI/MSIX authority, use a separately frozen policy for registry/WinGet authority,
and will not introduce a SlothSpace elevated helper in its first version. MSIX has a point of no return after
submission. ADR-008 at M4C-CP0 must freeze these details before any executor, write command, or real uninstall
is implemented.

## Consequences

Positive consequences: application claims stay explainable and non-exclusive; Windows-specific behavior has
locality behind an adapter seam; M4A remains auditable; M4B can be tested with platform-neutral observations;
and M4C cannot inherit write authority accidentally.

Negative consequences: catalog results can legitimately be incomplete or Unknown; identity correlation is more
work than display-name grouping; separate DTO and source states add mapping effort; and persistence and official
uninstall remain deferred.

## Rejected alternatives

- A single application string or display identity.
- Choosing the highest numeric score.
- Direct Win32 types in the domain module.
- Extending M4A semantic V1 as a mixed V2.
- An M4B SQLite catalog.
- Treating WinGet or a signature publisher as a unique catalog identity.
- Direct assessment-to-cleanup conversion.
- Executing a raw `UninstallString`.

## WP0 audit record

At baseline `0879b6c31b87d7fc5c03eed376653d54e82537e1`, `cargo metadata --no-deps` showed
`ownership-engine → fs-model` only; it has no direct Tauri, Windows, or cleanup dependency. The desktop
feature inventory contains only `experimental-semantic-debug` and `experimental-storage-explanation`; the
M4B feature is absent. The default Tauri handler inventory is `get_app_info`, `simulate_scan`, the five
read-only scan commands (`list_scan_roots`, `pick_and_start_scan`, `start_volume_scan`, `cancel_scan`,
`get_scan_status`), and the existing M3 cleanup commands (`create_cleanup_draft`, `revise_cleanup_draft`,
`preview_cleanup_plan`, `confirm_cleanup_plan`, `execute_cleanup_plan`, `cancel_cleanup_execution`,
`open_cleanup_item_location`). Feature-gated M4A adds `debug_get_experimental_semantic_v1` and the two
storage-explanation queries. None is an application catalog, AppMap DTO, uninstall, raw-registry, or process
command.

The legacy numeric `Confidence` is imported by `cleanup-engine` and guards low-confidence rule suggestions.
That proves it cannot be deleted as a WP1 convenience change. M4B instead starts with a separate model and
keeps the M3 writer and frozen M4A fixtures untouched.
