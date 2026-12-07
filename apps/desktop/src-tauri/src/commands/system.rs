use forge_storage::models::{ApprovalRow, AuditEntryRow, DashboardSummary, RunRow};
use serde::Serialize;
use tauri::State;

use crate::{
    commands::helpers::{fail, scope_hash},
    state::AppState,
};

#[derive(Debug, Clone, Serialize)]
pub struct HealthInfo {
    pub version: String,
    pub db_path: String,
    pub data_dir: String,
    pub database_ok: bool,
}

#[tauri::command]
pub async fn health_check(state: State<'_, AppState>) -> Result<HealthInfo, String> {
    let database_ok = state.db.ping().await.is_ok();
    Ok(HealthInfo {
        version: env!("CARGO_PKG_VERSION").to_string(),
        db_path: state.paths.db_path.to_string_lossy().to_string(),
        data_dir: state.paths.data_dir.to_string_lossy().to_string(),
        database_ok,
    })
}

#[tauri::command]
pub async fn dashboard_summary(state: State<'_, AppState>) -> Result<DashboardSummary, String> {
    state.db.dashboard_summary().await.map_err(fail)
}

#[tauri::command]
pub async fn settings_get(
    state: State<'_, AppState>,
    key: String,
) -> Result<Option<String>, String> {
    state.db.setting_get(&key).await.map_err(fail)
}

#[tauri::command]
pub async fn settings_set(
    state: State<'_, AppState>,
    key: String,
    value: String,
) -> Result<(), String> {
    state.db.setting_set(&key, &value).await.map_err(fail)
}

#[tauri::command]
pub async fn audit_list(
    state: State<'_, AppState>,
    limit: Option<i64>,
) -> Result<Vec<AuditEntryRow>, String> {
    state
        .db
        .audit_list(limit.unwrap_or(100))
        .await
        .map_err(fail)
}

#[tauri::command]
pub async fn approval_create(
    state: State<'_, AppState>,
    kind: String,
    scope_json: String,
    run_id: Option<String>,
) -> Result<ApprovalRow, String> {
    let hash = scope_hash(&scope_json);
    let approval = state
        .db
        .approval_create(run_id.as_deref(), &kind, &scope_json, &hash)
        .await
        .map_err(fail)?;
    state
        .db
        .audit_record(
            "user",
            "approval.create",
            Some(approval.id.as_str()),
            Some(hash.as_str()),
            "pending",
        )
        .await
        .map_err(fail)?;
    Ok(approval)
}

#[tauri::command]
pub async fn approval_decide(
    state: State<'_, AppState>,
    id: String,
    approved: bool,
) -> Result<(), String> {
    let decision = if approved { "approved" } else { "rejected" };
    state
        .db
        .approval_decide(&id, decision)
        .await
        .map_err(fail)?;
    state
        .db
        .audit_record("user", "approval.decide", Some(id.as_str()), None, decision)
        .await
        .map_err(fail)?;
    Ok(())
}

#[tauri::command]
pub async fn approval_list(
    state: State<'_, AppState>,
    limit: Option<i64>,
) -> Result<Vec<ApprovalRow>, String> {
    state
        .db
        .approval_list(limit.unwrap_or(50))
        .await
        .map_err(fail)
}

#[tauri::command]
pub async fn runs_list(
    state: State<'_, AppState>,
    project_id: Option<String>,
    limit: Option<i64>,
) -> Result<Vec<RunRow>, String> {
    let mut runs = state
        .db
        .run_list(project_id.as_deref())
        .await
        .map_err(fail)?;
    if let Some(limit) = limit {
        runs.truncate(limit.max(1) as usize);
    }
    Ok(runs)
}
