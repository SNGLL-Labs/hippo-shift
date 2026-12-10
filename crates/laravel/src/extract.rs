use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::LazyLock,
};

use regex::Regex;
use serde::{Deserialize, Serialize};
use tree_sitter::{Node, Parser};

use forge_core::Result;

use crate::scanner::{read_text, walk_files};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RouteInfo {
    pub method: String,
    pub path: String,
    pub handler: Option<String>,
    pub middleware: Vec<String>,
    pub source: String,
    pub line: u32,
    pub confidence: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RelationInfo {
    pub method: String,
    pub kind: String,
    pub target: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelInfo {
    pub class: String,
    pub file: String,
    pub table: Option<String>,
    pub fillable: Vec<String>,
    pub casts: BTreeMap<String, String>,
    pub relations: Vec<RelationInfo>,
    pub line: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FormRequestInfo {
    pub class: String,
    pub file: String,
    pub rules: BTreeMap<String, String>,
    pub line: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResourceInfo {
    pub class: String,
    pub file: String,
    pub line: u32,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PolicyInfo {
    pub class: String,
    pub file: String,
    pub line: u32,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NotificationInfo {
    pub class: String,
    pub file: String,
    pub line: u32,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServiceInfo {
    pub class: String,
    pub methods: Vec<String>,
    pub file: String,
    pub line: u32,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JobInfo {
    pub class: String,
    pub file: String,
    pub line: u32,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EventInfo {
    pub class: String,
    pub file: String,
    pub line: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ListenerInfo {
    pub class: String,
    pub event: Option<String>,
    pub file: String,
    pub line: u32,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MiddlewareInfo {
    pub class: String,
    pub file: String,
    pub line: u32,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConfigField {
    pub key: String,
    pub env: Option<String>,
    pub default: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConfigInfo {
    pub section: String,
    pub file: String,
    pub fields: Vec<ConfigField>,
    pub line: u32,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ColumnInfo {
    pub name: String,
    pub kind: String,
    pub nullable: bool,
    pub default: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MigrationInfo {
    pub table: String,
    pub file: String,
    pub columns: Vec<ColumnInfo>,
    pub line: u32,
}

static ROUTE_CALL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"Route::(get|post|put|patch|delete|options|any)\(\s*['"]([^'"]+)['"]\s*,\s*(.+)$"#)
        .expect("route pattern")
});

static ROUTE_RESOURCE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"Route::(apiResource|resource)\(\s*['"]([^'"]+)['"]\s*,\s*([\w\\]+)"#)
        .expect("resource pattern")
});

static HANDLER_CLASS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"([\w\\]+)::class\s*,\s*['"](\w+)['"]"#).expect("handler pattern")
});

static HANDLER_STRING: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"['"]([\w\\]+)@(\w+)['"]"#).expect("handler string pattern"));

static MIDDLEWARE_ARRAY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"->middleware\(\s*\[([^\]]*)\]").expect("middleware array pattern")
});

static MIDDLEWARE_SINGLE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"->middleware\(\s*['"]([^'"]+)['"]"#).expect("middleware pattern")
});

static QUOTED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"['"]([^'"]+)['"]"#).expect("quoted pattern"));

static MODEL_CLASS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"class\s+(\w+)\s+extends\s+(?:Model|Authenticatable)").expect("model class")
});

static MODEL_TABLE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"\$table\s*=\s*['"]([^'"]+)['"]"#).expect("model table"));

static MODEL_FILLABLE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?s)\$fillable\s*=\s*\[([^\]]*)\]").expect("model fillable"));

static MODEL_CASTS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?s)\$casts\s*=\s*\[([^\]]*)\]").expect("model casts"));

static CAST_PAIR: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"['"](\w+)['"]\s*=>\s*(?:['"]([^'"]+)['"]|([\w\\]+)::class)"#).expect("cast pair")
});

static RELATION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?s)function\s+(\w+)\s*\([^)]*\)[^{]*\{.{0,300}?return\s+\$this->(hasMany|hasOne|belongsTo|belongsToMany|morphMany|morphOne|morphTo|hasManyThrough)\(\s*([\w\\]+)::class",
    )
    .expect("relation pattern")
});

static REQUEST_CLASS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"class\s+(\w+)\s+extends\s+FormRequest").expect("request class"));

static RULES_BODY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?s)function\s+rules\s*\(\s*\)[^{]*\{(.*?)\}").expect("rules body")
});

static RULE_STRING: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"['"]([\w.\*]+)['"]\s*=>\s*['"]([^'"]+)['"]"#).expect("rule string")
});

