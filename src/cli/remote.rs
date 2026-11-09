//! `metrial remote ...`: the CLI against a panel over HTTP, with an API token instead of
//! database access. It calls the panel's MCP tools (`POST /mcp`), so a customer-scoped token
//! reaches only that customer's subscriptions, exactly like an MCP client.
//!
//! ```text
//! METRIAL_URL=https://panel.example.com METRIAL_TOKEN=mt_... metrial remote tools
//! metrial remote files_ls subscription=example.com path=/ [--json]
//! ```
//! `key=value` arguments: a value that parses as JSON (numbers, `true`, `["a","b"]`) is sent as
//! such, anything else as a string.

use std::time::Duration;

use http_body_util::{BodyExt, Full};
use hyper::body::Bytes;
use hyper_util::{client::legacy::Client, rt::TokioExecutor};
use serde_json::{Map, Value, json};

#[derive(Debug, PartialEq)]
pub struct Remote {
    /// `None`: list the tools.
    pub tool: Option<String>,
    pub args: Map<String, Value>,
    pub json: bool,
}

pub fn parse(words: &[&str]) -> Result<Remote, String> {
    let mut json = false;
    let mut tool = None;
    let mut args = Map::new();
    for w in words {
        if *w == "--json" {
            json = true;
        } else if let Some((k, v)) = w.split_once('=') {
            if tool.is_none() {
                return Err("name the tool before its arguments".into());
            }
            let value = serde_json::from_str(v).unwrap_or_else(|_| Value::String(v.to_string()));
            args.insert(k.to_string(), value);
        } else if tool.is_none() {
            tool = Some(w.to_string());
        } else {
            return Err(format!("unexpected argument {w}; use key=value"));
        }
    }
    let tool = tool.filter(|t| t != "tools");
    Ok(Remote { tool, args, json })
}

async fn post(url: &str, token: &str, body: Value) -> Result<Value, String> {
    let https = hyper_rustls::HttpsConnectorBuilder::new()
        .with_native_roots()
        .map_err(|e| format!("TLS roots: {e}"))?
        .https_or_http()
        .enable_http1()
        .build();
    let client: Client<_, Full<Bytes>> = Client::builder(TokioExecutor::new()).build(https);
    let req = hyper::Request::post(format!("{}/mcp", url.trim_end_matches('/')))
        .header("authorization", format!("Bearer {token}"))
        .header("content-type", "application/json")
        .header("accept", "application/json")
        .body(Full::new(Bytes::from(body.to_string())))
        .map_err(|e| e.to_string())?;
    let res = tokio::time::timeout(Duration::from_secs(120), client.request(req))
        .await
        .map_err(|_| "the panel did not answer in time".to_string())?
        .map_err(|e| format!("cannot reach {url}: {e}"))?;
    let status = res.status();
    let bytes = res
        .into_body()
        .collect()
        .await
        .map_err(|e| e.to_string())?
        .to_bytes();
    if status == hyper::StatusCode::UNAUTHORIZED {
        return Err("the panel rejected the token".into());
    }
    serde_json::from_slice(&bytes).map_err(|_| format!("unexpected answer (HTTP {status})"))
}

/// Returns whether the call succeeded.
pub async fn run(r: Remote) -> bool {
    let (Ok(url), Ok(token)) = (std::env::var("METRIAL_URL"), std::env::var("METRIAL_TOKEN"))
    else {
        eprintln!("error: set METRIAL_URL (the panel address) and METRIAL_TOKEN (an API token)");
        return false;
    };
    let body = match &r.tool {
        None => json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }),
        Some(tool) => json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": { "name": tool, "arguments": Value::Object(r.args.clone()) } }),
    };
    let reply = match post(&url, &token, body).await {
        Ok(v) => v,
        Err(e) => {
            eprintln!("error: {e}");
            return false;
        }
    };
    if let Some(err) = reply.get("error") {
        eprintln!(
            "error: {}",
            err["message"].as_str().unwrap_or("request failed")
        );
        return false;
    }
    let result = &reply["result"];
    if r.tool.is_none() {
        let tools = result["tools"].as_array().cloned().unwrap_or_default();
        if r.json {
            println!("{}", Value::Array(tools));
        } else {
            for t in tools {
                println!(
                    "{:<24} {}",
                    t["name"].as_str().unwrap_or(""),
                    t["description"].as_str().unwrap_or("")
                );
            }
        }
        return true;
    }
    let ok = result["isError"] != Value::Bool(true);
    let structured = &result["structuredContent"];
    if !ok {
        eprintln!(
            "error: {}",
            structured["error"].as_str().unwrap_or("failed")
        );
    } else if r.json {
        println!("{structured}");
    } else {
        println!(
            "{}",
            serde_json::to_string_pretty(structured).unwrap_or_default()
        );
    }
    ok
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_tool_and_arguments() {
        let r = parse(&["files_ls", "subscription=a.test", "path=/", "--json"]).unwrap();
        assert_eq!(r.tool.as_deref(), Some("files_ls"));
        assert_eq!(r.args["subscription"], "a.test");
        assert!(r.json);
        let r = parse(&["cron_show", "id=4"]).unwrap();
        assert_eq!(r.args["id"], 4);
        let r = parse(&["files_rm", "subscription=1", r#"paths=["a","b"]"#]).unwrap();
        assert_eq!(r.args["paths"], json!(["a", "b"]));
        assert_eq!(parse(&["tools"]).unwrap().tool, None);
        assert_eq!(parse(&[]).unwrap().tool, None);
        assert!(parse(&["x=1"]).is_err());
        assert!(parse(&["files_ls", "loose"]).is_err());
    }
}
