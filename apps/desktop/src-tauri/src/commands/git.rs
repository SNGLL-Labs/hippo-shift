use forge_core::{ids::new_id, time::now_iso};
use forge_git::{GitBranch, GitCommit, GitRepo, GitStatus};
use forge_storage::models::{GitBranchRow, GitCommitRow, ProjectGitStatusRow};
use serde_json::json;
use tauri::State;

use crate::{
    commands::helpers::{fail, require_approval},
    state::AppState,
};

async fn repo_for(
    state: &AppState,
    project_id: &str,
) -> Result<(forge_storage::models::ProjectRow, GitRepo), String> {
    let project = state
        .db
        .project_get(project_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "project not found".to_string())?;
    let repo = GitRepo::open(project.resolved_path.clone())
        .await
        .map_err(|error| format!("not a git repository: {error}"))?;
    Ok((project, repo))
}

async fn cache_status(
    state: &AppState,
    project_id: &str,
    status: &GitStatus,
) -> Result<(), String> {
    state
        .db
        .project_git_status_set(&ProjectGitStatusRow {
            project_id: project_id.to_string(),
            branch: status.branch.clone(),
            upstream: status.upstream.clone(),
            ahead: status.ahead,
            behind: status.behind,
            dirty: !status.clean,
            conflicts: status.conflicts,
            last_checked: now_iso(),
        })
        .await
        .map_err(fail)
}

#[tauri::command]
pub async fn git_status(
    state: State<'_, AppState>,
    project_id: String,
) -> Result<GitStatus, String> {
    let (_, repo) = repo_for(&state, &project_id).await?;
    let status = repo.status().await.map_err(fail)?;
    cache_status(&state, &project_id, &status).await?;
    Ok(status)
}

#[tauri::command]
pub async fn git_diff(
    state: State<'_, AppState>,
    project_id: String,
    path: Option<String>,
    staged: Option<bool>,
) -> Result<String, String> {
    let (_, repo) = repo_for(&state, &project_id).await?;
    repo.diff(path.as_deref(), staged.unwrap_or(false))
        .await
        .map_err(fail)
}

#[tauri::command]
pub async fn git_stage(
    state: State<'_, AppState>,
    project_id: String,
    paths: Vec<String>,
) -> Result<(), String> {
    let (_, repo) = repo_for(&state, &project_id).await?;
    repo.stage(&paths).await.map_err(fail)?;
    state.db.project_touch(&project_id).await.map_err(fail)
}

#[tauri::command]
pub async fn git_unstage(
    state: State<'_, AppState>,
    project_id: String,
    paths: Vec<String>,
) -> Result<(), String> {
    let (_, repo) = repo_for(&state, &project_id).await?;
    repo.unstage(&paths).await.map_err(fail)
}

#[tauri::command]
pub async fn git_discard(
    state: State<'_, AppState>,
    project_id: String,
    paths: Vec<String>,
    include_untracked: bool,
    approval_id: String,
) -> Result<(), String> {
    let scope = json!({
        "kind": "git_discard",
        "project_id": project_id,
        "paths": paths,
        "include_untracked": include_untracked,
    })
    .to_string();
    require_approval(&state.db, &approval_id, &scope).await?;
    let (_, repo) = repo_for(&state, &project_id).await?;
    repo.discard(&paths, include_untracked)
        .await
        .map_err(fail)?;
    state
        .db
        .audit_record(
            "user",
            "git.discard",
            Some(project_id.as_str()),
            None,
            &format!("{} paths discarded", paths.len()),
        )
        .await
        .map_err(fail)
}

#[tauri::command]
pub async fn git_commit(
    state: State<'_, AppState>,
    project_id: String,
    message: String,
) -> Result<Option<String>, String> {
    let (_, repo) = repo_for(&state, &project_id).await?;
    let hash = repo.commit(&message).await.map_err(fail)?;
    if hash.is_some() {
        state
            .db
            .audit_record(
                "user",
                "git.commit",
                Some(project_id.as_str()),
                None,
                "committed",
            )
            .await
            .map_err(fail)?;
        state.db.project_touch(&project_id).await.map_err(fail)?;
    }
    Ok(hash)
}

