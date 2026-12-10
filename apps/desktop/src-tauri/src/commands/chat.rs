use forge_agents::{AcpClient, kilo, opencode};
use forge_ai::{CompletionRequest, Executor, Message as AiMessage};
use forge_core::domain::ModelPurpose;
use forge_storage::models::{ChatAttachmentRow, ChatConversationRow, ChatMessageRow};
use forge_validation::run_cargo;
use serde::Serialize;
use tauri::{Emitter, State};

use crate::{
    commands::{
        helpers::{fail, require_approval},
        migration::{compile_scope, resolve_executor, valid_strategy},
    },
    state::AppState,
};

const CHAT_MODES: &[&str] = &["ask", "plan", "orchestrate", "build"];

fn valid_mode(mode: &str) -> Result<&str, String> {
    CHAT_MODES
        .iter()
        .copied()
        .find(|candidate| *candidate == mode)
        .ok_or_else(|| {
            format!("unknown chat mode `{mode}`; expected ask, plan, orchestrate or build")
        })
}

fn require_mode(conversation: &ChatConversationRow, expected: &str) -> Result<(), String> {
    if conversation.mode == expected {
        Ok(())
    } else {
        Err(format!(
            "this conversation is in {} mode; switch to {expected} mode before using that action",
            conversation.mode
        ))
    }
}

#[derive(Debug, Serialize)]
pub struct ChatConversationDetail {
    pub conversation: ChatConversationRow,
    pub messages: Vec<ChatMessageRow>,
    pub attachments: Vec<ChatAttachmentRow>,
}

#[tauri::command]
pub async fn chat_conversations(
    state: State<'_, AppState>,
    project_id: Option<String>,
) -> Result<Vec<ChatConversationRow>, String> {
    state
        .db
        .chat_conversations_list(project_id.as_deref())
        .await
        .map_err(fail)
}

#[tauri::command]
pub async fn chat_conversation_create(
    state: State<'_, AppState>,
    project_id: Option<String>,
    title: Option<String>,
    mode: Option<String>,
    engine_kind: Option<String>,
    strategy: Option<String>,
    agent_kind: Option<String>,
) -> Result<ChatConversationRow, String> {
    state
        .db
        .chat_conversation_create(
            project_id.as_deref(),
            title.as_deref().unwrap_or("New chat"),
            valid_mode(mode.as_deref().unwrap_or("ask"))?,
            engine_kind.as_deref().unwrap_or("provider"),
            valid_strategy(strategy.as_deref().unwrap_or("single"))?,
            None,
            None,
            agent_kind.as_deref(),
        )
        .await
        .map_err(fail)
}

#[tauri::command]
pub async fn chat_conversation_detail(
    state: State<'_, AppState>,
    conversation_id: String,
) -> Result<ChatConversationDetail, String> {
    let conversation = state
        .db
        .chat_conversation_get(&conversation_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "conversation not found".to_string())?;
    let messages = state
        .db
        .chat_messages_list(&conversation_id)
        .await
        .map_err(fail)?;
    let attachments = state
        .db
        .chat_attachments_list(&conversation_id)
        .await
        .map_err(fail)?;
    Ok(ChatConversationDetail {
        conversation,
        messages,
        attachments,
    })
}

#[tauri::command]
pub async fn chat_conversation_update(
    state: State<'_, AppState>,
    conversation_id: String,
    title: String,
    mode: String,
    engine_kind: String,
    strategy: Option<String>,
    agent_kind: Option<String>,
) -> Result<ChatConversationRow, String> {
    let conversation = state
        .db
        .chat_conversation_get(&conversation_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "conversation not found".to_string())?;
    valid_mode(&mode)?;
    let strategy = valid_strategy(strategy.as_deref().unwrap_or(&conversation.strategy))?;
    let agent_kind = agent_kind.as_deref().or(conversation.agent_kind.as_deref());
    let session_ref = if agent_kind != conversation.agent_kind.as_deref() {
        None
    } else {
        conversation.agent_session_ref.as_deref()
    };
    state
        .db
        .chat_conversation_update(
            &conversation_id,
            &title,
            &mode,
            &engine_kind,
            strategy,
            conversation.provider_id.as_deref(),
            conversation.model_id.as_deref(),
            agent_kind,
            session_ref,
        )
        .await
        .map_err(fail)?;
    state
        .db
        .chat_conversation_get(&conversation_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "conversation not found".to_string())
}

