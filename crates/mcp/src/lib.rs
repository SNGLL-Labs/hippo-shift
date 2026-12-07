//! MCP stdio bridge. It never touches project files directly: every tool call
//! goes to the app's authenticated loopback API, which owns roots and approvals.

#![forbid(unsafe_code)]

use std::time::Duration;

use forge_platform::AppPaths;
use serde_json::{Value, json};
use thiserror::Error;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

const KEYRING_SERVICE: &str = "hipposhift";
const KEYRING_ACCOUNT: &str = "mcp";
const ENDPOINT_FILE: &str = "mcp.json";
const PROTOCOL_VERSION: &str = "2024-11-05";

#[derive(Debug, Error)]
pub enum McpError {
    #[error("Hippo Shift is not running: {0}")]
    AppUnavailable(String),
    #[error("the MCP endpoint is not available: {0}")]
    Endpoint(String),
    #[error("the MCP token is not available: {0}")]
    Token(String),
    #[error("MCP protocol error: {0}")]
    Protocol(String),
    #[error("request failed: {0}")]
    Request(String),
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
}

#[derive(Debug, Clone, serde::Deserialize)]
pub struct Endpoint {
    pub port: u16,
    pub pid: u32,
    #[serde(default)]
    pub token_file: Option<String>,
}

pub fn read_token(endpoint: &Endpoint) -> Result<String, McpError> {
    let entry = keyring::Entry::new(KEYRING_SERVICE, KEYRING_ACCOUNT)
        .map_err(|error| McpError::Token(error.to_string()));
    if let Ok(entry) = entry {
        if let Ok(token) = entry.get_password() {
            if !token.trim().is_empty() {
                return Ok(token);
            }
        }
    }
    if let Some(path) = &endpoint.token_file {
        let token = std::fs::read_to_string(path).map_err(|error| {
            McpError::Token(format!("cannot read the protected token file: {error}"))
        })?;
        if !token.trim().is_empty() {
            return Ok(token.trim().to_string());
        }
    }
    Err(McpError::Token(
        "no keyring entry or protected token file was found".into(),
    ))
}

pub fn read_endpoint() -> Result<Endpoint, McpError> {
    let paths = AppPaths::resolve().map_err(|error| McpError::Endpoint(error.to_string()))?;
    let path = paths.data_dir.join(ENDPOINT_FILE);
    let text = std::fs::read_to_string(&path)
        .map_err(|error| McpError::AppUnavailable(format!("{}: {error}", path.display())))?;
    serde_json::from_str(&text).map_err(|error| McpError::Endpoint(error.to_string()))
}

async fn post(
    endpoint: &Endpoint,
    token: &str,
    method: &str,
    params: Value,
) -> Result<Value, McpError> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(330))
        .build()
        .map_err(|error| McpError::Request(error.to_string()))?;
    let response = client
        .post(format!("http://127.0.0.1:{}/rpc", endpoint.port))
        .bearer_auth(token)
        .json(&json!({ "method": method, "params": params }))
        .send()
        .await
        .map_err(|error| McpError::AppUnavailable(error.to_string()))?;
    let status = response.status();
    let body: Value = response
        .json()
        .await
        .map_err(|error| McpError::Request(format!("{status}: {error}")))?;
    if body.get("ok").and_then(Value::as_bool) == Some(true) {
        Ok(body.get("result").cloned().unwrap_or(Value::Null))
    } else {
        Err(McpError::Request(
            body.get("error")
                .and_then(Value::as_str)
                .unwrap_or("the app refused the request")
                .to_string(),
        ))
    }
}

pub fn tools() -> Value {
    json!([
        {
            "name": "list_projects",
            "description": "List the Laravel projects registered in Hippo Shift.",
            "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false }
        },
        {
            "name": "list_files",
            "description": "List files under a registered project, relative to its root.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "project_id": { "type": "string" },
                    "path": { "type": "string", "description": "Relative folder; defaults to the root." }
                },
                "required": ["project_id"],
                "additionalProperties": false
            }
        },
        {
            "name": "read_file",
            "description": "Read a UTF-8 file inside a registered project. Files are limited to 256 KiB.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "project_id": { "type": "string" },
                    "path": { "type": "string" }
                },
                "required": ["project_id", "path"],
                "additionalProperties": false
            }
        },
        {
            "name": "write_file",
            "description": "Write a UTF-8 file inside a registered project. The app pauses up to 5 minutes for the user to approve the exact path and content hash in Settings > Approvals.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "project_id": { "type": "string" },
                    "path": { "type": "string" },
                    "content": { "type": "string" }
                },
                "required": ["project_id", "path", "content"],
                "additionalProperties": false
            }
        },
        {
            "name": "list_skills",
            "description": "List skills in the local library.",
            "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false }
        },
        {
            "name": "read_skill",
            "description": "Read the SKILL.md instructions of an installed skill.",
            "inputSchema": {
                "type": "object",
                "properties": { "skill_id": { "type": "string" } },
                "required": ["skill_id"],
                "additionalProperties": false
            }
        }
    ])
}

