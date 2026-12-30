use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

use forge_ai::provider::ProviderKind;
use forge_ai::{
    CompletionRequest, Executor, FallbackAttempt, FallbackExecutor, Message, Price, ProviderClient,
    estimate_cost,
};
use forge_core::domain::{ModelPurpose, ValidationVerdict};
use forge_core::ids::new_id;
use forge_flutter::{ApiEndpoint, FlutterReport};
use forge_laravel::{
    ProjectAnalysis, UpgradePlan, analyze, apply_step, plan_upgrade, read_composer,
};
use forge_migration::{
    ConversionDraft, PlanDraft, TargetProfile, build_plan, convert_handler, convert_model,
    convert_request, convert_routes, refine_plan,
};
use forge_platform::{ensure_within, fsx::atomic_write};
use forge_reporting::{KeyValue, Report, ReportSection};
use forge_storage::models::{
    CheckpointRow, ConversionRow, NewPhase, NewTask, PhaseRow, PlanVersionRow, ProjectRow, RunRow,
    TaskRow,
};
use forge_validation::{
    ApiCompatibilityReport, Comparison, CompileReport, ContractRoute, EvidenceEntry, GateReport,
    Normalization, NormalizedResponse, SecurityReport, check_api, compare, gate, run_cargo,
    scan_security,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::State;

use crate::{
    commands::helpers::{command, fail, read_secret, require_approval, scope_hash},
    state::AppState,
};

#[derive(Debug, Clone, Serialize)]
pub struct AnalysisSummary {
    pub run_id: String,
    pub project_id: String,
    pub analysis: ProjectAnalysis,
}

#[derive(Debug, Clone, Serialize)]
pub struct PlanView {
    pub run: RunRow,
    pub version: PlanVersionRow,
    pub phases: Vec<PhaseRow>,
    pub tasks: Vec<TaskRow>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ConversionResult {
    pub run_id: String,
    pub target_dir: String,
    pub written: Vec<String>,
    pub drafts: Vec<ConversionDraft>,
    pub checkpoint_id: Option<String>,
    pub checkpoint_ids: Vec<String>,
    pub review: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ReportResult {
    pub path: String,
    pub content: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ReplayScenario {
    pub name: String,
    pub method: String,
    pub path: String,
    #[serde(default)]
    pub body: Value,
}

#[derive(Debug, Clone, Serialize)]
pub struct ReplayCase {
    pub name: String,
    pub method: String,
    pub path: String,
    pub php_status: u16,
    pub rust_status: u16,
    pub comparison: Comparison,
}

#[derive(Debug, Clone, Serialize)]
pub struct ReplayReport {
    pub passed: bool,
    pub total: usize,
    pub passed_cases: usize,
    pub cases: Vec<ReplayCase>,
    pub summary: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct UpgradeView {
    pub plan: UpgradePlan,
    pub worktree: Option<String>,
    pub run_id: Option<String>,
}

async fn project_of(state: &AppState, project_id: &str) -> Result<ProjectRow, String> {
    state
        .db
        .project_get(project_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| format!("project {project_id} not found"))
}

async fn latest_analysis(
    state: &AppState,
    project_id: &str,
) -> Result<(RunRow, ProjectAnalysis), String> {
    let runs = state.db.run_list(Some(project_id)).await.map_err(fail)?;

    for run in runs.into_iter().filter(|run| run.kind == "analysis") {
        if let Some((_, payload)) = state.db.analysis_latest(&run.id).await.map_err(fail)? {
            let analysis = serde_json::from_str::<ProjectAnalysis>(&payload).map_err(fail)?;
            return Ok((run, analysis));
        }
    }

    Err("no completed analysis found; run the analysis first".to_string())
}

pub(crate) fn valid_strategy(strategy: &str) -> Result<&str, String> {
    match strategy {
        "single" | "multi" => Ok(strategy),
        other => Err(format!(
            "unknown AI strategy `{other}`; expected single or multi"
        )),
    }
}

pub(crate) async fn resolve_executor(
    state: &AppState,
    purpose: ModelPurpose,
    strategy: &str,
) -> Result<(FallbackExecutor, String), String> {
    let providers = state.db.provider_list().await.map_err(fail)?;
    let mut failures = Vec::new();

    if strategy == "multi" && state.db.ai_subagents_enabled().await.map_err(fail)? {
        let rows = state.db.ai_subagents_list().await.map_err(fail)?;
        let mut attempts = Vec::new();
        for row in rows.into_iter().filter(|row| row.enabled) {
            let Some(provider) = providers
                .iter()
                .find(|provider| provider.id == row.provider_id && provider.enabled)
            else {
                failures.push(format!("{}: provider is missing or disabled", row.name));
                continue;
            };
            let kind = match ProviderKind::from_str(&provider.kind) {
                Ok(kind) => kind,
                Err(error) => {
                    failures.push(format!("{}: {error}", row.name));
                    continue;
                }
            };
            let key = provider
                .credential_ref
                .as_ref()
                .and_then(|_| read_secret(&provider.id));
            match ProviderClient::new(kind, Some(provider.base_url.as_str()), key.as_deref()) {
                Ok(client) => {
                    let label = format!("{} · {}", row.name, row.model_id);
                    let mut attempt = FallbackAttempt::new(
                        label,
                        row.model_id.clone(),
                        std::sync::Arc::new(client),
                    );
                    if let Some(prompt) = row.system_prompt.as_deref() {
                        attempt = attempt.with_system_prompt(prompt);
                    }
                    attempts.push(attempt);
                }
                Err(error) => failures.push(format!("{}: {error}", row.name)),
            }
        }
        if !attempts.is_empty() {
            let first = attempts[0].model.clone();
            return Ok((FallbackExecutor::new(attempts), first));
        }
    }

    let mut attempts = Vec::new();
    for provider in providers.into_iter().filter(|provider| provider.enabled) {
        let kind = match ProviderKind::from_str(&provider.kind) {
            Ok(kind) => kind,
            Err(error) => {
                failures.push(format!("{}: {error}", provider.label));
                continue;
            }
        };
        let key = provider
            .credential_ref
            .as_ref()
            .and_then(|_| read_secret(&provider.id));

        let models = state
            .db
            .provider_models_list(&provider.id)
            .await
            .map_err(fail)?;

        let selected = models
            .iter()
            .find(|model| model.available && model.purpose == purpose.as_str())
            .or_else(|| {
                models
                    .iter()
                    .find(|model| model.available && model.purpose.is_empty())
            });

        let Some(selected) = selected else {
            continue;
        };

        match ProviderClient::new(kind, Some(provider.base_url.as_str()), key.as_deref()) {
            Ok(client) => attempts.push(FallbackAttempt::new(
                format!("{} · {}", provider.label, selected.model_id),
                selected.model_id.clone(),
                std::sync::Arc::new(client),
            )),
            Err(error) => failures.push(format!("{}: {error}", provider.label)),
        }
    }

    if attempts.is_empty() {
        let suffix = if failures.is_empty() {
            String::new()
        } else {
            format!(" Tried: {}.", failures.join("; "))
        };
        return Err(format!(
            "configure at least one AI provider with a key and a model for this purpose in AI Providers.{suffix}"
        ));
    }

    let first = attempts[0].model.clone();
    Ok((FallbackExecutor::new(attempts), first))
}

#[tauri::command]
pub async fn analysis_run(
    state: State<'_, AppState>,
    project_id: String,
) -> Result<AnalysisSummary, String> {
    let project = project_of(&state, &project_id).await?;
    let root = PathBuf::from(&project.resolved_path);
    let is_git = project.is_git;

    let run = state
        .db
        .run_create(&project.id, "analysis", None)
        .await
        .map_err(fail)?;
    state
        .db
        .run_update_state(&run.id, "running", None)
        .await
        .map_err(fail)?;

    let analyzed = tauri::async_runtime::spawn_blocking(move || analyze(&root, is_git))
        .await
        .map_err(fail)?;

    match analyzed {
        Ok(analysis) => {
            let payload = serde_json::to_string(&analysis).map_err(fail)?;
            state
                .db
                .analysis_insert(&run.id, &payload)
                .await
                .map_err(fail)?;

            let endpoints = analysis
                .routes
                .iter()
                .map(|route| forge_storage::models::EndpointRow {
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
            state
                .db
                .run_update_state(&run.id, "completed", None)
                .await
                .map_err(fail)?;

            Ok(AnalysisSummary {
                run_id: run.id,
                project_id: project.id,
                analysis,
            })
        }
        Err(error) => {
            let message = error.to_string();
            let _ = state
                .db
                .run_update_state(&run.id, "failed", Some(message.as_str()))
                .await;
            Err(message)
        }
    }
}

#[tauri::command]
pub async fn analysis_latest(
    state: State<'_, AppState>,
    project_id: String,
) -> Result<Option<ProjectAnalysis>, String> {
    match latest_analysis(&state, &project_id).await {
        Ok((_, analysis)) => Ok(Some(analysis)),
        Err(_) => Ok(None),
    }
}

fn phases_from_plan(draft: &PlanDraft) -> Vec<NewPhase> {
    draft
        .phases
        .iter()
        .map(|phase| NewPhase {
            name: phase.name.clone(),
            weight: phase.weight,
            tasks: phase
                .tasks
                .iter()
                .map(|task| NewTask {
                    id: task.id.clone(),
                    kind: task.kind.clone(),
                    title: task.title.clone(),
                    source_file: task.source_file.clone(),
                    target_files: task.target_files.clone(),
                    depends_on: task.depends_on.clone(),
                    complexity: Some(task.complexity.clone()),
                    risk: Some(task.risk.clone()),
                })
                .collect(),
        })
        .collect()
}

fn phases_from_value(value: &Value) -> Result<Vec<NewPhase>, String> {
    let phases = value
        .get("phases")
        .and_then(Value::as_array)
        .ok_or_else(|| "the revised plan has no phases".to_string())?;

    let mut result = Vec::new();
    for phase in phases {
        let mut tasks = Vec::new();
        for task in phase
            .get("tasks")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
        {
            tasks.push(NewTask {
                id: new_id(),
                kind: task
                    .get("kind")
                    .and_then(Value::as_str)
                    .unwrap_or("task")
                    .to_string(),
                title: task
                    .get("title")
                    .and_then(Value::as_str)
                    .unwrap_or("Untitled task")
                    .to_string(),
                source_file: task
                    .get("source_file")
                    .and_then(Value::as_str)
                    .map(ToString::to_string),
                target_files: task
                    .get("target_files")
                    .and_then(Value::as_array)
                    .map(|items| {
                        items
                            .iter()
                            .filter_map(Value::as_str)
                            .map(ToString::to_string)
                            .collect()
                    })
                    .unwrap_or_default(),
                depends_on: Vec::new(),
                complexity: task
                    .get("complexity")
                    .and_then(Value::as_str)
                    .map(ToString::to_string),
                risk: task
                    .get("risk")
                    .and_then(Value::as_str)
                    .map(ToString::to_string),
            });
        }

        if tasks.is_empty() {
            tasks.push(NewTask {
                id: new_id(),
                kind: "review".into(),
                title: "Confirm this phase".into(),
                source_file: None,
                target_files: Vec::new(),
                depends_on: Vec::new(),
                complexity: Some("low".into()),
                risk: Some("low".into()),
            });
        }

        result.push(NewPhase {
            name: phase
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("Phase")
                .to_string(),
            weight: phase.get("weight").and_then(Value::as_f64).unwrap_or(1.0),
            tasks,
        });
    }

    Ok(result)
}

#[tauri::command]
pub async fn plan_generate(
    state: State<'_, AppState>,
    project_id: String,
) -> Result<PlanView, String> {
    let (_, analysis) = latest_analysis(&state, &project_id).await?;
    let draft = build_plan(&analysis);
    let phases = phases_from_plan(&draft);
    let payload = draft.payload().map_err(fail)?;

    let run = state
        .db
        .run_create(&project_id, "migration", None)
        .await
        .map_err(fail)?;
    let version = state
        .db
        .plan_create(&run.id, &payload, &phases)
        .await
        .map_err(fail)?;
    state
        .db
        .run_set_plan_version(&run.id, &version.id)
        .await
        .map_err(fail)?;
    state
        .db
        .run_update_state(&run.id, "paused", None)
        .await
        .map_err(fail)?;

    let refreshed = state
        .db
        .run_get(&run.id)
        .await
        .map_err(fail)?
        .unwrap_or(run);

    Ok(PlanView {
        run: refreshed,
        phases: state.db.phases_list(&version.id).await.map_err(fail)?,
        tasks: state.db.tasks_list(&version.id).await.map_err(fail)?,
        version,
    })
}

#[tauri::command]
pub async fn plan_get(
    state: State<'_, AppState>,
    project_id: String,
) -> Result<Option<PlanView>, String> {
    load_plan(&state, &project_id).await
}

async fn load_plan(state: &AppState, project_id: &str) -> Result<Option<PlanView>, String> {
    let runs = state.db.run_list(Some(project_id)).await.map_err(fail)?;

    let Some(run) = runs
        .into_iter()
        .find(|run| run.kind == "migration" && run.plan_version_id.is_some())
    else {
        return Ok(None);
    };

    let version_id = run.plan_version_id.clone().unwrap_or_default();
    let Some(version) = state.db.plan_version_get(&version_id).await.map_err(fail)? else {
        return Ok(None);
    };

    Ok(Some(PlanView {
        phases: state.db.phases_list(&version.id).await.map_err(fail)?,
        tasks: state.db.tasks_list(&version.id).await.map_err(fail)?,
        version,
        run,
    }))
}

#[tauri::command]
pub async fn plan_message(
    state: State<'_, AppState>,
    project_id: String,
    instruction: String,
    strategy: Option<String>,
) -> Result<PlanView, String> {
    let strategy = valid_strategy(strategy.as_deref().unwrap_or("single"))?;
    revise_plan_inner(&state, &project_id, &instruction, strategy)
        .await
        .map(|(view, _)| view)
}

pub(crate) async fn revise_plan_inner(
    state: &AppState,
    project_id: &str,
    instruction: &str,
    strategy: &str,
) -> Result<(PlanView, String), String> {
    if instruction.trim().is_empty() {
        return Err("the instruction is empty".to_string());
    }

    let view = load_plan(state, project_id)
        .await?
        .ok_or_else(|| "generate a plan first".to_string())?;
    let run_id = view.run.id.clone();
    if strategy != view.run.strategy {
        state
            .db
            .run_set_strategy(&run_id, strategy)
            .await
            .map_err(fail)?;
    }

    if view.version.approved_at.is_some() {
        return Err("this plan is approved; create a new plan before changing it".to_string());
    }

    let current: Value = serde_json::from_str(&view.version.payload).map_err(fail)?;
    let (executor, model) = resolve_executor(state, ModelPurpose::Planning, strategy).await?;
    let patch = refine_plan(&executor, &model, &current, instruction)
        .await
        .map_err(fail)?;
    let phases = phases_from_value(&patch.payload)?;
    let payload = serde_json::to_string(&patch.payload).map_err(fail)?;

    let new_version = state
        .db
        .plan_version_create(&view.version.plan_id, &payload, &phases)
        .await
        .map_err(fail)?;

    state
        .db
        .plan_message_add(&new_version.id, "user", instruction)
        .await
        .map_err(fail)?;
    state
        .db
        .plan_message_add(&new_version.id, "assistant", &patch.explanation)
        .await
        .map_err(fail)?;
    state
        .db
        .run_set_plan_version(&run_id, &new_version.id)
        .await
        .map_err(fail)?;
    state
        .db
        .run_add_spend(&run_id, estimate_cost(&patch.usage, &Price::ZERO))
        .await
        .map_err(fail)?;

    state
        .db
        .audit_record(
            "user",
            "plan.revise",
            Some(new_version.id.as_str()),
            None,
            &patch.model,
        )
        .await
        .map_err(fail)?;

    let explanation = patch.explanation.clone();
    let view = PlanView {
        run: state
            .db
            .run_get(&run_id)
            .await
            .map_err(fail)?
            .ok_or_else(|| "run not found".to_string())?,
        phases: state.db.phases_list(&new_version.id).await.map_err(fail)?,
        tasks: state.db.tasks_list(&new_version.id).await.map_err(fail)?,
        version: new_version,
    };
    Ok((view, explanation))
}

#[tauri::command]
pub async fn plan_approve(state: State<'_, AppState>, version_id: String) -> Result<(), String> {
    let version = state
        .db
        .plan_version_get(&version_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "plan version not found".to_string())?;

    if version.approved_at.is_some() {
        return Ok(());
    }

    state
        .db
        .plan_approve(&version_id, "user")
        .await
        .map_err(fail)?;
    state
        .db
        .audit_record(
            "user",
            "plan.approve",
            Some(version_id.as_str()),
            None,
            "approved",
        )
        .await
        .map_err(fail)?;
    Ok(())
}

#[tauri::command]
pub async fn upgrade_plan(
    state: State<'_, AppState>,
    project_id: String,
) -> Result<UpgradeView, String> {
    load_upgrade_plan(&state, &project_id).await
}

async fn load_upgrade_plan(state: &AppState, project_id: &str) -> Result<UpgradeView, String> {
    let project = project_of(state, project_id).await?;
    let composer = read_composer(Path::new(&project.resolved_path)).map_err(fail)?;
    Ok(UpgradeView {
        plan: plan_upgrade(&composer),
        worktree: None,
        run_id: None,
    })
}

fn upgrade_scope(project_id: &str, to_version: &str) -> String {
    json!({
        "kind": "apply_upgrade",
        "project": project_id,
        "file": "composer.json",
        "to": to_version,
    })
    .to_string()
}

#[tauri::command]
pub async fn upgrade_step_scope(
    state: State<'_, AppState>,
    project_id: String,
    step_index: usize,
) -> Result<String, String> {
    let plan = load_upgrade_plan(&state, &project_id).await?.plan;
    let step = plan
        .steps
        .get(step_index)
        .ok_or_else(|| format!("upgrade step {step_index} does not exist"))?;
    Ok(upgrade_scope(&project_id, &step.to))
}

#[tauri::command]
pub async fn upgrade_apply(
    state: State<'_, AppState>,
    project_id: String,
    step_index: usize,
    approval_id: String,
) -> Result<UpgradeView, String> {
    let project = project_of(&state, &project_id).await?;

    if !project.is_git {
        return Err(
            "upgrades run on a git worktree; initialise a repository for this project first"
                .to_string(),
        );
    }

    let composer = read_composer(Path::new(&project.resolved_path)).map_err(fail)?;
    let plan = plan_upgrade(&composer);
    if !plan.blocked.is_empty() {
        return Err(plan.blocked.join("; "));
    }
    let step = plan
        .steps
        .get(step_index)
        .cloned()
        .ok_or_else(|| format!("upgrade step {step_index} does not exist"))?;

    let scope = upgrade_scope(&project_id, &step.to);
    require_approval(&state.db, &approval_id, &scope).await?;

    let run = state
        .db
        .run_create(&project_id, "upgrade", None)
        .await
        .map_err(fail)?;
    let worktree = state.paths.runs_dir.join(&run.id).join("upgrade");
    let branch = format!("forge/upgrade-{}", &run.id[..8.min(run.id.len())]);

    let git = forge_platform::git::Git::new();
    git.create_worktree(Path::new(&project.resolved_path), &worktree, &branch)
        .await
        .map_err(fail)?;

    let worktree_text = worktree.to_string_lossy().to_string();
    state
        .db
        .run_set_paths(&run.id, Some(worktree_text.as_str()), None)
        .await
        .map_err(fail)?;
    state
        .db
        .run_update_state(&run.id, "running", None)
        .await
        .map_err(fail)?;

    match apply_step(&worktree, &step) {
        Ok(applied) => {
            let hash = scope_hash(&scope);
            state
                .db
                .audit_record(
                    "user",
                    "upgrade.apply",
                    Some(run.id.as_str()),
                    Some(hash.as_str()),
                    &applied.join("; "),
                )
                .await
                .map_err(fail)?;

            state
                .db
                .run_update_state(&run.id, "paused", None)
                .await
                .map_err(fail)?;
            Ok(UpgradeView {
                plan,
                worktree: Some(worktree_text),
                run_id: Some(run.id.clone()),
            })
        }
        Err(error) => {
            let message = error.to_string();
            let _ = state
                .db
                .run_update_state(&run.id, "failed", Some(message.as_str()))
                .await;
            Err(message)
        }
    }
}

fn composer_scope(run_id: &str, cwd: &str) -> String {
    json!({
        "kind": "composer_update",
        "run": run_id,
        "program": "composer",
        "argv": ["update", "--no-interaction"],
        "cwd": cwd,
    })
    .to_string()
}

#[tauri::command]
pub async fn upgrade_composer_scope(
    state: State<'_, AppState>,
    run_id: String,
) -> Result<String, String> {
    let run = state
        .db
        .run_get(&run_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "run not found".to_string())?;
    let cwd = run
        .worktree_path
        .ok_or_else(|| "this run has no worktree".to_string())?;
    Ok(composer_scope(&run_id, &cwd))
}

#[tauri::command]
pub async fn upgrade_composer_update(
    state: State<'_, AppState>,
    run_id: String,
    approval_id: String,
) -> Result<String, String> {
    let run = state
        .db
        .run_get(&run_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "run not found".to_string())?;
    let cwd = run
        .worktree_path
        .clone()
        .ok_or_else(|| "this run has no worktree".to_string())?;

    let scope = composer_scope(&run_id, &cwd);
    require_approval(&state.db, &approval_id, &scope).await?;

    let output = forge_platform::run(&command(
        "composer".to_string(),
        vec!["update".to_string(), "--no-interaction".to_string()],
        Some(Path::new(&cwd)),
    ))
    .await
    .map_err(fail)?;

    let hash = scope_hash(&scope);
    state
        .db
        .audit_record(
            "user",
            "upgrade.composer_update",
            Some(run_id.as_str()),
            Some(hash.as_str()),
            if output.success { "ok" } else { "failed" },
        )
        .await
        .map_err(fail)?;

    if !output.success {
        let message = output.combined();
        let _ = state
            .db
            .run_update_state(&run_id, "failed", Some(message.as_str()))
            .await;
    }

    Ok(output.combined())
}

#[tauri::command]
pub async fn conversion_run(
    state: State<'_, AppState>,
    project_id: String,
    target_dir: String,
    controller: Option<String>,
    strategy: Option<String>,
) -> Result<ConversionResult, String> {
    let strategy = valid_strategy(strategy.as_deref().unwrap_or("single"))?;
    let project = project_of(&state, &project_id).await?;
    let Some(plan) = load_plan(&state, &project_id).await? else {
        return Err("generate and approve a migration plan before converting".to_string());
    };
    if plan.version.approved_at.is_none() {
        return Err("approve the migration plan before converting".to_string());
    }
    let (_, analysis) = latest_analysis(&state, &project_id).await?;
    let profile = TargetProfile::embedded().map_err(fail)?;

    let target = PathBuf::from(&target_dir);
    std::fs::create_dir_all(&target).map_err(fail)?;
    let target = std::fs::canonicalize(&target).map_err(fail)?;
    let project_root = std::fs::canonicalize(&project.resolved_path).map_err(fail)?;
    if target.starts_with(&project_root) {
        return Err(
            "the target directory must be outside the original project; the original is never written to"
                .to_string(),
        );
    }
    let scaffold_files = if target.join("Cargo.toml").exists() {
        Vec::new()
    } else {
        forge_migration::scaffold::ensure(&target, &project.name).map_err(fail)?
    };

    let mut controllers: Vec<String> = analysis
        .routes
        .iter()
        .filter_map(|route| route.handler.as_deref())
        .filter_map(|handler| {
            handler
                .split_once('@')
                .map(|(controller, _)| controller.to_string())
        })
        .collect();
    controllers.sort();
    controllers.dedup();

    let controller = controller
        .or_else(|| controllers.first().cloned())
        .ok_or_else(|| "no controller with a resolvable handler was found".to_string())?;

    let base = forge_migration::util::struct_name(&controller);
    let base = base.trim_end_matches("Controller");
    let module = forge_migration::util::handler_module(&controller);

    let model = analysis
        .models
        .iter()
        .find(|model| model.class == base)
        .ok_or_else(|| format!("model `{base}` was not found for {controller}"))?;

    let migration = analysis.migrations.iter().find(|migration| {
        model
            .table
            .as_deref()
            .map(|table| table == migration.table.as_str())
            .unwrap_or(false)
            || forge_migration::util::snake_case(&model.class) == migration.table
    });

    let request = analysis
        .requests
        .iter()
        .find(|request| request.class.contains(base));

    let actions: Vec<forge_laravel::RouteInfo> = analysis
        .routes
        .iter()
        .filter(|route| {
            route
                .handler
                .as_deref()
                .map(|handler| handler.starts_with(&format!("{controller}@")))
                .unwrap_or(false)
        })
        .cloned()
        .collect();

    let source_route_file = actions
        .first()
        .map(|route| route.source.clone())
        .ok_or_else(|| "no routes found for this controller".to_string())?;

    let same_file_actions: Vec<forge_laravel::RouteInfo> = actions
        .iter()
        .filter(|route| route.source == source_route_file)
        .cloned()
        .collect();

    let mut drafts = Vec::new();
    let mut converted_models = BTreeSet::new();
    let mut model_queue = vec![model];
    while let Some(current) = model_queue.pop() {
        if !converted_models.insert(current.class.clone()) {
            continue;
        }
        let current_migration = analysis.migrations.iter().find(|migration| {
            current
                .table
                .as_deref()
                .map(|table| table == migration.table.as_str())
                .unwrap_or(false)
                || forge_migration::util::snake_case(&current.class) == migration.table
        });
        drafts.push(convert_model(&profile, current, current_migration).map_err(fail)?);
        for relation in &current.relations {
            if relation.kind != "belongsTo" {
                continue;
            }
            if let Some(target) = analysis
                .models
                .iter()
                .find(|candidate| candidate.class == relation.target)
            {
                model_queue.push(target);
            }
        }
    }

    if let Some(request) = request {
        drafts.push(convert_request(&profile, request, Some(model), migration).map_err(fail)?);
    }

    let controller_file = analysis
        .scan
        .categories
        .iter()
        .flat_map(|category| category.files.iter())
        .find(|file| {
            file.replace('\\', "/")
                .ends_with(&format!("{controller}.php"))
        })
        .cloned()
        .unwrap_or_else(|| format!("app/Http/Controllers/{controller}.php"));

    drafts.push(convert_routes(&profile, &same_file_actions, &source_route_file).map_err(fail)?);
    let mut handler_draft = convert_handler(
        &profile,
        &module,
        &controller,
        &same_file_actions,
        &analysis.models,
        &analysis.requests,
    )
    .map_err(fail)?;
    handler_draft.source_path = controller_file;
    drafts.push(handler_draft);
    if !analysis.configs.is_empty() {
        drafts.push(forge_migration::convert_config(&profile, &analysis.configs).map_err(fail)?);
    }
    if !analysis.middleware.is_empty() {
        drafts.push(
            forge_migration::convert_middleware(&profile, &analysis.middleware).map_err(fail)?,
        );
    }

    if !analysis.events.is_empty() {
        drafts.push(forge_migration::convert_events(&profile, &analysis.events).map_err(fail)?);
    }
    if !analysis.listeners.is_empty() {
        drafts
            .push(forge_migration::convert_listeners(&profile, &analysis.listeners).map_err(fail)?);
    }

    if !analysis.jobs.is_empty() {
        drafts.push(forge_migration::convert_jobs(&profile, &analysis.jobs).map_err(fail)?);
    }
    if !analysis.services.is_empty() {
        drafts.push(forge_migration::convert_services(&profile, &analysis.services).map_err(fail)?);
    }
    if !analysis.notifications.is_empty() {
        drafts.push(
            forge_migration::convert_notifications(&profile, &analysis.notifications)
                .map_err(fail)?,
        );
    }
    if !analysis.policies.is_empty() {
        drafts.push(forge_migration::convert_policies(&profile, &analysis.policies).map_err(fail)?);
    }
    if !analysis.resources.is_empty() {
        drafts
            .push(forge_migration::convert_resources(&profile, &analysis.resources).map_err(fail)?);
    }

    let run = state
        .db
        .run_create(&project_id, "migration", None)
        .await
        .map_err(fail)?;
    state
        .db
        .run_set_strategy(&run.id, strategy)
        .await
        .map_err(fail)?;
    let target_text = target.to_string_lossy().to_string();
    state
        .db
        .run_set_paths(&run.id, None, Some(target_text.as_str()))
        .await
        .map_err(fail)?;
    state
        .db
        .run_update_state(&run.id, "running", None)
        .await
        .map_err(fail)?;

    let mut written = scaffold_files
        .into_iter()
        .map(|path| path.to_string_lossy().to_string())
        .collect::<Vec<_>>();
    let snapshot_root = state.paths.data_dir.join("checkpoints").join(&run.id);
    let mut checkpoint_ids = Vec::new();
    for (index, draft) in drafts.iter().enumerate() {
        let php =
            std::fs::read_to_string(project_root.join(&draft.source_path)).unwrap_or_default();
        let rust = draft
            .target_files
            .iter()
            .map(|file| file.contents.clone())
            .collect::<Vec<_>>()
            .join("\n");

        let checkpoint = if draft.target_files.is_empty() {
            None
        } else {
            Some(
                state
                    .db
                    .checkpoint_create(
                        &run.id,
                        None,
                        None,
                        &format!("Task {}: {}", index + 1, draft.source_path),
                    )
                    .await
                    .map_err(fail)?,
            )
        };
        let mut draft_snapshots: Vec<(String, bool, Option<String>)> = Vec::new();

        for file in &draft.target_files {
            let candidate = target.join(&file.path);
            if let Some(parent) = candidate.parent() {
                std::fs::create_dir_all(parent).map_err(fail)?;
            }
            let destination = ensure_within(&target, &candidate).map_err(fail)?;
            let relative = file.path.clone();
            if destination.exists() {
                let backup = checkpoint
                    .as_ref()
                    .map(|checkpoint| snapshot_root.join(&checkpoint.id).join(&relative))
                    .unwrap_or_else(|| snapshot_root.join("unsnapshotted").join(&relative));
                if let Some(parent) = backup.parent() {
                    std::fs::create_dir_all(parent).map_err(fail)?;
                }
                std::fs::copy(&destination, &backup).map_err(fail)?;
                draft_snapshots.push((relative, true, Some(backup.to_string_lossy().to_string())));
            } else {
                draft_snapshots.push((relative, false, None));
            }
            atomic_write(&destination, file.contents.as_bytes()).map_err(fail)?;
            written.push(destination.to_string_lossy().to_string());
        }

        if let Some(checkpoint) = &checkpoint {
            for (relative, existed, backup) in &draft_snapshots {
                state
                    .db
                    .checkpoint_file_add(&checkpoint.id, relative, *existed, backup.as_deref())
                    .await
                    .map_err(fail)?;
            }
            checkpoint_ids.push(checkpoint.id.clone());
        }

        let target_path = draft
            .target_files
            .first()
            .map(|file| target.join(&file.path).to_string_lossy().to_string())
            .unwrap_or_else(|| target.to_string_lossy().to_string());

        let notes = draft.reasons.join("\n");
        state
            .db
            .conversion_create(
                &run.id,
                None,
                &draft.source_path,
                &target_path,
                &php,
                &rust,
                &draft.status,
                if notes.is_empty() {
                    None
                } else {
                    Some(notes.as_str())
                },
            )
            .await
            .map_err(fail)?;
    }

    state
        .db
        .run_update_state(&run.id, "paused", None)
        .await
        .map_err(fail)?;
    state
        .db
        .audit_record(
            "user",
            "conversion.run",
            Some(run.id.as_str()),
            None,
            &format!("{} files written", written.len()),
        )
        .await
        .map_err(fail)?;

    let review = if strategy == "multi" {
        let summary = drafts
            .iter()
            .take(40)
            .map(|draft| {
                format!(
                    "- {} -> {:?} [{}]",
                    draft.source_path,
                    draft
                        .target_files
                        .iter()
                        .map(|file| file.path.as_str())
                        .collect::<Vec<_>>(),
                    draft.status
                )
            })
            .collect::<Vec<_>>()
            .join("\n");
        match resolve_executor(&state, ModelPurpose::Conversion, strategy).await {
            Ok((executor, model)) => {
                let request = CompletionRequest::new(
                    &model,
                    vec![
                        Message::system(
                            "You review a Laravel PHP to Laravel for Rust conversion. \
                             Be concise. Report concrete risks, missing validation, route/contract \
                             mismatches and files that need a human. Do not claim to run commands.",
                        ),
                        Message::user(format!(
                            "Review these generated files and return a short Markdown checklist:\n{summary}"
                        )),
                    ],
                )
                .with_max_tokens(1200);
                match executor.complete(request, None).await {
                    Ok(response) => Some(response.text.trim().to_string()),
                    Err(error) => {
                        let _ = state
                            .db
                            .audit_record(
                                "ai",
                                "conversion.review_failed",
                                Some(run.id.as_str()),
                                None,
                                &error.to_string(),
                            )
                            .await;
                        None
                    }
                }
            }
            Err(error) => {
                let _ = state
                    .db
                    .audit_record(
                        "ai",
                        "conversion.review_skipped",
                        Some(run.id.as_str()),
                        None,
                        &error,
                    )
                    .await;
                None
            }
        }
    } else {
        None
    };

    Ok(ConversionResult {
        run_id: run.id,
        target_dir: target.to_string_lossy().to_string(),
        written,
        drafts,
        checkpoint_id: checkpoint_ids.last().cloned(),
        checkpoint_ids,
        review,
    })
}

#[tauri::command]
pub async fn conversion_list(
    state: State<'_, AppState>,
    run_id: String,
) -> Result<Vec<ConversionRow>, String> {
    state.db.conversion_list(&run_id).await.map_err(fail)
}

#[tauri::command]
pub async fn conversion_approve(
    state: State<'_, AppState>,
    conversion_id: String,
) -> Result<(), String> {
    state
        .db
        .conversion_set_status(&conversion_id, "approved", None)
        .await
        .map_err(fail)?;
    state
        .db
        .audit_record(
            "user",
            "conversion.approve",
            Some(conversion_id.as_str()),
            None,
            "approved",
        )
        .await
        .map_err(fail)?;
    Ok(())
}

async fn record_evidence(
    state: &AppState,
    project_id: Option<&str>,
    target_dir: &str,
    level: i64,
    state_name: &str,
    passed: bool,
    summary: &str,
    detail: Value,
) -> Result<(), String> {
    let mut evidence = serde_json::to_string(&detail).map_err(fail)?;
    if evidence.len() > 60_000 {
        evidence.truncate(60_000);
        evidence.push_str("ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¦");
    }
    state
        .db
        .validation_evidence_insert(
            project_id,
            target_dir,
            level,
            forge_validation::LEVEL_NAMES[level as usize - 1],
            if passed { "passed" } else { "failed" },
            summary,
            &evidence,
        )
        .await
        .map_err(fail)?;
    state
        .db
        .audit_record(
            "user",
            "validation.evidence",
            Some(target_dir),
            None,
            &format!(
                "{} {}: {}",
                level,
                state_name,
                if passed { "passed" } else { "failed" }
            ),
        )
        .await
        .map_err(fail)?;
    Ok(())
}

#[tauri::command]
pub async fn validation_gate(
    state: State<'_, AppState>,
    project_id: Option<String>,
    target_dir: String,
) -> Result<GateReport, String> {
    let rows = state
        .db
        .validation_evidence_list(project_id.as_deref(), &target_dir)
        .await
        .map_err(fail)?;
    let entries: Vec<EvidenceEntry> = rows
        .into_iter()
        .map(|row| EvidenceEntry {
            level: row.level.clamp(1, 8) as u8,
            name: row.name,
            state: row.state,
            summary: row.summary,
            evidence: serde_json::from_str(&row.evidence).unwrap_or(Value::String(row.evidence)),
            created_at: Some(row.created_at),
        })
        .collect();
    Ok(gate(&entries))
}

pub(crate) fn compile_scope(target_dir: &str) -> String {
    json!({
        "kind": "cargo",
        "argv": ["cargo", "check"],
        "cwd": target_dir,
    })
    .to_string()
}

#[tauri::command]
pub fn validation_compile_scope(target_dir: String) -> Result<String, String> {
    Ok(compile_scope(&target_dir))
}

#[tauri::command]
pub async fn validation_compile(
    state: State<'_, AppState>,
    target_dir: String,
    approval_id: String,
    project_id: Option<String>,
) -> Result<CompileReport, String> {
    let scope = compile_scope(&target_dir);
    require_approval(&state.db, &approval_id, &scope).await?;

    let report = run_cargo(Path::new(&target_dir), &["check"], 900)
        .await
        .map_err(fail)?;

    let hash = scope_hash(&scope);
    state
        .db
        .audit_record(
            "user",
            "validation.compile",
            Some(target_dir.as_str()),
            Some(hash.as_str()),
            if report.success { "passed" } else { "failed" },
        )
        .await
        .map_err(fail)?;

    record_evidence(
        &state,
        project_id.as_deref(),
        &target_dir,
        1,
        "compilation",
        report.success,
        if report.success {
            "cargo check passed"
        } else {
            "cargo check failed"
        },
        json!(report),
    )
    .await?;

    Ok(report)
}

fn validation_argv(level: &str) -> Result<Vec<&'static str>, String> {
    match level {
        "static_analysis" => Ok(vec!["clippy", "--all-targets", "--", "-D", "warnings"]),
        "unit_tests" => Ok(vec!["test", "--lib"]),
        "integration_tests" => Ok(vec!["test", "--tests"]),
        other => Err(format!(
            "validation level {other} is not runnable in this build"
        )),
    }
}

fn validation_scope_for(target_dir: &str, level: &str) -> Result<String, String> {
    let argv = validation_argv(level)?;
    let mut full = vec!["cargo"];
    full.extend(argv);
    Ok(json!({
        "kind": "cargo",
        "argv": full,
        "cwd": target_dir,
        "level": level,
    })
    .to_string())
}

#[tauri::command]
pub fn validation_level_scope(target_dir: String, level: String) -> Result<String, String> {
    validation_scope_for(&target_dir, &level)
}

#[tauri::command]
pub async fn validation_level_run(
    state: State<'_, AppState>,
    target_dir: String,
    level: String,
    approval_id: String,
    project_id: Option<String>,
) -> Result<CompileReport, String> {
    let scope = validation_scope_for(&target_dir, &level)?;
    require_approval(&state.db, &approval_id, &scope).await?;
    let argv = validation_argv(&level)?;
    let report = run_cargo(Path::new(&target_dir), &argv, 900)
        .await
        .map_err(fail)?;
    let hash = scope_hash(&scope);
    state
        .db
        .audit_record(
            "user",
            "validation.level",
            Some(target_dir.as_str()),
            Some(hash.as_str()),
            if report.success { "passed" } else { "failed" },
        )
        .await
        .map_err(fail)?;

    let number = match level.as_str() {
        "static_analysis" => 2,
        "unit_tests" => 3,
        "integration_tests" => 4,
        _ => 0,
    };
    if number > 0 {
        record_evidence(
            &state,
            project_id.as_deref(),
            &target_dir,
            number,
            &level,
            report.success,
            &format!(
                "cargo {level} {}",
                if report.success { "passed" } else { "failed" }
            ),
            json!(report),
        )
        .await?;
    }
    Ok(report)
}
#[tauri::command]
pub async fn validation_compare(
    state: State<'_, AppState>,
    expected_json: String,
    actual_json: String,
    volatile_keys: Option<Vec<String>>,
    accepted_paths: Option<Vec<String>>,
    ignore_body: Option<bool>,
    project_id: Option<String>,
    target_dir: Option<String>,
) -> Result<Comparison, String> {
    let expected: NormalizedResponse = serde_json::from_str(&expected_json).map_err(fail)?;
    let actual: NormalizedResponse = serde_json::from_str(&actual_json).map_err(fail)?;

    let normalization = Normalization {
        volatile_keys: volatile_keys.unwrap_or_default(),
        accepted_paths: accepted_paths.unwrap_or_default(),
        ignore_body: ignore_body.unwrap_or(false),
    };

    let comparison = compare(&expected, &actual, &normalization);
    if let Some(target) = target_dir.as_deref() {
        record_evidence(
            &state,
            project_id.as_deref(),
            target,
            7,
            "behaviour_equivalence",
            comparison.verdict != ValidationVerdict::Mismatch,
            &format!(
                "behaviour verdict: {}",
                match comparison.verdict {
                    ValidationVerdict::Equivalent => "equivalent",
                    ValidationVerdict::AcceptedDifference => "accepted difference",
                    ValidationVerdict::Mismatch => "mismatch",
                    ValidationVerdict::Failed => "failed",
                    ValidationVerdict::Unvalidated => "unvalidated",
                }
            ),
            json!(comparison),
        )
        .await?;
    }
    Ok(comparison)
}

#[tauri::command]
pub async fn report_generate(
    state: State<'_, AppState>,
    run_id: String,
    format: String,
) -> Result<ReportResult, String> {
    let run = state
        .db
        .run_get(&run_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "run not found".to_string())?;
    let project = project_of(&state, &run.project_id).await?;

    let mut metadata = vec![
        KeyValue {
            label: "Project".into(),
            value: project.name.clone(),
        },
        KeyValue {
            label: "Run".into(),
            value: run.id.clone(),
        },
        KeyValue {
            label: "Kind".into(),
            value: run.kind.clone(),
        },
        KeyValue {
            label: "State".into(),
            value: run.state.clone(),
        },
    ];

    if let Some(error) = &run.error {
        metadata.push(KeyValue {
            label: "Error".into(),
            value: error.clone(),
        });
    }

    let mut sections = Vec::new();

    if let Some(version_id) = &run.plan_version_id
        && let Some(version) = state.db.plan_version_get(version_id).await.map_err(fail)?
    {
        let tasks = state.db.tasks_list(&version.id).await.map_err(fail)?;
        let mut counts: std::collections::BTreeMap<String, usize> =
            std::collections::BTreeMap::new();
        for task in &tasks {
            *counts.entry(task.state.clone()).or_default() += 1;
        }
        sections.push(ReportSection {
            title: "Plan".into(),
            lines: vec![
                format!(
                    "Version {} (approved: {})",
                    version.version,
                    version.approved_at.is_some()
                ),
                format!("Tasks: {}", tasks.len()),
                counts
                    .into_iter()
                    .map(|(state, count)| format!("{state}: {count}"))
                    .collect::<Vec<_>>()
                    .join(", "),
            ],
        });
    }

    let conversions = state.db.conversion_list(&run.id).await.map_err(fail)?;
    if !conversions.is_empty() {
        sections.push(ReportSection {
            title: "Conversions".into(),
            lines: conversions
                .iter()
                .take(100)
                .map(|conversion| {
                    format!(
                        "{} -> {} [{}]",
                        conversion.source_path, conversion.target_path, conversion.status
                    )
                })
                .collect(),
        });

        let review = conversions
            .iter()
            .filter(|conversion| conversion.notes.is_some())
            .count();
        if review > 0 {
            sections.push(ReportSection {
                title: "Needs review".into(),
                lines: vec![format!("{review} conversion(s) carry reviewer notes")],
            });
        }
    }

    let report = Report {
        title: format!("Laravel Forge AI report - {}", project.name),
        generated_at: forge_core::time::now_iso(),
        metadata,
        sections,
    };

    let normalized = format.to_ascii_lowercase();
    let (extension, bytes, content) = if normalized == "pdf" {
        let bytes = report.render_pdf().map_err(fail)?;
        (
            "pdf",
            bytes.clone(),
            format!("Native PDF written ({} bytes).", bytes.len()),
        )
    } else {
        let content = report.render(&format).map_err(fail)?;
        let extension = match normalized.as_str() {
            "md" | "markdown" => "md",
            "html" => "html",
            other => other,
        };
        (extension, content.as_bytes().to_vec(), content)
    };
    let path = state
        .paths
        .runs_dir
        .join(&run.id)
        .join(format!("report.{extension}"));
    atomic_write(&path, &bytes).map_err(fail)?;

    Ok(ReportResult {
        path: path.to_string_lossy().to_string(),
        content,
    })
}

#[tauri::command]
pub async fn conversion_checkpoints(
    state: State<'_, AppState>,
    run_id: String,
) -> Result<Vec<CheckpointRow>, String> {
    state.db.checkpoint_list(&run_id).await.map_err(fail)
}

#[tauri::command]
pub async fn conversion_revert(
    state: State<'_, AppState>,
    checkpoint_id: String,
    approval_id: String,
) -> Result<(), String> {
    let scope = json!({
        "checkpoint_id": checkpoint_id,
        "kind": "checkpoint_revert",
    })
    .to_string();
    require_approval(&state.db, &approval_id, &scope).await?;
    let checkpoint = state
        .db
        .checkpoint_get(&checkpoint_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "checkpoint not found".to_string())?;
    let run = state
        .db
        .run_get(&checkpoint.run_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "run not found".to_string())?;
    let target = run
        .target_path
        .clone()
        .ok_or_else(|| "the run has no target directory".to_string())?;
    let target = std::fs::canonicalize(&target).map_err(fail)?;
    let files = state
        .db
        .checkpoint_files_list(&checkpoint_id)
        .await
        .map_err(fail)?;
    for file in files {
        let destination =
            ensure_within(&target, &target.join(&file.relative_path)).map_err(fail)?;
        if file.existed {
            let backup = file
                .backup_path
                .ok_or_else(|| format!("missing backup for {}", file.relative_path))?;
            if let Some(parent) = destination.parent() {
                std::fs::create_dir_all(parent).map_err(fail)?;
            }
            std::fs::copy(backup, destination).map_err(fail)?;
        } else if destination.exists() {
            std::fs::remove_file(destination).map_err(fail)?;
        }
    }
    state
        .db
        .audit_record(
            "user",
            "checkpoint.revert",
            Some(checkpoint_id.as_str()),
            None,
            "conversion reverted",
        )
        .await
        .map_err(fail)?;
    Ok(())
}

#[tauri::command]
pub async fn validation_security(
    state: State<'_, AppState>,
    project_id: Option<String>,
    target_dir: String,
) -> Result<SecurityReport, String> {
    let report = scan_security(Path::new(&target_dir)).map_err(fail)?;
    record_evidence(
        &state,
        project_id.as_deref(),
        &target_dir,
        6,
        "security",
        report.passed,
        &report.summary,
        json!(report),
    )
    .await?;
    Ok(report)
}

#[tauri::command]
pub async fn validation_api_contract(
    state: State<'_, AppState>,
    project_id: String,
    target_dir: String,
) -> Result<ApiCompatibilityReport, String> {
    let (_, analysis) = latest_analysis(&state, &project_id).await?;
    let expected: Vec<ContractRoute> = analysis
        .routes
        .iter()
        .map(|route| ContractRoute {
            method: route.method.clone(),
            path: route.path.clone(),
        })
        .collect();
    let report = check_api(Path::new(&target_dir), &expected).map_err(fail)?;
    record_evidence(
        &state,
        Some(&project_id),
        &target_dir,
        8,
        "api_compatibility",
        report.passed,
        &report.summary,
        json!(report),
    )
    .await?;
    Ok(report)
}

pub(crate) fn replay_scenarios(raw: &str) -> Result<Vec<ReplayScenario>, String> {
    let scenarios: Vec<ReplayScenario> = serde_json::from_str(raw).map_err(fail)?;
    if scenarios.is_empty() {
        return Err("add at least one replay scenario".to_string());
    }
    for scenario in &scenarios {
        if scenario.name.trim().is_empty() {
            return Err("every replay scenario needs a name".to_string());
        }
        if scenario.path.trim().is_empty() {
            return Err(format!("scenario {} has an empty path", scenario.name));
        }
    }
    Ok(scenarios)
}

pub(crate) fn replay_base(value: &str) -> Result<String, String> {
    let parsed =
        url::Url::parse(value.trim()).map_err(|error| format!("invalid base URL: {error}"))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err("base URLs must use http or https".to_string());
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err("base URLs must not embed credentials".to_string());
    }
    if parsed.query().is_some() || parsed.fragment().is_some() {
        return Err("base URLs must not include a query or fragment".to_string());
    }
    Ok(value.trim().trim_end_matches('/').to_string())
}

fn replay_scope(
    php_base: &str,
    rust_base: &str,
    scenarios_json: &str,
    volatile_keys: &[String],
    accepted_paths: &[String],
    ignore_body: bool,
) -> Result<String, String> {
    let scenarios = replay_scenarios(scenarios_json)?;
    let php_base = replay_base(php_base)?;
    let rust_base = replay_base(rust_base)?;
    Ok(json!({
        "kind": "functional_replay",
        "php_base": php_base,
        "rust_base": rust_base,
        "scenarios": scenarios,
        "normalization": {
            "volatile_keys": volatile_keys,
            "accepted_paths": accepted_paths,
            "ignore_body": ignore_body,
        }
    })
    .to_string())
}

#[tauri::command]
pub fn validation_replay_scope(
    php_base: String,
    rust_base: String,
    scenarios_json: String,
    volatile_keys: Option<Vec<String>>,
    accepted_paths: Option<Vec<String>>,
    ignore_body: Option<bool>,
) -> Result<String, String> {
    replay_scope(
        &php_base,
        &rust_base,
        &scenarios_json,
        &volatile_keys.unwrap_or_default(),
        &accepted_paths.unwrap_or_default(),
        ignore_body.unwrap_or(false),
    )
}

pub(crate) async fn replay_response(
    client: &reqwest::Client,
    base: &str,
    scenario: &ReplayScenario,
) -> Result<NormalizedResponse, String> {
    let url = format!(
        "{}/{}",
        base.trim_end_matches('/'),
        scenario.path.trim_start_matches('/')
    );
    let method =
        reqwest::Method::from_bytes(scenario.method.trim().to_ascii_uppercase().as_bytes())
            .map_err(|error| {
                format!("scenario {} has an invalid method: {error}", scenario.name)
            })?;
    let mut request = client
        .request(method, &url)
        .timeout(Duration::from_secs(30));
    if !scenario.body.is_null() {
        request = request.json(&scenario.body);
    }
    let response = request
        .send()
        .await
        .map_err(|error| format!("{} {}: {error}", scenario.method, url))?;
    let status = response.status().as_u16();
    let content_type = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .map(|value| value.to_string());
    let bytes = response
        .bytes()
        .await
        .map_err(|error| format!("reading {} response: {error}", scenario.name))?;
    if bytes.len() > 2_000_000 {
        return Err(format!(
            "scenario {} returned more than 2 MB; narrow the response",
            scenario.name
        ));
    }
    let body = if content_type
        .as_deref()
        .map(|value| value.contains("json"))
        .unwrap_or(false)
    {
        serde_json::from_slice(&bytes)
            .unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&bytes).to_string()))
    } else {
        Value::String(String::from_utf8_lossy(&bytes).to_string())
    };
    Ok(NormalizedResponse {
        status,
        content_type,
        body,
    })
}

#[tauri::command]
pub async fn validation_replay_run(
    state: State<'_, AppState>,
    project_id: Option<String>,
    php_base: String,
    rust_base: String,
    scenarios_json: String,
    volatile_keys: Option<Vec<String>>,
    accepted_paths: Option<Vec<String>>,
    ignore_body: Option<bool>,
    target_dir: Option<String>,
    approval_id: String,
) -> Result<ReplayReport, String> {
    let volatile_keys = volatile_keys.unwrap_or_default();
    let accepted_paths = accepted_paths.unwrap_or_default();
    let ignore_body = ignore_body.unwrap_or(false);
    let scope = replay_scope(
        &php_base,
        &rust_base,
        &scenarios_json,
        &volatile_keys,
        &accepted_paths,
        ignore_body,
    )?;
    require_approval(&state.db, &approval_id, &scope).await?;

    let scenarios = replay_scenarios(&scenarios_json)?;
    let php_base = replay_base(&php_base)?;
    let rust_base = replay_base(&rust_base)?;
    let normalization = Normalization {
        volatile_keys,
        accepted_paths,
        ignore_body,
    };
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(fail)?;

    let mut cases = Vec::new();
    for scenario in &scenarios {
        let php = replay_response(&client, &php_base, scenario).await?;
        let rust = replay_response(&client, &rust_base, scenario).await?;
        cases.push(ReplayCase {
            name: scenario.name.clone(),
            method: scenario.method.clone(),
            path: scenario.path.clone(),
            php_status: php.status,
            rust_status: rust.status,
            comparison: compare(&php, &rust, &normalization),
        });
    }

    let passed_cases = cases
        .iter()
        .filter(|case| case.comparison.verdict != ValidationVerdict::Mismatch)
        .count();
    let passed = passed_cases == cases.len();
    let summary = format!("{passed_cases} of {} replay scenarios matched", cases.len());
    let report = ReplayReport {
        passed,
        total: cases.len(),
        passed_cases,
        cases,
        summary: summary.clone(),
    };

    record_evidence(
        &state,
        project_id.as_deref(),
        target_dir.as_deref().unwrap_or(&rust_base),
        5,
        "functional",
        passed,
        &summary,
        json!(report),
    )
    .await?;

    Ok(report)
}

#[tauri::command]
pub async fn flutter_contract(
    state: State<'_, AppState>,
    project_id: String,
    flutter_dir: String,
    rust_target_dir: Option<String>,
) -> Result<FlutterReport, String> {
    let (_, analysis) = latest_analysis(&state, &project_id).await?;
    let endpoints: Vec<ApiEndpoint> = analysis
        .routes
        .iter()
        .map(|route| ApiEndpoint {
            method: route.method.clone(),
            path: route.path.clone(),
            handler: route.handler.clone(),
            source: Some(route.source.clone()),
        })
        .collect();
    let rust_routes = match rust_target_dir
        .as_deref()
        .filter(|path| !path.trim().is_empty())
    {
        Some(target) => Some(
            forge_validation::generated_routes(Path::new(target))
                .map_err(fail)?
                .into_iter()
                .map(|route| (route.method, route.path))
                .collect::<Vec<_>>(),
        ),
        None => None,
    };
    let report =
        forge_flutter::analyze(Path::new(&flutter_dir), &endpoints, rust_routes.as_deref())
            .map_err(fail)?;
    state
        .db
        .audit_record(
            "user",
            "flutter.contract",
            Some(flutter_dir.as_str()),
            None,
            &report.summary,
        )
        .await
        .map_err(fail)?;
    Ok(report)
}