#[tauri::command]
pub async fn chat_conversation_delete(
    state: State<'_, AppState>,
    conversation_id: String,
) -> Result<(), String> {
    if let Ok(attachments) = state.db.chat_attachments_list(&conversation_id).await {
        for attachment in attachments {
            let _ = std::fs::remove_file(&attachment.path);
            if let Some(thumb) = attachment.thumb_path {
                let _ = std::fs::remove_file(thumb);
            }
        }
    }
    let _ = std::fs::remove_dir_all(
        state
            .paths
            .data_dir
            .join("chat-attachments")
            .join(&conversation_id),
    );
    state
        .db
        .chat_conversation_delete(&conversation_id)
        .await
        .map_err(fail)
}

#[tauri::command]
pub async fn chat_send(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    conversation_id: String,
    content: String,
    attachment_ids: Option<Vec<String>>,
) -> Result<ChatMessageRow, String> {
    let content = content.trim().to_string();
    let has_attachments = attachment_ids.as_ref().is_some_and(|ids| !ids.is_empty());
    if content.is_empty() && !has_attachments {
        return Err("write a message".into());
    }
    let conversation = state
        .db
        .chat_conversation_get(&conversation_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "conversation not found".to_string())?;
    let engine = conversation.engine_kind.clone();
    if conversation.mode != "ask" {
        return Err(format!(
            "chat_send is for ask mode; this conversation is in {} mode",
            conversation.mode
        ));
    }

    let user_message = state
        .db
        .chat_message_create(
            &conversation_id,
            "user",
            &content,
            "complete",
            Some(&engine),
            None,
            None,
        )
        .await
        .map_err(fail)?;
    if let Some(ids) = attachment_ids.as_deref().filter(|ids| !ids.is_empty()) {
        state
            .db
            .chat_attachments_attach(&conversation_id, &user_message.id, ids)
            .await
            .map_err(fail)?;
    }
    let assistant = state
        .db
        .chat_message_create(
            &conversation_id,
            "assistant",
            "",
            "streaming",
            Some(&engine),
            None,
            None,
        )
        .await
        .map_err(fail)?;

    if matches!(conversation.title.as_str(), "New chat" | "Nuevo chat")
        || conversation.title.trim().is_empty()
    {
        let title: String = if content.trim().is_empty() {
            "Screenshot".into()
        } else {
            content.chars().take(56).collect()
        };
        state
            .db
            .chat_conversation_update(
                &conversation_id,
                title.trim(),
                &conversation.mode,
                &conversation.engine_kind,
                &conversation.strategy,
                conversation.provider_id.as_deref(),
                conversation.model_id.as_deref(),
                conversation.agent_kind.as_deref(),
                conversation.agent_session_ref.as_deref(),
            )
            .await
            .map_err(fail)?;
    }

    if engine != "provider" {
        return run_agent_turn(app, &state, conversation, assistant, conversation_id).await;
    }

    let (executor, model) =
        match resolve_executor(&state, ModelPurpose::Chat, &conversation.strategy).await {
            Ok(value) => value,
            Err(error) => {
                state
                    .db
                    .chat_message_update(&assistant.id, "", "failed", Some(&error))
                    .await
                    .map_err(fail)?;
                let _ = app.emit(
                    "chat://error",
                    serde_json::json!({ "conversation_id": conversation_id, "error": error }),
                );
                return Err(error);
            }
        };
    let mut history = state
        .db
        .chat_messages_list(&conversation_id)
        .await
        .map_err(fail)?;
    history.retain(|message| message.status == "complete" && message.id != assistant.id);

    let mut system_prompt = format!(
        "You are HippoShift, an assistant inside a Laravel-to-Rust migration studio. \
         Answer clearly in Markdown. Do not claim to have run commands or tools. Current mode: {}.",
        conversation.mode
    );
    if let Some(project_id) = conversation.project_id.as_deref() {
        system_prompt.push_str(&active_skill_prompt(&state, project_id).await);
    }
    if attachment_ids.as_deref().is_some_and(|ids| !ids.is_empty()) {
        system_prompt.push_str(
            "\n\nThe user attached files stored locally. This provider adapter receives text only; do not claim to see images or read document contents unless the user describes them.",
        );
    }
    let mut messages = vec![AiMessage::system(system_prompt)];
    for message in history {
        match message.role.as_str() {
            "user" => messages.push(AiMessage::user(message.content)),
            "assistant" => messages.push(AiMessage::assistant(message.content)),
            _ => {}
        }
    }
    let request = CompletionRequest::new(&model, messages).with_max_tokens(4096);

    let (deltas, mut receiver) = tokio::sync::mpsc::unbounded_channel::<String>();
    let emitter = app.clone();
    let conversation_key = conversation_id.clone();
    let message_key = assistant.id.clone();
    let forwarder = tokio::spawn(async move {
        while let Some(delta) = receiver.recv().await {
            let _ = emitter.emit(
                "chat://delta",
                serde_json::json!({
                    "conversation_id": conversation_key,
                    "message_id": message_key,
                    "delta": delta,
                }),
            );
        }
    });

    let result = executor.complete(request, Some(deltas)).await;
    let _ = forwarder.await;

    match result {
        Ok(response) => {
            state
                .db
                .chat_message_update(&assistant.id, &response.text, "complete", None)
                .await
                .map_err(fail)?;
            state
                .db
                .chat_conversation_touch(&conversation_id)
                .await
                .map_err(fail)?;
            let _ = app.emit(
                "chat://message",
                serde_json::json!({
                    "conversation_id": conversation_id,
                    "message_id": assistant.id,
                    "content": response.text,
                }),
            );
            Ok(ChatMessageRow {
                content: response.text,
                status: "complete".into(),
                ..assistant
            })
        }
        Err(error) => {
            let text = error.to_string();
            state
                .db
                .chat_message_update(&assistant.id, "", "failed", Some(&text))
                .await
                .map_err(fail)?;
            let _ = app.emit(
                "chat://error",
                serde_json::json!({ "conversation_id": conversation_id, "error": text }),
            );
            Err(format!("the provider call failed: {text}"))
        }
    }
}