fn argument<'a>(args: &'a Value, key: &str) -> Result<&'a str, McpError> {
    args.get(key)
        .and_then(Value::as_str)
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| McpError::Protocol(format!("missing argument: {key}")))
}

async fn call_tool(name: &str, arguments: Value) -> Result<Value, McpError> {
    let endpoint = read_endpoint()?;
    let token = read_token(&endpoint)?;
    let (method, params) = match name {
        "list_projects" => ("projects.list", json!({})),
        "list_files" => (
            "project.list",
            json!({
                "project_id": argument(&arguments, "project_id")?,
                "path": arguments.get("path").and_then(Value::as_str).unwrap_or(""),
            }),
        ),
        "read_file" => (
            "project.read",
            json!({
                "project_id": argument(&arguments, "project_id")?,
                "path": argument(&arguments, "path")?,
            }),
        ),
        "write_file" => (
            "project.write",
            json!({
                "project_id": argument(&arguments, "project_id")?,
                "path": argument(&arguments, "path")?,
                "content": argument(&arguments, "content")?,
            }),
        ),
        "list_skills" => ("skills.list", json!({})),
        "read_skill" => (
            "skill.read",
            json!({ "skill_id": argument(&arguments, "skill_id")? }),
        ),
        other => {
            return Err(McpError::Protocol(format!("unknown tool: {other}")));
        }
    };
    post(&endpoint, &token, method, params).await
}

fn response(id: Value, result: Result<Value, McpError>) -> Value {
    match result {
        Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
        Err(McpError::Protocol(message)) => json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": { "code": -32602, "message": message }
        }),
        Err(error) => json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": { "code": -32000, "message": error.to_string() }
        }),
    }
}

async fn handle(message: Value) -> Option<Value> {
    let method = message.get("method")?.as_str()?;
    let id = message.get("id").cloned()?;
    let result = match method {
        "initialize" => Ok(json!({
            "protocolVersion": PROTOCOL_VERSION,
            "capabilities": { "tools": { "listChanged": false } },
            "serverInfo": { "name": "hipposhift", "version": env!("CARGO_PKG_VERSION") }
        })),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": tools() })),
        "tools/call" => {
            let params = message.get("params").cloned().unwrap_or(Value::Null);
            let Some(name) = params.get("name").and_then(Value::as_str) else {
                return Some(response(
                    id,
                    Err(McpError::Protocol("missing tool name".into())),
                ));
            };
            let arguments = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            match call_tool(name, arguments).await {
                Ok(value) => {
                    let text = serde_json::to_string_pretty(&value)
                        .unwrap_or_else(|error| format!("cannot render result: {error}"));
                    Ok(json!({ "content": [{ "type": "text", "text": text }], "isError": false }))
                }
                Err(error) => Ok(json!({
                    "content": [{ "type": "text", "text": error.to_string() }],
                    "isError": true
                })),
            }
        }
        other => Err(McpError::Protocol(format!("unknown method: {other}"))),
    };
    Some(response(id, result))
}

pub async fn run_stdio() -> Result<(), McpError> {
    // Fail early with a clear message on stderr, before a client starts a
    // conversation it cannot use.
    let _ = read_endpoint()?;
    let stdin = tokio::io::stdin();
    let mut reader = BufReader::new(stdin).lines();
    let mut stdout = tokio::io::stdout();
    while let Some(line) = reader.next_line().await? {
        if line.trim().is_empty() {
            continue;
        }
        let message: Value = match serde_json::from_str(&line) {
            Ok(message) => message,
            Err(error) => {
                let body = json!({
                    "jsonrpc": "2.0",
                    "id": Value::Null,
                    "error": { "code": -32700, "message": format!("parse error: {error}") }
                });
                stdout.write_all(format!("{body}\n").as_bytes()).await?;
                stdout.flush().await?;
                continue;
            }
        };
        if let Some(body) = handle(message).await {
            stdout.write_all(format!("{body}\n").as_bytes()).await?;
            stdout.flush().await?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exposes_the_expected_tools() {
        let tools = tools();
        let names = tools
            .as_array()
            .expect("tools")
            .iter()
            .filter_map(|tool| tool.get("name").and_then(Value::as_str))
            .collect::<Vec<_>>();
        assert!(names.contains(&"list_projects"));
        assert!(names.contains(&"write_file"));
        assert_eq!(names.len(), 6);
    }

    #[test]
    fn requires_arguments() {
        assert!(argument(&json!({}), "project_id").is_err());
        assert!(argument(&json!({"project_id": "  "}), "project_id").is_err());
        assert_eq!(
            argument(&json!({"project_id": "p1"}), "project_id").expect("arg"),
            "p1"
        );
    }
}
