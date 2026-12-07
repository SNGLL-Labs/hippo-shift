//! Loopback MCP host. The stdio bridge authenticates with a keyring token and
//! forwards every call here, where project roots, approvals and writes live.

use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use forge_skills::scan_root;
use forge_storage::{Db, models::ProjectRow};
use serde::Serialize;
use serde_json::{Value, json};
use tauri::async_runtime;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

const KEYRING_SERVICE: &str = "hipposhift";
const KEYRING_ACCOUNT: &str = "mcp";
const MAX_HEADER: usize = 64 * 1024;
const MAX_BODY: usize = 1024 * 1024;
const READ_LIMIT: usize = 256 * 1024;
const WRITE_LIMIT: usize = 512 * 1024;
const APPROVAL_SECONDS: u64 = 300;

#[derive(Debug, Clone, Serialize)]
pub struct McpStatus {
    pub enabled: bool,
    pub port: Option<u16>,
    pub endpoint: Option<String>,
    pub command: String,
    pub args: Vec<String>,
    pub message: Option<String>,
    pub claude: Option<String>,
    pub codex: Option<String>,
    pub opencode: Option<String>,
}

pub struct McpHost {
    pub status: McpStatus,
}

impl McpHost {
    pub async fn start(db: Db, paths: forge_platform::AppPaths) -> Arc<Self> {
        let token = hex::encode(rand::random::<[u8; 32]>());
        let entry = match keyring::Entry::new(KEYRING_SERVICE, KEYRING_ACCOUNT) {
            Ok(entry) => entry,
            Err(error) => return Arc::new(Self::disabled(format!("keyring unavailable: {error}"))),
        };
        let _ = entry.set_password(&token);
        let path = paths.data_dir.join("mcp.token");
        if let Err(error) = forge_platform::fsx::atomic_write(&path, token.as_bytes()) {
            return Arc::new(Self::disabled(format!(
                "cannot store the MCP token: {error}"
            )));
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
        }
        let token_file = Some(path);
        let listener = match TcpListener::bind("127.0.0.1:0").await {
            Ok(listener) => listener,
            Err(error) => {
                return Arc::new(Self::disabled(format!("cannot open the MCP port: {error}")));
            }
        };
        let port = match listener.local_addr() {
            Ok(address) => address.port(),
            Err(error) => {
                return Arc::new(Self::disabled(format!("cannot read the MCP port: {error}")));
            }
        };
        let endpoint = paths.data_dir.join("mcp.json");
        let endpoint_body = json!({
            "port": port,
            "pid": std::process::id(),
            "token_file": token_file.map(|path| path.to_string_lossy().to_string()),
        });
        if let Err(error) = forge_platform::fsx::atomic_write(
            &endpoint,
            serde_json::to_vec_pretty(&endpoint_body)
                .unwrap_or_default()
                .as_slice(),
        ) {
            return Arc::new(Self::disabled(format!(
                "cannot write the MCP endpoint: {error}"
            )));
        }

        let server = Arc::new(Self {
            status: status_for(port, &endpoint, None),
        });
        let state = (db, token);
        async_runtime::spawn(async move {
            accept_loop(listener, state).await;
        });
        server
    }

    fn disabled(message: String) -> Self {
        Self {
            status: McpStatus {
                enabled: false,
                port: None,
                endpoint: None,
                command: String::new(),
                args: Vec::new(),
                message: Some(message),
                claude: None,
                codex: None,
                opencode: None,
            },
        }
    }
}

fn sidecar() -> (String, Vec<String>) {
    let executable = std::env::current_exe().unwrap_or_default();
    let name = if cfg!(windows) {
        "hipposhift-mcp.exe"
    } else {
        "hipposhift-mcp"
    };
    if let Some(parent) = executable.parent() {
        let candidate = parent.join(name);
        if candidate.is_file() {
            return (candidate.to_string_lossy().to_string(), Vec::new());
        }
    }
    (
        executable.to_string_lossy().to_string(),
        vec!["--mcp-stdio".to_string()],
    )
}

fn status_for(port: u16, endpoint: &Path, message: Option<String>) -> McpStatus {
    let (command, args) = sidecar();
    let claude = json!({
        "mcpServers": {
            "hipposhift": { "command": command, "args": args }
        }
    })
    .to_string();
    let codex = format!(
        "[mcp_servers.hipposhift]\ncommand = {:?}\nargs = {:?}",
        command, args
    );
    let opencode = json!({
        "mcp": {
            "hipposhift": {
                "type": "local",
                "command": { "command": command, "args": args },
                "enabled": true
            }
        }
    })
    .to_string();
    McpStatus {
        enabled: true,
        port: Some(port),
        endpoint: Some(endpoint.to_string_lossy().to_string()),
        command,
        args,
        message,
        claude: Some(claude),
        codex: Some(codex),
        opencode: Some(opencode),
    }
}