#[tauri::command]
pub async fn chat_plan(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    conversation_id: String,
    content: String,
) -> Result<ChatMessageRow, String> {
    let content = content.trim().to_string();
    if content.is_empty() {
        return Err("write an instruction for the planner".into());
    }
    let conversation = state
        .db
        .chat_conversation_get(&conversation_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "conversation not found".to_string())?;
    require_mode(&conversation, "plan")?;
    let project_id = conversation
        .project_id
        .clone()
        .ok_or_else(|| "select a project before using Plan mode".to_string())?;
    state
        .db
        .chat_message_create(
            &conversation_id,
            "user",
            &content,
            "complete",
            Some("provider"),
            None,
            None,
        )
        .await
        .map_err(fail)?;
    let assistant = state
        .db
        .chat_message_create(
            &conversation_id,
            "assistant",
            "",
            "streaming",
            Some("provider"),
            None,
            None,
        )
        .await
        .map_err(fail)?;
    if matches!(conversation.title.as_str(), "New chat" | "Nuevo chat")
        || conversation.title.trim().is_empty()
    {
        let title: String = content.chars().take(56).collect();
        state
            .db
            .chat_conversation_update(
                &conversation_id,
                title.trim(),
                &conversation.mode,
                &conversation.engine_kind,
                &conversation.strategy,
                conversation.provider_id.as_deref(),
                conversation.model_id.as_deref(),
                conversation.agent_kind.as_deref(),
                conversation.agent_session_ref.as_deref(),
            )
            .await
            .map_err(fail)?;
    }

    match super::migration::revise_plan_inner(&state, &project_id, &content, &conversation.strategy)
        .await
    {
        Ok((view, explanation)) => {
            let mut text = explanation;
            text.push_str(&format!("\n\n### Plan version {}\n", view.version.version));
            for phase in &view.phases {
                let count = view
                    .tasks
                    .iter()
                    .filter(|task| task.phase_id == phase.id)
                    .count();
                text.push_str(&format!(
                    "\n{}. {} (weight {:.0}%) - {} task{}\n",
                    phase.idx + 1,
                    phase.name,
                    phase.weight,
                    count,
                    if count == 1 { "" } else { "s" }
                ));
            }
            state
                .db
                .chat_message_update(&assistant.id, &text, "complete", None)
                .await
                .map_err(fail)?;
            state
                .db
                .chat_conversation_touch(&conversation_id)
                .await
                .map_err(fail)?;
            let _ = app.emit(
                "chat://message",
                serde_json::json!({
                    "conversation_id": conversation_id,
                    "message_id": assistant.id,
                    "content": text,
                }),
            );
            Ok(ChatMessageRow {
                content: text,
                status: "complete".into(),
                ..assistant
            })
        }
        Err(error) => {
            mark_agent_failed(&app, &state, &assistant, &conversation_id, &error).await?;
            Err(error)
        }
    }
}
#[derive(Debug, Serialize)]
pub struct BuildScope {
    pub target_dir: String,
    pub scope: String,
    pub command: String,
}