#[tauri::command]
pub async fn git_log(
    state: State<'_, AppState>,
    project_id: String,
    limit: Option<u32>,
) -> Result<Vec<GitCommit>, String> {
    let (_, repo) = repo_for(&state, &project_id).await?;
    let commits = repo.log(limit.unwrap_or(30)).await.map_err(fail)?;
    let rows: Vec<GitCommitRow> = commits
        .iter()
        .map(|commit| GitCommitRow {
            id: new_id(),
            project_id: project_id.clone(),
            hash: commit.hash.clone(),
            author: Some(commit.author.clone()),
            email: Some(commit.email.clone()),
            date: Some(commit.date.clone()),
            message: Some(commit.message.clone()),
            files_json: serde_json::to_string(&commit.files).unwrap_or_else(|_| "[]".into()),
            fetched_at: now_iso(),
        })
        .collect();
    state
        .db
        .git_commits_replace(&project_id, &rows)
        .await
        .map_err(fail)?;
    Ok(commits)
}

#[tauri::command]
pub async fn git_branches(
    state: State<'_, AppState>,
    project_id: String,
) -> Result<Vec<GitBranch>, String> {
    let (_, repo) = repo_for(&state, &project_id).await?;
    let branches = repo.branches().await.map_err(fail)?;
    let rows: Vec<GitBranchRow> = branches
        .iter()
        .map(|branch| GitBranchRow {
            id: new_id(),
            project_id: project_id.clone(),
            name: branch.name.clone(),
            is_remote: branch.is_remote,
            is_current: branch.is_current,
            upstream: branch.upstream.clone(),
            last_commit: branch.last_commit.clone(),
            fetched_at: now_iso(),
        })
        .collect();
    state
        .db
        .git_branches_replace(&project_id, &rows)
        .await
        .map_err(fail)?;
    Ok(branches)
}

#[tauri::command]
pub async fn git_switch(
    state: State<'_, AppState>,
    project_id: String,
    branch: String,
    stash: Option<bool>,
) -> Result<(), String> {
    let (_, repo) = repo_for(&state, &project_id).await?;
    let status = repo.status().await.map_err(fail)?;
    if !status.clean && !stash.unwrap_or(false) {
        return Err(
            "the working tree has uncommitted changes; commit, stash or discard them first"
                .to_string(),
        );
    }
    if !status.clean {
        repo.stash("hipposhift: switch branch")
            .await
            .map_err(fail)?;
    }
    if let Err(error) = repo.switch(&branch).await {
        if !status.clean {
            let _ = repo.stash_pop().await;
        }
        return Err(fail(error));
    }
    Ok(())
}

#[tauri::command]
pub async fn git_create_branch(
    state: State<'_, AppState>,
    project_id: String,
    branch: String,
) -> Result<(), String> {
    let (_, repo) = repo_for(&state, &project_id).await?;
    repo.create_branch(&branch).await.map_err(fail)
}

#[tauri::command]
pub async fn git_rename_branch(
    state: State<'_, AppState>,
    project_id: String,
    from: String,
    to: String,
) -> Result<(), String> {
    let (_, repo) = repo_for(&state, &project_id).await?;
    repo.rename_branch(&from, &to).await.map_err(fail)
}

#[tauri::command]
pub async fn git_delete_branch(
    state: State<'_, AppState>,
    project_id: String,
    branch: String,
    force: bool,
    approval_id: String,
) -> Result<(), String> {
    let scope = json!({
        "kind": "git_delete_branch",
        "project_id": project_id,
        "branch": branch,
        "force": force,
    })
    .to_string();
    require_approval(&state.db, &approval_id, &scope).await?;
    let (_, repo) = repo_for(&state, &project_id).await?;
    repo.delete_branch(&branch, force).await.map_err(fail)?;
    state
        .db
        .audit_record(
            "user",
            "git.delete_branch",
            Some(project_id.as_str()),
            None,
            &format!("deleted branch {branch}"),
        )
        .await
        .map_err(fail)
}

