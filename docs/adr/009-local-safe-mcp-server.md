# ADR-009: Local Safe MCP Server (Read-Only Query & Draft-Only Collaboration)

- Status: Accepted
- Date: 2026-12-28
- Numbering note: [ARCHITECTURE.md](../ARCHITECTURE.md) and [ADR-007](./007-m4-application-ownership.md) reserve `ADR-008` for the future `M4C-CP0` official uninstall and elevation contract. This decision therefore takes `ADR-009`.

## Context

SlothSpace's product boundary is local-first Windows storage visualization and safe reclamation: **See where your storage went, and reclaim it safely.**

Developers and power users increasingly use local coding/desktop agents (such as Codex, Antigravity, and Claude Code) to inspect workspace bloat, build outputs, and cache directories. Without a dedicated safe storage interface, external agents resort to ad-hoc shell traversal (`Get-ChildItem`, `du`, PowerShell scripts) that:

1. Lacks SlothSpace's NTFS hard-link physical allocation deduplication, `no-follow` reparse-point safety, and bounded `ScanTree` memory index;
2. Lacks SlothSpace's centralized `Space Guard` protection policy and reviewable workflow explanation semantics;
3. Risks accidental destructive shell commands against protected paths, junctions, or user data.

This ADR defines a narrowly scoped **Local Safe MCP Server (`slothspace-mcp`)** that gives external local agents truthful, bounded, read-only visibility into explicitly authorized local roots and—in Phase 2—a strictly non-executing **Draft-only** proposal channel into the desktop Cleanup Basket.

## Scope Revision to Existing Boundaries

This ADR **does not weaken** SlothSpace's prohibitions against built-in AI, cloud services, telemetry, permanent deletion, or automatic cleanup. It makes one explicit boundary distinction:

- **Still strictly prohibited**: built-in AI/LLM models or chat UI, cloud AI calls, remote MCP/network servers, background always-on daemons, telemetry, automatic cleanup, and any MCP tool capable of deleting, recycling, moving, uninstalling, elevating, reading file contents, or spawning shell commands.
- **Explicitly permitted**: a user-configured, on-demand local `stdio` MCP binary (`slothspace-mcp`) that reads metadata only under user-authorized roots and optionally submits declarative `AgentDraft` proposals for manual human review inside the desktop application.

## Decisions

### D01 — Architecture: Shared Read-Only Index + Standalone `stdio` MCP Binary + Local Draft Inbox

1. **Shared read-only index (`crates/scan-index`)**: Extract the pure, non-Tauri `ScanTree` and `ScanTreeBuilder` index from `apps/desktop/src-tauri` into `crates/scan-index` so both the desktop host and `slothspace-mcp` share identical compact CSR storage, paging, search, and safety checks without duplicating code.
2. **Phase 1 — Standalone `stdio` binary (`apps/mcp-server` / `slothspace-mcp`)**:
   - Uses standard MCP JSON-RPC 2.0 over `stdio` (newline-delimited frames) with zero network sockets, zero HTTP/SSE listeners, zero WebView2 dependency, and zero background daemon persistence.
   - Life cycle is bound strictly to the invoking local agent process.
   - Implements a minimal, auditable `serde` + `std::io` JSON-RPC dispatcher with `#![forbid(unsafe_code)]`, compatible with workspace MSRV (`rust-version = "1.88"`), avoiding unnecessary async-runtime or network crate bloat.
