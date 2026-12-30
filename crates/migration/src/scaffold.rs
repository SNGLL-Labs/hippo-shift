//! Minimal Laravel for Rust scaffold. It uses only APIs documented in the
//! pinned target profile and is intentionally small: converters add the rest.

use std::path::{Path, PathBuf};

use forge_core::Result;

use crate::profile::TargetProfile;

const CARGO: &str = r#"[package]
name = "{name}"
version = "0.1.0"
edition = "2024"
rust-version = "1.99"
publish = false

[lib]
name = "app"

[dependencies]
laravel-rust = { version = "{laravel_rust_version}", features = ["database", "database-sqlite"] }
serde_json = "1"
"#;

const LIB: &str = r#"mod app;
pub mod config;
pub mod events;
pub mod http;
pub mod jobs;
pub mod listeners;
pub mod models;
pub mod notifications;
pub mod policies;
pub mod resources;
pub mod services;
pub mod routes;
pub use app::{configure, create};
"#;

const MAIN: &str = r#"use std::process::ExitCode;

fn main() -> ExitCode {
    app::configure().run()
}
"#;

const APP: &str = r#"use laravel::foundation::ApplicationBuilder;
use laravel::Application;

use crate::routes;

pub fn configure() -> ApplicationBuilder {
    Application::configure().with_routing(|routing, _| {
        routing
            .web(routes::web::routes)
            .api(routes::api::routes);
    })
}

pub fn create() -> Application {
    configure().create()
}
"#;

const ROUTES_MOD: &str = r#"pub mod api;
pub mod web;
"#;

const CONFIG_MOD: &str = r#"pub mod generated;
"#;

const CONFIG_GENERATED: &str = "// Laravel config sections are generated here.\n";

const HTTP_MOD: &str = r#"pub mod middleware;
"#;

const EVENTS_MOD: &str = r#"pub mod generated;
"#;

const EVENTS_GENERATED: &str = "// Generated event structs live here.\n";

const JOBS_MOD: &str = r#"pub mod generated;
"#;

const JOBS_GENERATED: &str = "// Generated jobs live here.\n";

const SERVICES_MOD: &str = r#"pub mod generated;
"#;

const SERVICES_GENERATED: &str = "// Generated services live here.\n";

const NOTIFICATIONS_MOD: &str = r#"pub mod generated;
"#;

const NOTIFICATIONS_GENERATED: &str = "// Generated notifications live here.\n";

const POLICIES_MOD: &str = r#"pub mod generated;
"#;

const POLICIES_GENERATED: &str = "// Generated policies live here.\n";

const RESOURCES_MOD: &str = r#"pub mod generated;
"#;

const RESOURCES_GENERATED: &str = "// Generated resources live here.\n";

const LISTENERS_MOD: &str = r#"pub mod generated;
"#;

const LISTENERS_GENERATED: &str = "// Generated listeners live here.\n";

const MIDDLEWARE_MOD: &str = r#"pub mod generated;
"#;

const MIDDLEWARE_GENERATED: &str = "// Generated Laravel middleware lives here.\n";

const WEB: &str = r#"use laravel::prelude::*;

pub fn routes(route: &mut Router) {
    route.get("/", async || "Laravel for Rust");
}
"#;

const API: &str = r#"use laravel::prelude::*;
use serde_json::json;

pub fn routes(route: &mut Router) {
    route.get("/version", async || Json(json!({ "laravel": laravel::VERSION })));
}
"#;

const ENV: &str = r#"APP_NAME="{name}"
APP_ENV=local
APP_DEBUG=true
APP_KEY=
"#;

const GITIGNORE: &str = r#"/target
/.env
/node_modules
/public/build
"#;

pub fn package_name(name: &str) -> String {
    let mut slug = String::new();
    let mut dash = false;
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
            dash = false;
        } else if !dash && !slug.is_empty() {
            slug.push('-');
            dash = true;
        }
    }
    let slug = slug.trim_matches('-').to_string();
    if slug.is_empty() { "app".into() } else { slug }
}