static RULE_ARRAY: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"['"]([\w.\*]+)['"]\s*=>\s*\[([^\]]*)\]"#).expect("rule array"));

static SCHEMA_CREATE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"Schema::create\(\s*['"]([^'"]+)['"]"#).expect("schema create"));

static COLUMN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"\$table->(\w+)\(\s*['"]([^'"]+)['"]"#).expect("column pattern"));

static DEFAULT_VALUE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"default\(\s*['"]?([^'")]+)['"]?\s*\)"#).expect("default value pattern")
});

fn line_of(text: &str, byte: usize) -> u32 {
    text.as_bytes()[..byte.min(text.len())]
        .iter()
        .filter(|byte| **byte == b'\n')
        .count() as u32
        + 1
}

fn handler_of(raw: &str) -> Option<String> {
    if let Some(captures) = HANDLER_CLASS.captures(raw) {
        return Some(format!("{}@{}", &captures[1], &captures[2]));
    }
    if let Some(captures) = HANDLER_STRING.captures(raw) {
        return Some(format!("{}@{}", &captures[1], &captures[2]));
    }
    let trimmed = raw.trim().trim_end_matches(';').trim();
    if trimmed.is_empty() || trimmed.starts_with("fn") || trimmed.starts_with("function") {
        None
    } else {
        Some(trimmed.to_string())
    }
}

fn middleware_of(line: &str) -> Vec<String> {
    if let Some(captures) = MIDDLEWARE_ARRAY.captures(line) {
        return QUOTED
            .captures_iter(&captures[1])
            .map(|item| item[1].to_string())
            .collect();
    }
    MIDDLEWARE_SINGLE
        .captures(line)
        .map(|captures| vec![captures[1].to_string()])
        .unwrap_or_default()
}
fn node_text<'a>(node: Node<'_>, source: &'a str) -> &'a str {
    &source[node.byte_range()]
}

fn call_name<'a>(node: Node<'_>, source: &'a str) -> Option<&'a str> {
    node.child_by_field_name("name")
        .map(|name| node_text(name, source))
}

fn call_scope<'a>(node: Node<'_>, source: &'a str) -> Option<&'a str> {
    node.child_by_field_name("scope")
        .map(|scope| node_text(scope, source))
}

fn first_argument<'tree>(node: Node<'tree>, _source: &str) -> Option<Node<'tree>> {
    let arguments = node.child_by_field_name("arguments")?;
    let mut cursor = arguments.walk();
    arguments
        .named_children(&mut cursor)
        .find(|child| child.kind() == "argument")
}

fn first_string(node: Node<'_>, source: &str) -> Option<String> {
    if node.kind() == "string_content" {
        return Some(node_text(node, source).to_string());
    }
    let mut cursor = node.walk();
    for child in node.named_children(&mut cursor) {
        if let Some(value) = first_string(child, source) {
            return Some(value);
        }
    }
    None
}

fn all_strings(node: Node<'_>, source: &str, out: &mut Vec<String>) {
    if node.kind() == "string_content" {
        out.push(node_text(node, source).to_string());
        return;
    }
    let mut cursor = node.walk();
    for child in node.named_children(&mut cursor) {
        all_strings(child, source, out);
    }
}

fn call_strings(node: Node<'_>, source: &str) -> Vec<String> {
    let mut values = Vec::new();
    if let Some(arguments) = node.child_by_field_name("arguments") {
        all_strings(arguments, source, &mut values);
    }
    values
}

fn chain_context<'a>(mut node: Node<'a>, source: &str) -> (Vec<String>, Vec<String>) {
    let mut prefixes = Vec::new();
    let mut middleware = Vec::new();
    loop {
        match node.kind() {
            "member_call_expression" => {
                if let Some(name) = call_name(node, source) {
                    match name {
                        "prefix" => {
                            if let Some(value) = call_strings(node, source).into_iter().next() {
                                prefixes.push(value);
                            }
                        }
                        "middleware" => middleware.extend(call_strings(node, source)),
                        _ => {}
                    }
                }
                let Some(object) = node.child_by_field_name("object") else {
                    break;
                };
                node = object;
            }
            "scoped_call_expression" => {
                if let Some(name) = call_name(node, source) {
                    match name {
                        "prefix" => {
                            if let Some(value) = call_strings(node, source).into_iter().next() {
                                prefixes.push(value);
                            }
                        }
                        "middleware" => middleware.extend(call_strings(node, source)),
                        _ => {}
                    }
                }
                break;
            }
            _ => break,
        }
    }
    (prefixes, middleware)
}

