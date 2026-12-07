use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use forge_platform::git::Git;
use forge_skills::{ScannedSkill, copy_tree, extract_zip, find_skill_roots, scan_root};
use forge_storage::models::{ProjectSkillRow, SkillDetail, SkillRow};
use serde::Serialize;
use tauri::State;

use crate::{
    commands::helpers::{fail, require_approval},
    state::AppState,
};

#[derive(Debug, Serialize)]
pub struct SkillMaterializeResult {
    pub path: String,
    pub backup: Option<String>,
}

fn skills_root(state: &AppState) -> PathBuf {
    state.paths.data_dir.join("skills")
}

fn file_rows(skill: &ScannedSkill) -> Vec<(String, Option<String>, i64)> {
    skill
        .files
        .iter()
        .map(|file| {
            (
                file.relative_path.clone(),
                Some(file.sha256.clone()),
                file.size as i64,
            )
        })
        .collect()
}

async fn import_roots(
    state: &AppState,
    roots: Vec<PathBuf>,
    source_kind: &str,
    source_ref: Option<&str>,
) -> Result<Vec<SkillRow>, String> {
    if roots.is_empty() {
        return Err("no SKILL.md was found in that source".into());
    }
    let scans = roots
        .iter()
        .map(|root| scan_root(root))
        .collect::<forge_core::Result<Vec<_>>>()
        .map_err(fail)?;

    let mut slugs = HashSet::new();
    for skill in &scans {
        if !slugs.insert(skill.slug.clone()) {
            return Err(format!(
                "the source contains more than one skill with slug {}",
                skill.slug
            ));
        }
        if state
            .db
            .skill_get_by_slug(&skill.slug)
            .await
            .map_err(fail)?
            .is_some()
        {
            return Err(format!(
                "skill {} is already installed; delete it before importing again",
                skill.slug
            ));
        }
    }

    let root = skills_root(state);
    std::fs::create_dir_all(&root).map_err(fail)?;
    let mut copied = Vec::new();
    for skill in &scans {
        let destination = root.join(&skill.slug);
        if let Err(error) = copy_tree(&skill.root, &destination) {
            for path in &copied {
                let _ = std::fs::remove_dir_all(path);
            }
            return Err(fail(error));
        }
        copied.push(destination);
    }

    let mut rows = Vec::new();
    for skill in &scans {
        let path = root.join(&skill.slug);
        let row = state
            .db
            .skill_create(
                &skill.slug,
                &skill.name,
                &skill.description,
                skill.version.as_deref(),
                source_kind,
                source_ref,
                skill.license.as_deref(),
                &skill.checksum,
                &path.to_string_lossy(),
                &file_rows(skill),
            )
            .await;
        match row {
            Ok(row) => rows.push(row),
            Err(error) => {
                for row in &rows {
                    let _ = state.db.skill_delete(&row.id).await;
                    let _ = std::fs::remove_dir_all(&row.path);
                }
                let _ = std::fs::remove_dir_all(&path);
                return Err(fail(error));
            }
        }
    }
    Ok(rows)
}

fn redact_git_url(url: &str) -> String {
    let Some(scheme) = url.find("://") else {
        return url.to_string();
    };
    let rest = &url[scheme + 3..];
    match rest.find('@') {
        Some(at) => format!("{}://***@{}", &url[..scheme], &rest[at + 1..]),
        None => url.to_string(),
    }
}

#[tauri::command]
pub async fn skills_list(state: State<'_, AppState>) -> Result<Vec<SkillRow>, String> {
    state.db.skill_list().await.map_err(fail)
}

#[tauri::command]
pub async fn skills_import_folder(
    state: State<'_, AppState>,
    path: String,
) -> Result<Vec<SkillRow>, String> {
    let roots = find_skill_roots(Path::new(&path)).map_err(fail)?;
    import_roots(&state, roots, "folder", Some(&path)).await
}

#[tauri::command]
pub async fn skills_import_zip(
    state: State<'_, AppState>,
    path: String,
) -> Result<Vec<SkillRow>, String> {
    let temp = tempfile::tempdir().map_err(fail)?;
    extract_zip(Path::new(&path), temp.path()).map_err(fail)?;
    let roots = find_skill_roots(temp.path()).map_err(fail)?;
    import_roots(&state, roots, "zip", Some(&path)).await
}

#[tauri::command]
pub async fn skills_import_git(
    state: State<'_, AppState>,
    url: String,
    branch: Option<String>,
) -> Result<Vec<SkillRow>, String> {
    let url = url.trim();
    if url.is_empty() || url.starts_with('-') {
        return Err("enter a Git URL or path".into());
    }
    let branch = branch
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    if branch.is_some_and(|value| value.starts_with('-')) {
        return Err("the branch name cannot start with '-'".into());
    }
    let temp = tempfile::tempdir().map_err(fail)?;
    let target = temp.path().join("repo");
    let mut args = vec!["clone".to_string(), "--depth".to_string(), "1".to_string()];
    if let Some(branch) = branch {
        args.push("--branch".into());
        args.push(branch.to_string());
    }
    args.push(url.to_string());
    args.push(target.to_string_lossy().to_string());
    let refs = args.iter().map(String::as_str).collect::<Vec<_>>();
    let output = Git::new().run(temp.path(), &refs).await.map_err(fail)?;
    if !output.success {
        return Err(format!("git clone failed: {}", output.combined().trim()));
    }
    let roots = find_skill_roots(&target).map_err(fail)?;
    import_roots(&state, roots, "git", Some(&redact_git_url(url))).await
}

