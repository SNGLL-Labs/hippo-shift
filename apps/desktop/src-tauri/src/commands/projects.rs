use forge_laravel::{analyze, read_composer};
use forge_platform::git::Git;
use forge_storage::models::{EndpointRow, ProjectLocationRow, ProjectRow, RunRow};
use serde::Serialize;
use tauri::State;

use crate::{
    commands::helpers::{fail, require_approval, scope_hash},
    state::AppState,
};

#[derive(Debug, Clone, Serialize)]
pub struct ProjectDetail {
    pub project: ProjectRow,
    pub runs: Vec<RunRow>,
    pub endpoints: Vec<EndpointRow>,
    pub analysis: Option<serde_json::Value>,
}

#[tauri::command]
pub async fn projects_list(state: State<'_, AppState>) -> Result<Vec<ProjectRow>, String> {
    state.db.project_list().await.map_err(fail)
}

#[tauri::command]
pub async fn project_add(
    state: State<'_, AppState>,
    root_path: String,
    name: Option<String>,
) -> Result<ProjectRow, String> {
    let root = std::fs::canonicalize(&root_path)
        .map_err(|error| format!("cannot open {root_path}: {error}"))?;
    if !root.is_dir() {
        return Err(format!("{root_path} is not a directory"));
    }

    let git = Git::new();
    let is_git = git.is_repo(&root).await;
    let composer =
        read_composer(&root).map_err(|error| format!("not a Laravel project: {error}"))?;
    let resolved = root.to_string_lossy().to_string();

    let project = state
        .db
        .project_create(
            name.as_deref().unwrap_or(composer.name.as_str()),
            &root_path,
            &resolved,
            is_git,
            composer
                .laravel_version
                .as_deref()
                .or(composer.laravel_constraint.as_deref()),
            composer.php_constraint.as_deref(),
        )
        .await
        .map_err(fail)?;

    let branch = if is_git {
        git.current_branch(&root).await.ok()
    } else {
        None
    };
    let remote = if is_git {
        git.run(&root, &["remote", "get-url", "origin"])
            .await
            .ok()
            .filter(|output| output.success)
            .map(|output| output.stdout.trim().to_string())
            .filter(|url| !url.is_empty())
    } else {
        None
    };
    state
        .db
        .project_update(
            &project.id,
            &project.name,
            &project.root_path,
            &project.resolved_path,
            "laravel-php",
            Some("laravel"),
            remote.as_deref(),
            branch.as_deref(),
            None,
        )
        .await
        .map_err(fail)?;
    let project = state
        .db
        .project_get(&project.id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "project not found after creation".to_string())?;

    let root_for_analysis = root.clone();
    let analysis =
        tauri::async_runtime::spawn_blocking(move || analyze(&root_for_analysis, is_git))
            .await
            .map_err(fail)?;

    if let Ok(analysis) = analysis {
        let endpoints = analysis
            .routes
            .iter()
            .map(|route| EndpointRow {
                id: String::new(),
                project_id: project.id.clone(),
                method: route.method.clone(),
                path: route.path.clone(),
                handler: route.handler.clone(),
                middleware: Some(route.middleware.join(",")),
                source: Some(route.source.clone()),
            })
            .collect::<Vec<_>>();

        state
            .db
            .endpoints_replace(&project.id, &endpoints)
            .await
            .map_err(fail)?;
        state
            .db
            .project_update_scan(
                &project.id,
                analysis
                    .composer
                    .laravel_version
                    .as_deref()
                    .or(analysis.composer.laravel_constraint.as_deref()),
                analysis.composer.php_constraint.as_deref(),
            )
            .await
            .map_err(fail)?;
    }

    Ok(project)
}

#[tauri::command]
pub async fn project_open(
    state: State<'_, AppState>,
    project_id: String,
) -> Result<ProjectDetail, String> {
    let project = state
        .db
        .project_get(&project_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| format!("project {project_id} not found"))?;

    let runs = state
        .db
        .run_list(Some(project.id.as_str()))
        .await
        .map_err(fail)?;
    let endpoints = state.db.endpoints_list(&project.id).await.map_err(fail)?;

    let analysis = if let Some(run) = runs
        .iter()
        .find(|run| run.kind == "analysis" && run.state == "completed")
    {
        state
            .db
            .analysis_latest(&run.id)
            .await
            .map_err(fail)?
            .and_then(|(_, payload)| serde_json::from_str(&payload).ok())
    } else {
        None
    };

    Ok(ProjectDetail {
        project,
        runs,
        endpoints,
        analysis,
    })
}

#[tauri::command]
pub async fn project_delete(state: State<'_, AppState>, project_id: String) -> Result<(), String> {
    state.db.project_delete(&project_id).await.map_err(fail)?;
    state
        .db
        .audit_record(
            "user",
            "project.delete",
            Some(project_id.as_str()),
            None,
            "deleted",
        )
        .await
        .map_err(fail)?;
    Ok(())
}