fn route_context(node: Node<'_>, source: &str) -> (Vec<String>, Vec<String>) {
    let mut prefixes = Vec::new();
    let mut middleware = Vec::new();
    let mut current = node;
    while let Some(parent) = current.parent() {
        if parent.kind() == "member_call_expression" {
            match call_name(parent, source) {
                Some("middleware") => middleware.extend(call_strings(parent, source)),
                Some("prefix") => {
                    if let Some(value) = call_strings(parent, source).into_iter().next() {
                        prefixes.push(value);
                    }
                }
                Some("group") => {
                    if let Some(object) = parent.child_by_field_name("object") {
                        let (group_prefixes, group_middleware) = chain_context(object, source);
                        prefixes.extend(group_prefixes);
                        middleware.extend(group_middleware);
                    }
                }
                _ => {}
            }
        }
        current = parent;
    }
    prefixes.reverse();
    middleware.reverse();
    (prefixes, middleware)
}

fn joined_path(prefixes: &[String], path: &str) -> String {
    let mut parts: Vec<String> = prefixes
        .iter()
        .map(|value| value.trim_matches('/').to_string())
        .filter(|value| !value.is_empty())
        .collect();
    let route = path.trim_matches('/');
    if !route.is_empty() {
        parts.push(route.to_string());
    }
    if parts.is_empty() {
        "/".to_string()
    } else {
        format!("/{}", parts.join("/"))
    }
}

fn route_handler(node: Node<'_>, source: &str) -> Option<String> {
    let arguments = node.child_by_field_name("arguments")?;
    let mut cursor = arguments.walk();
    let argument = arguments
        .named_children(&mut cursor)
        .filter(|child| child.kind() == "argument")
        .nth(1)?;
    handler_of(node_text(argument, source))
}

fn routes_ast(relative_text: &str, text: &str) -> Option<Vec<RouteInfo>> {
    let mut parser = Parser::new();
    if parser
        .set_language(&tree_sitter_php::LANGUAGE_PHP.into())
        .is_err()
    {
        return None;
    }
    let tree = parser.parse(text, None)?;
    if tree.root_node().has_error() {
        return None;
    }
    let mut found = Vec::new();
    let mut stack = vec![tree.root_node()];
    while let Some(node) = stack.pop() {
        if node.kind() == "scoped_call_expression" {
            let scope = call_scope(node, text).unwrap_or_default();
            let name = call_name(node, text).unwrap_or_default();
            if scope.trim_start_matches('\\') == "Route" {
                let (prefixes, mut middleware) = route_context(node, text);
                middleware.dedup();
                if name.eq_ignore_ascii_case("apiResource") || name.eq_ignore_ascii_case("resource")
                {
                    if let Some(base_arg) = first_argument(node, text)
                        && let Some(base) = first_string(base_arg, text)
                    {
                        let base = joined_path(&prefixes, &base);
                        let controller = node
                            .child_by_field_name("arguments")
                            .and_then(|arguments| {
                                let mut cursor = arguments.walk();
                                arguments
                                    .named_children(&mut cursor)
                                    .filter(|child| child.kind() == "argument")
                                    .nth(1)
                            })
                            .map(|argument| {
                                node_text(argument, text)
                                    .trim_start_matches('\\')
                                    .trim_end_matches("::class")
                                    .trim()
                                    .to_string()
                            })
                            .unwrap_or_default();
                        for (method, suffix, action) in [
                            ("GET", "", "index"),
                            ("POST", "", "store"),
                            ("GET", "/{id}", "show"),
                            ("PUT", "/{id}", "update"),
                            ("PATCH", "/{id}", "update"),
                            ("DELETE", "/{id}", "destroy"),
                        ] {
                            found.push(RouteInfo {
                                method: method.to_string(),
                                path: format!("{base}{suffix}"),
                                handler: if controller.is_empty() {
                                    None
                                } else {
                                    Some(format!("{controller}@{action}"))
                                },
                                middleware: middleware.clone(),
                                source: relative_text.to_string(),
                                line: node.start_position().row as u32 + 1,
                                confidence: 0.98,
                            });
                        }
                    }
                } else if matches!(
                    name.to_ascii_lowercase().as_str(),
                    "get" | "post" | "put" | "patch" | "delete" | "options" | "any"
                ) && let Some(path_arg) = first_argument(node, text)
                    && let Some(path) = first_string(path_arg, text)
                {
                    found.push(RouteInfo {
                        method: name.to_ascii_uppercase(),
                        path: joined_path(&prefixes, &path),
                        handler: route_handler(node, text),
                        middleware,
                        source: relative_text.to_string(),
                        line: node.start_position().row as u32 + 1,
                        confidence: 0.98,
                    });
                }
            }
        }
        let mut cursor = node.walk();
        for child in node.named_children(&mut cursor) {
            stack.push(child);
        }
    }
    Some(found)
}

