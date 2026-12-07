use forge_core::{ids::new_id, time::now_iso};
use forge_git::clone_repo;
use forge_github::{
    DevicePoll, GithubClient, GithubPullComment, GithubPullRequest, GithubPullReview,
    poll_device_token, start_device_flow,
};
use forge_storage::models::{
    GithubAccountRow, GithubRepositoryRow, ProjectRow, PullRequestRow, ReleaseNoteRow,
};
use serde::Serialize;
use std::path::PathBuf;
use tauri::{Emitter, State};

use crate::{
    commands::helpers::{
        KEYRING_SERVICE, delete_secret_for, fail, read_secret_for, require_approval,
    },
    state::AppState,
};

#[derive(Debug, Serialize)]
pub struct GithubConnectView {
    pub device_code: String,
    pub user_code: String,
    pub verification_uri: String,
    pub expires_in: u64,
    pub interval: u64,
    pub scopes: String,
}

#[derive(Debug, Serialize)]
pub struct GithubPollView {
    pub status: String,
    pub account: Option<GithubAccountRow>,
    pub message: Option<String>,
}

async fn setting(state: &AppState, key: &str, default: &str) -> String {
    state
        .db
        .setting_get(key)
        .await
        .ok()
        .flatten()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| default.to_string())
}

async fn client_id(state: &AppState) -> Result<String, String> {
    let value = state
        .db
        .setting_get("github.client_id")
        .await
        .map_err(fail)?
        .or_else(|| std::env::var("HIPPOSHIFT_GITHUB_CLIENT_ID").ok())
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    value.ok_or_else(|| {
        "configure the GitHub OAuth App client id in Settings → GitHub Account".to_string()
    })
}

async fn account_token(state: &AppState) -> Result<(GithubAccountRow, String), String> {
    let account = state
        .db
        .github_account_get()
        .await
        .map_err(fail)?
        .ok_or_else(|| "connect a GitHub account first".to_string())?;
    let token = read_secret_for(KEYRING_SERVICE, &account.token_ref)
        .ok_or_else(|| "the GitHub token is missing from the OS keychain".to_string())?;
    Ok((account, token))
}

async fn client_for(state: &AppState) -> Result<GithubClient, String> {
    let (_, token) = account_token(state).await?;
    Ok(GithubClient::with_token(token))
}

#[tauri::command]
pub async fn github_connect_start(state: State<'_, AppState>) -> Result<GithubConnectView, String> {
    let client_id = client_id(&state).await?;
    let private = setting(&state, "github.private_repos", "false").await == "true";
    let scopes = if private {
        "read:user repo".to_string()
    } else {
        "read:user public_repo".to_string()
    };
    let device = start_device_flow(&client_id, &scopes).await.map_err(fail)?;
    Ok(GithubConnectView {
        device_code: device.device_code,
        user_code: device.user_code,
        verification_uri: device.verification_uri,
        expires_in: device.expires_in,
        interval: device.interval,
        scopes,
    })
}

#[tauri::command]
pub async fn github_connect_poll(
    state: State<'_, AppState>,
    device_code: String,
) -> Result<GithubPollView, String> {
    let client_id = client_id(&state).await?;
    match poll_device_token(&client_id, &device_code)
        .await
        .map_err(fail)?
    {
        DevicePoll::Pending => Ok(GithubPollView {
            status: "pending".into(),
            account: None,
            message: None,
        }),
        DevicePoll::SlowDown => Ok(GithubPollView {
            status: "slow_down".into(),
            account: None,
            message: None,
        }),
        DevicePoll::Failed(message) => Ok(GithubPollView {
            status: "failed".into(),
            account: None,
            message: Some(message),
        }),
        DevicePoll::Token(token) => {
            let client = GithubClient::with_token(token.access_token.clone());
            let user = client.user().await.map_err(fail)?;
            let entry = crate::commands::helpers::keyring_entry_for(KEYRING_SERVICE, &user.login)
                .map_err(fail)?;
            entry.set_password(&token.access_token).map_err(fail)?;
            let account = state
                .db
                .github_account_upsert(
                    &user.login,
                    user.avatar_url.as_deref(),
                    token.scope.as_deref(),
                    &user.login,
                )
                .await
                .map_err(fail)?;
            state
                .db
                .audit_record(
                    "user",
                    "github.connect",
                    Some(&user.login),
                    None,
                    "connected",
                )
                .await
                .map_err(fail)?;
            Ok(GithubPollView {
                status: "connected".into(),
                account: Some(account),
                message: None,
            })
        }
    }
}

