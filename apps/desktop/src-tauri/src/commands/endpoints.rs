use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    time::Instant,
};

use forge_core::time::now_iso;
use forge_laravel::analyze;
use forge_storage::models::{ApiEndpointRow, EndpointScanRow, EndpointTestRunRow};
use serde::Serialize;
use tauri::State;

use crate::{
    commands::helpers::{fail, read_secret},
    state::AppState,
};

const MAX_RESPONSE_BYTES: usize = 1024 * 1024;

#[derive(Debug, Clone, Serialize)]
pub struct EndpointScanView {
    pub scan: EndpointScanRow,
    pub endpoints: Vec<ApiEndpointRow>,
    pub unchanged: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct EndpointTestResult {
    pub run: EndpointTestRunRow,
    pub status: Option<u16>,
    pub duration_ms: u64,
    pub body_excerpt: String,
    pub truncated: bool,
}

fn path_params(path: &str) -> Vec<String> {
    let mut params = Vec::new();
    let mut current = String::new();
    let mut inside = false;
    for character in path.chars() {
        match character {
            '{' => {
                inside = true;
                current.clear();
            }
            '}' if inside => {
                if !current.is_empty() {
                    // Strip optional marker/constraints: {id}, {id?}, {id:...}
                    let name = current
                        .split(['?', ':'])
                        .next()
                        .unwrap_or("")
                        .trim()
                        .to_string();
                    if !name.is_empty() && !params.contains(&name) {
                        params.push(name);
                    }
                }
                inside = false;
            }
            _ if inside => current.push(character),
            _ => {}
        }
    }
    params
}

fn fingerprint(
    method: &str,
    path: &str,
    handler: Option<&str>,
    middleware: &[String],
    source: &str,
) -> String {
    let joined = [
        method,
        path,
        handler.unwrap_or(""),
        &middleware.join(","),
        source,
    ]
    .join("\u{0}");
    forge_platform::fsx::sha256_bytes(joined.as_bytes())
}

fn validate_base_url(value: &str) -> Result<String, String> {
    let trimmed = value.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return Err("base URL is required".into());
    }
    let parsed = reqwest::Url::parse(trimmed).map_err(fail)?;
    let host = parsed.host_str().unwrap_or("");
    let is_local = matches!(host, "127.0.0.1" | "localhost" | "::1");
    if (parsed.scheme() == "https" || (parsed.scheme() == "http" && is_local))
        && parsed.username().is_empty()
        && parsed.password().is_none()
    {
        return Ok(trimmed.to_string());
    }
    Err("base URL must be https, or http on loopback, without embedded credentials".into())
}

fn substitute_path(
    path: &str,
    values: &serde_json::Map<String, serde_json::Value>,
) -> Result<String, String> {
    let mut output = String::with_capacity(path.len());
    let mut chars = path.chars().peekable();
    while let Some(character) = chars.next() {
        if character == '{' {
            let mut name = String::new();
            let mut closed = false;
            for inner in chars.by_ref() {
                if inner == '}' {
                    closed = true;
                    break;
                }
                name.push(inner);
            }
            if !closed {
                return Err("unclosed path parameter in endpoint path".into());
            }
            let key = name.split(['?', ':']).next().unwrap_or("").trim();
            let value = values
                .get(key)
                .ok_or_else(|| format!("missing value for path parameter {key}"))?;
            let text = match value {
                serde_json::Value::String(text) => text.clone(),
                serde_json::Value::Number(number) => number.to_string(),
                serde_json::Value::Bool(flag) => flag.to_string(),
                _ => return Err(format!("path parameter {key} must be a scalar")),
            };
            output.push_str(&percent_encode_segment(&text));
        } else {
            output.push(character);
        }
    }
    Ok(output)
}

