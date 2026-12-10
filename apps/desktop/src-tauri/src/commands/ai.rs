use std::path::{Path, PathBuf};

use forge_ai::client::ProviderClient;
use forge_ai::provider::{ProviderKind, default_base_url};
use forge_core::domain::ModelPurpose;
use forge_core::ids::new_id;
use forge_storage::models::{AgentRow, AiSubagentRow, ProviderModelRow, ProviderRow};
use serde::Serialize;
use tauri::State;

use crate::{
    commands::helpers::{delete_secret, fail, read_secret, store_secret},
    state::AppState,
};

#[tauri::command]
pub async fn providers_list(state: State<'_, AppState>) -> Result<Vec<ProviderRow>, String> {
    state.db.provider_list().await.map_err(fail)
}

#[tauri::command]
pub async fn provider_add(
    state: State<'_, AppState>,
    kind: String,
    label: String,
    base_url: Option<String>,
    api_key: Option<String>,
) -> Result<ProviderRow, String> {
    let kind = ProviderKind::from_str(&kind).map_err(fail)?;

    let key = api_key
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());

    if kind.requires_key() && key.is_none() {
        return Err(format!("{} requires an API key", kind.label()));
    }

    let base = base_url
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| default_base_url(kind).to_string());

    if base.is_empty() {
        return Err("custom providers need an explicit base URL".to_string());
    }

    let provider = state
        .db
        .provider_create(kind.as_str(), &label, &base, None)
        .await
        .map_err(fail)?;

    if let Some(key) = key {
        store_secret(&provider.id, &key)?;
        state
            .db
            .provider_set_credential(&provider.id, Some(provider.id.as_str()))
            .await
            .map_err(fail)?;
    }

    state
        .db
        .provider_get(&provider.id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "provider not found after creation".to_string())
}

#[tauri::command]
pub async fn provider_test_draft(
    kind: String,
    base_url: Option<String>,
    api_key: Option<String>,
) -> Result<Vec<String>, String> {
    let kind = ProviderKind::from_str(&kind).map_err(fail)?;
    let key = api_key
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    if kind.requires_key() && key.is_none() {
        return Err(format!("{} requires an API key", kind.label()));
    }
    let base = base_url
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| default_base_url(kind).to_string());
    let client = ProviderClient::new(kind, Some(base.as_str()), key.as_deref()).map_err(fail)?;
    client.list_models().await.map_err(fail)
}

#[tauri::command]
pub async fn provider_test(
    state: State<'_, AppState>,
    provider_id: String,
) -> Result<Vec<String>, String> {
    let provider = state
        .db
        .provider_get(&provider_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "provider not found".to_string())?;

    let kind = ProviderKind::from_str(&provider.kind).map_err(fail)?;
    let key = provider
        .credential_ref
        .as_ref()
        .and_then(|_| read_secret(&provider.id));

    let client = ProviderClient::new(kind, Some(provider.base_url.as_str()), key.as_deref())
        .map_err(fail)?;

    let models = client.list_models().await.map_err(fail)?;

    let existing = state
        .db
        .provider_models_list(&provider.id)
        .await
        .map_err(fail)?;

    let rows: Vec<ProviderModelRow> = models
        .iter()
        .map(|model_id| ProviderModelRow {
            id: String::new(),
            provider_id: provider.id.clone(),
            model_id: model_id.clone(),
            purpose: existing
                .iter()
                .find(|row| row.model_id == *model_id)
                .map(|row| row.purpose.clone())
                .unwrap_or_default(),
            context_window: None,
            input_price: None,
            output_price: None,
            available: true,
        })
        .collect();

    state
        .db
        .provider_models_replace(&provider.id, &rows)
        .await
        .map_err(fail)?;

    Ok(models)
}

#[tauri::command]
pub async fn provider_models(
    state: State<'_, AppState>,
    provider_id: String,
) -> Result<Vec<ProviderModelRow>, String> {
    state
        .db
        .provider_models_list(&provider_id)
        .await
        .map_err(fail)
}

#[tauri::command]
pub async fn provider_set_model(
    state: State<'_, AppState>,
    provider_id: String,
    model_id: String,
    purpose: String,
) -> Result<(), String> {
    let purpose = ModelPurpose::ALL
        .into_iter()
        .find(|candidate| candidate.as_str() == purpose)
        .ok_or_else(|| format!("unknown model purpose: {purpose}"))?;

    if !state
        .db
        .provider_models_list(&provider_id)
        .await
        .map_err(fail)?
        .iter()
        .any(|row| row.model_id == model_id)
    {
        return Err(format!(
            "model {model_id} is not known for this provider; test the connection first"
        ));
    }

    let mut rows = state
        .db
        .provider_models_list(&provider_id)
        .await
        .map_err(fail)?;
    rows.retain(|row| row.purpose != purpose.as_str());
    rows.push(ProviderModelRow {
        id: new_id(),
        provider_id: provider_id.clone(),
        model_id,
        purpose: purpose.as_str().to_string(),
        context_window: None,
        input_price: None,
        output_price: None,
        available: true,
    });

    state
        .db
        .provider_models_replace(&provider_id, &rows)
        .await
        .map_err(fail)?;
    Ok(())
}