#[tauri::command]
pub async fn github_disconnect(state: State<'_, AppState>) -> Result<(), String> {
    if let Some(account) = state.db.github_account_get().await.map_err(fail)? {
        delete_secret_for(KEYRING_SERVICE, &account.token_ref);
    }
    state.db.github_account_delete().await.map_err(fail)?;
    state
        .db
        .audit_record("user", "github.disconnect", None, None, "disconnected")
        .await
        .map_err(fail)
}

#[tauri::command]
pub async fn github_account(
    state: State<'_, AppState>,
) -> Result<Option<GithubAccountRow>, String> {
    state.db.github_account_get().await.map_err(fail)
}

#[tauri::command]
pub async fn github_test_connection(state: State<'_, AppState>) -> Result<String, String> {
    let client = client_for(&state).await?;
    let user = client.user().await.map_err(fail)?;
    Ok(user.login)
}

#[tauri::command]
pub async fn github_repositories_sync(
    state: State<'_, AppState>,
) -> Result<Vec<GithubRepositoryRow>, String> {
    let (account, _) = account_token(&state).await?;
    let client = client_for(&state).await?;
    let mut rows = Vec::new();
    for page in 1..=10 {
        let repos = client.repositories(page, 100).await.map_err(fail)?;
        let count = repos.len();
        for repo in repos {
            rows.push(GithubRepositoryRow {
                id: new_id(),
                account_id: account.id.clone(),
                github_id: repo.id.to_string(),
                full_name: repo.full_name,
                description: repo.description,
                private: repo.private,
                default_branch: repo.default_branch,
                clone_url: repo.clone_url,
                ssh_url: repo.ssh_url,
                permissions: repo.permissions.map(|value| value.to_string()),
                pushed_at: repo.pushed_at,
                cached_at: now_iso(),
            });
        }
        if count < 100 {
            break;
        }
    }
    state
        .db
        .github_repositories_replace(&account.id, &rows)
        .await
        .map_err(fail)?;
    Ok(rows)
}

#[tauri::command]
pub async fn github_repositories_list(
    state: State<'_, AppState>,
) -> Result<Vec<GithubRepositoryRow>, String> {
    state.db.github_repositories_list(None).await.map_err(fail)
}

#[tauri::command]
pub async fn github_clone(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    full_name: String,
    destination: String,
    branch: Option<String>,
) -> Result<ProjectRow, String> {
    let (account, token) = account_token(&state).await?;
    let repo = state
        .db
        .github_repositories_list(Some(&account.id))
        .await
        .map_err(fail)?
        .into_iter()
        .find(|repo| repo.full_name == full_name)
        .ok_or_else(|| {
            "repository not found in the GitHub cache; sync repositories first".to_string()
        })?;
    let url = repo
        .clone_url
        .clone()
        .ok_or_else(|| "the repository has no HTTPS clone URL".to_string())?;
    let destination_path = PathBuf::from(&destination);
    let emitter = app.clone();
    let output = clone_repo(
        &url,
        &destination_path,
        branch.as_deref(),
        Some(&token),
        move |line, is_stderr| {
            let _ = emitter.emit(
                "github://clone-progress",
                serde_json::json!({ "line": line, "stderr": is_stderr }),
            );
        },
    )
    .await
    .map_err(fail)?;
    if !output.success {
        return Err(format!("git clone failed: {}", output.combined().trim()));
    }

    let name = full_name
        .split('/')
        .next_back()
        .unwrap_or(full_name.as_str())
        .to_string();
    let git = forge_platform::git::Git::new();
    let branch = git.current_branch(&destination_path).await.ok().or(branch);
    let project = state
        .db
        .project_create(&name, &destination, &destination, true, None, None)
        .await
        .map_err(fail)?;
    state
        .db
        .project_update(
            &project.id,
            &project.name,
            &project.root_path,
            &project.resolved_path,
            "laravel-php",
            None,
            Some(&url),
            branch.as_deref(),
            None,
        )
        .await
        .map_err(fail)?;
    state
        .db
        .project_location_set(&project.id, "original", &destination, true)
        .await
        .map_err(fail)?;
    state
        .db
        .audit_record(
            "user",
            "github.clone",
            Some(project.id.as_str()),
            None,
            "cloned",
        )
        .await
        .map_err(fail)?;
    state
        .db
        .project_get(&project.id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "project not found after clone".to_string())
}

async fn owner_repo(state: &AppState) -> Result<(String, String), String> {
    let owner = setting(state, "github.owner", "").await;
    let repo = setting(state, "github.repository", "").await;
    if owner.is_empty() || repo.is_empty() {
        return Err("configure github.owner and github.repository in Settings".to_string());
    }
    Ok((owner, repo))
}

