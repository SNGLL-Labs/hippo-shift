//! Structural Flutter/Dart client extraction and API contract mapping.
//!
//! This is not a Dart type-checker. It extracts real HTTP call sites from
//! `.dart` files, normalizes path parameters, and maps them to the stored
//! Laravel routes and, when supplied, generated Rust routes.

#![forbid(unsafe_code)]

use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    sync::LazyLock,
};

use forge_core::{CoreError, Result};
use regex::Regex;
use serde::{Deserialize, Serialize};
use tree_sitter::{Node, Parser};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FlutterCall {
    pub service: Option<String>,
    pub method: String,
    pub path: String,
    pub raw_path: String,
    pub base_url: Option<String>,
    pub client: String,
    pub file: String,
    pub line: usize,
    pub auth: bool,
    pub refresh: bool,
    #[serde(default)]
    pub payload_fields: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ApiEndpoint {
    pub method: String,
    pub path: String,
    pub handler: Option<String>,
    pub source: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FlutterMapping {
    pub call: FlutterCall,
    pub laravel: Option<ApiEndpoint>,
    pub rust: Option<ApiEndpoint>,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RefreshFlow {
    pub file: String,
    pub line: usize,
    pub marker: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FlutterReport {
    pub calls: Vec<FlutterCall>,
    pub mappings: Vec<FlutterMapping>,
    pub services: Vec<String>,
    pub base_urls: Vec<String>,
    pub refresh_flows: Vec<RefreshFlow>,
    pub files_scanned: usize,
    pub mapped: usize,
    pub rust_present: usize,
    pub rust_checked: bool,
    pub unmapped: usize,
    pub contract_test: String,
    pub summary: String,
}

struct ScanOutput {
    calls: Vec<FlutterCall>,
    base_urls: Vec<String>,
    refresh_flows: Vec<RefreshFlow>,
    files_scanned: usize,
}

static BASE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)(?:baseUrl|base_url|apiBaseUrl|api_base_url|apiUrl|api_url|API_URL)\s*[:=]\s*['"]([^'"]+)['"]"#)
        .expect("base regex")
});
static REFRESH_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(refreshToken|refresh_token|/auth/refresh|refresh token)")
        .expect("refresh regex")
});
static AUTH_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(Authorization|Bearer|accessToken|access_token)").expect("auth regex")
});

/// Scans a Flutter project without modifying it.
fn scan(root: &Path) -> Result<ScanOutput> {
    if !root.is_dir() {
        return Err(CoreError::Invalid(format!(
            "Flutter directory {} does not exist",
            root.display()
        )));
    }
    let mut files = Vec::new();
    collect(root, &mut files)?;
    files.sort();

    let mut calls = Vec::new();
    let mut base_urls = BTreeSet::new();
    let mut refresh_flows = Vec::new();
    let mut files_scanned = 0;

    for file in files {
        let relative = file
            .strip_prefix(root)
            .unwrap_or(&file)
            .to_string_lossy()
            .replace('\\', "/");
        let Ok(text) = fs::read_to_string(&file) else {
            continue;
        };
        files_scanned += 1;

        let mut file_bases = Vec::new();
        for capture in BASE_RE.captures_iter(&text) {
            file_bases.push(capture[1].to_string());
        }
        for value in &file_bases {
            base_urls.insert(value.clone());
        }
        let auth = AUTH_RE.is_match(&text);
        let refresh = REFRESH_RE.is_match(&text);

        for capture in REFRESH_RE.captures_iter(&text) {
            let marker = capture[1].to_string();
            let offset = capture.get(0).map(|m| m.start()).unwrap_or(0);
            refresh_flows.push(RefreshFlow {
                file: relative.clone(),
                line: line_at(&text, offset),
                marker,
            });
        }

        calls.extend(scan_calls(&text, &relative, &file_bases, auth, refresh));
    }

    calls.sort_by(|left, right| {
        (left.file.as_str(), left.line).cmp(&(right.file.as_str(), right.line))
    });
    Ok(ScanOutput {
        calls,
        base_urls: base_urls.into_iter().collect(),
        refresh_flows,
        files_scanned,
    })
}