async fn latest_target(state: &AppState, project_id: &str) -> Result<String, String> {
    let runs = state.db.run_list(Some(project_id)).await.map_err(fail)?;
    runs.into_iter()
        .filter_map(|run| run.target_path)
        .find(|path| std::path::Path::new(path).is_dir())
        .ok_or_else(|| {
            "no generated Rust target exists for this project; run a conversion in Workspace first"
                .to_string()
        })
}

#[tauri::command]
pub async fn chat_build_scope(
    state: State<'_, AppState>,
    project_id: String,
) -> Result<BuildScope, String> {
    let target_dir = latest_target(&state, &project_id).await?;
    let scope = compile_scope(&target_dir);
    Ok(BuildScope {
        target_dir,
        scope,
        command: "cargo check".into(),
    })
}

fn set_chat_title_if_new(conversation: &ChatConversationRow, content: &str) -> Option<String> {
    if matches!(conversation.title.as_str(), "New chat" | "Nuevo chat")
        || conversation.title.trim().is_empty()
    {
        Some(content.chars().take(56).collect())
    } else {
        None
    }
}

#[tauri::command]
pub async fn chat_orchestrate(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    conversation_id: String,
    content: String,
) -> Result<ChatMessageRow, String> {
    let content = content.trim().to_string();
    if content.is_empty() {
        return Err("write an instruction for Orchestrate mode".into());
    }
    let conversation = state
        .db
        .chat_conversation_get(&conversation_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "conversation not found".to_string())?;
    require_mode(&conversation, "orchestrate")?;
    let project_id = conversation
        .project_id
        .clone()
        .ok_or_else(|| "select a project before using Orchestrate mode".to_string())?;
    state
        .db
        .chat_message_create(
            &conversation_id,
            "user",
            &content,
            "complete",
            Some("provider"),
            None,
            None,
        )
        .await
        .map_err(fail)?;
    let assistant = state
        .db
        .chat_message_create(
            &conversation_id,
            "assistant",
            "",
            "streaming",
            Some("provider"),
            None,
            None,
        )
        .await
        .map_err(fail)?;
    if let Some(title) = set_chat_title_if_new(&conversation, &content) {
        state
            .db
            .chat_conversation_update(
                &conversation_id,
                &title,
                &conversation.mode,
                &conversation.engine_kind,
                &conversation.strategy,
                conversation.provider_id.as_deref(),
                conversation.model_id.as_deref(),
                conversation.agent_kind.as_deref(),
                conversation.agent_session_ref.as_deref(),
            )
            .await
            .map_err(fail)?;
    }

    let runs = state.db.run_list(Some(&project_id)).await.map_err(fail)?;
    let Some(run) = runs
        .into_iter()
        .find(|run| run.kind == "migration" && run.plan_version_id.is_some())
    else {
        let error = "generate a plan first".to_string();
        mark_agent_failed(&app, &state, &assistant, &conversation_id, &error).await?;
        return Err(error);
    };
    let version_id = run.plan_version_id.clone().unwrap_or_default();
    let Some(version) = state.db.plan_version_get(&version_id).await.map_err(fail)? else {
        let error = "plan version not found".to_string();
        mark_agent_failed(&app, &state, &assistant, &conversation_id, &error).await?;
        return Err(error);
    };
    let phases = state.db.phases_list(&version.id).await.map_err(fail)?;
    let tasks = state.db.tasks_list(&version.id).await.map_err(fail)?;
    let done = tasks
        .iter()
        .filter(|task| matches!(task.state.as_str(), "passed" | "approved"))
        .count();
    let blocked = tasks
        .iter()
        .filter(|task| matches!(task.state.as_str(), "failed" | "needs_review"))
        .count();
    let mut text = format!(
        "Read-only orchestration brief for plan v{}.\n\nProgress: {} of {} tasks done; {} blocked or needing review.\n",
        version.version,
        done,
        tasks.len(),
        blocked
    );
    for phase in &phases {
        let phase_tasks = tasks
            .iter()
            .filter(|task| task.phase_id == phase.id)
            .collect::<Vec<_>>();
        let pending = phase_tasks
            .iter()
            .filter(|task| !matches!(task.state.as_str(), "passed" | "approved"))
            .count();
        if pending == 0 {
            continue;
        }
        text.push_str(&format!(
            "\n### {} (weight {:.0}%, {} pending)\n",
            phase.name, phase.weight, pending
        ));
        for task in phase_tasks
            .iter()
            .filter(|task| !matches!(task.state.as_str(), "passed" | "approved"))
            .take(6)
        {
            text.push_str(&format!(
                "- {} [{}] {}\n",
                task.title, task.state, task.kind
            ));
        }
        if pending > 6 {
            text.push_str(&format!("- ... {} more\n", pending - 6));
        }
    }
    text.push_str(
        "\nNo task was started, changed or executed. Use the Workspace or agent tools with an approval to act.",
    );
    state
        .db
        .chat_message_update(&assistant.id, &text, "complete", None)
        .await
        .map_err(fail)?;
    state
        .db
        .chat_conversation_touch(&conversation_id)
        .await
        .map_err(fail)?;
    let _ = app.emit(
        "chat://message",
        serde_json::json!({
            "conversation_id": conversation_id,
            "message_id": assistant.id,
            "content": text,
        }),
    );
    Ok(ChatMessageRow {
        content: text,
        status: "complete".into(),
        ..assistant
    })
}

