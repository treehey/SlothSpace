//! SlothSpace 本地安全 `stdio` MCP Server（ADR-009）。
//!
//! 仅向用户显式授权的本地外部 Agent 提供只读存储查询与 Draft-only 清理草案投递能力。
//! 整个二进制编译期物理隔离：不依赖 `cleanup-engine`、`tauri` 或任何 Windows 回收站/卸载写适配器。

pub mod config;
pub mod protocol;
pub mod service;

#[cfg(test)]
mod tests {
    use std::fs;
    use std::io::Cursor;
    use std::path::PathBuf;

    use serde_json::{json, Value};

    use crate::config::{parse_cli_args, resolve_config, CliAction, RawCliOptions};
    use crate::protocol::{handle_jsonrpc_message, serve_stdio};
    use crate::service::McpStorageService;

    #[test]
    fn cargo_manifest_enforces_compile_time_zero_write_isolation() {
        let active_lines: String = include_str!("../Cargo.toml")
            .lines()
            .filter(|line| !line.trim_start().starts_with('#'))
            .collect::<Vec<_>>()
            .join("\n");
        assert!(
            !active_lines.contains("cleanup-engine"),
            "slothspace-mcp must never depend on cleanup-engine"
        );
        assert!(
            !active_lines.contains("tauri"),
            "slothspace-mcp must never depend on tauri"
        );
        assert!(
            active_lines.contains("default-features = false"),
            "windows-integration must disable cleanup-adapter in slothspace-mcp"
        );
    }

    #[test]
    fn tool_inventory_never_exposes_destructive_or_shell_tools() {
        let config = resolve_config(RawCliOptions::default()).unwrap();
        let service = McpStorageService::new(config);
        let names: Vec<&str> = service
            .tool_definitions()
            .into_iter()
            .map(|t| t.name)
            .collect();
        let forbidden = [
            "delete",
            "recycle",
            "remove",
            "uninstall",
            "execute",
            "confirm",
            "shell",
            "command",
            "elevate",
            "read_file",
            "write_file",
        ];
        for name in &names {
            for word in forbidden {
                assert!(
                    !name.to_lowercase().contains(word),
                    "forbidden capability token `{word}` found in MCP tool `{name}`"
                );
            }
        }
        assert!(names.contains(&"slothspace_list_authorized_roots"));
        assert!(names.contains(&"slothspace_scan_root"));
        assert!(names.contains(&"slothspace_get_scope"));
        assert!(names.contains(&"slothspace_get_top_consumers"));
        assert!(names.contains(&"slothspace_search_nodes"));
        assert!(names.contains(&"slothspace_explain_rules"));
        assert!(names.contains(&"slothspace_submit_cleanup_draft"));
    }

    #[test]
    fn rejects_relative_traversal_and_unc_roots_fail_closed() {
        for bad in [
            PathBuf::from("relative/dir"),
            PathBuf::from(r"C:\Temp\..\Windows"),
            PathBuf::from(r"\\server\share"),
            PathBuf::from(r"\\?\C:\Windows"),
        ] {
            let result = resolve_config(RawCliOptions {
                allow_roots: vec![bad.clone()],
                ..RawCliOptions::default()
            });
            assert!(result.is_err());

            let bad_inbox = resolve_config(RawCliOptions {
                draft_inbox_dir: Some(bad),
                ..RawCliOptions::default()
            });
            assert!(bad_inbox.is_err());
        }
    }

    #[test]
    fn disable_draft_submit_exposes_strictly_read_only_surface() {
        let CliAction::Run(options) =
            parse_cli_args(["--disable-draft-submit", "--redact-paths"]).unwrap()
        else {
            panic!("expected Run action");
        };
        let config = resolve_config(options).unwrap();
        let service = McpStorageService::new(config);
        let names: Vec<&str> = service
            .tool_definitions()
            .into_iter()
            .map(|t| t.name)
            .collect();
        assert!(!names.contains(&"slothspace_submit_cleanup_draft"));
        assert!(!names.contains(&"slothspace_list_draft_statuses"));
    }

