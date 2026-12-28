//! MCP server (Model Context Protocol, JSON-RPC 2.0, protocol 2025-06-18), hand-rolled: only
//! the `tools` capability. Transports: stdio (`metrial mcp`, actor `cli`) and Streamable HTTP
//! (`POST /mcp`, bearer API token, actor `mcp:<token name>`).

mod http;
mod stdio;
mod tools;

pub use http::{handle as http_handler, no_stream};
pub use stdio::serve as serve_stdio;

use serde_json::{Value, json};

use crate::core::{Actor, Core, CoreError};

pub const PROTOCOL_VERSION: &str = "2025-06-18";
/// Older versions we can speak as well (the tool subset did not change).
const SUPPORTED_VERSIONS: &[&str] = &[PROTOCOL_VERSION, "2025-03-26", "2024-11-05"];

const PARSE_ERROR: i64 = -32700;
const INVALID_REQUEST: i64 = -32600;
const METHOD_NOT_FOUND: i64 = -32601;
const INVALID_PARAMS: i64 = -32602;

const INSTRUCTIONS: &str = "metrial is a hosting control panel. Projects are sites \
(one Linux user each) of customers on plans. Tools mirror the `metrial <noun> <verb>` CLI. \
Destructive tools require confirm: true. Every write is recorded in the action log \
(action_list).";