async fn accept_loop(listener: TcpListener, state: (Db, String)) {
    loop {
        match listener.accept().await {
            Ok((stream, _)) => {
                let db = state.0.clone();
                let token = state.1.clone();
                async_runtime::spawn(async move {
                    let _ = serve(stream, db, token).await;
                });
            }
            Err(_) => tokio::time::sleep(Duration::from_millis(250)).await,
        }
    }
}

async fn serve(mut stream: TcpStream, db: Db, token: String) -> Result<(), String> {
    let (method, path, headers, body) = read_request(&mut stream).await?;
    if method != "POST" || path != "/rpc" {
        return respond(
            &mut stream,
            404,
            &json!({ "ok": false, "error": "not found" }),
        )
        .await;
    }
    let authorized = headers
        .get("authorization")
        .and_then(|value| value.strip_prefix("Bearer "))
        .is_some_and(|value| value == token);
    if !authorized {
        return respond(
            &mut stream,
            401,
            &json!({ "ok": false, "error": "unauthorized" }),
        )
        .await;
    }
    let request: Value = match serde_json::from_slice(&body) {
        Ok(value) => value,
        Err(error) => {
            return respond(
                &mut stream,
                400,
                &json!({ "ok": false, "error": format!("invalid JSON: {error}") }),
            )
            .await;
        }
    };
    let method = request
        .get("method")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let params = request.get("params").cloned().unwrap_or(Value::Null);
    let response = match dispatch(&db, method, params).await {
        Ok(result) => json!({ "ok": true, "result": result }),
        Err(error) => json!({ "ok": false, "error": error }),
    };
    respond(&mut stream, 200, &response).await
}

async fn dispatch(db: &Db, method: &str, params: Value) -> Result<Value, String> {
    match method {
        "ping" => Ok(json!({ "ok": true })),
        "projects.list" => {
            let projects = db.project_list().await.map_err(|error| error.to_string())?;
            Ok(json!(
                projects
                    .iter()
                    .map(|project| json!({
                        "id": project.id,
                        "name": project.name,
                        "path": project.resolved_path,
                        "laravel_version": project.laravel_version,
                    }))
                    .collect::<Vec<_>>()
            ))
        }
        "project.list" => {
            let project = project_for(db, &params).await?;
            let root = canonical_project(&project)?;
            let relative = params.get("path").and_then(Value::as_str).unwrap_or("");
            let folder = resolve_within(&root, relative)?;
            if !folder.is_dir() {
                return Err("path is not a folder".into());
            }
            let files = list_files(&root, &folder, 500).map_err(|error| error.to_string())?;
            Ok(json!({ "project_id": project.id, "path": relative, "files": files }))
        }
        "project.read" => {
            let project = project_for(db, &params).await?;
            let root = canonical_project(&project)?;
            let relative = string_param(&params, "path")?;
            let target = resolve_within(&root, relative)?;
            if !target.is_file() {
                return Err("path is not a file".into());
            }
            let metadata = std::fs::metadata(&target).map_err(|error| error.to_string())?;
            if metadata.len() > READ_LIMIT as u64 {
                return Err(format!("file is larger than {} KiB", READ_LIMIT / 1024));
            }
            let bytes = std::fs::read(&target).map_err(|error| error.to_string())?;
            let text =
                String::from_utf8(bytes).map_err(|_| "file is not valid UTF-8".to_string())?;
            Ok(json!({
                "project_id": project.id,
                "path": relative,
                "content": text,
                "sha256": forge_platform::fsx::sha256_bytes(text.as_bytes()),
            }))
        }
        "project.write" => {
            let project = project_for(db, &params).await?;
            let relative = string_param(&params, "path")?;
            let content = string_param(&params, "content")?;
            if content.len() > WRITE_LIMIT {
                return Err(format!("content is larger than {} KiB", WRITE_LIMIT / 1024));
            }
            let root = canonical_project(&project)?;
            resolve_within(&root, relative)?;
            let sha = forge_platform::fsx::sha256_bytes(content.as_bytes());
            let scope = json!({
                "content_sha256": sha,
                "kind": "mcp_write_file",
                "path": relative,
                "project_id": project.id,
            })
            .to_string();
            let approval_id = db
                .approval_create(
                    None,
                    "mcp_write_file",
                    &scope,
                    &forge_platform::fsx::sha256_bytes(scope.as_bytes()),
                )
                .await
                .map_err(|error| error.to_string())?
                .id;
            for _ in 0..APPROVAL_SECONDS {
                tokio::time::sleep(Duration::from_secs(1)).await;
                let row = db
                    .approval_get(&approval_id)
                    .await
                    .map_err(|error| error.to_string())?
                    .ok_or_else(|| "the approval disappeared".to_string())?;
                match row.state.as_str() {
                    "approved" => {
                        let scoped = db
                            .project_get(&project.id)
                            .await
                            .map_err(|error| error.to_string())?
                            .ok_or_else(|| "project disappeared".to_string())?;
                        let root = canonical_project(&scoped)?;
                        let target = resolve_within(&root, relative)?;
                        forge_platform::fsx::atomic_write(&target, content.as_bytes())
                            .map_err(|error| error.to_string())?;
                        return Ok(json!({
                            "status": "written",
                            "approval_id": approval_id,
                            "path": relative,
                            "sha256": sha,
                        }));
                    }
                    "rejected" => {
                        return Err(format!("the user rejected approval {approval_id}"));
                    }
                    _ => {}
                }
            }
            Err(format!(
                "timed out waiting for approval {approval_id}; approve it in Settings > Approvals"
            ))
        }
        "skills.list" => {
            let skills = db.skill_list().await.map_err(|error| error.to_string())?;
            Ok(json!(
                skills
                    .iter()
                    .map(|skill| json!({
                        "id": skill.id,
                        "slug": skill.slug,
                        "name": skill.name,
                        "description": skill.description,
                        "version": skill.version,
                        "files": skill.file_count,
                    }))
                    .collect::<Vec<_>>()
            ))
        }
        "skill.read" => {
            let id = string_param(&params, "skill_id")?;
            let skill = db
                .skill_get(id)
                .await
                .map_err(|error| error.to_string())?
                .ok_or_else(|| "skill not found".to_string())?;
            let scanned = scan_root(Path::new(&skill.path)).map_err(|error| error.to_string())?;
            Ok(json!({
                "id": skill.id,
                "name": skill.name,
                "instructions": scanned.instructions,
            }))
        }
        other => Err(format!("unknown method: {other}")),
    }
}

