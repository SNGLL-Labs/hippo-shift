#![allow(clippy::too_many_arguments)]

mod commands;
mod mcp;
mod power;
mod state;

use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_log::Builder::new().build())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .setup(|app| {
            let handle = app.handle().clone();
            tauri::async_runtime::block_on(async move {
                let paths = forge_platform::AppPaths::resolve()?;
                let db = forge_storage::Db::connect(&paths.db_path).await?;
                let supervisor = std::sync::Arc::new(forge_local::Supervisor::new());

                // Recovery: anything left running by a crash or a closed app is
                // marked interrupted and its jobs are queued again.
                let _ = db.requeue_interrupted_runs().await;
                let _ = db.local_services_reset_active().await;
                let _ = db.job_requeue_expired().await;

                let mcp = crate::mcp::McpHost::start(db.clone(), paths.clone()).await;
                let power = power::PowerManager::new();
                power::start(db.clone(), power.clone());
                handle.manage(state::AppState::new(db, paths, supervisor, mcp, power));
                Ok::<(), Box<dyn std::error::Error>>(())
            })?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::chat::chat_conversations,
            commands::chat::chat_conversation_create,
            commands::chat::chat_conversation_detail,
            commands::chat::chat_conversation_update,
            commands::chat::chat_conversation_delete,
            commands::chat::chat_send,
            commands::chat::chat_plan,
            commands::chat::chat_orchestrate,
            commands::chat::chat_build_scope,
            commands::chat::chat_build,
            commands::databases::database_engines,
            commands::databases::database_versions,
            commands::databases::database_instances,
            commands::databases::database_create,
            commands::databases::database_action,
            commands::databases::database_logs,
            commands::databases::database_credential,
            commands::databases::database_delete,
            commands::databases::database_schemas,
            commands::databases::database_schema_create,
            commands::databases::database_backup,
            commands::databases::database_backups,
            commands::databases::database_restore,
            commands::databases::database_users,
            commands::databases::database_user_create,
            commands::skills::skills_list,
            commands::skills::skills_import_folder,
            commands::skills::skills_import_zip,
            commands::skills::skills_import_git,
            commands::skills::skill_detail,
            commands::skills::skill_delete,
            commands::skills::project_skills_list,
            commands::skills::project_skill_set,
            commands::skills::project_skill_materialize,
            commands::skills::skill_pick_zip,
            commands::screenshot::screenshot_monitors,
            commands::screenshot::screenshot_windows,
            commands::screenshot::screenshot_capture,
            commands::screenshot::chat_attachment_save,
            commands::screenshot::chat_attachment_import,
            commands::screenshot::chat_attachment_data,
            commands::mcp::mcp_status,
            commands::local::local_adapters,
            commands::local::local_catalog,
            commands::local::local_services_list,
            commands::local::local_service_install,
            commands::local::local_service_start,
            commands::local::local_service_stop,
            commands::local::local_service_restart,
            commands::local::local_service_set_port,
            commands::local::local_service_check_updates,
            commands::local::local_service_update,
            commands::local::local_service_rollback,
            commands::local::local_service_uninstall_version,
            commands::local::local_service_logs,
            commands::local::local_service_delete,
            commands::system::health_check,
            commands::system::dashboard_summary,
            commands::system::settings_get,
            commands::system::settings_set,
            commands::system::audit_list,
            commands::system::approval_create,
            commands::system::approval_decide,
            commands::system::approval_list,
            commands::system::runs_list,
            commands::projects::projects_list,
            commands::projects::project_add,
            commands::projects::project_open,
            commands::projects::project_delete,
            commands::projects::project_update,
            commands::projects::project_refresh_metadata,
            commands::projects::project_delete_files,
            commands::projects::project_locations_list,
            commands::projects::project_location_set,
            commands::projects::project_location_remove,
            commands::projects::pick_directory,
            commands::git::git_status,
            commands::git::git_diff,
            commands::git::git_stage,
            commands::git::git_unstage,
            commands::git::git_discard,
            commands::git::git_commit,
            commands::git::git_log,
            commands::git::git_branches,
            commands::git::git_switch,
            commands::git::git_create_branch,
            commands::git::git_rename_branch,
            commands::git::git_delete_branch,
            commands::git::git_publish_branch,
            commands::git::git_fetch,
            commands::git::git_pull,
            commands::git::git_push,
            commands::git::git_merge,
            commands::git::git_sync_status,
            commands::git::git_remotes,
            commands::git::git_stash,
            commands::git::git_stash_pop,
            commands::github::github_connect_start,
            commands::github::github_connect_poll,
            commands::github::github_disconnect,
            commands::github::github_account,
            commands::github::github_test_connection,
            commands::github::github_repositories_sync,
            commands::github::github_repositories_list,
            commands::github::github_clone,
            commands::github::github_releases,
            commands::github::github_releases_cached,
            commands::github::github_pull_requests,
            commands::github::github_pull_reviews,
            commands::github::github_pull_comments,
            commands::github::github_create_pull_request,
            commands::updates::updates_check,
            commands::updates::updates_mark_notified,
            commands::updates::updates_history,
            commands::updates::updates_settings,
            commands::updates::updates_download_install,
            commands::updates::updates_relaunch,
            commands::git_ai::git_ai_commit_message,
            commands::git_ai::git_ai_explain_diff,
            commands::git_ai::git_ai_review_staged,
            commands::git_ai::git_ai_pr_description,
            commands::git_ai::git_ai_conflict_help,
            commands::requirements::requirements_list,
            commands::requirements::requirements_check,
            commands::requirements::requirements_install_plan,
            commands::requirements::requirements_install_scope,
            commands::requirements::requirements_install,
            commands::ai::providers_list,
            commands::ai::provider_add,
            commands::ai::provider_test_draft,
            commands::ai::provider_test,
            commands::ai::provider_models,
            commands::ai::provider_set_model,
            commands::ai::provider_delete,
            commands::ai::subagents_get,
            commands::ai::subagents_set_enabled,
            commands::ai::subagent_create,
            commands::ai::subagent_update,
            commands::ai::subagent_delete,
            commands::ai::agents_list,
            commands::ai::agents_probe,
            commands::ai::agent_paths_list,
            commands::ai::agent_path_set,
            commands::migration::analysis_run,
            commands::migration::analysis_latest,
            commands::migration::plan_generate,
            commands::migration::plan_get,
            commands::migration::plan_message,
            commands::migration::plan_approve,
            commands::migration::upgrade_plan,
            commands::migration::upgrade_step_scope,
            commands::migration::upgrade_apply,
            commands::migration::upgrade_composer_scope,
            commands::migration::upgrade_composer_update,
            commands::migration::conversion_run,
            commands::migration::conversion_list,
            commands::migration::conversion_checkpoints,
            commands::migration::conversion_revert,
            commands::migration::conversion_approve,
            commands::migration::validation_compile_scope,
            commands::migration::validation_compile,
            commands::migration::validation_level_scope,
            commands::migration::validation_level_run,
            commands::migration::validation_compare,
            commands::migration::validation_gate,
            commands::migration::validation_security,
            commands::migration::validation_api_contract,
            commands::migration::validation_replay_scope,
            commands::migration::validation_replay_run,
            commands::migration::flutter_contract,
            commands::plugins::plugins_scan,
            commands::power::power_status,
            commands::power::power_set,
            commands::power::power_cancel_shutdown,
            commands::migration::report_generate,
        ])
        .build(tauri::generate_context!())
        .expect("failed to run Laravel Forge AI")
        .run(|app, event| {
            if let tauri::RunEvent::Exit = event {
                let state = app.state::<state::AppState>();
                state.power.cancel_shutdown();
                tauri::async_runtime::block_on(state.supervisor.shutdown_all());
            }
        });
}