fn scan_calls(
    text: &str,
    relative: &str,
    file_bases: &[String],
    auth: bool,
    refresh: bool,
) -> Vec<FlutterCall> {
    let mut parser = Parser::new();
    if parser
        .set_language(&tree_sitter_dart::LANGUAGE.into())
        .is_err()
    {
        return Vec::new();
    }
    let Some(tree) = parser.parse(text, None) else {
        return Vec::new();
    };
    let mut calls = Vec::new();
    let mut stack = vec![tree.root_node()];
    while let Some(node) = stack.pop() {
        if node.kind() == "call_expression"
            && let Some(call) = call_from(node, text, relative, file_bases, auth, refresh)
        {
            calls.push(call);
        }
        let mut cursor = node.walk();
        for child in node.named_children(&mut cursor) {
            stack.push(child);
        }
    }
    calls
}

fn call_from(
    node: Node<'_>,
    text: &str,
    relative: &str,
    file_bases: &[String],
    auth: bool,
    refresh: bool,
) -> Option<FlutterCall> {
    let function = node.child_by_field_name("function")?;
    if function.kind() != "member_expression" {
        return None;
    }
    let object = function.child_by_field_name("object")?;
    let property = function.child_by_field_name("property")?;
    let client = node_text(object, text).trim().to_string();
    let method_name = node_text(property, text);
    let arguments = node.child_by_field_name("arguments")?;

    let (method, raw_path, payload_fields) = if method_name == "Request" {
        let first = nth_expression(arguments, 0)?;
        let method = first_string(first, text)?;
        let second = nth_expression(arguments, 1)?;
        let path = find_string(second, text)?;
        (method.to_ascii_uppercase(), path, Vec::new())
    } else if matches!(method_name, "get" | "post" | "put" | "patch" | "delete") {
        let first = nth_expression(arguments, 0)?;
        let path = find_string(first, text)?;
        let fields = payload_fields(arguments, text);
        (method_name.to_ascii_uppercase(), path, fields)
    } else {
        return None;
    };

    let base_url = base_for(&raw_path, file_bases);
    Some(FlutterCall {
        service: class_name(node, text),
        method,
        path: normalize_path(&raw_path, base_url.as_deref()),
        raw_path,
        base_url,
        client,
        file: relative.to_string(),
        line: node.start_position().row + 1,
        auth,
        refresh,
        payload_fields,
    })
}

fn node_text<'a>(node: Node<'_>, source: &'a str) -> &'a str {
    &source[node.byte_range()]
}

fn nth_expression<'tree>(arguments: Node<'tree>, index: usize) -> Option<Node<'tree>> {
    let mut cursor = arguments.walk();
    arguments
        .named_children(&mut cursor)
        .filter(|child| !matches!(child.kind(), "comment" | "label"))
        .nth(index)
}

fn find_string(node: Node<'_>, source: &str) -> Option<String> {
    if node.kind() == "string_literal" {
        return string_value(node, source);
    }
    let mut cursor = node.walk();
    for child in node.named_children(&mut cursor) {
        if let Some(value) = find_string(child, source) {
            return Some(value);
        }
    }
    None
}

fn first_string(node: Node<'_>, source: &str) -> Option<String> {
    find_string(node, source)
}

fn string_value(node: Node<'_>, source: &str) -> Option<String> {
    let raw = node_text(node, source).trim();
    let raw = raw.strip_prefix('r').unwrap_or(raw);
    let quote = raw.chars().next()?;
    if quote != '\'' && quote != '"' {
        return None;
    }
    let triple = format!("{quote}{quote}{quote}");
    let inner = if raw.starts_with(&triple) {
        raw.strip_prefix(&triple)?.strip_suffix(&triple)?
    } else {
        raw.strip_prefix(quote)?.strip_suffix(quote)?
    };
    Some(
        inner
            .replace("\\$", "$")
            .replace("\\'", "'")
            .replace("\\\"", "\""),
    )
}

fn class_name(node: Node<'_>, source: &str) -> Option<String> {
    let mut current = node;
    while let Some(parent) = current.parent() {
        if parent.kind() == "class_declaration" {
            let name = parent.child_by_field_name("name")?;
            return Some(node_text(name, source).to_string());
        }
        current = parent;
    }
    None
}

fn payload_fields(arguments: Node<'_>, source: &str) -> Vec<String> {
    let mut fields = BTreeSet::new();
    let mut cursor = arguments.walk();
    for argument in arguments.named_children(&mut cursor) {
        if argument.kind() != "named_argument" {
            continue;
        }
        let mut inner = argument.walk();
        let mut label = None;
        let mut value = None;
        for child in argument.named_children(&mut inner) {
            if child.kind() == "label" {
                label = Some(node_text(child, source).trim_end_matches(':').to_string());
            } else {
                value = Some(child);
            }
        }
        if !matches!(label.as_deref(), Some("data" | "body")) {
            continue;
        }
        if let Some(value) = value {
            collect_map_keys(value, source, &mut fields);
        }
    }
    fields.into_iter().collect()
}