async fn project_for(db: &Db, params: &Value) -> Result<ProjectRow, String> {
    let id = string_param(params, "project_id")?;
    db.project_get(id)
        .await
        .map_err(|error| error.to_string())?
        .ok_or_else(|| "project not found".to_string())
}

fn string_param<'a>(params: &'a Value, key: &str) -> Result<&'a str, String> {
    params
        .get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("missing {key}"))
}

fn canonical_project(project: &ProjectRow) -> Result<PathBuf, String> {
    std::fs::canonicalize(&project.resolved_path)
        .map_err(|error| format!("project root is not accessible: {error}"))
}

fn resolve_within(root: &Path, relative: &str) -> Result<PathBuf, String> {
    let relative = Path::new(relative);
    if relative.is_absolute()
        || relative.components().any(|part| {
            matches!(
                part,
                Component::ParentDir | Component::RootDir | Component::Prefix(_)
            )
        })
    {
        return Err("path must stay inside the project".into());
    }
    let candidate = root.join(relative);
    if candidate.exists() {
        let resolved = std::fs::canonicalize(&candidate)
            .map_err(|error| format!("cannot resolve path: {error}"))?;
        if !resolved.starts_with(root) {
            return Err("path escaped the project".into());
        }
        return Ok(resolved);
    }
    let parent = candidate
        .parent()
        .ok_or_else(|| "path has no parent".to_string())?;
    let parent = std::fs::canonicalize(parent)
        .map_err(|error| format!("parent folder is not accessible: {error}"))?;
    if !parent.starts_with(root) {
        return Err("path escaped the project".into());
    }
    Ok(parent.join(
        candidate
            .file_name()
            .ok_or_else(|| "path has no file name".to_string())?,
    ))
}