pub fn routes(root: &Path) -> Result<Vec<RouteInfo>> {
    let mut found = Vec::new();
    for relative in walk_files(root)? {
        let relative_text = relative.to_string_lossy().replace('\\', "/");
        if !relative_text.starts_with("routes/") || !relative_text.ends_with(".php") {
            continue;
        }
        let Some(text) = read_text(root, &relative)? else {
            continue;
        };
        if let Some(mut ast_routes) = routes_ast(&relative_text, &text) {
            found.append(&mut ast_routes);
        } else {
            found.extend(routes_regex_file(&relative_text, &text));
        }
    }
    Ok(found)
}

fn routes_regex_file(relative_text: &str, text: &str) -> Vec<RouteInfo> {
    let mut found = Vec::new();
    for (index, line) in text.lines().enumerate() {
        if !line.contains("Route::") {
            continue;
        }

        if let Some(captures) = ROUTE_CALL.captures(line) {
            let method = captures[1].to_uppercase();
            let path = format!("/{}", captures[2].trim_start_matches('/'));
            found.push(RouteInfo {
                method,
                path,
                handler: handler_of(&captures[3]),
                middleware: middleware_of(line),
                source: relative_text.to_string(),
                line: index as u32 + 1,
                confidence: 0.9,
            });
            continue;
        }

        if let Some(captures) = ROUTE_RESOURCE.captures(line) {
            let controller = &captures[3];
            let base = format!("/{}", captures[2].trim_start_matches('/'));
            let base = base.trim_end_matches('/').to_string();
            let middleware = middleware_of(line);
            for (method, suffix, action) in [
                ("GET", "", "index"),
                ("POST", "", "store"),
                ("GET", "/{id}", "show"),
                ("PUT", "/{id}", "update"),
                ("PATCH", "/{id}", "update"),
                ("DELETE", "/{id}", "destroy"),
            ] {
                found.push(RouteInfo {
                    method: method.to_string(),
                    path: format!("{base}{suffix}"),
                    handler: Some(format!("{controller}@{action}")),
                    middleware: middleware.clone(),
                    source: relative_text.to_string(),
                    line: index as u32 + 1,
                    confidence: 0.85,
                });
            }
        }
    }
    found
}

fn php_files_under(root: &Path, prefix: &str) -> Result<Vec<(PathBuf, String)>> {
    let mut files = Vec::new();
    for relative in walk_files(root)? {
        let relative_text = relative.to_string_lossy().replace('\\', "/");
        if !relative_text.starts_with(prefix) || !relative_text.ends_with(".php") {
            continue;
        }
        if let Some(text) = read_text(root, &relative)? {
            files.push((relative, text));
        }
    }
    Ok(files)
}

