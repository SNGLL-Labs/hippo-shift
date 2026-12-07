use std::path::Path;

use serde::{Deserialize, Serialize};

use forge_core::{Result, time::now_iso};

use crate::{
    composer::{ComposerInfo, read_composer},
    extract::{
        self, ConfigInfo, EventInfo, FormRequestInfo, JobInfo, ListenerInfo, MiddlewareInfo,
        MigrationInfo, ModelInfo, NotificationInfo, PolicyInfo, ResourceInfo, RouteInfo,
        ServiceInfo,
    },
    graph::{self, DependencyGraph},
    scanner::{self, ProjectScan, read_text, walk_files},
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Risk {
    pub id: String,
    pub level: String,
    pub title: String,
    pub detail: String,
    pub files: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectAnalysis {
    pub scan: ProjectScan,
    pub composer: ComposerInfo,
    pub routes: Vec<RouteInfo>,
    pub models: Vec<ModelInfo>,
    pub requests: Vec<FormRequestInfo>,
    pub migrations: Vec<MigrationInfo>,
    #[serde(default)]
    pub configs: Vec<ConfigInfo>,
    #[serde(default)]
    pub middleware: Vec<MiddlewareInfo>,
    #[serde(default)]
    pub events: Vec<EventInfo>,
    #[serde(default)]
    pub listeners: Vec<ListenerInfo>,
    #[serde(default)]
    pub jobs: Vec<JobInfo>,
    #[serde(default)]
    pub services: Vec<ServiceInfo>,
    #[serde(default)]
    pub notifications: Vec<NotificationInfo>,
    #[serde(default)]
    pub policies: Vec<PolicyInfo>,
    #[serde(default)]
    pub resources: Vec<ResourceInfo>,
    pub graph: DependencyGraph,
    pub risks: Vec<Risk>,
    pub unsupported: Vec<String>,
    pub generated_at: String,
}

pub fn analyze(root: &Path, is_git: bool) -> Result<ProjectAnalysis> {
    let composer = read_composer(root)?;
    let scan = scanner::scan_project(root, &composer, is_git)?;

    let routes = extract::routes(root)?;
    let models = extract::models(root)?;
    let requests = extract::requests(root)?;
    let migrations = extract::migrations(root)?;
    let configs = extract::configs(root)?;
    let middleware = extract::middleware(root)?;
    let events = extract::events(root)?;
    let listeners = extract::listeners(root)?;
    let jobs = extract::jobs(root)?;
    let services = extract::services(root)?;
    let notifications = extract::notifications(root)?;
    let policies = extract::policies(root)?;
    let resources = extract::resources(root)?;

    let mut app_files = Vec::new();
    for relative in walk_files(root)? {
        let path = relative.to_string_lossy().replace('\\', "/");
        if !path.starts_with("app/") || !path.ends_with(".php") {
            continue;
        }
        if let Some(text) = read_text(root, &relative)? {
            app_files.push((path, text));
        }
    }
    let graph = graph::build(&app_files);

    let risks = detect_risks(&composer, &routes, &migrations, &app_files, &graph);
    let unsupported = unsupported_capabilities(&composer);

    Ok(ProjectAnalysis {
        scan,
        composer,
        routes,
        models,
        requests,
        migrations,
        configs,
        middleware,
        events,
        listeners,
        jobs,
        services,
        notifications,
        policies,
        resources,
        graph,
        risks,
        unsupported,
        generated_at: now_iso(),
    })
}

const PACKAGE_RISKS: &[(&str, &str, &str)] = &[
    (
        "filament/filament",
        "high",
        "Filament admin panels have no known equivalent in laravel-rust 0.2.0",
    ),
    (
        "laravel/nova",
        "high",
        "Laravel Nova is proprietary and has no known equivalent in laravel-rust",
    ),
    (
        "livewire/livewire",
        "high",
        "Livewire components have no known equivalent in laravel-rust 0.2.0",
    ),
    (
        "laravel/horizon",
        "high",
        "Horizon dashboards and Redis queue supervision are not covered by the target profile",
    ),
    (
        "laravel/passport",
        "high",
        "OAuth2 server behaviour must be reimplemented and verified against clients",
    ),
    (
        "laravel/sanctum",
        "medium",
        "Token authentication needs a hand-written equivalent and contract tests",
    ),
    (
        "spatie/laravel-permission",
        "medium",
        "Role and permission checks must be reimplemented and tested",
    ),
    (
        "laravel/telescope",
        "medium",
        "Telescope is a debugging dashboard; port it only if it is part of the product",
    ),
];

fn detect_risks(
    composer: &ComposerInfo,
    routes: &[RouteInfo],
    migrations: &[MigrationInfo],
    files: &[(String, String)],
    graph: &DependencyGraph,
) -> Vec<Risk> {
    let mut risks = Vec::new();

    for (package, level, title) in PACKAGE_RISKS {
        if composer.has_package(package) {
            risks.push(Risk {
                id: format!("package:{package}"),
                level: (*level).to_string(),
                title: (*title).to_string(),
                detail: format!(
                    "composer.json requires {package}. Confirm the target profile or schedule manual work."
                ),
                files: vec!["composer.json".to_string()],
            });
        }
    }

    let mut raw_sql = Vec::new();
    let mut storage = Vec::new();
    let mut http = Vec::new();
    let mut views = Vec::new();
    let mut broadcasting = Vec::new();

    for (path, text) in files {
        if text.contains("DB::raw") || text.contains("selectRaw") || text.contains("whereRaw") {
            raw_sql.push(path.clone());
        }
        if text.contains("Storage::") {
            storage.push(path.clone());
        }
        if text.contains("Http::") {
            http.push(path.clone());
        }
        if text.contains("return view(") || text.contains("View::make") {
            views.push(path.clone());
        }
        if text.contains("broadcast(") || text.contains("Broadcast::") {
            broadcasting.push(path.clone());
        }
    }

    for (id, level, title, detail, files) in [
        (
            "code:raw-sql",
            "medium",
            "Raw SQL fragments must be reviewed for portability",
            "DB::raw, selectRaw or whereRaw bypass the query builder and may not behave the same on the target.",
            raw_sql,
        ),
        (
            "code:storage",
            "medium",
            "Filesystem usage needs an explicit target adapter",
            "Storage facade calls must map to the target's storage API and be covered by tests.",
            storage,
        ),
        (
            "code:http-client",
            "low",
            "Outbound HTTP integrations must be verified",
            "Http facade calls to third-party services are side effects that contract tests must cover.",
            http,
        ),
        (
            "code:blade-views",
            "medium",
            "Blade views have no equivalent; the target renders Inertia pages",
            "Controllers returning view() require an Inertia page and a frontend component.",
            views,
        ),
        (
            "code:broadcasting",
            "medium",
            "Broadcasting parity is not covered by the target profile",
            "Broadcast events need a target equivalent and client contract tests.",
            broadcasting,
        ),
    ] {
        if files.is_empty() {
            continue;
        }
        let mut files = files;
        files.sort();
        files.dedup();
        files.truncate(20);
        risks.push(Risk {
            id: id.to_string(),
            level: level.to_string(),
            title: title.to_string(),
            detail: detail.to_string(),
            files,
        });
    }

    if !graph.cycles.is_empty() {
        risks.push(Risk {
            id: "graph:cycles".to_string(),
            level: "medium".to_string(),
            title: format!("{} dependency cycle(s) detected", graph.cycles.len()),
            detail: "Cycles force a conversion order that differs from the import graph; review them before planning.".to_string(),
            files: graph
                .cycles
                .iter()
                .flatten()
                .cloned()
                .collect::<Vec<_>>(),
        });
    }

    for route in routes {
        if route.handler.is_none() {
            risks.push(Risk {
                id: format!("route:{}:{}", route.method, route.path),
                level: "low".to_string(),
                title: "Route handler could not be resolved statically".to_string(),
                detail: "Closures and dynamic route definitions require manual inspection."
                    .to_string(),
                files: vec![route.source.clone()],
            });
        }
    }

    for migration in migrations {
        if migration.columns.is_empty() {
            risks.push(Risk {
                id: format!("migration:{}", migration.table),
                level: "low".to_string(),
                title: format!("No columns detected in migration for {}", migration.table),
                detail: "The migration may use dynamic schema calls; inspect it manually."
                    .to_string(),
                files: vec![migration.file.clone()],
            });
        }
    }

    risks
}

fn unsupported_capabilities(composer: &ComposerInfo) -> Vec<String> {
    let mut unsupported = Vec::new();
    for (package, _, title) in PACKAGE_RISKS {
        if composer.has_package(package) {
            unsupported.push(format!("{package}: {title}"));
        }
    }
    unsupported
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> tempfile::TempDir {
        let dir = tempfile::tempdir().expect("temp dir");
        std::fs::create_dir_all(dir.path().join("app/Models")).expect("dirs");
        std::fs::create_dir_all(dir.path().join("routes")).expect("dirs");
        std::fs::create_dir_all(dir.path().join("database/migrations")).expect("dirs");

        std::fs::write(
            dir.path().join("composer.json"),
            r#"{
              "name": "acme/blog",
              "require": {
                "php": "^8.2",
                "laravel/framework": "^11.0",
                "filament/filament": "^3.0"
              }
            }"#,
        )
        .expect("composer");

        std::fs::write(
            dir.path().join("routes/api.php"),
            "<?php\nRoute::get('/posts', [PostController::class, 'index']);\n",
        )
        .expect("routes");

        std::fs::write(
            dir.path().join("app/Models/Post.php"),
            "<?php\nnamespace App\\Models;\nclass Post extends Model {}\n",
        )
        .expect("model");

        std::fs::write(
            dir.path()
                .join("database/migrations/2024_01_01_create_posts.php"),
            "<?php\nSchema::create('posts', function ($table) { $table->id(); });\n",
        )
        .expect("migration");

        dir
    }

    #[test]
    fn analyses_a_project_without_writing_to_it() {
        let dir = fixture();
        let before = forge_platform::fsx::hash_tree(dir.path(), &Default::default())
            .expect("hash")
            .combined;

        let analysis = analyze(dir.path(), true).expect("analysis");
        assert_eq!(analysis.routes.len(), 1);
        assert_eq!(analysis.models.len(), 1);
        assert_eq!(analysis.migrations.len(), 1);
        assert!(
            analysis
                .risks
                .iter()
                .any(|risk| risk.id == "package:filament/filament")
        );
        assert!(!analysis.unsupported.is_empty());

        let after = forge_platform::fsx::hash_tree(dir.path(), &Default::default())
            .expect("hash")
            .combined;
        assert_eq!(before, after, "analysis must not modify the project");
    }
}