#[tauri::command]
pub async fn chat_build(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    conversation_id: String,
    content: String,
    approval_id: String,
) -> Result<ChatMessageRow, String> {
    let content = content.trim().to_string();
    let conversation = state
        .db
        .chat_conversation_get(&conversation_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "conversation not found".to_string())?;
    require_mode(&conversation, "build")?;
    let project_id = conversation
        .project_id
        .clone()
        .ok_or_else(|| "select a project before using Build mode".to_string())?;
    let target = latest_target(&state, &project_id).await?;
    let scope = compile_scope(&target);
    require_approval(&state.db, &approval_id, &scope).await?;

    let message = if content.is_empty() {
        "Check the generated Rust target".to_string()
    } else {
        content
    };
    state
        .db
        .chat_message_create(
            &conversation_id,
            "user",
            &message,
            "complete",
            Some("provider"),
            None,
            None,
        )
        .await
        .map_err(fail)?;
    let assistant = state
        .db
        .chat_message_create(
            &conversation_id,
            "assistant",
            "",
            "streaming",
            Some("provider"),
            None,
            None,
        )
        .await
        .map_err(fail)?;
    if let Some(title) = set_chat_title_if_new(&conversation, &message) {
        state
            .db
            .chat_conversation_update(
                &conversation_id,
                &title,
                &conversation.mode,
                &conversation.engine_kind,
                &conversation.strategy,
                conversation.provider_id.as_deref(),
                conversation.model_id.as_deref(),
                conversation.agent_kind.as_deref(),
                conversation.agent_session_ref.as_deref(),
            )
            .await
            .map_err(fail)?;
    }

    match run_cargo(std::path::Path::new(&target), &["check"], 900).await {
        Ok(report) => {
            let output = if report.output.chars().count() > 12_000 {
                format!(
                    "{}\n... output truncated",
                    report.output.chars().take(12_000).collect::<String>()
                )
            } else {
                report.output
            };
            let text = format!(
                "Build check for `{}`.\n\nCommand: `{}`\nResult: **{}**\n\n```text\n{}\n```",
                target,
                report.command,
                if report.success { "passed" } else { "failed" },
                output.trim()
            );
            state
                .db
                .chat_message_update(&assistant.id, &text, "complete", None)
                .await
                .map_err(fail)?;
            state
                .db
                .chat_conversation_touch(&conversation_id)
                .await
                .map_err(fail)?;
            state
                .db
                .audit_record(
                    "user",
                    "build.check",
                    None,
                    Some(target.as_str()),
                    if report.success { "passed" } else { "failed" },
                )
                .await
                .map_err(fail)?;
            let _ = app.emit(
                "chat://message",
                serde_json::json!({
                    "conversation_id": conversation_id,
                    "message_id": assistant.id,
                    "content": text,
                }),
            );
            Ok(ChatMessageRow {
                content: text,
                status: "complete".into(),
                ..assistant
            })
        }
        Err(error) => {
            let error = fail(error);
            mark_agent_failed(&app, &state, &assistant, &conversation_id, &error).await?;
            Err(error)
        }
    }
}
async fn run_agent_turn(
    app: tauri::AppHandle,
    state: &AppState,
    conversation: ChatConversationRow,
    assistant: ChatMessageRow,
    conversation_id: String,
) -> Result<ChatMessageRow, String> {
    let Some(project_id) = conversation.project_id.clone() else {
        let error = "select a project before using an agent".to_string();
        mark_agent_failed(&app, state, &assistant, &conversation_id, &error).await?;
        return Err(error);
    };
    let project = match state.db.project_get(&project_id).await {
        Ok(Some(project)) => project,
        Ok(None) => {
            let error = "project not found".to_string();
            mark_agent_failed(&app, state, &assistant, &conversation_id, &error).await?;
            return Err(error);
        }
        Err(error) => {
            let error = fail(error);
            mark_agent_failed(&app, state, &assistant, &conversation_id, &error).await?;
            return Err(error);
        }
    };
    let agent_kind = conversation
        .agent_kind
        .as_deref()
        .unwrap_or("opencode")
        .to_string();
    let spec = match agent_kind.as_str() {
        "opencode" => &opencode::SPEC,
        "kilo" => &kilo::SPEC,
        "claude" => &forge_agents::claude::SPEC,
        "codex" => &forge_agents::codex::SPEC,
        other => {
            let error = format!("unsupported agent: {other}");
            mark_agent_failed(&app, state, &assistant, &conversation_id, &error).await?;
            return Err(error);
        }
    };
    let cwd = std::path::Path::new(&project.resolved_path);
    let probe = super::ai::probe_agent(state, spec, &agent_kind, cwd).await;
    let Some(program) = probe.executable.clone() else {
        let error = format!("{agent_kind} is not installed or not on PATH");
        mark_agent_failed(&app, state, &assistant, &conversation_id, &error).await?;
        return Err(error);
    };
    let Some(args) = probe.acp_args.clone() else {
        let error = format!("{agent_kind} did not complete the ACP handshake");
        mark_agent_failed(&app, state, &assistant, &conversation_id, &error).await?;
        return Err(error);
    };

    let mut history = state
        .db
        .chat_messages_list(&conversation_id)
        .await
        .map_err(fail)?;
    history.retain(|message| message.status == "complete" && message.id != assistant.id);
    let mut prompt = format!(
        "You are HippoShift, an assistant inside a Laravel-to-Rust migration studio. \
         Answer in Markdown. Do not claim to have run commands or tools. Current mode: {}. \
         This session is read-only; permission requests are denied.",
        conversation.mode
    );
    prompt.push_str(&active_skill_prompt(state, &project_id).await);
    if let Ok(attachments) = state.db.chat_attachments_list(&conversation_id).await
        && !attachments.is_empty()
    {
        prompt.push_str("\n\nAttached files:");
        for attachment in attachments.iter().filter(|row| row.message_id.is_some()) {
            prompt.push_str(&format!("\n- {}", attachment.path));
        }
    }
    for message in history {
        match message.role.as_str() {
            "user" => prompt.push_str(&format!("\n\nUser: {}", message.content)),
            "assistant" => prompt.push_str(&format!("\n\nAssistant: {}", message.content)),
            _ => {}
        }
    }

    let mut client = match AcpClient::start(&program, &args, cwd).await {
        Ok(client) => client,
        Err(error) => {
            let text = fail(error);
            mark_agent_failed(&app, state, &assistant, &conversation_id, &text).await?;
            return Err(text);
        }
    };
    let (deltas, mut receiver) = tokio::sync::mpsc::unbounded_channel::<String>();
    let emitter = app.clone();
    let conversation_key = conversation_id.clone();
    let message_key = assistant.id.clone();
    let forwarder = tokio::spawn(async move {
        while let Some(delta) = receiver.recv().await {
            let _ = emitter.emit(
                "chat://delta",
                serde_json::json!({
                    "conversation_id": conversation_key,
                    "message_id": message_key,
                    "delta": delta,
                }),
            );
        }
    });
    let outcome = match tokio::time::timeout(std::time::Duration::from_secs(180), async {
        let _handshake = client.handshake().await.map_err(fail)?;
        let (session, resumed) = match conversation
            .agent_session_ref
            .as_deref()
            .filter(|reference| !reference.trim().is_empty())
        {
            Some(saved) => match client.resume_session(saved, cwd).await {
                Ok(()) => (saved.to_string(), true),
                Err(_) => (client.new_session(cwd).await.map_err(fail)?, false),
            },
            None => (client.new_session(cwd).await.map_err(fail)?, false),
        };
        if !resumed {
            state
                .db
                .chat_conversation_update(
                    &conversation_id,
                    &conversation.title,
                    &conversation.mode,
                    &conversation.engine_kind,
                    &conversation.strategy,
                    conversation.provider_id.as_deref(),
                    conversation.model_id.as_deref(),
                    Some(&agent_kind),
                    Some(&session),
                )
                .await
                .map_err(fail)?;
        }
        client
            .prompt(&session, &prompt, Some(deltas))
            .await
            .map_err(fail)
    })
    .await
    {
        Ok(result) => result,
        Err(_) => Err(format!("{agent_kind} did not answer within 180 seconds")),
    };
    let _ = forwarder.await;
    client.shutdown().await;

    match outcome {
        Ok((text, _stop_reason)) => {
            state
                .db
                .chat_message_update(&assistant.id, &text, "complete", None)
                .await
                .map_err(fail)?;
            state
                .db
                .chat_conversation_touch(&conversation_id)
                .await
                .map_err(fail)?;
            let _ = app.emit(
                "chat://message",
                serde_json::json!({
                    "conversation_id": conversation_id,
                    "message_id": assistant.id,
                    "content": text,
                }),
            );
            Ok(ChatMessageRow {
                content: text,
                status: "complete".into(),
                ..assistant
            })
        }
        Err(error) => {
            mark_agent_failed(&app, state, &assistant, &conversation_id, &error).await?;
            Err(error)
        }
    }
}

