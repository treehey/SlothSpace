# Security Policy

**English** · [简体中文](./docs/i18n/SECURITY.zh-CN.md)

Because SlothSpace inspects local filesystems and (in future milestones) coordinates space reclamation, **data safety and boundary integrity outrank every feature goal**.

---

## Supported Versions

| Version / Channel                              | Scope                                                                      | Security Updates |
| :--------------------------------------------- | :------------------------------------------------------------------------- | :--------------- |
| `0.2.0-preview` (`main`)                       | Storage analysis + reviewed Recycle Bin Cleanup Basket + local `stdio` MCP | Supported        |
| `0.1.0-preview`                                | Read-only storage analysis (`--no-default-features`)                       | Supported        |
| Experimental feature builds (`experimental-*`) | Developer-only opt-in verification targets                                 | Tracked in repo  |

---

## Reporting a Vulnerability

> [!CAUTION]
> **Please do NOT report security vulnerabilities or potential data-loss bugs in public GitHub Issues.**

Please report suspected vulnerabilities privately through **[GitHub Private Vulnerability Reporting](https://github.com/TreeHey/SlothSpace/security/advisories/new)**.

### High-Priority Security & Safety Scope

We treat the following classes of issues as security-critical:

- **Read-Only Isolation Bypass**: Triggering any file modification, move, registry write, or process spawn in the default read-only `0.1.0 Preview` build;
- **IPC / Capability Escalation**: Bypassing `deny_unknown_fields`, injecting arbitrary host paths where opaque `taskId` / `nodeId` handles are required, or escaping Tauri CSP / capability restrictions;
- **Reparse Point / Symlink Traversal Escape**: Following NTFS junctions, mount points, or symbolic links outside the user-selected scan root or revalidating the wrong `FileIdentity` during Explorer reveal or future Recycle Bin operations;
- **`Space Guard` or Rule Boundary Bypass**: Allowing protected system/shared paths or unconfirmed user data to enter an executable cleanup plan;
- **Local MCP Boundary Violation (ADR-009)**: Escaping `--allow-root` authorization, reading file contents, forging/tampering with Draft Inbox envelopes to bypass `FileIdentity` verification or human confirmation, or achieving any file mutation through `slothspace-mcp`;
- **Sensitive Path Exfiltration**: Exposing private user paths or file names outside local memory without explicit user action.

### What to Include in Your Report

- Affected version, commit SHA, Cargo feature flags, and Windows version/build;
- Minimal, reproducible steps using **synthetic or disposable test directories** (never attach real personal directory trees or private files);
- Observed vs. expected security boundary behavior and potential impact.

### Response Targets (Best-Effort, Non-SLA)

- **Acknowledgement**: Within **3 business days** of submission;
- **Initial Triage & Severity Assessment**: Within **7 calendar days**;
- **Remediation & Coordinated Disclosure**: Critical data-loss or boundary-bypass fixes take priority over feature work. Once a fix and regression test land, we coordinate credit and advisory publication with the reporter.

---

## Built-In Defense in Depth

- **Workspace-Wide `#![forbid(unsafe_code)]`** enforced across Cargo workspace lints (`windows-integration` isolates OS FFI behind narrow safe wrappers);
- **Compile-Time Capability Gating**: Unshipped write/experimental commands are excluded via `#[cfg(feature = "...")]`, not merely hidden in the UI;
- **Opaque Handle Revalidation**: Native commands reject raw path strings and revalidate `FileIdentity` + reparse tags with `no-follow` semantics anchored to the verified scan root;
- **Strict Content Security Policy**: `default-src 'self'; connect-src ipc: http://ipc.localhost` with zero external network permissions.

For full architectural threat modeling, see [`docs/SAFETY.md`](./docs/SAFETY.md).