fn percent_encode_segment(value: &str) -> String {
    let mut encoded = String::new();
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            encoded.push(byte as char);
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

fn short_class(name: &str) -> &str {
    name.rsplit('\\').next().unwrap_or(name)
}

fn example_for_rule(rule: &str) -> serde_json::Value {
    let parts = rule.split('|').collect::<Vec<_>>();
    if parts.contains(&"integer") || parts.contains(&"numeric") {
        serde_json::json!(1)
    } else if parts.contains(&"boolean") {
        serde_json::json!(true)
    } else if parts.contains(&"array") {
        serde_json::json!([])
    } else if parts.contains(&"email") {
        serde_json::json!("user@example.com")
    } else if parts.contains(&"url") {
        serde_json::json!("https://example.com")
    } else if parts.iter().any(|part| part.starts_with("date")) {
        serde_json::json!("2026-01-01")
    } else {
        serde_json::json!("string")
    }
}

fn body_schema_for_route(
    root: &Path,
    analysis: &forge_laravel::ProjectAnalysis,
    controller_files: &BTreeMap<String, PathBuf>,
    handler: Option<&str>,
) -> Option<String> {
    let handler = handler?;
    let (controller, action) = handler.split_once('@')?;
    let controller_file = controller_files.get(short_class(controller))?;
    let text = forge_laravel::scanner::read_text(root, controller_file)
        .ok()
        .flatten()?;
    let marker = format!("function {action}");
    let start = text.find(&marker)?;
    let params_open = text[start..].find('(')? + start;
    let params_close = text[params_open..].find(')')? + params_open;
    let params = &text[params_open + 1..params_close];
    let first_param = params.split(',').next()?;
    let type_part = first_param.split('$').next()?;
    let type_token = type_part
        .split_whitespace()
        .rfind(|token| !matches!(*token, "public" | "private" | "protected" | "readonly"))?
        .trim_start_matches('?')
        .trim_start_matches('\\');
    let request = analysis
        .requests
        .iter()
        .find(|request| short_class(&request.class) == type_token)?;
    let mut example = serde_json::Map::new();
    let mut required = Vec::new();
    for (field, rule) in &request.rules {
        if rule.split('|').any(|part| part == "required") {
            required.push(serde_json::Value::String(field.clone()));
        }
        example.insert(field.clone(), example_for_rule(rule));
    }
    Some(
        serde_json::json!({
            "rules": request.rules,
            "example": example,
            "required": required,
        })
        .to_string(),
    )
}

#[tauri::command]
pub async fn endpoints_scan(
    state: State<'_, AppState>,
    project_id: String,
    force: Option<bool>,
) -> Result<EndpointScanView, String> {
    let project = state
        .db
        .project_get(&project_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "project not found".to_string())?;
    let root = PathBuf::from(&project.resolved_path);
    let root_for_scan = root.clone();
    let is_git = project.is_git;
    let analyzed = tauri::async_runtime::spawn_blocking(move || analyze(&root, is_git))
        .await
        .map_err(fail)?;
    let analysis = analyzed.map_err(fail)?;
    let tree_hash = analysis.scan.tree_hash.clone();

    if !force.unwrap_or(false)
        && let Some(latest) = state
            .db
            .endpoint_scan_latest(&project_id)
            .await
            .map_err(fail)?
        && latest.tree_hash == tree_hash
    {
        let endpoints = state
            .db
            .api_endpoints_list(&project_id, true)
            .await
            .map_err(fail)?;
        return Ok(EndpointScanView {
            scan: latest,
            endpoints,
            unchanged: true,
        });
    }

    let route_count = analysis.routes.len() as i64;
    let scan = state
        .db
        .endpoint_scan_create(&project_id, &tree_hash, route_count)
        .await
        .map_err(fail)?;

    let controller_files = forge_laravel::scanner::walk_files(&root_for_scan)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|relative| {
            let stem = relative.file_stem()?.to_string_lossy().to_string();
            Some((stem, relative))
        })
        .collect::<BTreeMap<_, _>>();

    let mut seen = BTreeSet::new();
    let mut rows = Vec::new();
    for route in &analysis.routes {
        let key = (route.method.clone(), route.path.clone());
        if !seen.insert(key) {
            continue;
        }
        let params = path_params(&route.path);
        rows.push((
            route.method.clone(),
            route.path.clone(),
            route.handler.clone(),
            serde_json::to_string(&route.middleware).map_err(fail)?,
            route.source.clone(),
            i64::from(route.line),
            f64::from(route.confidence),
            serde_json::to_string(&params).map_err(fail)?,
            body_schema_for_route(
                &root_for_scan,
                &analysis,
                &controller_files,
                route.handler.as_deref(),
            ),
            fingerprint(
                &route.method,
                &route.path,
                route.handler.as_deref(),
                &route.middleware,
                &route.source,
            ),
        ));
    }
    state
        .db
        .endpoints_upsert_scan(&project_id, &scan.id, &rows)
        .await
        .map_err(fail)?;
    state
        .db
        .audit_record(
            "user",
            "endpoints.scan",
            Some(scan.id.as_str()),
            None,
            &format!(
                "{} routes, tree {}",
                rows.len(),
                &tree_hash[..12.min(tree_hash.len())]
            ),
        )
        .await
        .map_err(fail)?;
    let endpoints = state
        .db
        .api_endpoints_list(&project_id, true)
        .await
        .map_err(fail)?;
    Ok(EndpointScanView {
        scan,
        endpoints,
        unchanged: false,
    })
}