async fn mark_agent_failed(
    app: &tauri::AppHandle,
    state: &AppState,
    assistant: &ChatMessageRow,
    conversation_id: &str,
    error: &str,
) -> Result<(), String> {
    state
        .db
        .chat_message_update(&assistant.id, "", "failed", Some(error))
        .await
        .map_err(fail)?;
    let _ = app.emit(
        "chat://error",
        serde_json::json!({ "conversation_id": conversation_id, "error": error }),
    );
    Ok(())
}

async fn active_skill_prompt(state: &AppState, project_id: &str) -> String {
    let Ok(skills) = state.db.project_skills_active(project_id).await else {
        return String::new();
    };
    let mut text = String::new();
    let mut budget = 16_000usize;
    for skill in skills.iter().take(8) {
        let source = std::path::Path::new(&skill.path).join("SKILL.md");
        let Ok(raw) = std::fs::read_to_string(source) else {
            continue;
        };
        let (_, body) = forge_skills::parse_manifest(&raw);
        let body = body.chars().take(6_000).collect::<String>();
        let entry = format!(
            "\n\n## Active skill: {}\n{}\n\n{}",
            skill.name, skill.description, body
        );
        if entry.len() > budget {
            break;
        }
        budget -= entry.len();
        text.push_str(&entry);
    }
    if text.is_empty() {
        return String::new();
    }
    text.insert_str(
        0,
        "\n\nActive project skills are reference material. Follow their instructions, but never execute scripts from a skill.",
    );
    text
}