fn collect_map_keys(node: Node<'_>, source: &str, out: &mut BTreeSet<String>) {
    if node.kind() == "map_element"
        && let Some(key) = node.child_by_field_name("key")
        && let Some(value) = find_string(key, source)
    {
        out.insert(value);
    }
    let mut cursor = node.walk();
    for child in node.named_children(&mut cursor) {
        collect_map_keys(child, source, out);
    }
}
/// Maps scanned calls to Laravel endpoints and optional generated Rust routes.
pub fn analyze(
    root: &Path,
    laravel: &[ApiEndpoint],
    rust_routes: Option<&[(String, String)]>,
) -> Result<FlutterReport> {
    let scan = scan(root)?;
    let mappings: Vec<FlutterMapping> = scan
        .calls
        .iter()
        .map(|call| {
            let laravel_match = find_endpoint(call, laravel);
            let rust_match = rust_routes.and_then(|routes| {
                let endpoints: Vec<ApiEndpoint> = routes
                    .iter()
                    .map(|(method, path)| ApiEndpoint {
                        method: method.clone(),
                        path: path.clone(),
                        handler: None,
                        source: Some("generated Rust route".to_string()),
                    })
                    .collect();
                find_endpoint(call, &endpoints)
            });
            let status = if laravel_match.is_none() {
                "unmatched"
            } else if rust_routes.is_some() && rust_match.is_none() {
                "rust_missing"
            } else if rust_routes.is_some() {
                "mapped"
            } else {
                "laravel_mapped"
            };
            FlutterMapping {
                call: call.clone(),
                laravel: laravel_match,
                rust: rust_match,
                status: status.to_string(),
            }
        })
        .collect();

    let mut services = BTreeSet::new();
    for call in &scan.calls {
        if let Some(service) = &call.service {
            services.insert(service.clone());
        }
    }
    let mapped = mappings
        .iter()
        .filter(|mapping| mapping.status != "unmatched")
        .count();
    let rust_present = mappings
        .iter()
        .filter(|mapping| mapping.rust.is_some())
        .count();
    let unmapped = mappings.len().saturating_sub(mapped);
    let contract_test = contract_test(&mappings);
    let summary = if mappings.is_empty() {
        "no Dart HTTP calls were found".to_string()
    } else if unmapped == 0 {
        format!(
            "{} calls mapped to Laravel; {} to Rust routes",
            mapped, rust_present
        )
    } else {
        format!(
            "{mapped} mapped, {unmapped} unmatched of {} calls",
            mappings.len()
        )
    };

    Ok(FlutterReport {
        calls: scan.calls,
        mappings,
        services: services.into_iter().collect(),
        base_urls: scan.base_urls,
        refresh_flows: scan.refresh_flows,
        files_scanned: scan.files_scanned,
        mapped,
        rust_present,
        rust_checked: rust_routes.is_some(),
        unmapped,
        contract_test,
        summary,
    })
}

fn find_endpoint(call: &FlutterCall, endpoints: &[ApiEndpoint]) -> Option<ApiEndpoint> {
    endpoints
        .iter()
        .find(|endpoint| {
            let method_matches = endpoint.method.eq_ignore_ascii_case(&call.method)
                || endpoint.method.eq_ignore_ascii_case("ANY")
                || call.method.eq_ignore_ascii_case("ANY");
            method_matches && path_matches(&call.path, &endpoint.path)
        })
        .cloned()
}

fn path_matches(call_path: &str, endpoint_path: &str) -> bool {
    let call_variants = path_variants(&match_key(call_path));
    let endpoint_variants = path_variants(&match_key(endpoint_path));
    call_variants.iter().any(|call| {
        endpoint_variants.iter().any(|endpoint| {
            let call_segments: Vec<&str> =
                call.split('/').filter(|part| !part.is_empty()).collect();
            let endpoint_segments: Vec<&str> = endpoint
                .split('/')
                .filter(|part| !part.is_empty())
                .collect();
            call_segments.len() == endpoint_segments.len()
                && call_segments.iter().zip(endpoint_segments.iter()).all(
                    |(call_segment, endpoint_segment)| {
                        *call_segment == *endpoint_segment
                            || *call_segment == "{}"
                            || *endpoint_segment == "{}"
                    },
                )
        })
    })
}