pub fn models(root: &Path) -> Result<Vec<ModelInfo>> {
    let mut found = Vec::new();

    for (relative, text) in php_files_under(root, "app/")? {
        let Some(class) = MODEL_CLASS.captures(&text) else {
            continue;
        };
        let class_name = class[1].to_string();
        let class_offset = class.get(0).map(|item| item.start()).unwrap_or(0);

        let table = MODEL_TABLE
            .captures(&text)
            .map(|captures| captures[1].to_string());

        let fillable = MODEL_FILLABLE
            .captures(&text)
            .map(|captures| {
                QUOTED
                    .captures_iter(&captures[1])
                    .map(|item| item[1].to_string())
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();

        let mut casts = BTreeMap::new();
        if let Some(captures) = MODEL_CASTS.captures(&text) {
            for pair in CAST_PAIR.captures_iter(&captures[1]) {
                let cast = pair
                    .get(2)
                    .map(|value| value.as_str().to_string())
                    .or_else(|| pair.get(3).map(|value| value.as_str().to_string()))
                    .unwrap_or_default();
                casts.insert(pair[1].to_string(), cast);
            }
        }

        let relations = RELATION
            .captures_iter(&text)
            .map(|captures| RelationInfo {
                method: captures[1].to_string(),
                kind: captures[2].to_string(),
                target: captures[3].trim_start_matches('\\').to_string(),
            })
            .collect();

        found.push(ModelInfo {
            class: class_name,
            file: relative.to_string_lossy().replace('\\', "/"),
            table,
            fillable,
            casts,
            relations,
            line: line_of(&text, class_offset),
        });
    }

    Ok(found)
}

pub fn requests(root: &Path) -> Result<Vec<FormRequestInfo>> {
    let mut found = Vec::new();

    for (relative, text) in php_files_under(root, "app/Http/Requests/")? {
        let Some(class) = REQUEST_CLASS.captures(&text) else {
            continue;
        };
        let class_offset = class.get(0).map(|item| item.start()).unwrap_or(0);

        let mut rules = BTreeMap::new();
        if let Some(body) = RULES_BODY.captures(&text) {
            for rule in RULE_STRING.captures_iter(&body[1]) {
                rules.insert(rule[1].to_string(), rule[2].to_string());
            }
            for rule in RULE_ARRAY.captures_iter(&body[1]) {
                if rules.contains_key(&rule[1]) {
                    continue;
                }
                let joined = QUOTED
                    .captures_iter(&rule[2])
                    .map(|item| item[1].to_string())
                    .collect::<Vec<_>>()
                    .join("|");
                rules.insert(rule[1].to_string(), joined);
            }
        }

        found.push(FormRequestInfo {
            class: class[1].to_string(),
            file: relative.to_string_lossy().replace('\\', "/"),
            rules,
            line: line_of(&text, class_offset),
        });
    }

    Ok(found)
}

pub fn migrations(root: &Path) -> Result<Vec<MigrationInfo>> {
    let mut found = Vec::new();

    for (relative, text) in php_files_under(root, "database/migrations/")? {
        let Some(table) = SCHEMA_CREATE.captures(&text) else {
            continue;
        };
        let table_offset = table.get(0).map(|item| item.start()).unwrap_or(0);
        let mut columns: Vec<ColumnInfo> = Vec::new();

        for captures in COLUMN.captures_iter(&text) {
            let kind = captures[1].to_string();
            let name = captures[2].to_string();
            let tail_start = captures.get(0).map(|item| item.end()).unwrap_or(0);
            let tail_end = text[tail_start..]
                .find(';')
                .map(|offset| tail_start + offset)
                .unwrap_or(tail_start);
            let tail = &text[tail_start..tail_end];

            let default = DEFAULT_VALUE
                .captures(tail)
                .map(|item| item[1].trim().to_string());

            columns.push(ColumnInfo {
                name,
                kind,
                nullable: tail.contains("nullable"),
                default,
            });
        }

        for (marker_kind, column_kind, names) in [
            ("id", "id", vec!["id"]),
            ("timestamps", "timestamp", vec!["created_at", "updated_at"]),
            ("softDeletes", "timestamp", vec!["deleted_at"]),
        ] {
            let marker = format!("$table->{marker_kind}()");
            if text.contains(marker.as_str()) {
                for name in names {
                    if !columns.iter().any(|column| column.name == name) {
                        columns.push(ColumnInfo {
                            name: name.to_string(),
                            kind: column_kind.to_string(),
                            nullable: column_kind != "id",
                            default: None,
                        });
                    }
                }
            }
        }

        found.push(MigrationInfo {
            table: table[1].to_string(),
            file: relative.to_string_lossy().replace('\\', "/"),
            columns,
            line: line_of(&text, table_offset),
        });
    }

    Ok(found)
}

#[cfg(test)]
#[allow(clippy::items_after_test_module)]
mod tests {
    use super::*;

    fn fixture() -> tempfile::TempDir {
        let dir = tempfile::tempdir().expect("temp dir");
        std::fs::create_dir_all(dir.path().join("routes")).expect("routes");
        std::fs::create_dir_all(dir.path().join("app/Models")).expect("models");
        std::fs::create_dir_all(dir.path().join("app/Http/Requests")).expect("requests");
        std::fs::create_dir_all(dir.path().join("database/migrations")).expect("migrations");

        std::fs::write(
            dir.path().join("routes/api.php"),
            r#"<?php
Route::get('/posts/{post}', [PostController::class, 'show'])->middleware(['auth:sanctum']);
Route::post('/posts', [PostController::class, 'store']);
Route::apiResource('comments', CommentController::class);
Route::prefix('admin')->middleware(['auth'])->group(function () {
    Route::get('/stats', [StatsController::class, 'index']);
});
"#,
        )
        .expect("routes");

        std::fs::write(
            dir.path().join("app/Models/Post.php"),
            r#"<?php
namespace App\Models;
class Post extends Model
{
    protected $table = 'blog_posts';
    protected $fillable = ['title', 'body', 'user_id'];
    protected $casts = ['published_at' => 'datetime', 'meta' => 'array'];
    public function user() { return $this->belongsTo(User::class); }
    public function comments() { return $this->hasMany(Comment::class); }
}
"#,
        )
        .expect("model");

        std::fs::write(
            dir.path().join("app/Http/Requests/StorePostRequest.php"),
            r#"<?php
namespace App\Http\Requests;
class StorePostRequest extends FormRequest
{
    public function rules(): array
    {
        return [
            'title' => 'required|string|max:255',
            'body' => ['required', 'string'],
            'user_id' => ['required', 'exists:users,id'],
        ];
    }
}
"#,
        )
        .expect("request");

        std::fs::write(
            dir.path()
                .join("database/migrations/2024_01_01_create_posts.php"),
            r#"<?php
Schema::create('blog_posts', function (Blueprint $table) {
    $table->id();
    $table->string('title');
    $table->text('body')->nullable();
    $table->boolean('published')->default(false);
    $table->timestamps();
});
"#,
        )
        .expect("migration");

        dir
    }

    #[test]
    fn extracts_routes_resources_and_middleware() {
        let dir = fixture();
        let routes = routes(dir.path()).expect("routes");
        assert!(routes.iter().any(|route| route.method == "GET"
            && route.path == "/posts/{post}"
            && route.handler.as_deref() == Some("PostController@show")
            && route.middleware.contains(&"auth:sanctum".to_string())));
        assert!(
            routes
                .iter()
                .any(|route| route.method == "POST" && route.path == "/comments")
        );
        assert!(
            routes
                .iter()
                .any(|route| route.method == "DELETE" && route.path == "/comments/{id}")
        );
        assert!(routes.iter().any(|route| route.method == "GET"
            && route.path == "/admin/stats"
            && route.middleware.contains(&"auth".to_string())));
    }

    #[test]
    fn extracts_models_with_casts_and_relations() {
        let dir = fixture();
        let models = models(dir.path()).expect("models");
        let post = models
            .iter()
            .find(|model| model.class == "Post")
            .expect("post");
        assert_eq!(post.table.as_deref(), Some("blog_posts"));
        assert_eq!(post.fillable, vec!["title", "body", "user_id"]);
        assert_eq!(
            post.casts.get("published_at").map(String::as_str),
            Some("datetime")
        );
        assert!(
            post.relations
                .iter()
                .any(|relation| relation.kind == "belongsTo")
        );
        assert!(
            post.relations
                .iter()
                .any(|relation| relation.kind == "hasMany")
        );
    }

    #[test]
    fn extracts_form_request_rules_in_both_syntaxes() {
        let dir = fixture();
        let requests = requests(dir.path()).expect("requests");
        let request = requests
            .iter()
            .find(|request| request.class == "StorePostRequest")
            .expect("request");
        assert_eq!(
            request.rules.get("title").map(String::as_str),
            Some("required|string|max:255")
        );
        assert_eq!(
            request.rules.get("body").map(String::as_str),
            Some("required|string")
        );
        assert_eq!(
            request.rules.get("user_id").map(String::as_str),
            Some("required|exists:users,id")
        );
    }

    #[test]
    fn extracts_migrations_with_columns() {
        let dir = fixture();
        let migrations = migrations(dir.path()).expect("migrations");
        let migration = migrations
            .iter()
            .find(|migration| migration.table == "blog_posts")
            .expect("migration");
        assert!(migration.columns.iter().any(|column| column.name == "id"));
        assert!(
            migration
                .columns
                .iter()
                .any(|column| column.name == "body" && column.nullable && column.kind == "text")
        );
        assert!(
            migration
                .columns
                .iter()
                .any(|column| column.name == "published"
                    && column.default.as_deref() == Some("false"))
        );
        assert!(
            migration
                .columns
                .iter()
                .any(|column| column.name == "created_at"
                    && column.kind == "timestamp"
                    && column.nullable)
        );
        assert!(
            migration
                .columns
                .iter()
                .any(|column| column.name == "updated_at" && column.kind == "timestamp")
        );
    }
}

static CONFIG_ENV: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"'([^']+)'\s*=>\s*env\(\s*'([^']+)'(?:\s*,\s*([^)]*))?\)"#)
        .expect("config env pattern")
});

