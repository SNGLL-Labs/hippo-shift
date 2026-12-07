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

static CLASS_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\bclass\s+([A-Za-z_]\w*)").expect("class regex"));
static BASE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)(?:baseUrl|base_url|apiBaseUrl|api_base_url|apiUrl|api_url|API_URL)\s*[:=]\s*['"]([^'"]+)['"]"#)
        .expect("base regex")
});
static CALL_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?xs)\b(?P<client>[A-Za-z_]\w*)\s*\.\s*(?P<method>get|post|put|patch|delete)\s*(?:<[^>]*>)?\s*\((?P<args>[^;]{0,500})",
    )
    .expect("call regex")
});
static REQUEST_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?xs)Request\s*\(\s*['"](?P<method>GET|POST|PUT|PATCH|DELETE)['"]\s*,\s*(?P<args>[^;]{0,300})"#,
    )
    .expect("request regex")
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

        for capture in REFRESH_RE.captures_iter(&text) {
            let marker = capture[1].to_string();
            let offset = capture.get(0).map(|m| m.start()).unwrap_or(0);
            refresh_flows.push(RefreshFlow {
                file: relative.clone(),
                line: line_at(&text, offset),
                marker,
            });
        }

        let classes: Vec<(usize, String)> = CLASS_RE
            .captures_iter(&text)
            .filter_map(|capture| Some((capture.get(0)?.start(), capture[1].to_string())))
            .collect();

        for capture in CALL_RE.captures_iter(&text) {
            let Some(method) = capture.name("method").map(|m| m.as_str()) else {
                continue;
            };
            let args = capture.name("args").map(|m| m.as_str()).unwrap_or_default();
            let Some(raw_path) = first_quoted(args) else {
                continue;
            };
            let offset = capture.get(0).map(|m| m.start()).unwrap_or(0);
            let service = classes
                .iter()
                .rev()
                .find(|(position, _)| *position <= offset)
                .map(|(_, name)| name.clone());
            let base_url = base_for(&raw_path, &file_bases);
            calls.push(FlutterCall {
                service,
                method: method.to_ascii_uppercase(),
                path: normalize_path(&raw_path, base_url.as_deref()),
                raw_path,
                base_url,
                client: capture
                    .name("client")
                    .map(|m| m.as_str().to_string())
                    .unwrap_or_default(),
                file: relative.clone(),
                line: line_at(&text, offset),
                auth,
                refresh: !refresh_flows.is_empty(),
            });
        }

        for capture in REQUEST_RE.captures_iter(&text) {
            let Some(method) = capture.name("method").map(|m| m.as_str()) else {
                continue;
            };
            let args = capture.name("args").map(|m| m.as_str()).unwrap_or_default();
            let Some(raw_path) = first_quoted(args) else {
                continue;
            };
            let offset = capture.get(0).map(|m| m.start()).unwrap_or(0);
            let service = classes
                .iter()
                .rev()
                .find(|(position, _)| *position <= offset)
                .map(|(_, name)| name.clone());
            let base_url = base_for(&raw_path, &file_bases);
            calls.push(FlutterCall {
                service,
                method: method.to_string(),
                path: normalize_path(&raw_path, base_url.as_deref()),
                raw_path,
                base_url,
                client: "Request".to_string(),
                file: relative.clone(),
                line: line_at(&text, offset),
                auth,
                refresh: !refresh_flows.is_empty(),
            });
        }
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

fn first_quoted(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        let quote = bytes[index];
        if quote == b'\'' || quote == b'"' {
            let start = index + 1;
            let mut end = start;
            while end < bytes.len() {
                if bytes[end] == b'\\' {
                    end += 2;
                    continue;
                }
                if bytes[end] == quote {
                    return Some(text[start..end].to_string());
                }
                end += 1;
            }
            return None;
        }
        index += 1;
    }
    None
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
    if raw_path.starts_with("http://") || raw_path.starts_with("https://") {
        if let Ok(parsed) = url::Url::parse(raw_path) {
            return clean_path(parsed.path());
        }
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
            "const baseUrl = 'https://api.example.test';\nclass PostsApi {\n  Future<void> load() async {\n    await http.get(Uri.parse('$baseUrl/api/posts'));\n    await dio.post('/api/posts/$postId');\n  }\n}\n",
        )
        .expect("write");

        let scan = scan(dir.path()).expect("scan");
        assert_eq!(scan.calls.len(), 2);
        assert_eq!(scan.calls[0].method, "GET");
        assert_eq!(scan.calls[0].path, "/api/posts");
        assert_eq!(scan.calls[1].method, "POST");
        assert_eq!(scan.calls[1].path, "/api/posts/{param}");
        assert_eq!(scan.calls[0].service.as_deref(), Some("PostsApi"));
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
