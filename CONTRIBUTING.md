# Contributing to SlothSpace

**English** · [简体中文](./docs/i18n/CONTRIBUTING.zh-CN.md)

Thank you for your interest in contributing to **SlothSpace**! Our mission is to make Windows storage analysis and reclamation transparent, explainable, and verifiably safe.

Before opening an issue or pull request, please review our [Code of Conduct](./CODE_OF_CONDUCT.md) and core governance guide in [`docs/OPEN_SOURCE.md`](./docs/OPEN_SOURCE.md).

---

## 1. Product & Architectural Guardrails

Every contribution must uphold SlothSpace's non-negotiable boundaries:

1. **Product Scope**: SlothSpace is a local-first storage visualization and explainable reclamation tool—not a general PC cleaner. Do not introduce registry cleaners, RAM/boot "boosters", permanent deletion, telemetry, accounts, cloud sync, paywalls, or AI-generated cleanup advice.
2. **Strict Layering**:
   - **Rust** owns scanning, file identity verification, persistence, Windows integration, safety policy, and all state-changing operations.
   - **Domain crates** (`fs-model`, `scan-core`, `ownership-engine`, `cleanup-engine`, `rule-engine`, `snapshot-store`, `semantic-validation`) must remain pure Rust (`#![forbid(unsafe_code)]`) with zero Win32 or UI dependencies.
   - **`crates/windows-integration`** is the sole adapter crate permitted to call Win32, Shell, Recycle Bin, registry, or Authenticode APIs.
   - **React / TypeScript** owns presentation, spatial navigation, and accessible equivalents. Never use `any` in `packages/shared-types` to mask IPC contract gaps, and never pass raw filesystem paths from the frontend to trigger native operations.
3. **Safety Invariants**:
   - Never delete an installed application's directory in place of its official uninstaller.
   - Default ordinary file removal (when `cleanup-basket` is enabled) to the Windows Recycle Bin—never silent permanent deletion.
   - Keep application uninstallation, regenerable cache cleanup, and user-data handling strictly separate; user data defaults to **keep**.
   - Never run state-changing tests against real user files, installed applications, or host registry keys; use mocks, process-owned temporary roots, disposable VHDs, or isolated VMs.
4. **Honest Claims**: Never claim scan speed, scale, recovery guarantees, or OS compatibility without recorded benchmark/test conditions and measurements.

---

## 2. Development Setup

### Prerequisites

- Windows 11 (x64, NTFS — verified target for `0.1.0 Preview`; Windows 10 x64 targeted in M6) + Microsoft Edge WebView2 Runtime
- Node.js `>= 20.19.0` & `pnpm >= 10.0.0` (`pnpm@10.13.1`)
- Rust `>= 1.88` (`stable-x86_64-pc-windows-msvc`) + Microsoft C++ Build Tools

```powershell
pnpm.cmd install --frozen-lockfile
pnpm.cmd dev          # Web prototype (synthetic Sample Space)
pnpm.cmd dev:tauri    # Native Tauri desktop app (read-only default features)
```

---

## 3. Contribution Workflow

1. **Search first**: Check existing issues and [`docs/MILESTONES.md`](./docs/MILESTONES.md) to ensure your work aligns with the current milestone order (`0.1.0 Preview` → `M4B` → `M4C` → `M5` → `M6`).
2. **Discuss large changes early**: Small bug fixes, accessibility improvements, translations, and deterministic tests can be submitted directly as PRs. Larger architectural changes, IPC changes, or cleanup rules should start with a design issue.
3. **Keep PRs focused**: One logical change per pull request. Avoid unrelated repo-wide reformatting.
4. **Localization & Accessibility**: User-facing strings must keep English (`en`) and Simplified Chinese (`zh`) in sync in [`apps/desktop/src/lib/i18n.ts`](./apps/desktop/src/lib/i18n.ts), maintain WCAG AA contrast in both dark and light themes, respect `prefers-reduced-motion`, and remain keyboard operable.
5. **Privacy Hygiene**: Sanitize all screenshots, fixtures, and logs before committing—never include personal usernames, private directory listings, or `.db`/`.sqlite` files.

---

## 4. Contributing Cleanup Rules (`rules/`)

Cleanup rules are **safety-critical code**, not ordinary data. Every rule PR under [`rules/`](./rules/README.md) must include:

- A stable `kebab-case` ID, category, and explicit risk classification;
- Narrow, explainable `include` paths and explicit `exclude` paths using only allowlisted environment variables (no `**` or broad trailing `*` wildcards; never target root `AppData`, `LocalAppData`, `UserProfile`, `Documents`, or `Desktop`);
- Explicit flags for `requires_app_closed`, `send_to_recycle_bin`, `contains_user_data`, and `requires_admin`;
- Localized (`zh` + `en`) explanation of ownership and post-cleanup regeneration impact;
- Verified application versions, Windows versions, and primary documentation/source evidence;
- Both **positive fixtures** (must match) and **negative fixtures** (user projects, profiles, or sibling directories that must _not_ match).

---

## 5. Required Quality Gates

Run the full verification suite locally before requesting review:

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

_(Note: On hosts with <= 16 GB RAM, run `pnpm.cmd test` and `cargo` commands sequentially rather than in parallel to avoid exhausting virtual memory commit limits.)_

---

## 6. Licensing & AI-Assisted Contributions

By submitting a contribution, you agree that your work will be licensed under the repository's [MIT License](./LICENSE). Contributors using AI coding assistants remain fully responsible for understanding, testing, verifying licensing provenance, and standing behind every line of submitted code.