#[tauri::command]
pub async fn project_update(
    state: State<'_, AppState>,
    project_id: String,
    name: String,
    root_path: String,
    resolved_path: String,
    project_type: String,
    framework: Option<String>,
    remote_url: Option<String>,
    branch: Option<String>,
    migration_status: Option<String>,
) -> Result<ProjectRow, String> {
    state
        .db
        .project_update(
            &project_id,
            &name,
            &root_path,
            &resolved_path,
            &project_type,
            framework.as_deref(),
            remote_url.as_deref(),
            branch.as_deref(),
            migration_status.as_deref(),
        )
        .await
        .map_err(fail)?;
    state
        .db
        .audit_record(
            "user",
            "project.update",
            Some(project_id.as_str()),
            None,
            "updated",
        )
        .await
        .map_err(fail)?;
    state
        .db
        .project_get(&project_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "project not found".to_string())
}

#[tauri::command]
pub async fn project_locations_list(
    state: State<'_, AppState>,
    project_id: String,
) -> Result<Vec<ProjectLocationRow>, String> {
    state
        .db
        .project_locations_list(&project_id)
        .await
        .map_err(fail)
}

#[tauri::command]
pub async fn project_location_set(
    state: State<'_, AppState>,
    project_id: String,
    kind: String,
    path: String,
    is_default: bool,
) -> Result<ProjectLocationRow, String> {
    if !std::path::Path::new(&path).is_absolute() {
        return Err("the location must be an absolute path".to_string());
    }
    state
        .db
        .project_location_set(&project_id, &kind, &path, is_default)
        .await
        .map_err(fail)
}

#[tauri::command]
pub async fn project_location_remove(
    state: State<'_, AppState>,
    project_id: String,
    location_id: String,
) -> Result<(), String> {
    state
        .db
        .project_location_delete(&project_id, &location_id)
        .await
        .map_err(fail)
}

#[tauri::command]
pub async fn project_refresh_metadata(
    state: State<'_, AppState>,
    project_id: String,
) -> Result<ProjectRow, String> {
    let project = state
        .db
        .project_get(&project_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "project not found".to_string())?;
    let root = std::path::PathBuf::from(&project.resolved_path);
    if !root.exists() {
        return Err(format!(
            "the project path no longer exists: {}",
            root.display()
        ));
    }

    let git = Git::new();
    let is_git = git.is_repo(&root).await;
    let branch = if is_git {
        git.current_branch(&root).await.ok()
    } else {
        None
    };
    let remote = if is_git {
        git.run(&root, &["remote", "get-url", "origin"])
            .await
            .ok()
            .filter(|output| output.success)
            .map(|output| output.stdout.trim().to_string())
            .filter(|url| !url.is_empty())
    } else {
        None
    };
    let composer = read_composer(&root).ok();

    state
        .db
        .project_update(
            &project.id,
            &project.name,
            &project.root_path,
            &project.resolved_path,
            &project.project_type,
            composer.as_ref().map(|_| "laravel"),
            remote.as_deref(),
            branch.as_deref(),
            project.migration_status.as_deref(),
        )
        .await
        .map_err(fail)?;
    if let Some(composer) = &composer {
        state
            .db
            .project_update_scan(
                &project.id,
                composer
                    .laravel_version
                    .as_deref()
                    .or(composer.laravel_constraint.as_deref()),
                composer.php_constraint.as_deref(),
            )
            .await
            .map_err(fail)?;
    }
    state.db.project_touch(&project.id).await.map_err(fail)?;
    state
        .db
        .project_get(&project_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "project not found".to_string())
}

#[tauri::command]
pub async fn project_delete_files(
    state: State<'_, AppState>,
    project_id: String,
    confirmation: String,
    approval_id: String,
) -> Result<(), String> {
    let project = state
        .db
        .project_get(&project_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "project not found".to_string())?;
    let scope = serde_json::json!({
        "kind": "project_delete_files",
        "project_id": project.id,
        "resolved_path": project.resolved_path,
        "confirmation": "DELETE",
    })
    .to_string();
    require_approval(&state.db, &approval_id, &scope).await?;
    if confirmation.trim() != "DELETE" {
        return Err("type DELETE to confirm removing the files".to_string());
    }

    let path = std::path::PathBuf::from(&project.resolved_path);
    if path.components().count() < 3 || path.parent().is_none() || !path.is_dir() {
        return Err("refusing to remove an unsafe project path".to_string());
    }
    for home in ["USERPROFILE", "HOME"] {
        if let Ok(value) = std::env::var(home) {
            let home = std::path::PathBuf::from(value);
            if home.exists() && path == home {
                return Err("refusing to delete a home directory".to_string());
            }
        }
    }
    std::fs::remove_dir_all(&path)
        .map_err(|error| format!("cannot remove {}: {error}", path.display()))?;
    state.db.project_delete(&project_id).await.map_err(fail)?;
    let hash = scope_hash(&scope);
    state
        .db
        .audit_record(
            "user",
            "project.delete_files",
            Some(project_id.as_str()),
            Some(hash.as_str()),
            "deleted",
        )
        .await
        .map_err(fail)?;
    Ok(())
}

/// Opens a native folder picker and returns the chosen directory.
#[tauri::command]
pub async fn pick_directory(app: tauri::AppHandle) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    let folder = app
        .dialog()
        .file()
        .blocking_pick_folder()
        .and_then(|path| path.into_path().ok())
        .map(|path| path.to_string_lossy().to_string());
    Ok(folder)
}