#[tauri::command]
pub async fn github_releases(
    state: State<'_, AppState>,
    per_page: Option<u32>,
) -> Result<Vec<ReleaseNoteRow>, String> {
    let (owner, repo) = owner_repo(&state).await?;
    let client = GithubClient::new(None);
    let releases = client
        .releases(&owner, &repo, per_page.unwrap_or(20).clamp(1, 100))
        .await
        .map_err(fail)?;
    let mut rows = Vec::new();
    for release in releases {
        let row = ReleaseNoteRow {
            version: release.tag_name,
            name: release.name,
            body: release.body.unwrap_or_default(),
            published_at: release.published_at,
            prerelease: release.prerelease,
            html_url: release.html_url,
            etag: None,
            fetched_at: now_iso(),
        };
        state.db.release_notes_upsert(&row).await.map_err(fail)?;
        rows.push(row);
    }
    Ok(rows)
}

#[tauri::command]
pub async fn github_releases_cached(
    state: State<'_, AppState>,
    limit: Option<i64>,
) -> Result<Vec<ReleaseNoteRow>, String> {
    state
        .db
        .release_notes_list(limit.unwrap_or(50))
        .await
        .map_err(fail)
}

#[tauri::command]
pub async fn github_pull_requests(
    state: State<'_, AppState>,
    repo_full_name: String,
    sync: Option<bool>,
) -> Result<Vec<GithubPullRequest>, String> {
    let (owner, repo) = repo_full_name
        .split_once('/')
        .ok_or_else(|| "repository must be owner/name".to_string())?;
    if sync.unwrap_or(false) {
        let client = client_for(&state).await?;
        let pulls = client
            .pull_requests(owner, repo, "all")
            .await
            .map_err(fail)?;
        let rows: Vec<PullRequestRow> = pulls
            .iter()
            .map(|pull| PullRequestRow {
                id: new_id(),
                repo_full_name: repo_full_name.clone(),
                number: pull.number as i64,
                title: pull.title.clone(),
                state: Some(pull.state.clone()),
                head_ref: Some(pull.head.ref_name.clone()),
                base_ref: Some(pull.base.ref_name.clone()),
                author: Some(pull.user.login.clone()),
                draft: pull.draft,
                payload_json: serde_json::to_string(pull).unwrap_or_default(),
                cached_at: now_iso(),
            })
            .collect();
        state
            .db
            .pull_requests_replace(&repo_full_name, &rows)
            .await
            .map_err(fail)?;
        return Ok(pulls);
    }
    let rows = state
        .db
        .pull_requests_list(&repo_full_name)
        .await
        .map_err(fail)?;
    Ok(rows
        .into_iter()
        .filter_map(|row| serde_json::from_str(&row.payload_json).ok())
        .collect())
}

#[tauri::command]
pub async fn github_pull_reviews(
    state: State<'_, AppState>,
    repo_full_name: String,
    number: u64,
) -> Result<Vec<GithubPullReview>, String> {
    let (owner, repo) = repo_full_name
        .split_once('/')
        .ok_or_else(|| "repository must be owner/name".to_string())?;
    client_for(&state)
        .await?
        .pull_reviews(owner, repo, number)
        .await
        .map_err(fail)
}

#[tauri::command]
pub async fn github_pull_comments(
    state: State<'_, AppState>,
    repo_full_name: String,
    number: u64,
) -> Result<Vec<GithubPullComment>, String> {
    let (owner, repo) = repo_full_name
        .split_once('/')
        .ok_or_else(|| "repository must be owner/name".to_string())?;
    client_for(&state)
        .await?
        .pull_comments(owner, repo, number)
        .await
        .map_err(fail)
}

#[tauri::command]
pub async fn github_create_pull_request(
    state: State<'_, AppState>,
    repo_full_name: String,
    title: String,
    head: String,
    base: String,
    body: String,
    draft: Option<bool>,
    approval_id: String,
) -> Result<GithubPullRequest, String> {
    let scope = serde_json::json!({
        "kind": "github_create_pull_request",
        "repo": repo_full_name,
        "title": title,
        "head": head,
        "base": base,
        "draft": draft.unwrap_or(false),
    })
    .to_string();
    require_approval(&state.db, &approval_id, &scope).await?;
    let (owner, repo) = repo_full_name
        .split_once('/')
        .ok_or_else(|| "repository must be owner/name".to_string())?;
    let pull = client_for(&state)
        .await?
        .create_pull_request(
            owner,
            repo,
            &title,
            &head,
            &base,
            &body,
            draft.unwrap_or(false),
        )
        .await
        .map_err(fail)?;
    state
        .db
        .audit_record(
            "user",
            "github.create_pull_request",
            Some(&repo_full_name),
            None,
            &format!("PR #{}", pull.number),
        )
        .await
        .map_err(fail)?;
    Ok(pull)
}
