//! 极简、可审计的 MCP JSON-RPC 2.0 `stdio` 协议分发器（零外部网络/异步依赖）。

use std::io::{self, BufRead, Write};

use serde::Deserialize;
use serde_json::{json, Value};

use crate::service::McpStorageService;

/// 单条 JSON-RPC 输入行最大字节上限（512 KiB，防内存耗尽）。
pub const MAX_JSONRPC_LINE_BYTES: usize = 512 * 1024;
/// 默认协商协议版本。
const DEFAULT_MCP_PROTOCOL_VERSION: &str = "2024-11-05";

#[derive(Debug, Deserialize)]
struct JsonRpcRequest {
    jsonrpc: String,
    #[serde(default)]
    id: Option<Value>,
    method: String,
    #[serde(default)]
    params: Value,
}

/// 从 `reader` 逐行读取 MCP JSON-RPC 2.0 消息并将响应写入 `writer`，直到 EOF。
pub fn serve_stdio<R: BufRead, W: Write>(
    service: &mut McpStorageService,
    mut reader: R,
    mut writer: W,
) -> io::Result<()> {
    let mut line = String::new();
    loop {
        line.clear();
        let bytes_read = read_bounded_line(&mut reader, &mut line, MAX_JSONRPC_LINE_BYTES)?;
        if bytes_read == 0 {
            break;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(response) = handle_jsonrpc_message(service, trimmed) {
            let encoded = serde_json::to_string(&response).map_err(io::Error::other)?;
            writer.write_all(encoded.as_bytes())?;
            writer.write_all(b"\n")?;
            writer.flush()?;
        }
    }
    Ok(())
}

fn read_bounded_line<R: BufRead>(
    reader: &mut R,
    out: &mut String,
    max_bytes: usize,
) -> io::Result<usize> {
    let mut total = 0_usize;
    loop {
        let available = reader.fill_buf()?;
        if available.is_empty() {
            return Ok(total);
        }
        if let Some(pos) = available.iter().position(|&b| b == b'\n') {
            let chunk_len = pos + 1;
            let chunk = &available[..chunk_len];
            total = total.saturating_add(chunk_len);
            if total > max_bytes {
                reader.consume(chunk_len);
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "JSON-RPC request line exceeds 512 KiB limit",
                ));
            }
            let text = std::str::from_utf8(chunk)
                .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "invalid UTF-8 frame"))?;
            out.push_str(text);
            reader.consume(chunk_len);
            return Ok(total);
        }
        let len = available.len();
        total = total.saturating_add(len);
        if total > max_bytes {
            reader.consume(len);
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "JSON-RPC request line exceeds 512 KiB limit",
            ));
        }
        let text = std::str::from_utf8(available)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "invalid UTF-8 frame"))?;
        out.push_str(text);
        reader.consume(len);
    }
}

/// 处理单条 JSON-RPC 2.0 文本消息；通知类消息返回 `None`。
pub fn handle_jsonrpc_message(service: &mut McpStorageService, raw: &str) -> Option<Value> {
    let request: JsonRpcRequest = match serde_json::from_str(raw) {
        Ok(req) => req,
        Err(error) => {
            return Some(jsonrpc_error(
                Value::Null,
                -32700,
                &format!("Parse error: {error}"),
            ));
        }
    };

    if request.jsonrpc != "2.0" {
        return request
            .id
            .map(|id| jsonrpc_error(id, -32600, "Invalid Request: jsonrpc must be \"2.0\""));
    }

    // 通知（无 id）按 JSON-RPC 2.0 规范静默处理不返回响应。
    let id = request.id?;

    match request.method.as_str() {
        "initialize" => {
            let negotiated = request
                .params
                .get("protocolVersion")
                .and_then(Value::as_str)
                .filter(|version| matches!(*version, "2024-11-05" | "2025-03-26" | "2025-06-18"))
                .unwrap_or(DEFAULT_MCP_PROTOCOL_VERSION);
            Some(jsonrpc_ok(
                id,
                json!({
                    "protocolVersion": negotiated,
                    "capabilities": {
                        "tools": {
                            "listChanged": false
                        }
                    },
                    "serverInfo": {
                        "name": "slothspace-mcp",
                        "version": env!("CARGO_PKG_VERSION"),
                    },
                    "instructions": "SlothSpace Local Safe MCP Server (ADR-009). Read-only storage metadata queries under user-authorized roots, plus optional Draft-only cleanup proposals reviewed manually in SlothSpace Desktop. Never executes deletions, uninstalls, or shell commands."
                }),
            ))
        }
        "ping" => Some(jsonrpc_ok(id, json!({}))),
        "tools/list" => Some(jsonrpc_ok(
            id,
            json!({
                "tools": service.tool_definitions()
            }),
        )),
        "tools/call" => {
            let Some(name) = request.params.get("name").and_then(Value::as_str) else {
                return Some(jsonrpc_error(
                    id,
                    -32602,
                    "Invalid params: missing tool name",
                ));
            };
            let arguments = request
                .params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            match service.call_tool(name, arguments) {
                Ok(payload) => {
                    let text = serde_json::to_string_pretty(&payload)
                        .unwrap_or_else(|_| payload.to_string());
                    Some(jsonrpc_ok(
                        id,
                        json!({
                            "content": [{ "type": "text", "text": text }],
                            "structuredContent": payload,
                            "isError": false
                        }),
                    ))
                }
                Err(error) => {
                    let payload = json!({
                        "errorCode": error.code,
                        "message": error.message,
                    });
                    let text = serde_json::to_string(&payload).unwrap_or(error.message);
                    Some(jsonrpc_ok(
                        id,
                        json!({
                            "content": [{ "type": "text", "text": text }],
                            "isError": true
                        }),
                    ))
                }
            }
        }
        other => Some(jsonrpc_error(
            id,
            -32601,
            &format!("Method not found: {other}"),
        )),
    }
}

fn jsonrpc_ok(id: Value, result: Value) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "result": result,
    })
}

fn jsonrpc_error(id: Value, code: i32, message: &str) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": {
            "code": code,
            "message": message,
        }
    })
}