/// Creates the scaffold when `root` has no `Cargo.toml`. An existing project is
/// left untouched so conversion never overwrites a user's setup.
pub fn ensure(root: &Path, name: &str) -> Result<Vec<PathBuf>> {
    if root.join("Cargo.toml").exists() {
        return Ok(Vec::new());
    }
    let package = package_name(name);
    let profile = TargetProfile::embedded()?;
    let cargo_toml = CARGO
        .replace("{name}", &package)
        .replace("{laravel_rust_version}", &profile.version_req);
    let files = [
        ("Cargo.toml", cargo_toml),
        ("src/lib.rs", LIB.to_string()),
        ("src/main.rs", MAIN.to_string()),
        ("src/app.rs", APP.to_string()),
        ("src/routes/mod.rs", ROUTES_MOD.to_string()),
        ("src/routes/web.rs", WEB.to_string()),
        ("src/routes/api.rs", API.to_string()),
        ("src/config/mod.rs", CONFIG_MOD.to_string()),
        ("src/config/generated.rs", CONFIG_GENERATED.to_string()),
        ("src/http/mod.rs", HTTP_MOD.to_string()),
        ("src/http/middleware/mod.rs", MIDDLEWARE_MOD.to_string()),
        (
            "src/http/middleware/generated.rs",
            MIDDLEWARE_GENERATED.to_string(),
        ),
        ("src/events/mod.rs", EVENTS_MOD.to_string()),
        ("src/events/generated.rs", EVENTS_GENERATED.to_string()),
        ("src/jobs/mod.rs", JOBS_MOD.to_string()),
        ("src/jobs/generated.rs", JOBS_GENERATED.to_string()),
        ("src/services/mod.rs", SERVICES_MOD.to_string()),
        ("src/services/generated.rs", SERVICES_GENERATED.to_string()),
        ("src/notifications/mod.rs", NOTIFICATIONS_MOD.to_string()),
        (
            "src/notifications/generated.rs",
            NOTIFICATIONS_GENERATED.to_string(),
        ),
        ("src/policies/mod.rs", POLICIES_MOD.to_string()),
        ("src/policies/generated.rs", POLICIES_GENERATED.to_string()),
        ("src/resources/mod.rs", RESOURCES_MOD.to_string()),
        (
            "src/resources/generated.rs",
            RESOURCES_GENERATED.to_string(),
        ),
        ("src/models/mod.rs", String::new()),
        ("src/listeners/mod.rs", LISTENERS_MOD.to_string()),
        (
            "src/listeners/generated.rs",
            LISTENERS_GENERATED.to_string(),
        ),
        (".env.example", ENV.replace("{name}", name)),
        (".gitignore", GITIGNORE.to_string()),
    ];
    let mut written = Vec::new();
    for (relative, contents) in files {
        let path = root.join(relative);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&path, contents)?;
        written.push(path);
    }
    Ok(written)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slugifies_package_names() {
        assert_eq!(package_name("Acme Blog"), "acme-blog");
        assert_eq!(package_name("---"), "app");
    }

    #[test]
    fn writes_the_scaffold_once() {
        let dir = tempfile::tempdir().expect("temp");
        let files = ensure(dir.path(), "Acme Blog").expect("scaffold");
        assert_eq!(files.len(), 29);
        assert!(dir.path().join("src/app.rs").is_file());
        let cargo = std::fs::read_to_string(dir.path().join("Cargo.toml")).expect("cargo");
        assert!(cargo.contains("name = \"acme-blog\""));
        assert!(cargo.contains("laravel-rust = { version = \"=0.7.0\", features = [\"database\", \"database-sqlite\"] }"));
        let second = ensure(dir.path(), "Acme Blog").expect("again");
        assert!(second.is_empty());
    }
}
