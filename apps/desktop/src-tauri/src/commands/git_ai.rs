use forge_ai::{CompletionRequest, Executor, Message};
use forge_core::domain::ModelPurpose;
use forge_git::GitRepo;
use tauri::State;

use crate::{commands::helpers::fail, state::AppState};

const MAX_DIFF: usize = 18_000;

fn truncate(text: &str) -> String {
    if text.len() <= MAX_DIFF {
        return text.to_string();
    }
    let mut end = MAX_DIFF;
    while !text.is_char_boundary(end) && end > 0 {
        end -= 1;
    }
    format!("{}\n\n[diff truncated by HippoShift]", &text[..end])
}

async fn assist(
    state: &AppState,
    project_id: &str,
    system: &str,
    user: String,
) -> Result<String, String> {
    let (executor, model) =
        super::migration::resolve_executor(state, ModelPurpose::Git, "single").await?;
    let request =
        CompletionRequest::new(&model, vec![Message::system(system), Message::user(user)])
            .with_temperature(0.2)
            .with_max_tokens(2048);

    let response = executor.complete(request, None).await.map_err(fail)?;
    state
        .db
        .audit_record(
            "ai",
            "git.assist",
            Some(project_id),
            None,
            &format!("model {model}"),
        )
        .await
        .map_err(fail)?;
    Ok(response.text.trim().to_string())
}

async fn status_and_diff(
    state: &AppState,
    project_id: &str,
    staged_only: bool,
) -> Result<(forge_git::GitStatus, String), String> {
    let project = state
        .db
        .project_get(project_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "project not found".to_string())?;
    let repo = GitRepo::open(project.resolved_path)
        .await
        .map_err(|error| format!("not a git repository: {error}"))?;
    let status = repo.status().await.map_err(fail)?;
    let files: Vec<String> = status
        .files
        .iter()
        .filter(|file| !staged_only || file.staged)
        .map(|file| format!("{} {}", file.kind, file.path))
        .collect();
    let diff = repo.diff(None, staged_only).await.map_err(fail)?;
    Ok((
        status,
        format!("Files:\n{}\n\nDiff:\n{}", files.join("\n"), truncate(&diff)),
    ))
}

#[tauri::command]
pub async fn git_ai_commit_message(
    state: State<'_, AppState>,
    project_id: String,
) -> Result<String, String> {
    let (_, context) = status_and_diff(&state, &project_id, true).await?;
    assist(
        &state,
        &project_id,
        "You write Conventional Commits in English. Reply with only the commit subject line \
         (for example `feat(auth): improve token validation`), no quotes, no body, no Markdown.",
        context,
    )
    .await
}

#[tauri::command]
pub async fn git_ai_explain_diff(
    state: State<'_, AppState>,
    project_id: String,
) -> Result<String, String> {
    let (_, context) = status_and_diff(&state, &project_id, false).await?;
    assist(
        &state,
        &project_id,
        "Explain the following Git diff for a developer in concise Markdown. Focus on behavior, \
         risks and anything that looks unintended. Do not suggest shell commands.",
        context,
    )
    .await
}

#[tauri::command]
pub async fn git_ai_review_staged(
    state: State<'_, AppState>,
    project_id: String,
) -> Result<String, String> {
    let (_, context) = status_and_diff(&state, &project_id, true).await?;
    assist(
        &state,
        &project_id,
        "Review the staged Git changes like a senior reviewer. Return Markdown with findings \
         grouped as Blocking, Should fix and Nit. If there are no findings say so.",
        context,
    )
    .await
}

#[tauri::command]
pub async fn git_ai_pr_description(
    state: State<'_, AppState>,
    project_id: String,
    base: String,
) -> Result<String, String> {
    let (status, context) = status_and_diff(&state, &project_id, false).await?;
    assist(
        &state,
        &project_id,
        "Write a pull request description in Markdown with Summary, Changes, Testing and Risks. \
         Use the current branch and diff; never claim tests were run unless the diff proves it.",
        format!(
            "Base branch: {base}\nCurrent branch: {}\n\n{context}",
            status.branch.unwrap_or_else(|| "unknown".into())
        ),
    )
    .await
}

#[tauri::command]
pub async fn git_ai_conflict_help(
    state: State<'_, AppState>,
    project_id: String,
    path: String,
) -> Result<String, String> {
    let project = state
        .db
        .project_get(&project_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "project not found".to_string())?;
    let repo = GitRepo::open(project.resolved_path)
        .await
        .map_err(|error| format!("not a git repository: {error}"))?;
    let diff = repo.diff(Some(&path), false).await.map_err(fail)?;
    let content = repo.diff(Some(&path), true).await.map_err(fail)?;
    assist(
        &state,
        &project_id,
        "Explain this merge conflict and propose a safe resolution. Return Markdown. Do not \
         discard either side implicitly; call out which intent each side expresses.",
        format!(
            "Conflict file: {path}\n\nWorking tree diff:\n{}\n\nStaged diff:\n{}",
            truncate(&diff),
            truncate(&content)
        ),
    )
    .await
}