#[tauri::command]
pub async fn provider_delete(
    state: State<'_, AppState>,
    provider_id: String,
) -> Result<(), String> {
    delete_secret(&provider_id);
    state.db.provider_delete(&provider_id).await.map_err(fail)?;
    state
        .db
        .audit_record(
            "user",
            "provider.delete",
            Some(provider_id.as_str()),
            None,
            "deleted",
        )
        .await
        .map_err(fail)?;
    Ok(())
}

#[derive(Debug, Serialize)]
pub struct SubagentsState {
    pub enabled: bool,
    pub agents: Vec<AiSubagentRow>,
}

#[tauri::command]
pub async fn subagents_get(state: State<'_, AppState>) -> Result<SubagentsState, String> {
    Ok(SubagentsState {
        enabled: state.db.ai_subagents_enabled().await.map_err(fail)?,
        agents: state.db.ai_subagents_list().await.map_err(fail)?,
    })
}

#[tauri::command]
pub async fn subagents_set_enabled(
    state: State<'_, AppState>,
    enabled: bool,
) -> Result<SubagentsState, String> {
    state
        .db
        .ai_subagents_set_enabled(enabled)
        .await
        .map_err(fail)?;
    subagents_get(state).await
}

async fn check_subagent_target(
    state: &AppState,
    provider_id: &str,
    model_id: &str,
) -> Result<(), String> {
    let provider = state
        .db
        .provider_get(provider_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "provider not found".to_string())?;
    if !provider.enabled {
        return Err("the selected provider is disabled".to_string());
    }
    let models = state
        .db
        .provider_models_list(provider_id)
        .await
        .map_err(fail)?;
    if !models
        .iter()
        .any(|row| row.available && row.model_id == model_id)
    {
        return Err("load the provider models first and pick one from the list".to_string());
    }
    Ok(())
}

#[tauri::command]
pub async fn subagent_create(
    state: State<'_, AppState>,
    name: String,
    role: String,
    provider_id: String,
    model_id: String,
    system_prompt: Option<String>,
) -> Result<AiSubagentRow, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("give the sub-agent a name".to_string());
    }
    check_subagent_target(&state, &provider_id, &model_id).await?;
    let role = if role.trim().is_empty() {
        "reviewer"
    } else {
        role.trim()
    };
    state
        .db
        .ai_subagent_create(
            name,
            role,
            &provider_id,
            &model_id,
            system_prompt.as_deref(),
        )
        .await
        .map_err(fail)
}

#[tauri::command]
pub async fn subagent_update(
    state: State<'_, AppState>,
    subagent_id: String,
    name: String,
    role: String,
    provider_id: String,
    model_id: String,
    system_prompt: Option<String>,
    enabled: bool,
) -> Result<(), String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("give the sub-agent a name".to_string());
    }
    check_subagent_target(&state, &provider_id, &model_id).await?;
    let role = if role.trim().is_empty() {
        "reviewer"
    } else {
        role.trim()
    };
    state
        .db
        .ai_subagent_update(
            &subagent_id,
            name,
            role,
            &provider_id,
            &model_id,
            system_prompt.as_deref(),
            enabled,
        )
        .await
        .map_err(fail)
}

#[tauri::command]
pub async fn subagent_delete(
    state: State<'_, AppState>,
    subagent_id: String,
) -> Result<(), String> {
    state
        .db
        .ai_subagent_delete(&subagent_id)
        .await
        .map_err(fail)
}
#[tauri::command]
pub async fn agents_list(state: State<'_, AppState>) -> Result<Vec<AgentRow>, String> {
    state.db.agent_list().await.map_err(fail)
}