fn path_variants(path: &str) -> Vec<String> {
    let mut variants = BTreeSet::new();
    variants.insert(path.to_string());
    if let Some(rest) = path.strip_prefix("/api/") {
        variants.insert(format!("/{rest}"));
        variants.insert(format!("/{}", rest.trim_matches('/')));
    } else if path != "/api" {
        variants.insert(format!("/api{}", if path == "/" { "" } else { path }));
    }
    if path == "/api" {
        variants.insert("/".to_string());
    }
    variants.into_iter().collect()
}

fn match_key(path: &str) -> String {
    static PARAM_RE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\{[^/}]+\}|:[A-Za-z_]\w*").expect("param regex"));
    let normalized = PARAM_RE.replace_all(path, "{}").to_string();
    let trimmed = normalized.trim_end_matches('/');
    if trimmed.is_empty() {
        "/".to_string()
    } else {
        format!("/{}", trimmed.trim_matches('/'))
    }
}

fn contract_test(mappings: &[FlutterMapping]) -> String {
    let mut unique = BTreeSet::new();
    let mut body = String::new();
    for mapping in mappings {
        if mapping.status == "unmatched" {
            continue;
        }
        let method = mapping.call.method.to_ascii_uppercase();
        let path = mapping.call.path.clone();
        if !unique.insert((method.clone(), path.clone())) {
            continue;
        }
        let function = match method.as_str() {
            "GET" => "get",
            "POST" => "post",
            "PUT" => "put",
            "PATCH" => "patch",
            "DELETE" => "delete",
            _ => "get",
        };
        let safe_path = dart_string(&path);
        let safe_name = dart_string(&format!("{method} {path}"));
        if path.contains('{') || path.contains(':') {
            body.push_str(&format!(
                "  test('{safe_name}', () {{}}, skip: 'path parameter needs a fixture');\n",
            ));
        } else {
            body.push_str(&format!(
                "  test('{safe_name}', () async {{\n    final response = await http.{function}(Uri.parse('$baseUrl{safe_path}'));\n    expect(response.statusCode, isNot(404), reason: 'route must exist');\n  }});\n",
            ));
        }
        if unique.len() >= 50 {
            break;
        }
    }
    if body.is_empty() {
        return String::new();
    }
    format!(
        "// Generated smoke contract. Add fixtures before asserting payloads.\nimport 'package:http/http.dart' as http;\nimport 'package:test/test.dart';\n\nconst baseUrl = String.fromEnvironment('API_BASE_URL', defaultValue: 'http://127.0.0.1:8000');\n\nvoid main() {{\n  group('Flutter API contract', () {{\n{body}  }});\n}}\n"
    )
}

fn dart_string(value: &str) -> String {
    value.replace('\\', "\\\\").replace('\'', "\\'")
}

fn base_for(raw_path: &str, bases: &[String]) -> Option<String> {
    if raw_path.starts_with("http://") || raw_path.starts_with("https://") {
        return url::Url::parse(raw_path).ok().and_then(|parsed| {
            parsed.host_str().map(|host| {
                let port = parsed
                    .port()
                    .map(|port| format!(":{port}"))
                    .unwrap_or_default();
                format!("{}://{}{}", parsed.scheme(), host, port)
            })
        });
    }
    bases.first().cloned()
}

fn normalize_path(raw_path: &str, base: Option<&str>) -> String {
    if (raw_path.starts_with("http://") || raw_path.starts_with("https://"))
        && let Ok(parsed) = url::Url::parse(raw_path)
    {
        return clean_path(parsed.path());
    }
    let mut path = raw_path.to_string();
    if let Some(base) = base {
        path = path.replace(base, "");
    }
    path = path
        .replace("${baseUrl}", "")
        .replace("$baseUrl", "")
        .replace("${apiBaseUrl}", "")
        .replace("$apiBaseUrl", "");
    clean_path(&path)
}

fn clean_path(path: &str) -> String {
    static PARAM_RE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\$\{[^}]+\}|\$[A-Za-z_]\w*").expect("dart param regex"));
    let without_query = path.split(['?', '#']).next().unwrap_or(path);
    let replaced = PARAM_RE.replace_all(without_query, "{param}");
    let trimmed = replaced.trim_end_matches('/');
    if trimmed.is_empty() {
        "/".to_string()
    } else {
        format!("/{}", trimmed.trim_start_matches('/'))
    }
}

fn line_at(text: &str, offset: usize) -> usize {
    text[..offset.min(text.len())]
        .bytes()
        .filter(|byte| *byte == b'\n')
        .count()
        + 1
}

