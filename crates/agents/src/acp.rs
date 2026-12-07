use std::{path::Path, process::Stdio, time::Duration};

use serde_json::{Value, json};
use tokio::sync::mpsc::UnboundedSender;
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    process::{Child, ChildStdin, ChildStdout},
};

use forge_core::{CoreError, Result};

const PROMPT_TIMEOUT_SECS: u64 = 600;

#[derive(Debug, Clone)]
pub struct Handshake {
    pub protocol_version: i64,
    pub agent_name: Option<String>,
    pub auth_required: bool,
}

/// One ACP session over a child process. The process is killed when the client
/// is dropped.
pub struct AcpClient {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    next_id: i64,
}

impl AcpClient {
    pub async fn start(program: &str, args: &[String], cwd: &Path) -> Result<Self> {
        if !cwd.exists() {
            return Err(CoreError::Invalid(format!(
                "agent working directory does not exist: {}",
                cwd.display()
            )));
        }

        let mut command = tokio::process::Command::new(program);
        command
            .args(args)
            .current_dir(cwd)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);

        let mut child = command
            .spawn()
            .map_err(|error| CoreError::Other(format!("starting agent {program}: {error}")))?;

        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| CoreError::Other("agent stdin is unavailable".into()))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| CoreError::Other("agent stdout is unavailable".into()))?;

        if let Some(stderr) = child.stderr.take() {
            tokio::spawn(async move {
                let mut lines = BufReader::new(stderr).lines();
                while let Ok(Some(_line)) = lines.next_line().await {}
            });
        }

        Ok(Self {
            child,
            stdin,
            stdout: BufReader::new(stdout),
            next_id: 1,
        })
    }

    async fn send(&mut self, message: &Value) -> Result<()> {
        let mut line = serde_json::to_string(message)
            .map_err(|error| CoreError::Other(format!("encoding ACP message: {error}")))?;
        line.push('\n');
        self.stdin
            .write_all(line.as_bytes())
            .await
            .map_err(|error| CoreError::Other(format!("writing to agent: {error}")))?;
        self.stdin
            .flush()
            .await
            .map_err(|error| CoreError::Other(format!("flushing to agent: {error}")))?;
        Ok(())
    }

    async fn read_message(&mut self, timeout_secs: u64) -> Result<Value> {
        let mut line = String::new();
        let read = tokio::time::timeout(
            Duration::from_secs(timeout_secs),
            self.stdout.read_line(&mut line),
        )
        .await
        .map_err(|_| CoreError::Other("agent did not respond in time".into()))?
        .map_err(|error| CoreError::Other(format!("reading agent output: {error}")))?;

        if read == 0 {
            return Err(CoreError::Other("agent closed the connection".into()));
        }

        serde_json::from_str(line.trim())
            .map_err(|error| CoreError::Other(format!("agent sent invalid JSON-RPC: {error}")))
    }

    async fn request_inner(
        &mut self,
        method: &str,
        params: Value,
        sink: Option<&UnboundedSender<String>>,
        timeout_secs: u64,
    ) -> Result<(Value, String)> {
        let id = self.next_id;
        self.next_id += 1;

        self.send(&json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params,
        }))
        .await?;

        let mut collected = String::new();

        loop {
            let message = self.read_message(timeout_secs).await?;

            if message.get("id").and_then(Value::as_i64) == Some(id)
                && message.get("method").is_none()
            {
                if let Some(error) = message.get("error") {
                    return Err(CoreError::Other(format!("ACP {method} failed: {error}")));
                }
                return Ok((
                    message.get("result").cloned().unwrap_or(Value::Null),
                    collected,
                ));
            }

            if let Some(text) = update_text(&message) {
                collected.push_str(&text);
                if let Some(sender) = sink {
                    let _ = sender.send(text);
                }
                continue;
            }

            self.answer_agent_request(&message).await?;
        }
    }

    async fn answer_agent_request(&mut self, message: &Value) -> Result<()> {
        let Some(method) = message.get("method").and_then(Value::as_str) else {
            return Ok(());
        };
        let Some(id) = message.get("id").cloned() else {
            return Ok(());
        };

        let response = if method == "session/request_permission" {
            // Deny by default. Capabilities are granted by the UI, never by the agent.
            json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": { "outcome": { "outcome": "cancelled" } }
            })
        } else {
            json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": { "code": -32601, "message": "method not supported by Laravel Forge AI" }
            })
        };

        self.send(&response).await
    }

    pub async fn handshake(&mut self) -> Result<Handshake> {
        let (result, _) = self
            .request_inner(
                "initialize",
                json!({
                    "protocolVersion": 1,
                    "clientCapabilities": {
                        "fs": { "readTextFile": false, "writeTextFile": false },
                        "terminal": false
                    }
                }),
                None,
                15,
            )
            .await?;

        let protocol_version = result
            .get("protocolVersion")
            .and_then(Value::as_i64)
            .unwrap_or(0);

        if protocol_version != 1 {
            return Err(CoreError::Unsupported(format!(
                "agent speaks ACP protocol version {protocol_version}, expected 1"
            )));
        }

        let agent_name = result
            .get("agentInfo")
            .and_then(|info| info.get("name"))
            .and_then(Value::as_str)
            .map(ToString::to_string);

        let auth_required = result
            .get("authMethods")
            .and_then(Value::as_array)
            .map(|methods| !methods.is_empty())
            .unwrap_or(false);

        Ok(Handshake {
            protocol_version,
            agent_name,
            auth_required,
        })
    }

    pub async fn new_session(&mut self, cwd: &Path) -> Result<String> {
        let (result, _) = self
            .request_inner(
                "session/new",
                json!({
                    "cwd": cwd.to_string_lossy(),
                    "mcpServers": [],
                }),
                None,
                30,
            )
            .await?;

        result
            .get("sessionId")
            .and_then(Value::as_str)
            .map(ToString::to_string)
            .ok_or_else(|| CoreError::Other("agent did not return a sessionId".into()))
    }

    /// Attempts to resume a session previously created by this agent. ACP
    /// agents differ in whether they expose `session/load` or `session/resume`;
    /// both are tried before the caller falls back to a new session.
    pub async fn resume_session(&mut self, session_id: &str, cwd: &Path) -> Result<()> {
        let params = json!({
            "sessionId": session_id,
            "cwd": cwd.to_string_lossy(),
            "mcpServers": [],
        });
        if self
            .request_inner("session/load", params.clone(), None, 30)
            .await
            .is_ok()
        {
            return Ok(());
        }
        self.request_inner("session/resume", params, None, 30)
            .await
            .map(|_| ())
    }

    pub async fn prompt(
        &mut self,
        session_id: &str,
        text: &str,
        sink: Option<UnboundedSender<String>>,
    ) -> Result<(String, String)> {
        let (result, collected) = self
            .request_inner(
                "session/prompt",
                json!({
                    "sessionId": session_id,
                    "prompt": [{ "type": "text", "text": text }],
                }),
                sink.as_ref(),
                PROMPT_TIMEOUT_SECS,
            )
            .await?;

        let stop_reason = result
            .get("stopReason")
            .and_then(Value::as_str)
            .unwrap_or("unknown")
            .to_string();

        Ok((collected, stop_reason))
    }

    pub async fn shutdown(mut self) {
        let _ = self.stdin.shutdown().await;
        let _ = self.child.kill().await;
    }
}