fn list_files(root: &Path, folder: &Path, limit: usize) -> std::io::Result<Vec<Value>> {
    let mut out = Vec::new();
    let mut stack = vec![folder.to_path_buf()];
    while let Some(directory) = stack.pop() {
        if out.len() >= limit {
            break;
        }
        let mut entries = std::fs::read_dir(&directory)?.collect::<std::io::Result<Vec<_>>>()?;
        entries.sort_by_key(|entry| entry.file_name());
        for entry in entries {
            if out.len() >= limit {
                break;
            }
            let name = entry.file_name();
            if name == ".git"
                || name == ".hipposhift"
                || name == "node_modules"
                || name == "vendor"
                || name == "target"
                || name == "dist"
            {
                continue;
            }
            let path = entry.path();
            let metadata = std::fs::symlink_metadata(&path)?;
            if metadata.file_type().is_symlink() {
                continue;
            }
            let relative = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            if metadata.is_dir() {
                out.push(json!({ "path": relative, "kind": "dir" }));
                stack.push(path);
            } else if metadata.is_file() {
                out.push(json!({
                    "path": relative,
                    "kind": "file",
                    "size": metadata.len(),
                }));
            }
        }
    }
    Ok(out)
}

async fn read_request(
    stream: &mut TcpStream,
) -> Result<(String, String, HashMap<String, String>, Vec<u8>), String> {
    let mut buffer = Vec::new();
    let header_end = loop {
        if let Some(index) = buffer.windows(4).position(|window| window == b"\r\n\r\n") {
            break index;
        }
        if buffer.len() > MAX_HEADER {
            return Err("request headers are too large".into());
        }
        let mut chunk = [0u8; 8192];
        let read = stream
            .read(&mut chunk)
            .await
            .map_err(|error| error.to_string())?;
        if read == 0 {
            return Err("connection closed".into());
        }
        buffer.extend_from_slice(&chunk[..read]);
    };
    let header = std::str::from_utf8(&buffer[..header_end]).map_err(|_| "headers are not UTF-8")?;
    let mut lines = header.lines();
    let request_line = lines.next().ok_or("missing request line")?;
    let mut request_parts = request_line.split_whitespace();
    let method = request_parts.next().ok_or("missing method")?.to_string();
    let path = request_parts.next().ok_or("missing path")?.to_string();
    let mut headers = HashMap::new();
    for line in lines {
        if let Some((key, value)) = line.split_once(':') {
            headers.insert(key.trim().to_ascii_lowercase(), value.trim().to_string());
        }
    }
    let length = headers
        .get("content-length")
        .map(|value| value.parse::<usize>())
        .transpose()
        .map_err(|_| "invalid content-length")?
        .unwrap_or(0);
    if length > MAX_BODY {
        return Err("request body is too large".into());
    }
    let start = header_end + 4;
    while buffer.len() < start + length {
        let mut chunk = [0u8; 8192];
        let read = stream
            .read(&mut chunk)
            .await
            .map_err(|error| error.to_string())?;
        if read == 0 {
            break;
        }
        buffer.extend_from_slice(&chunk[..read]);
    }
    let body = buffer[start..(start + length).min(buffer.len())].to_vec();
    Ok((method, path, headers, body))
}

async fn respond(stream: &mut TcpStream, code: u16, body: &Value) -> Result<(), String> {
    let body = serde_json::to_vec(body).map_err(|error| error.to_string())?;
    let reason = match code {
        200 => "OK",
        400 => "Bad Request",
        401 => "Unauthorized",
        404 => "Not Found",
        _ => "Error",
    };
    let head = format!(
        "HTTP/1.1 {code} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream
        .write_all(head.as_bytes())
        .await
        .map_err(|error| error.to_string())?;
    stream
        .write_all(&body)
        .await
        .map_err(|error| error.to_string())?;
    stream.flush().await.map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_traversal_and_absolute_paths() {
        let dir = tempfile::tempdir().expect("temp");
        let root = std::fs::canonicalize(dir.path()).expect("root");
        assert!(resolve_within(&root, "../escape").is_err());
        assert!(resolve_within(&root, "/etc/passwd").is_err());
        std::fs::create_dir_all(root.join("src")).expect("src");
        assert!(resolve_within(&root, "src/main.rs").is_ok());
    }

    #[test]
    fn lists_files_without_vendor_noise() {
        let dir = tempfile::tempdir().expect("temp");
        let root = std::fs::canonicalize(dir.path()).expect("root");
        std::fs::create_dir_all(root.join("vendor")).expect("vendor");
        std::fs::write(root.join("composer.json"), "{}").expect("file");
        std::fs::write(root.join("vendor/noise.php"), "x").expect("noise");
        let files = list_files(&root, &root, 100).expect("list");
        assert!(files.iter().any(|file| file["path"] == "composer.json"));
        assert!(!files.iter().any(|file| file["path"] == "vendor/noise.php"));
    }
}