fn collect(root: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
    if out.len() >= 5_000 {
        return Ok(());
    }
    for entry in fs::read_dir(root)
        .map_err(|error| CoreError::Other(format!("reading {}: {error}", root.display())))?
        .flatten()
    {
        let path = entry.path();
        let Ok(metadata) = fs::symlink_metadata(&path) else {
            continue;
        };
        if metadata.file_type().is_symlink() {
            continue;
        }
        if metadata.is_dir() {
            let name = path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or_default();
            if matches!(
                name,
                ".dart_tool"
                    | "build"
                    | ".git"
                    | "ios"
                    | "android"
                    | "macos"
                    | "windows"
                    | "linux"
                    | "web"
            ) {
                continue;
            }
            collect(&path, out)?;
        } else if metadata.is_file() && is_dart_source(&path) {
            out.push(path);
        }
    }
    Ok(())
}

fn is_dart_source(path: &Path) -> bool {
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default();
    path.extension().and_then(|extension| extension.to_str()) == Some("dart")
        && !name.ends_with(".g.dart")
        && !name.ends_with(".freezed.dart")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scans_http_and_dio_calls() {
        let dir = tempfile::tempdir().expect("temp");
        std::fs::create_dir_all(dir.path().join("lib/services")).expect("lib");
        std::fs::write(
            dir.path().join("lib/services/api.dart"),
            "const baseUrl = 'https://api.example.test';\nclass PostsApi {\n  Future<void> load() async {\n    await http.get(Uri.parse('$baseUrl/api/posts'));\n    await dio.post('/api/posts/$postId', data: {'title': title, 'body': body});\n  }\n}\n",
        )
        .expect("write");

        let scan = scan(dir.path()).expect("scan");
        assert_eq!(scan.calls.len(), 2);
        assert_eq!(scan.calls[0].method, "GET");
        assert_eq!(scan.calls[0].path, "/api/posts");
        assert_eq!(scan.calls[1].method, "POST");
        assert_eq!(scan.calls[1].path, "/api/posts/{param}");
        assert_eq!(scan.calls[0].service.as_deref(), Some("PostsApi"));
        assert_eq!(scan.calls[1].payload_fields, vec!["body", "title"]);
    }

    #[test]
    fn maps_calls_with_api_prefix_and_rust_routes() {
        let dir = tempfile::tempdir().expect("temp");
        std::fs::create_dir_all(dir.path().join("lib")).expect("lib");
        std::fs::write(
            dir.path().join("lib/api.dart"),
            "class Api { Future<void> load() async { await http.get('/api/posts/$postId'); } }",
        )
        .expect("write");
        let laravel = vec![ApiEndpoint {
            method: "GET".to_string(),
            path: "/posts/{post}".to_string(),
            handler: Some("PostController@show".to_string()),
            source: None,
        }];
        let rust = vec![("GET".to_string(), "/posts/{post}".to_string())];
        let report = analyze(dir.path(), &laravel, Some(&rust)).expect("analyze");
        assert_eq!(report.mapped, 1);
        assert_eq!(report.rust_present, 1);
        assert_eq!(report.mappings[0].status, "mapped");
        assert!(report.contract_test.contains("GET /api/posts/{param}"));
        assert!(
            report
                .contract_test
                .contains("path parameter needs a fixture")
        );
    }

    #[test]
    fn reports_refresh_flows_and_unmatched_calls() {
        let dir = tempfile::tempdir().expect("temp");
        std::fs::create_dir_all(dir.path().join("lib")).expect("lib");
        std::fs::write(
            dir.path().join("lib/auth.dart"),
            "class Auth { final refreshToken = 1; Future<void> x() async { await http.get('/missing'); } }",
        )
        .expect("write");
        let report = analyze(dir.path(), &[], None).expect("analyze");
        assert_eq!(report.unmapped, 1);
        assert_eq!(report.refresh_flows.len(), 1);
        assert!(!report.rust_checked);
    }

    #[test]
    fn scans_raw_http_requests_and_full_urls() {
        let dir = tempfile::tempdir().expect("temp");
        std::fs::create_dir_all(dir.path().join("lib")).expect("lib");
        std::fs::write(
            dir.path().join("lib/raw.dart"),
            "Future<void> remove(String id) async { await http.Request('DELETE', Uri.parse('https://api.example.test/posts/$id')); }",
        )
        .expect("write");
        let scan = scan(dir.path()).expect("scan");
        assert_eq!(scan.calls.len(), 1);
        assert_eq!(scan.calls[0].method, "DELETE");
        assert_eq!(scan.calls[0].path, "/posts/{param}");
        assert_eq!(
            scan.calls[0].base_url.as_deref(),
            Some("https://api.example.test")
        );
    }
}