#[tauri::command]
pub async fn git_publish_branch(
    state: State<'_, AppState>,
    project_id: String,
    branch: String,
    remote: Option<String>,
    approval_id: String,
) -> Result<(), String> {
    let remote = remote.unwrap_or_else(|| "origin".to_string());
    let scope = json!({
        "kind": "git_push",
        "project_id": project_id,
        "remote": remote,
        "branch": branch,
        "set_upstream": true,
    })
    .to_string();
    require_approval(&state.db, &approval_id, &scope).await?;
    let (_, repo) = repo_for(&state, &project_id).await?;
    repo.publish_branch(&branch, &remote).await.map_err(fail)?;
    state
        .db
        .sync_history_insert(&project_id, "push", "ok", Some(&branch))
        .await
        .map_err(fail)?;
    Ok(())
}

#[tauri::command]
pub async fn git_fetch(
    state: State<'_, AppState>,
    project_id: String,
    remote: Option<String>,
) -> Result<String, String> {
    let (_, repo) = repo_for(&state, &project_id).await?;
    let output = repo.fetch(remote.as_deref()).await.map_err(fail)?;
    state
        .db
        .sync_history_insert(&project_id, "fetch", "ok", Some(&output))
        .await
        .map_err(fail)?;
    Ok(output)
}

#[tauri::command]
pub async fn git_pull(
    state: State<'_, AppState>,
    project_id: String,
    remote: Option<String>,
    branch: Option<String>,
    approval_id: String,
) -> Result<String, String> {
    let scope = json!({
        "kind": "git_pull",
        "project_id": project_id,
        "remote": remote,
        "branch": branch,
    })
    .to_string();
    require_approval(&state.db, &approval_id, &scope).await?;
    let (_, repo) = repo_for(&state, &project_id).await?;
    let output = repo
        .pull(remote.as_deref(), branch.as_deref())
        .await
        .map_err(fail)?;
    state
        .db
        .sync_history_insert(&project_id, "pull", "ok", Some(&output))
        .await
        .map_err(fail)?;
    Ok(output)
}

#[tauri::command]
pub async fn git_push(
    state: State<'_, AppState>,
    project_id: String,
    remote: Option<String>,
    branch: Option<String>,
    approval_id: String,
) -> Result<String, String> {
    let scope = json!({
        "kind": "git_push",
        "project_id": project_id,
        "remote": remote,
        "branch": branch,
        "set_upstream": false,
    })
    .to_string();
    require_approval(&state.db, &approval_id, &scope).await?;
    let (_, repo) = repo_for(&state, &project_id).await?;
    let output = repo
        .push(remote.as_deref(), branch.as_deref(), false)
        .await
        .map_err(fail)?;
    state
        .db
        .sync_history_insert(&project_id, "push", "ok", Some(&output))
        .await
        .map_err(fail)?;
    Ok(output)
}

#[tauri::command]
pub async fn git_merge(
    state: State<'_, AppState>,
    project_id: String,
    branch: String,
    no_ff: bool,
    approval_id: String,
) -> Result<String, String> {
    let scope = json!({
        "kind": "git_merge",
        "project_id": project_id,
        "branch": branch,
        "no_ff": no_ff,
    })
    .to_string();
    require_approval(&state.db, &approval_id, &scope).await?;
    let (_, repo) = repo_for(&state, &project_id).await?;
    let output = repo.merge(&branch, no_ff).await.map_err(fail)?;
    state
        .db
        .sync_history_insert(&project_id, "merge", "ok", Some(&branch))
        .await
        .map_err(fail)?;
    Ok(output)
}

#[tauri::command]
pub async fn git_sync_status(
    state: State<'_, AppState>,
    project_id: String,
) -> Result<GitStatus, String> {
    git_status(state, project_id).await
}

#[tauri::command]
pub async fn git_remotes(
    state: State<'_, AppState>,
    project_id: String,
) -> Result<Vec<forge_git::GitRemote>, String> {
    let (_, repo) = repo_for(&state, &project_id).await?;
    repo.remotes().await.map_err(fail)
}

#[tauri::command]
pub async fn git_stash(
    state: State<'_, AppState>,
    project_id: String,
    message: String,
) -> Result<(), String> {
    let (_, repo) = repo_for(&state, &project_id).await?;
    repo.stash(&message).await.map_err(fail)
}

#[tauri::command]
pub async fn git_stash_pop(state: State<'_, AppState>, project_id: String) -> Result<(), String> {
    let (_, repo) = repo_for(&state, &project_id).await?;
    repo.stash_pop().await.map_err(fail)
}