#[tauri::command]
pub async fn endpoints_list(
    state: State<'_, AppState>,
    project_id: String,
    active_only: Option<bool>,
) -> Result<Vec<ApiEndpointRow>, String> {
    state
        .db
        .api_endpoints_list(&project_id, active_only.unwrap_or(true))
        .await
        .map_err(fail)
}

#[tauri::command]
pub async fn endpoint_test_runs_list(
    state: State<'_, AppState>,
    endpoint_id: String,
) -> Result<Vec<EndpointTestRunRow>, String> {
    state
        .db
        .api_endpoint_test_runs_list(&endpoint_id, 50)
        .await
        .map_err(fail)
}

#[allow(clippy::too_many_arguments)]
async fn execute_endpoint_test(
    state: &AppState,
    endpoint: &ApiEndpointRow,
    base: &str,
    path_values: serde_json::Map<String, serde_json::Value>,
    query_values: serde_json::Map<String, serde_json::Value>,
    body_json: Option<String>,
    auth: Option<(String, String, String)>,
    headers_map: serde_json::Map<String, serde_json::Value>,
) -> Result<EndpointTestResult, String> {
    let path = substitute_path(&endpoint.path, &path_values)?;
    let mut url = reqwest::Url::parse(&format!(
        "{}{}",
        base,
        if path.starts_with('/') {
            path.clone()
        } else {
            format!("/{path}")
        }
    ))
    .map_err(fail)?;
    for (key, value) in &query_values {
        let text =
            scalar_text(value).ok_or_else(|| format!("query parameter {key} must be a scalar"))?;
        url.query_pairs_mut().append_pair(key, &text);
    }
    let method = reqwest::Method::from_bytes(endpoint.method.to_ascii_uppercase().as_bytes())
        .map_err(|_| format!("unsupported HTTP method {}", endpoint.method))?;
    let mut request = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .build()
        .map_err(fail)?
        .request(method, url.clone())
        .header(reqwest::header::ACCEPT, "application/json");
    if let Some((header, scheme, secret)) = &auth {
        let header_name = reqwest::header::HeaderName::from_bytes(header.as_bytes())
            .map_err(|_| format!("invalid auth header name {header}"))?;
        let value = if scheme.is_empty() {
            secret.clone()
        } else {
            format!("{scheme} {secret}")
        };
        request = request.header(header_name, value);
    }
    for (key, value) in &headers_map {
        if key.eq_ignore_ascii_case("authorization") {
            continue;
        }
        let text = scalar_text(value).ok_or_else(|| format!("header {key} must be a scalar"))?;
        request = request.header(key.as_str(), text);
    }
    let body_text = body_json
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty());
    if let Some(body) = body_text {
        serde_json::from_str::<serde_json::Value>(body)
            .map_err(|error| format!("request body is not valid JSON: {error}"))?;
        request = request
            .header(reqwest::header::CONTENT_TYPE, "application/json")
            .body(body.to_string());
    }

    let request_record = serde_json::json!({
        "method": endpoint.method,
        "url": url.to_string(),
        "path_params": path_values,
        "query": query_values,
        "has_body": body_text.is_some(),
        "has_auth": auth.is_some(),
    })
    .to_string();

    let started = Instant::now();
    let send = request.send().await;
    let (status, excerpt, truncated, error_text) = match send {
        Ok(response) => {
            let status = response.status().as_u16();
            let mut bytes = Vec::new();
            let mut truncated = false;
            let mut stream_error: Option<String> = None;
            let mut response = response;
            loop {
                match response.chunk().await {
                    Ok(Some(chunk)) => {
                        if bytes.len() + chunk.len() > MAX_RESPONSE_BYTES {
                            let remaining = MAX_RESPONSE_BYTES.saturating_sub(bytes.len());
                            bytes.extend_from_slice(&chunk[..remaining]);
                            truncated = true;
                            break;
                        }
                        bytes.extend_from_slice(&chunk);
                        if bytes.len() >= MAX_RESPONSE_BYTES {
                            truncated = true;
                            break;
                        }
                    }
                    Ok(None) => break,
                    Err(error) => {
                        stream_error = Some(error.to_string());
                        break;
                    }
                }
            }
            let text = String::from_utf8_lossy(&bytes).into_owned();
            (
                Some(status),
                forge_core::redact::bounded_redacted(&text, 32 * 1024),
                truncated,
                stream_error,
            )
        }
        Err(error) => (None, String::new(), false, Some(error.to_string())),
    };
    let duration_ms = started.elapsed().as_millis() as i64;
    let run = state
        .db
        .endpoint_test_run_insert(
            &endpoint.id,
            base,
            &request_record,
            status.map(i64::from),
            Some(duration_ms),
            if excerpt.is_empty() {
                None
            } else {
                Some(excerpt.clone())
            },
            error_text.clone(),
        )
        .await
        .map_err(fail)?;
    state
        .db
        .audit_record(
            "user",
            "endpoint.test",
            Some(endpoint.id.as_str()),
            None,
            &format!(
                "{} {} -> {}",
                endpoint.method,
                endpoint.path,
                status
                    .map(|value| value.to_string())
                    .unwrap_or_else(|| "error".into())
            ),
        )
        .await
        .map_err(fail)?;
    let _ = now_iso();
    Ok(EndpointTestResult {
        run,
        status,
        duration_ms: duration_ms as u64,
        body_excerpt: excerpt,
        truncated,
    })
}

