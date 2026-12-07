use forge_platform::run;
use forge_storage::models::RequirementRow;
use forge_toolchain::{
    InstallPlan, ToolReport, ToolSpec, detect, detect_all, install_plan, registry,
};
use serde_json::json;
use tauri::State;

use crate::{
    commands::helpers::{command, fail, require_approval, scope_hash},
    state::AppState,
};

fn spec_for(tool: &str) -> Result<&'static ToolSpec, String> {
    registry()
        .iter()
        .find(|spec| spec.id.as_str() == tool)
        .ok_or_else(|| format!("unknown tool: {tool}"))
}

fn install_scope(tool: &str) -> Result<String, String> {
    let plan = install_plan(spec_for(tool)?);
    let Some(program) = plan.program.clone() else {
        return Err(format!(
            "no automated installer is available for {tool}; follow the manual instructions"
        ));
    };

    Ok(json!({
        "kind": "install",
        "tool": tool,
        "program": program,
        "argv": plan.argv,
        "privileges": plan.requires_privileges,
    })
    .to_string())
}

#[tauri::command]
pub async fn requirements_list(state: State<'_, AppState>) -> Result<Vec<RequirementRow>, String> {
    state.db.requirement_list().await.map_err(fail)
}

#[tauri::command]
pub async fn requirements_check(state: State<'_, AppState>) -> Result<Vec<ToolReport>, String> {
    let reports = detect_all().await;
    for report in &reports {
        state
            .db
            .requirement_upsert(
                &report.tool,
                report.required_version.as_deref(),
                report.installed_version.as_deref(),
                &report.status,
                &report.platform,
                report.install_method.as_deref(),
                report.error.as_deref(),
            )
            .await
            .map_err(fail)?;
    }
    Ok(reports)
}

#[tauri::command]
pub fn requirements_install_plan(tool: String) -> Result<InstallPlan, String> {
    Ok(install_plan(spec_for(&tool)?))
}

#[tauri::command]
pub fn requirements_install_scope(tool: String) -> Result<String, String> {
    install_scope(&tool)
}

#[tauri::command]
pub async fn requirements_install(
    state: State<'_, AppState>,
    tool: String,
    approval_id: String,
) -> Result<String, String> {
    let scope = install_scope(&tool)?;
    require_approval(&state.db, &approval_id, &scope).await?;

    let spec = spec_for(&tool)?;
    let plan = install_plan(spec);
    let program = plan
        .program
        .clone()
        .ok_or_else(|| format!("no automated installer for {tool}"))?;

    let output = run(&command(program, plan.argv.clone(), None))
        .await
        .map_err(fail)?;

    let hash = scope_hash(&scope);
    state
        .db
        .audit_record(
            "user",
            "requirements.install",
            Some(tool.as_str()),
            Some(hash.as_str()),
            if output.success {
                "installed"
            } else {
                "failed"
            },
        )
        .await
        .map_err(fail)?;

    let report = detect(spec).await;
    state
        .db
        .requirement_upsert(
            &report.tool,
            report.required_version.as_deref(),
            report.installed_version.as_deref(),
            &report.status,
            &report.platform,
            report.install_method.as_deref(),
            report.error.as_deref(),
        )
        .await
        .map_err(fail)?;

    Ok(output.combined())
}
