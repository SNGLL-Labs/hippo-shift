use std::collections::BTreeSet;

use forge_core::Result;
use forge_laravel::extract::RouteInfo;

use crate::{
    convert::{ConversionDraft, GeneratedFile},
    profile::TargetProfile,
    util,
};

pub fn convert(
    profile: &TargetProfile,
    routes: &[RouteInfo],
    source_file: &str,
) -> Result<ConversionDraft> {
    let normalized = source_file.replace('\\', "/");
    let is_api = normalized.ends_with("routes/api.php");
    let is_web = normalized.ends_with("routes/web.php");

    if !is_api && !is_web {
        return Ok(ConversionDraft::needs_review(
            source_file.to_string(),
            vec![format!(
                "{source_file} is neither routes/api.php nor routes/web.php"
            )],
        ));
    }

    let target_path = if is_api {
        "src/routes/api.rs"
    } else {
        "src/routes/web.rs"
    };

    let mut entries = Vec::new();
    let mut modules: BTreeSet<String> = BTreeSet::new();
    let mut reasons = Vec::new();
    let mut notes = Vec::new();
    let mut uses_authenticate = false;
    let mut stripped_prefixes = 0usize;

    for route in routes {
        let Some(handler) = &route.handler else {
            reasons.push(format!(
                "route {} {} has no statically resolvable handler",
                route.method, route.path
            ));
            continue;
        };
        let Some((controller, action)) = handler.split_once('@') else {
            reasons.push(format!(
                "handler `{handler}` is not a controller@method pair"
            ));
            continue;
        };
        if action.is_empty() {
            reasons.push(format!("handler `{handler}` has an empty method"));
            continue;
        }

        let module = util::handler_module(controller);
        if module.is_empty() {
            reasons.push(format!(
                "controller `{controller}` has no usable module name"
            ));
            continue;
        }

        let path = if is_api {
            let stripped = strip_api_prefix(&route.path);
            if stripped != route.path {
                stripped_prefixes += 1;
            }
            stripped
        } else {
            route.path.clone()
        };

        let method = route.method.to_ascii_lowercase();
        let call_method = match method.as_str() {
            "get" | "post" | "put" | "patch" | "delete" | "options" => method.clone(),
            "any" => "any".to_string(),
            other => {
                reasons.push(format!("HTTP method `{other}` has no router method"));
                continue;
            }
        };

        let mut call = format!("    route.{call_method}(\"{path}\", {module}::{action})");

        for middleware in &route.middleware {
            if middleware == "auth" || middleware.starts_with("auth:") {
                call.push_str(".middleware(Authenticate)");
                uses_authenticate = true;
                if middleware != "auth" {
                    reasons.push(format!(
                        "middleware `{middleware}` was mapped to Authenticate; confirm the guard semantics"
                    ));
                }
            } else {
                reasons.push(format!(
                    "middleware `{middleware}` on {} {} has no deterministic mapping",
                    route.method, route.path
                ));
            }
        }

        call.push(';');
        entries.push(call);
        modules.insert(module);
    }

    if entries.is_empty() {
        return Ok(ConversionDraft::needs_review(
            source_file.to_string(),
            reasons,
        ));
    }

    if is_api && stripped_prefixes > 0 {
        notes.push(format!(
            "{stripped_prefixes} route(s) had the /api prefix removed because src/routes/api.rs already mounts under /api"
        ));
    }

    let mut contents = String::from("use laravel::prelude::*;\n");
    if uses_authenticate {
        contents.push_str("use laravel::auth::Authenticate;\n");
    }
    contents.push('\n');
    for module in &modules {
        contents.push_str(&format!("use crate::http::handlers::{module};\n"));
    }
    contents.push('\n');
    contents.push_str("pub fn routes(route: &mut Router) {\n");
    for entry in &entries {
        contents.push_str(entry);
        contents.push('\n');
    }
    contents.push_str("}\n");

    let draft = ConversionDraft::generated(
        source_file.to_string(),
        vec![GeneratedFile {
            path: target_path.to_string(),
            contents,
        }],
        notes,
        reasons,
    );
    draft.check(profile)?;
    Ok(draft)
}

fn strip_api_prefix(path: &str) -> String {
    let trimmed = path.trim_end_matches('/');
    if trimmed == "/api" {
        return "/".to_string();
    }
    if let Some(rest) = trimmed.strip_prefix("/api/") {
        return format!("/{rest}");
    }
    trimmed.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn route(method: &str, path: &str, handler: &str, middleware: &[&str]) -> RouteInfo {
        RouteInfo {
            method: method.into(),
            path: path.into(),
            handler: Some(handler.into()),
            middleware: middleware.iter().map(|item| (*item).to_string()).collect(),
            source: "routes/api.php".into(),
            line: 2,
            confidence: 0.9,
        }
    }

    #[test]
    fn rewrites_api_routes_and_handlers() {
        let profile = TargetProfile::embedded().expect("profile");
        let routes = vec![
            route(
                "GET",
                "/api/posts/{post}",
                "PostController@show",
                &["auth:sanctum"],
            ),
            route("POST", "/api/posts", "PostController@store", &[]),
        ];
        let draft = convert(&profile, &routes, "routes/api.php").expect("draft");
        let contents = &draft.target_files[0].contents;
        assert_eq!(draft.target_files[0].path, "src/routes/api.rs");
        assert!(
            contents
                .contains(r#"route.get("/posts/{post}", post::show).middleware(Authenticate);"#)
        );
        assert!(contents.contains(r#"route.post("/posts", post::store);"#));
        assert!(contents.contains("use laravel::auth::Authenticate;"));
        assert!(draft.is_review(), "sanctum guard needs review");
    }

    #[test]
    fn keeps_web_paths_untouched() {
        let profile = TargetProfile::embedded().expect("profile");
        let mut routes = vec![route("GET", "/posts", "PostController@index", &[])];
        routes[0].source = "routes/web.php".into();
        let draft = convert(&profile, &routes, "routes/web.php").expect("draft");
        assert!(
            draft.target_files[0]
                .contents
                .contains(r#"route.get("/posts", post::index);"#)
        );
        assert!(draft.reasons.is_empty());
    }

    #[test]
    fn rejects_unknown_route_files() {
        let profile = TargetProfile::embedded().expect("profile");
        let draft = convert(&profile, &[], "routes/console.php").expect("draft");
        assert!(draft.is_review());
    }

    #[test]
    fn flags_unmapped_middleware() {
        let profile = TargetProfile::embedded().expect("profile");
        let routes = vec![route(
            "GET",
            "/api/x",
            "XController@index",
            &["throttle:api"],
        )];
        let draft = convert(&profile, &routes, "routes/api.php").expect("draft");
        assert!(
            draft
                .reasons
                .iter()
                .any(|reason| reason.contains("throttle:api"))
        );
    }
}