pub fn configs(root: &Path) -> Result<Vec<ConfigInfo>> {
    let mut configs = Vec::new();
    for relative in walk_files(root)? {
        let file = relative.to_string_lossy().replace('\\', "/");
        if !file.starts_with("config/") || !file.ends_with(".php") {
            continue;
        }
        let Some(text) = read_text(root, &relative)? else {
            continue;
        };
        let section = Path::new(&file)
            .file_stem()
            .and_then(|value| value.to_str())
            .unwrap_or("app")
            .to_string();
        let mut fields = Vec::new();
        for (index, line) in text.lines().enumerate() {
            let Some(captures) = CONFIG_ENV.captures(line) else {
                continue;
            };
            let key = captures.get(1).map(|value| value.as_str()).unwrap_or("");
            let env = captures.get(2).map(|value| value.as_str()).unwrap_or("");
            if key.is_empty() || env.is_empty() {
                continue;
            }
            let default = captures
                .get(3)
                .map(|value| value.as_str().trim().to_string())
                .filter(|value| !value.is_empty());
            fields.push(ConfigField {
                key: key.to_string(),
                env: Some(env.to_string()),
                default,
            });
            if fields.len() >= 80 {
                break;
            }
            let _ = index;
        }
        if !fields.is_empty() {
            configs.push(ConfigInfo {
                section,
                file,
                fields,
                line: 1,
            });
        }
    }
    configs.sort_by(|left, right| left.section.cmp(&right.section));
    Ok(configs)
}