#[tauri::command]
pub async fn skill_detail(
    state: State<'_, AppState>,
    skill_id: String,
) -> Result<SkillDetail, String> {
    let skill = state
        .db
        .skill_get(&skill_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "skill not found".to_string())?;
    let files = state.db.skill_files_list(&skill_id).await.map_err(fail)?;
    let scanned = scan_root(Path::new(&skill.path)).map_err(fail)?;
    Ok(SkillDetail {
        skill,
        files,
        instructions: scanned.instructions,
    })
}

#[tauri::command]
pub async fn skill_delete(state: State<'_, AppState>, skill_id: String) -> Result<(), String> {
    let skill = state
        .db
        .skill_get(&skill_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "skill not found".to_string())?;
    let root = skills_root(&state);
    if let (Ok(root), Ok(path)) = (
        std::fs::canonicalize(&root),
        std::fs::canonicalize(&skill.path),
    ) {
        if !path.starts_with(&root) {
            return Err("the skill folder is outside the library; refusing to delete it".into());
        }
        std::fs::remove_dir_all(&path).map_err(fail)?;
    }
    state.db.skill_delete(&skill_id).await.map_err(fail)
}

#[tauri::command]
pub async fn project_skills_list(
    state: State<'_, AppState>,
    project_id: String,
) -> Result<Vec<ProjectSkillRow>, String> {
    state
        .db
        .project_skills_list(&project_id)
        .await
        .map_err(fail)
}

#[tauri::command]
pub async fn project_skill_set(
    state: State<'_, AppState>,
    project_id: String,
    skill_id: String,
    enabled: bool,
) -> Result<ProjectSkillRow, String> {
    state
        .db
        .project_skill_set(&project_id, &skill_id, enabled)
        .await
        .map_err(fail)
}

#[tauri::command]
pub async fn project_skill_materialize(
    state: State<'_, AppState>,
    project_id: String,
    skill_id: String,
    approval_id: String,
) -> Result<SkillMaterializeResult, String> {
    let scope = serde_json::json!({
        "kind": "skill_materialize",
        "project_id": project_id,
        "skill_id": skill_id,
    })
    .to_string();
    require_approval(&state.db, &approval_id, &scope).await?;

    let project = state
        .db
        .project_get(&project_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "project not found".to_string())?;
    let skill = state
        .db
        .skill_get(&skill_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "skill not found".to_string())?;
    let library = skills_root(&state);
    let library = std::fs::canonicalize(&library).map_err(fail)?;
    let source = std::fs::canonicalize(&skill.path).map_err(fail)?;
    if !source.starts_with(&library) {
        return Err("the skill folder is outside the library; refusing to copy it".into());
    }

    let project_root = std::fs::canonicalize(&project.resolved_path).map_err(fail)?;
    let parent = project_root.join(".hipposhift").join("skills");
    std::fs::create_dir_all(&parent).map_err(fail)?;
    let parent = std::fs::canonicalize(&parent).map_err(fail)?;
    if !parent.starts_with(&project_root) {
        return Err("the materialized folder escaped the project".into());
    }
    let target = parent.join(&skill.slug);
    let mut backup = None;
    if target.exists() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|value| value.as_secs())
            .unwrap_or_default();
        let backup_path = parent.join(format!("{}.backup-{stamp}", skill.slug));
        std::fs::rename(&target, &backup_path).map_err(fail)?;
        backup = Some(backup_path.to_string_lossy().to_string());
    }
    if let Err(error) = copy_tree(&source, &target) {
        if let Some(backup_path) = &backup {
            let _ = std::fs::remove_dir_all(&target);
            let _ = std::fs::rename(backup_path, &target);
        }
        return Err(fail(error));
    }
    state
        .db
        .project_skill_set(&project_id, &skill_id, true)
        .await
        .map_err(fail)?;
    state
        .db
        .project_skill_materialized(&project_id, &skill_id, &target.to_string_lossy())
        .await
        .map_err(fail)?;
    Ok(SkillMaterializeResult {
        path: target.to_string_lossy().to_string(),
        backup,
    })
}

#[tauri::command]
pub async fn skill_pick_zip(app: tauri::AppHandle) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    let file = app
        .dialog()
        .file()
        .add_filter("Skill archive", &["zip"])
        .blocking_pick_file()
        .and_then(|path| path.into_path().ok())
        .map(|path| path.to_string_lossy().to_string());
    Ok(file)
}