/// Extracts assistant text from a `session/update` notification.
pub fn update_text(message: &Value) -> Option<String> {
    if message.get("method").and_then(Value::as_str)? != "session/update" {
        return None;
    }
    let update = message.get("params")?.get("update")?;
    if update.get("sessionUpdate").and_then(Value::as_str)? != "agent_message_chunk" {
        return None;
    }
    let text = update.get("content")?.get("text")?.as_str()?;
    (!text.is_empty()).then(|| text.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_agent_message_chunks() {
        let message = json!({
            "jsonrpc": "2.0",
            "method": "session/update",
            "params": {
                "sessionId": "s1",
                "update": {
                    "sessionUpdate": "agent_message_chunk",
                    "content": { "type": "text", "text": "hello" }
                }
            }
        });
        assert_eq!(update_text(&message).as_deref(), Some("hello"));
    }

    #[test]
    fn ignores_thought_chunks_and_other_notifications() {
        let thought = json!({
            "method": "session/update",
            "params": { "update": { "sessionUpdate": "agent_thought_chunk", "content": { "type": "text", "text": "hmm" } } }
        });
        assert!(update_text(&thought).is_none());

        let other = json!({ "method": "session/update", "params": { "update": {} } });
        assert!(update_text(&other).is_none());
    }
}