fn error(id: Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

fn result(id: Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

/// Response to a line/body that is not JSON.
pub fn parse_error() -> Value {
    error(Value::Null, PARSE_ERROR, "parse error")
}

/// Handles one JSON-RPC message. Returns `None` for notifications and responses, which get
/// no answer.
pub async fn handle(core: &Core, actor: &Actor, msg: Value) -> Option<Value> {
    let Some(obj) = msg.as_object() else {
        return Some(error(
            Value::Null,
            INVALID_REQUEST,
            "expected a JSON-RPC object",
        ));
    };
    let id = obj.get("id").cloned();
    let method = obj.get("method").and_then(Value::as_str);
    if obj.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
        return Some(error(
            id.unwrap_or(Value::Null),
            INVALID_REQUEST,
            "jsonrpc must be \"2.0\"",
        ));
    }
    let (Some(id), Some(method)) = (id, method) else {
        // Notifications (no id) and client responses (no method) are accepted silently.
        return None;
    };
    let params = obj.get("params").cloned().unwrap_or(Value::Null);
    Some(match method {
        "initialize" => result(id, initialize(&params)),
        "ping" => result(id, json!({})),
        "tools/list" => {
            // A customer or staff token lists only the tools it may call.
            let tools: Vec<Value> = tools::all()
                .into_iter()
                .filter(|t| tools::policy::allowed(actor, t.name))
                .map(|mut tool| {
                    if !actor.is_admin() && tool.name == "project_create" {
                        tool.params.retain(|(name, _, _)| *name != "admin_only");
                    }
                    tool.describe()
                })
                .collect();
            result(id, json!({ "tools": tools }))
        }
        "tools/call" => {
            let Some(name) = params.get("name").and_then(Value::as_str) else {
                return Some(error(id, INVALID_PARAMS, "missing tool name"));
            };
            let args = params.get("arguments").cloned().unwrap_or(Value::Null);
            match tools::call(core, actor, name, args).await {
                None => error(id, INVALID_PARAMS, &format!("unknown tool: {name}")),
                // Over stdio the caller is on the server's shell anyway.
                Some(outcome) => result(id, tool_result(outcome, *actor == Actor::Cli)),
            }
        }
        _ => error(id, METHOD_NOT_FOUND, &format!("method not found: {method}")),
    })
}

fn initialize(params: &Value) -> Value {
    let requested = params.get("protocolVersion").and_then(Value::as_str);
    let version = requested
        .filter(|v| SUPPORTED_VERSIONS.contains(v))
        .unwrap_or(PROTOCOL_VERSION);
    json!({
        "protocolVersion": version,
        "capabilities": { "tools": { "listChanged": false } },
        "serverInfo": { "name": "metrial", "title": "metrial", "version": env!("CARGO_PKG_VERSION") },
        "instructions": INSTRUCTIONS,
    })
}

/// Tool errors are results with `isError: true`, so the model sees the message.
fn tool_result(outcome: Result<Value, CoreError>, reveal_internal: bool) -> Value {
    match outcome {
        Ok(value) => {
            let structured = match value {
                Value::Object(_) => value,
                Value::Array(_) => json!({ "items": value }),
                other => json!({ "result": other }),
            };
            json!({
                "content": [{ "type": "text", "text": structured.to_string() }],
                "structuredContent": structured,
                "isError": false,
            })
        }
        Err(e) => {
            let text = match &e {
                CoreError::Internal(m) if reveal_internal => m.clone(),
                // Internal details stay in the server log.
                CoreError::Internal(m) => {
                    eprintln!("mcp: internal error: {m}");
                    "internal error".to_string()
                }
                other => other.to_string(),
            };
            // `{ error, code, field?, limit? }`, the same shape as HTTP API errors.
            let mut structured = json!(e.code());
            structured["error"] = json!(text);
            json!({
                "content": [{ "type": "text", "text": text }],
                "structuredContent": structured,
                "isError": true,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn core() -> Core {
        let db = sqlx::postgres::PgPoolOptions::new()
            .connect_lazy("postgres://nobody@127.0.0.1:1/none")
            .unwrap();
        Core::new(db, Arc::new(crate::hosting::HostingConfig::dev()))
    }

    async fn call(msg: Value) -> Option<Value> {
        handle(&core(), &Actor::Cli, msg).await
    }

    #[tokio::test]
    async fn initialize_negotiates_the_version() {
        let r = call(json!({"jsonrpc":"2.0","id":1,"method":"initialize",
            "params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"t","version":"1"}}}))
        .await
        .unwrap();
        assert_eq!(r["id"], 1);
        assert_eq!(r["result"]["protocolVersion"], "2025-06-18");
        assert!(r["result"]["capabilities"]["tools"].is_object());
        assert_eq!(r["result"]["serverInfo"]["name"], "metrial");
        let r = call(json!({"jsonrpc":"2.0","id":"a","method":"initialize","params":{"protocolVersion":"1999-01-01"}}))
            .await
            .unwrap();
        assert_eq!(r["result"]["protocolVersion"], PROTOCOL_VERSION);
        let r = call(json!({"jsonrpc":"2.0","id":2,"method":"initialize","params":{"protocolVersion":"2025-03-26"}}))
            .await
            .unwrap();
        assert_eq!(r["result"]["protocolVersion"], "2025-03-26");
    }

    #[tokio::test]
    async fn notifications_get_no_answer() {
        assert!(
            call(json!({"jsonrpc":"2.0","method":"notifications/initialized"}))
                .await
                .is_none()
        );
        assert!(
            call(json!({"jsonrpc":"2.0","id":3,"result":{}}))
                .await
                .is_none()
        );
    }

    #[tokio::test]
    async fn lists_tools_with_schemas() {
        let r = call(json!({"jsonrpc":"2.0","id":1,"method":"tools/list"}))
            .await
            .unwrap();
        let tools = r["result"]["tools"].as_array().unwrap();
        let remove = tools
            .iter()
            .find(|t| t["name"] == "project_remove")
            .unwrap();
        assert_eq!(remove["annotations"]["destructiveHint"], true);
        assert!(
            remove["inputSchema"]["required"]
                .as_array()
                .unwrap()
                .contains(&json!("confirm"))
        );
        let list = tools.iter().find(|t| t["name"] == "plan_list").unwrap();
        assert_eq!(list["annotations"]["readOnlyHint"], true);
    }

    #[tokio::test]
    async fn errors() {
        let r = call(json!({"jsonrpc":"2.0","id":1,"method":"nope"}))
            .await
            .unwrap();
        assert_eq!(r["error"]["code"], METHOD_NOT_FOUND);
        let r = call(json!({"jsonrpc":"1.0","id":1,"method":"ping"}))
            .await
            .unwrap();
        assert_eq!(r["error"]["code"], INVALID_REQUEST);
        let r = call(json!([1, 2])).await.unwrap();
        assert_eq!(r["error"]["code"], INVALID_REQUEST);
        let r =
            call(json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"nope"}}))
                .await
                .unwrap();
        assert_eq!(r["error"]["code"], INVALID_PARAMS);
        let r = call(json!({"jsonrpc":"2.0","id":1,"method":"ping"}))
            .await
            .unwrap();
        assert_eq!(r["result"], json!({}));
    }

    #[tokio::test]
    async fn destructive_call_without_confirm_is_a_tool_error() {
        let r = call(json!({"jsonrpc":"2.0","id":7,"method":"tools/call",
            "params":{"name":"project_remove","arguments":{"project":"a.test"}}}))
        .await
        .unwrap();
        assert_eq!(r["result"]["isError"], true);
        let text = r["result"]["content"][0]["text"].as_str().unwrap();
        assert!(text.contains("confirm: true"), "{text}");
    }

    #[test]
    fn results_are_structured() {
        let r = tool_result(Ok(json!([1])), false);
        assert_eq!(r["structuredContent"], json!({ "items": [1] }));
        assert_eq!(r["content"][0]["type"], "text");
        let r = tool_result(Err(CoreError::not_found("subscription")), false);
        assert_eq!(r["content"][0]["text"], "project not found");
        assert_eq!(
            r["structuredContent"],
            json!({ "error": "project not found", "code": "subscription_not_found" })
        );
        let r = tool_result(Err(CoreError::Internal("secret path".into())), false);
        assert_eq!(r["content"][0]["text"], "internal error");
        let r = tool_result(Err(CoreError::Internal("secret path".into())), true);
        assert_eq!(r["content"][0]["text"], "secret path");
    }
}