pub async fn agent_program(state: &AppState, kind: &str) -> Option<String> {
    if let Ok(Some(row)) = state.db.agent_path_get(kind).await
        && !row.path.trim().is_empty()
    {
        return Some(row.path);
    }
    let env = match kind {
        "opencode" => std::env::var("HIPPO_OPENCODE_BIN").ok(),
        "kilo" => std::env::var("HIPPO_KILO_BIN").ok(),
        "claude" => std::env::var("HIPPO_CLAUDE_BIN").ok(),
        "codex" => std::env::var("HIPPO_CODEX_BIN").ok(),
        _ => None,
    };
    if let Some(path) = env.filter(|value| Path::new(value).is_file()) {
        return Some(path);
    }
    let appdata = std::env::var("APPDATA").ok();
    let home = std::env::var("USERPROFILE").ok();
    let mut candidates = Vec::new();
    match kind {
        "opencode" => {
            if let Some(appdata) = &appdata {
                candidates.push(
                    PathBuf::from(appdata).join("npm/node_modules/@opencode/cli/bin/opencode.exe"),
                );
                candidates.push(PathBuf::from(appdata).join("npm/opencode.cmd"));
            }
            if let Some(home) = &home {
                candidates.push(PathBuf::from(home).join(".opencode/bin/opencode"));
                candidates.push(PathBuf::from(home).join(".local/bin/opencode"));
            }
            candidates.push(PathBuf::from("/usr/local/bin/opencode"));
            candidates.push(PathBuf::from("/opt/homebrew/bin/opencode"));
        }
        "claude" => {
            candidates.push(PathBuf::from("/usr/local/bin/claude-code-acp"));
            candidates.push(PathBuf::from("/opt/homebrew/bin/claude-code-acp"));
            if let Some(home) = &home {
                candidates.push(PathBuf::from(home).join(".local/bin/claude-code-acp"));
                candidates.push(PathBuf::from(home).join(".claude/local/claude"));
            }
            if let Some(appdata) = &appdata {
                candidates.push(PathBuf::from(appdata).join("npm/claude-code-acp.cmd"));
                candidates.push(PathBuf::from(appdata).join("npm/claude.cmd"));
            }
        }
        "codex" => {
            candidates.push(PathBuf::from("/usr/local/bin/codex-acp"));
            candidates.push(PathBuf::from("/opt/homebrew/bin/codex-acp"));
            if let Some(home) = &home {
                candidates.push(PathBuf::from(home).join(".local/bin/codex-acp"));
                candidates.push(PathBuf::from(home).join(".codex/bin/codex"));
            }
            if let Some(appdata) = &appdata {
                candidates.push(PathBuf::from(appdata).join("npm/codex-acp.cmd"));
                candidates.push(PathBuf::from(appdata).join("npm/codex.cmd"));
            }
        }
        "kilo" => {
            if let Some(appdata) = &appdata {
                candidates.push(PathBuf::from(appdata).join("npm/kilo.cmd"));
                candidates
                    .push(PathBuf::from(appdata).join("npm/node_modules/@kilocode/cli/bin/kilo"));
            }
            if let Some(home) = &home {
                candidates.push(PathBuf::from(home).join("kilo.exe"));
                candidates.push(PathBuf::from(home).join(".local/bin/kilo"));
            }
            candidates.push(PathBuf::from("/usr/local/bin/kilo"));
            candidates.push(PathBuf::from("/opt/homebrew/bin/kilo"));
        }
        _ => {}
    }
    candidates
        .into_iter()
        .find(|path| path.is_file())
        .map(|path| path.to_string_lossy().to_string())
}

pub async fn probe_agent(
    state: &AppState,
    spec: &'static forge_agents::adapter::AdapterSpec,
    kind: &str,
    cwd: &Path,
) -> forge_agents::adapter::AgentProbe {
    match agent_program(state, kind).await {
        Some(program) => forge_agents::probe_at(spec, &program, cwd).await,
        None => forge_agents::probe(spec, cwd).await,
    }
}

#[tauri::command]
pub async fn agent_paths_list(state: State<'_, AppState>) -> Result<Vec<String>, String> {
    Ok(state
        .db
        .agent_paths_list()
        .await
        .map_err(fail)?
        .into_iter()
        .map(|row| format!("{}\u{1f}{}", row.agent_kind, row.path))
        .collect())
}

#[tauri::command]
pub async fn agent_path_set(
    state: State<'_, AppState>,
    kind: String,
    path: String,
) -> Result<(), String> {
    if !matches!(kind.as_str(), "opencode" | "kilo" | "claude" | "codex") {
        return Err("unknown agent".into());
    }
    state.db.agent_path_set(&kind, &path).await.map_err(fail)
}
#[tauri::command]
pub async fn agents_probe(
    state: State<'_, AppState>,
    cwd: Option<String>,
) -> Result<Vec<AgentRow>, String> {
    let directory = cwd.map(PathBuf::from).unwrap_or_else(std::env::temp_dir);

    for spec in [
        &forge_agents::opencode::SPEC,
        &forge_agents::kilo::SPEC,
        &forge_agents::claude::SPEC,
        &forge_agents::codex::SPEC,
    ] {
        let report = probe_agent(&state, spec, spec.kind, &directory).await;
        let acp_args = report.acp_args.map(|args| args.join("\u{1f}"));

        state
            .db
            .agent_upsert(
                &report.kind,
                report.executable.as_deref(),
                report.version.as_deref(),
                report.acp_supported,
                acp_args.as_deref(),
                report.auth_state.as_deref(),
            )
            .await
            .map_err(fail)?;
    }

    state.db.agent_list().await.map_err(fail)
}