async fn resolve_auth(
    state: &AppState,
    auth_profile_id: Option<&str>,
    credential_ref: Option<&str>,
) -> Result<Option<(String, String, String)>, String> {
    if let Some(profile_id) = auth_profile_id.filter(|value| !value.trim().is_empty()) {
        let profile = state
            .db
            .api_auth_profile_get(profile_id)
            .await
            .map_err(fail)?
            .ok_or_else(|| "auth profile not found".to_string())?;
        let secret = read_secret(&profile.credential_ref).ok_or_else(|| {
            "the auth profile credential is not available in the keyring".to_string()
        })?;
        return Ok(Some((profile.header_name, profile.scheme, secret)));
    }
    if let Some(reference) = credential_ref.filter(|value| !value.trim().is_empty()) {
        let secret = read_secret(reference)
            .ok_or_else(|| "the selected credential is not available in the keyring".to_string())?;
        return Ok(Some((
            "Authorization".to_string(),
            "Bearer".to_string(),
            secret,
        )));
    }
    Ok(None)
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn endpoint_test_run(
    state: State<'_, AppState>,
    endpoint_id: String,
    base_url: String,
    path_params_json: Option<String>,
    query_json: Option<String>,
    body_json: Option<String>,
    credential_ref: Option<String>,
    extra_headers_json: Option<String>,
    auth_profile_id: Option<String>,
) -> Result<EndpointTestResult, String> {
    let endpoint = state
        .db
        .api_endpoint_get(&endpoint_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "endpoint not found".to_string())?;
    let base = validate_base_url(&base_url)?;
    let auth = resolve_auth(
        &state,
        auth_profile_id.as_deref(),
        credential_ref.as_deref(),
    )
    .await?;
    execute_endpoint_test(
        &state,
        &endpoint,
        base.as_str(),
        parse_object(path_params_json.as_deref(), "path_params")?,
        parse_object(query_json.as_deref(), "query")?,
        body_json,
        auth,
        parse_object(extra_headers_json.as_deref(), "headers")?,
    )
    .await
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct EndpointBatchResult {
    pub endpoint_id: String,
    pub path: String,
    pub status: Option<u16>,
    pub duration_ms: u64,
    pub error: Option<String>,
}

#[tauri::command]
pub async fn endpoint_batch_smoke(
    state: State<'_, AppState>,
    project_id: String,
    base_url: String,
    auth_profile_id: Option<String>,
) -> Result<Vec<EndpointBatchResult>, String> {
    let _ = state
        .db
        .project_get(&project_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "project not found".to_string())?;
    let base = validate_base_url(&base_url)?;
    let auth = resolve_auth(&state, auth_profile_id.as_deref(), None).await?;
    let endpoints = state
        .db
        .api_endpoints_list(&project_id, true)
        .await
        .map_err(fail)?;
    let mut results = Vec::new();
    for endpoint in endpoints.iter().filter(|endpoint| {
        matches!(
            endpoint.method.to_ascii_uppercase().as_str(),
            "GET" | "HEAD"
        )
    }) {
        let mut path_values = serde_json::Map::new();
        for param in path_params(&endpoint.path) {
            path_values.insert(param, serde_json::Value::String("1".to_string()));
        }
        match execute_endpoint_test(
            &state,
            endpoint,
            &base,
            path_values,
            serde_json::Map::new(),
            None,
            auth.clone(),
            serde_json::Map::new(),
        )
        .await
        {
            Ok(outcome) => results.push(EndpointBatchResult {
                endpoint_id: endpoint.id.clone(),
                path: endpoint.path.clone(),
                status: outcome.status,
                duration_ms: outcome.duration_ms,
                error: outcome.run.error,
            }),
            Err(error) => results.push(EndpointBatchResult {
                endpoint_id: endpoint.id.clone(),
                path: endpoint.path.clone(),
                status: None,
                duration_ms: 0,
                error: Some(error),
            }),
        }
    }
    Ok(results)
}

#[tauri::command]
pub async fn endpoints_export_openapi(
    state: State<'_, AppState>,
    project_id: String,
) -> Result<String, String> {
    let project = state
        .db
        .project_get(&project_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "project not found".to_string())?;
    let endpoints = state
        .db
        .api_endpoints_list(&project_id, true)
        .await
        .map_err(fail)?;
    let mut paths = serde_json::Map::new();
    for endpoint in &endpoints {
        let mut operation = serde_json::Map::new();
        if let Some(handler) = &endpoint.handler {
            operation.insert(
                "summary".to_string(),
                serde_json::Value::String(handler.clone()),
            );
        }
        let parameters = parse_string_list(&endpoint.params_json)
            .into_iter()
            .map(|name| {
                serde_json::json!({
                    "name": name,
                    "in": "path",
                    "required": true,
                    "schema": { "type": "string" }
                })
            })
            .collect::<Vec<_>>();
        if !parameters.is_empty() {
            operation.insert(
                "parameters".to_string(),
                serde_json::Value::Array(parameters),
            );
        }
        if let Some(schema_json) = &endpoint.body_schema_json
            && let Ok(schema) = serde_json::from_str::<serde_json::Value>(schema_json)
            && let Some(rules) = schema.get("rules").cloned()
        {
            operation.insert(
                "requestBody".to_string(),
                serde_json::json!({
                    "required": true,
                    "content": { "application/json": { "schema": rules_to_openapi_schema(&rules) } }
                }),
            );
        }
        operation.insert(
            "responses".to_string(),
            serde_json::json!({ "200": { "description": "OK" } }),
        );
        let entry = paths
            .entry(endpoint.path.clone())
            .or_insert_with(|| serde_json::Value::Object(serde_json::Map::new()));
        if let serde_json::Value::Object(map) = entry {
            map.insert(
                endpoint.method.to_ascii_lowercase(),
                serde_json::Value::Object(operation),
            );
        }
    }
    let document = serde_json::json!({
        "openapi": "3.0.3",
        "info": { "title": project.name, "version": "1.0.0" },
        "paths": paths,
    });
    serde_json::to_string_pretty(&document).map_err(fail)
}

fn parse_string_list(raw: &str) -> Vec<String> {
    serde_json::from_str::<Vec<String>>(raw).unwrap_or_default()
}

fn rules_to_openapi_schema(rules: &serde_json::Value) -> serde_json::Value {
    let Some(object) = rules.as_object() else {
        return serde_json::json!({ "type": "object" });
    };
    let mut properties = serde_json::Map::new();
    let mut required = Vec::new();
    for (field, rule) in object {
        let rule_text = rule.as_str().unwrap_or("");
        let parts = rule_text.split('|').collect::<Vec<_>>();
        if parts.contains(&"required") {
            required.push(serde_json::Value::String(field.clone()));
        }
        let schema_type = if parts.contains(&"integer") || parts.contains(&"numeric") {
            "integer"
        } else if parts.contains(&"boolean") {
            "boolean"
        } else if parts.contains(&"array") {
            "array"
        } else {
            "string"
        };
        properties.insert(field.clone(), serde_json::json!({ "type": schema_type }));
    }
    serde_json::json!({ "type": "object", "properties": properties, "required": required })
}

#[tauri::command]
pub async fn endpoint_auth_profiles_list(
    state: State<'_, AppState>,
    project_id: String,
) -> Result<Vec<forge_storage::models::ApiAuthProfileRow>, String> {
    state
        .db
        .api_auth_profiles_list(&project_id)
        .await
        .map_err(fail)
}

#[tauri::command]
pub async fn endpoint_auth_profile_save(
    state: State<'_, AppState>,
    project_id: String,
    name: String,
    secret: String,
    header_name: Option<String>,
    scheme: Option<String>,
) -> Result<forge_storage::models::ApiAuthProfileRow, String> {
    if name.trim().is_empty() || secret.is_empty() {
        return Err("profile name and secret are required".into());
    }
    let _ = state
        .db
        .project_get(&project_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "project not found".to_string())?;
    let credential_ref = forge_core::ids::new_id();
    crate::commands::helpers::store_secret(&credential_ref, &secret)?;
    let row = state
        .db
        .api_auth_profile_create(
            &project_id,
            name.trim(),
            &credential_ref,
            header_name.as_deref().unwrap_or("Authorization"),
            scheme.as_deref().unwrap_or("Bearer"),
        )
        .await
        .map_err(fail);
    if row.is_err() {
        crate::commands::helpers::delete_secret(&credential_ref);
    }
    row
}

#[tauri::command]
pub async fn endpoint_auth_profile_delete(
    state: State<'_, AppState>,
    id: String,
) -> Result<(), String> {
    let profile = state
        .db
        .api_auth_profile_get(&id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "auth profile not found".to_string())?;
    state.db.api_auth_profile_delete(&id).await.map_err(fail)?;
    crate::commands::helpers::delete_secret(&profile.credential_ref);
    Ok(())
}

fn parse_object(
    raw: Option<&str>,
    label: &str,
) -> Result<serde_json::Map<String, serde_json::Value>, String> {
    match raw.map(str::trim).filter(|text| !text.is_empty()) {
        None => Ok(serde_json::Map::new()),
        Some(text) => {
            let value: serde_json::Value = serde_json::from_str(text)
                .map_err(|error| format!("{label} must be a JSON object: {error}"))?;
            match value {
                serde_json::Value::Object(map) => Ok(map),
                _ => Err(format!("{label} must be a JSON object")),
            }
        }
    }
}

fn scalar_text(value: &serde_json::Value) -> Option<String> {
    match value {
        serde_json::Value::String(text) => Some(text.clone()),
        serde_json::Value::Number(number) => Some(number.to_string()),
        serde_json::Value::Bool(flag) => Some(flag.to_string()),
        _ => None,
    }
}