static PHP_CLASS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"\bclass\s+([A-Za-z_][A-Za-z0-9_]*)"#).expect("class pattern"));

pub fn middleware(root: &Path) -> Result<Vec<MiddlewareInfo>> {
    let mut rows = Vec::new();
    for relative in walk_files(root)? {
        let file = relative.to_string_lossy().replace('\\', "/");
        if !file.starts_with("app/Http/Middleware/") || !file.ends_with(".php") {
            continue;
        }
        let Some(text) = read_text(root, &relative)? else {
            continue;
        };
        let Some(captures) = PHP_CLASS.captures(&text) else {
            continue;
        };
        let class = captures.get(1).map(|value| value.as_str()).unwrap_or("");
        if class.is_empty() || !text.contains("function handle") {
            continue;
        }
        rows.push(MiddlewareInfo {
            class: class.to_string(),
            file,
            line: 1,
        });
    }
    rows.sort_by(|left, right| left.class.cmp(&right.class));
    Ok(rows)
}

static LISTENER_EVENT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"function\s+handle\s*\(\s*([A-Za-z_\\][A-Za-z0-9_\\]*)\s+\$"#)
        .expect("listener event pattern")
});

pub fn events(root: &Path) -> Result<Vec<EventInfo>> {
    let mut rows = Vec::new();
    for relative in walk_files(root)? {
        let file = relative.to_string_lossy().replace('\\', "/");
        if !file.starts_with("app/Events/") || !file.ends_with(".php") {
            continue;
        }
        let Some(text) = read_text(root, &relative)? else {
            continue;
        };
        let Some(captures) = PHP_CLASS.captures(&text) else {
            continue;
        };
        let class = captures.get(1).map(|value| value.as_str()).unwrap_or("");
        if class.is_empty() {
            continue;
        }
        rows.push(EventInfo {
            class: class.to_string(),
            file,
            line: 1,
        });
    }
    rows.sort_by(|left, right| left.class.cmp(&right.class));
    Ok(rows)
}

pub fn listeners(root: &Path) -> Result<Vec<ListenerInfo>> {
    let mut rows = Vec::new();
    for relative in walk_files(root)? {
        let file = relative.to_string_lossy().replace('\\', "/");
        if !file.starts_with("app/Listeners/") || !file.ends_with(".php") {
            continue;
        }
        let Some(text) = read_text(root, &relative)? else {
            continue;
        };
        let Some(captures) = PHP_CLASS.captures(&text) else {
            continue;
        };
        let class = captures.get(1).map(|value| value.as_str()).unwrap_or("");
        if class.is_empty() {
            continue;
        }
        let event = LISTENER_EVENT
            .captures(&text)
            .and_then(|captures| captures.get(1))
            .map(|value| value.as_str().rsplit('\\').next().unwrap_or("").to_string());
        rows.push(ListenerInfo {
            class: class.to_string(),
            event,
            file,
            line: 1,
        });
    }
    rows.sort_by(|left, right| left.class.cmp(&right.class));
    Ok(rows)
}

