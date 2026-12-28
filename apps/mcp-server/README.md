# SlothSpace Local Safe MCP Server (`slothspace-mcp`)

A local-only, on-demand `stdio` [Model Context Protocol (MCP)](https://modelcontextprotocol.io/) server governed by [ADR-009](../../docs/adr/009-local-safe-mcp-server.md).

## Safety Guarantees

- **Zero Destructive Execution**: Compiled with `#![forbid(unsafe_code)]` and zero dependency on `cleanup-engine`, `tauri`, or the Windows Recycle Bin / uninstall adapters.
- **Explicit Root Allowlist**: Only scans directories explicitly passed via `--allow-root <LOCAL_DIR>` and anchored through `no-follow` handle & `FileIdentity` validation. Rejects relative paths, `..`, UNC, device paths, and symlink/junction roots.
- **No Network Ports / No Background Daemon**: Communicates strictly over local `stdio` JSON-RPC 2.0 and exits immediately when the host agent closes stdin.
- **Draft-Only Collaboration**: `slothspace_submit_cleanup_draft` writes a bounded, sanitized proposal (`<= 64` items, `<= 64 KiB`, max `16` pending drafts) to SlothSpace's local Draft Inbox without modifying any user files. Every real preview, `Space Guard` check, human confirmation, Recycle Bin move, and SQLite audit remains inside **SlothSpace Desktop**.

## Build

```powershell
cargo build --release -p slothspace-mcp
```

## Example MCP Client Configuration

For Codex, Antigravity, Claude Code, or any standard local `stdio` MCP client:

```json
{
  "mcpServers": {
    "slothspace": {
      "command": "D:/path/to/slothspace-mcp.exe",
      "args": ["--allow-root", "D:\\Projects", "--redact-paths"]
    }
  }
}
```

Pass `--disable-draft-submit` to expose a strictly read-only tool surface (disabling `slothspace_submit_cleanup_draft`).