3. **Phase 2 — Draft-only collaboration via Local Draft Inbox**:
   - Rather than opening a local TCP port, `slothspace-mcp` submits declarative `CleanupDraftProposalV1` envelopes into a bounded, current-user-scoped local Draft Inbox directory (`%LOCALAPPDATA%\com.treehey.slothspace\draft-inbox\` by default, overridable via `--draft-inbox` for isolated tests).
   - This supports both workflows: submitting a draft while the desktop app is already open, or submitting a draft from a CLI agent and reviewing it later in SlothSpace Desktop.
   - Desktop treats every inbox envelope as **completely untrusted input**, re-binding items strictly against the active completed/partial `ScanTree` and `FileIdentity`, discarding any agent-supplied size/risk/category claims, and enforcing `Space Guard`, independent high-risk acknowledgement, explicit confirmation, Windows Recycle Bin execution, and local SQLite auditing.

### D02 — Compile-Time Physical Isolation of Write Capabilities

- `apps/mcp-server` must **never** link `windows-integration` Recycle Bin execution, Explorer reveal, uninstall adapters, Tauri, or `cleanup-engine` confirmation/execution primitives (`ValidatedRecycleOperation`).
- Automated workspace tests must verify that `slothspace-mcp` exposes zero destructive tools and cannot execute file mutations.

### D03 — Explicit Authorized Root Allowlist (No Arbitrary Path Scanning)

1. `slothspace-mcp` only accepts scan roots explicitly supplied by the user at startup via `--allow-root <path>` (repeatable, bounded).
2. Each configured root is validated at startup through `windows-integration`'s `no-follow` handle inspection and anchored to a `ScanRootAnchor` (`final_path` + `FileIdentity`):
   - Relative paths, `..` traversal, UNC paths, Win32 device namespace paths, and roots that are themselves reparse points / junctions / symlinks are rejected fail-closed.
3. Tool calls reference only opaque `rootId`, `scanId`, and `nodeId` tokens. No MCP tool accepts arbitrary raw filesystem paths to scan or read.
4. `slothspace-mcp` reads filesystem metadata and repository-audited read-only rules only; it **never reads file contents**, environment dumps, credentials, or raw uninstall command strings.

### D04 — Tool Inventory

#### Phase 1: Read-Only Space Analysis Tools

All request payloads enforce `deny_unknown_fields` and strict bounds:

- `slothspace_list_authorized_roots`: Lists startup-authorized roots (`rootId`, display label, volume filesystem/capacity when available, and current cached `scanId` if scanned).
- `slothspace_scan_root`: Runs a bounded, read-only `scan-core` scan on one authorized `rootId` (`no-follow` reparse points, hard-link allocation deduplication), storing its immutable `ScanTree` in process memory under an opaque `scanId`. At most one scan executes at a time; bounded active scans are retained in memory.
- `slothspace_get_scope`: Paginated direct children (`limit <= 200`), ancestor chain, and `remainder` summary for a `(scanId, nodeId?)` directory from memory (zero disk I/O).
- `slothspace_get_top_consumers`: Bounded Top-K largest directories or files (`limit <= 100`) under `(scanId, nodeId?)` by logical or allocated size, explicitly flagging incomplete or reparse-point observations.
- `slothspace_search_nodes`: Bounded in-memory substring search (`query <= 128 chars`, `limit <= 100`) over `ScanTree`.
- `slothspace_get_scan_issues_summary`: Bounded summary of scan issues (access denied, reparse points skipped, disappeared/changed nodes; sample cap `<= 50`).
- `slothspace_explain_rules`: Pure read-only explanation combining `Space Guard` protection status and audited pnpm/Cargo workflow semantics (`inform_only`), explicitly stating that associated space is not automatically reclaimable.

Privacy control: `--redact-paths` masks user profile prefixes (e.g. `<USER_PROFILE>`) in tool responses while retaining opaque IDs for follow-up queries.

#### Phase 2: Draft-Only Collaboration Tools

- `slothspace_submit_cleanup_draft`: Accepts `{ scanId, title, summary, items: [{ nodeId, reason, evidenceTags }] }` (`<= 64` items per draft, text fields length-capped and sanitized). Resolves each `nodeId` strictly from the in-memory `ScanTree`, attaches the observed `FileIdentity` and root anchor metadata, and writes a bounded `CleanupDraftProposalV1` JSON envelope (`<= 64 KiB`, inbox cap `<= 16` pending drafts) into the local Draft Inbox. **Never modifies user files or authorizes execution.**
- `slothspace_list_draft_statuses`: Lists current inbox draft IDs and review status (`pending-user-review`, `imported`, `dismissed`, `expired`) without exposing audit log history or unrelated plans.

#### Permanently Prohibited Tools

No MCP tool may ever be added to: delete, move to Recycle Bin, permanently delete, empty Recycle Bin, rename/write files, execute or confirm a `CleanupPlan`, invoke an uninstaller, spawn arbitrary processes or shell commands, elevate privileges, read file contents, or scan unconfigured arbitrary paths.

### D05 — Prompt Injection & Untrusted-Input Defense

- Malicious file or directory names (e.g., containing control characters or prompt-injection directives) are escaped/sanitized and truncated in structured JSON responses, and tool responses explicitly tag filesystem metadata as `untrustedFilesystemData: true`.
- Even if an external agent is completely compromised by prompt injection, its maximum capability is submitting a rate-limited declarative draft into a bounded inbox.
- Inside SlothSpace Desktop, every imported draft item is labeled `AgentDraft` ("External agent suggestion — requires manual verification"), never auto-selected as safe, re-evaluated against real `ScanTree` identity and `Space Guard`, and requires the user's explicit preview, high-risk acknowledgement, confirmation, and Recycle Bin action.

## Rejected Alternatives

1. **Embedded loopback HTTP/SSE MCP server inside the Tauri process**: Introduces a local listening port, Host/CSRF/DNS-rebinding surface, token management complexity, and forces the GUI to stay open.
2. **Allowing MCP to execute Recycle Bin removal for low-risk items**: Violates SlothSpace's non-negotiable human-confirmation and conservative risk invariants.
3. **Allowing arbitrary paths as MCP tool parameters**: Breaks explicit scope authorization and enables unauthorized traversal of user directories.
4. **Embedding LLM clients or chat UI inside SlothSpace**: Violates zero-network, zero-telemetry, and local-instrument boundaries.

## Verification Gates

- Phase 0 (`crates/scan-index`): Full desktop default, `--no-default-features`, and `--all-features` Clippy + test suites pass with zero regressions.
- Phase 1 (`slothspace-mcp` read-only): Strict Cargo dependency boundary audit (no write/Tauri/Recycle Bin crates), unit & integration tests covering unauthorized paths, symlink/junction roots, invalid IDs, bounded pagination/search, path redaction, and control-character escaping, plus `slothspace-safety-audit`.
- Phase 2 (Draft-only bridge): Negative tests for forged/corrupted inbox JSON, oversized drafts, inbox flood limits, protected-path proposals, `FileIdentity` mismatch/TOCTOU between MCP scan and desktop scan, and XSS/control-character reason strings, followed by native `slothspace-design-qa` and blocking `slothspace-safety-audit`.