pub fn jobs(root: &Path) -> Result<Vec<JobInfo>> {
    let mut rows = Vec::new();
    for relative in walk_files(root)? {
        let file = relative.to_string_lossy().replace('\\', "/");
        if !file.starts_with("app/Jobs/") || !file.ends_with(".php") {
            continue;
        }
        let Some(text) = read_text(root, &relative)? else {
            continue;
        };
        let Some(captures) = PHP_CLASS.captures(&text) else {
            continue;
        };
        let class = captures.get(1).map(|value| value.as_str()).unwrap_or("");
        if class.is_empty() || !text.contains("function handle") {
            continue;
        }
        rows.push(JobInfo {
            class: class.to_string(),
            file,
            line: 1,
        });
    }
    rows.sort_by(|left, right| left.class.cmp(&right.class));
    Ok(rows)
}

static PUBLIC_METHOD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"public\s+(?:async\s+)?function\s+([A-Za-z_][A-Za-z0-9_]*)"#)
        .expect("public method pattern")
});

pub fn services(root: &Path) -> Result<Vec<ServiceInfo>> {
    let mut rows = Vec::new();
    for relative in walk_files(root)? {
        let file = relative.to_string_lossy().replace('\\', "/");
        let is_service = (file.starts_with("app/Services/") || file.ends_with("Service.php"))
            && file.ends_with(".php");
        if !is_service {
            continue;
        }
        let Some(text) = read_text(root, &relative)? else {
            continue;
        };
        let Some(captures) = PHP_CLASS.captures(&text) else {
            continue;
        };
        let class = captures.get(1).map(|value| value.as_str()).unwrap_or("");
        if class.is_empty() {
            continue;
        }
        let methods = PUBLIC_METHOD
            .captures_iter(&text)
            .filter_map(|captures| captures.get(1).map(|value| value.as_str().to_string()))
            .filter(|method| method != "__construct")
            .collect::<Vec<_>>();
        rows.push(ServiceInfo {
            class: class.to_string(),
            methods,
            file,
            line: 1,
        });
    }
    rows.sort_by(|left, right| left.class.cmp(&right.class));
    Ok(rows)
}

pub fn notifications(root: &Path) -> Result<Vec<NotificationInfo>> {
    let mut rows = Vec::new();
    for relative in walk_files(root)? {
        let file = relative.to_string_lossy().replace('\\', "/");
        if !file.starts_with("app/Notifications/") || !file.ends_with(".php") {
            continue;
        }
        let Some(text) = read_text(root, &relative)? else {
            continue;
        };
        let Some(captures) = PHP_CLASS.captures(&text) else {
            continue;
        };
        let class = captures.get(1).map(|value| value.as_str()).unwrap_or("");
        if class.is_empty() {
            continue;
        }
        rows.push(NotificationInfo {
            class: class.to_string(),
            file,
            line: 1,
        });
    }
    rows.sort_by(|left, right| left.class.cmp(&right.class));
    Ok(rows)
}

pub fn policies(root: &Path) -> Result<Vec<PolicyInfo>> {
    let mut rows = Vec::new();
    for relative in walk_files(root)? {
        let file = relative.to_string_lossy().replace('\\', "/");
        if !file.starts_with("app/Policies/") || !file.ends_with(".php") {
            continue;
        }
        let Some(text) = read_text(root, &relative)? else {
            continue;
        };
        let Some(captures) = PHP_CLASS.captures(&text) else {
            continue;
        };
        let class = captures.get(1).map(|value| value.as_str()).unwrap_or("");
        if class.is_empty() {
            continue;
        }
        rows.push(PolicyInfo {
            class: class.to_string(),
            file,
            line: 1,
        });
    }
    rows.sort_by(|left, right| left.class.cmp(&right.class));
    Ok(rows)
}

pub fn resources(root: &Path) -> Result<Vec<ResourceInfo>> {
    let mut rows = Vec::new();
    for relative in walk_files(root)? {
        let file = relative.to_string_lossy().replace('\\', "/");
        if !file.starts_with("app/Http/Resources/") || !file.ends_with(".php") {
            continue;
        }
        let Some(text) = read_text(root, &relative)? else {
            continue;
        };
        let Some(captures) = PHP_CLASS.captures(&text) else {
            continue;
        };
        let class = captures.get(1).map(|value| value.as_str()).unwrap_or("");
        if class.is_empty() {
            continue;
        }
        rows.push(ResourceInfo {
            class: class.to_string(),
            file,
            line: 1,
        });
    }
    rows.sort_by(|left, right| left.class.cmp(&right.class));
    Ok(rows)
}