    #[cfg(windows)]
    #[test]
    fn end_to_end_stdio_session_reads_fixture_and_submits_draft_without_mutating_files() {
        let base = std::env::temp_dir().join(format!("slothspace-mcp-e2e-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let scan_root = base.join("workspace");
        let inbox_dir = base.join("inbox");
        let cargo_target = scan_root.join("target");
        fs::create_dir_all(&cargo_target).unwrap();
        fs::write(
            scan_root.join("Cargo.toml"),
            b"[package]\nname = \"demo\"\n",
        )
        .unwrap();
        let artifact = cargo_target.join("big-build.bin");
        fs::write(&artifact, vec![0x5Au8; 32_768]).unwrap();

        let config = resolve_config(RawCliOptions {
            allow_roots: vec![scan_root.clone()],
            redact_paths: true,
            draft_inbox_dir: Some(inbox_dir.clone()),
            disable_draft_submit: false,
        })
        .unwrap();
        let mut service = McpStorageService::new(config);

        // 1. initialize + tools/list via stdio stream
        let init_req = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": { "protocolVersion": "2024-11-05" }
        });
        let list_req = json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/list",
            "params": {}
        });
        let input = format!("{init_req}\n{list_req}\n");
        let mut output = Vec::new();
        serve_stdio(&mut service, Cursor::new(input.as_bytes()), &mut output).unwrap();
        let lines: Vec<Value> = String::from_utf8(output)
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0]["result"]["serverInfo"]["name"], "slothspace-mcp");

        // 2. Reject unknown `path` field in tool call
        let injected = handle_jsonrpc_message(
            &mut service,
            &json!({
                "jsonrpc": "2.0",
                "id": 3,
                "method": "tools/call",
                "params": {
                    "name": "slothspace_scan_root",
                    "arguments": { "rootId": "root-01", "path": "C:\\Windows" }
                }
            })
            .to_string(),
        )
        .unwrap();
        assert_eq!(injected["result"]["isError"], true);

        // 3. Scan authorized root
        let scan_resp = service
            .call_tool("slothspace_scan_root", json!({ "rootId": "root-01" }))
            .unwrap();
        let scan_id = scan_resp["scanId"].as_str().unwrap().to_string();
        assert_eq!(scan_resp["status"], "completed");

        // 4. Top consumers + search + explain rules
        let top = service
            .call_tool(
                "slothspace_get_top_consumers",
                json!({ "scanId": scan_id, "kind": "files", "limit": 5 }),
            )
            .unwrap();
        assert_eq!(top["untrustedFilesystemData"], true);
        let top_node_id = top["items"][0]["nodeId"].as_str().unwrap().to_string();
        assert_eq!(top["items"][0]["name"], "big-build.bin");

        let explained = service
            .call_tool(
                "slothspace_explain_rules",
                json!({ "scanId": scan_id, "nodeId": top_node_id }),
            )
            .unwrap();
        assert_eq!(explained["informOnly"], true);
        assert_eq!(explained["reclaimableGuarantee"], false);
        assert_eq!(explained["spaceGuard"]["protected"], false);

        // 5. Submit Draft-only proposal
        let submitted = service
            .call_tool(
                "slothspace_submit_cleanup_draft",
                json!({
                    "scanId": scan_id,
                    "title": "Review Cargo build output",
                    "summary": "Can be regenerated with cargo build.",
                    "sourceAgent": "antigravity-test",
                    "items": [{
                        "nodeId": top_node_id,
                        "reason": "Large regenerable build artifact",
                        "evidenceTags": ["cargo-target"]
                    }]
                }),
            )
            .unwrap();
        assert_eq!(submitted["executed"], false);
        assert_eq!(submitted["status"], "pending-user-review");
        assert_eq!(submitted["acceptedItemCount"], 1);
        let draft_id = submitted["draftId"].as_str().unwrap().to_string();

        // 6. Verify file was NEVER touched and inbox persisted valid proposal
        assert_eq!(fs::read(&artifact).unwrap().len(), 32_768);
        let statuses = service
            .call_tool(
                "slothspace_list_draft_statuses",
                json!({ "draftId": draft_id }),
            )
            .unwrap();
        assert_eq!(statuses["drafts"][0]["status"], "pending-user-review");

        let _ = fs::remove_dir_all(&base);
    }
}
