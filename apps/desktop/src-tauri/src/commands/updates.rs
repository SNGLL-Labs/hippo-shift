use forge_core::time::now_iso;
use forge_github::GithubClient;
use forge_storage::models::ReleaseNoteRow;
use forge_updates::{ReleaseCandidate, UpdateDecision, decide};
use serde::Serialize;
use tauri::{Emitter, State};
use tauri_plugin_updater::UpdaterExt;

use crate::{
    commands::helpers::{fail, require_approval},
    state::AppState,
};

#[derive(Debug, Serialize)]
pub struct UpdateCheckView {
    pub state: String,
    pub installed: String,
    pub latest: Option<String>,
    pub available: bool,
    pub reason: String,
    pub release: Option<ReleaseNoteRow>,
    pub last_check_at: Option<String>,
    pub should_notify: bool,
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

async fn release_repo(state: &AppState) -> Option<(String, String)> {
    // This app updates from its own repository; fall back to it when the
    // user has not overridden the GitHub owner/repository in Settings.
    let owner = setting(state, "github.owner", "SNGLL-Labs").await;
    let repo = setting(state, "github.repository", "hippo-shift").await;
    (!owner.is_empty() && !repo.is_empty()).then_some((owner, repo))
}

#[tauri::command]
pub async fn updates_check(state: State<'_, AppState>) -> Result<UpdateCheckView, String> {
    let installed = env!("CARGO_PKG_VERSION").to_string();
    let checked_at = now_iso();
    let Some((owner, repo)) = release_repo(&state).await else {
        return Ok(UpdateCheckView {
            state: "unconfigured".into(),
            installed,
            latest: None,
            available: false,
            reason: "configure github.owner and github.repository in Settings".into(),
            release: None,
            last_check_at: None,
            should_notify: false,
            message: None,
        });
    };

    let allow_prerelease = setting(&state, "updates.allow_prerelease", "false").await == "true";
    let notify = setting(&state, "updates.notify", "true").await == "true";
    let client = GithubClient::new(None);
    let release = match client.latest_release(&owner, &repo, None).await {
        Ok((Some(release), _)) if !release.draft => release,
        Ok((None, _)) => {
            return Ok(UpdateCheckView {
                state: "error".into(),
                installed,
                latest: None,
                available: false,
                reason: "no published release was found".into(),
                release: None,
                last_check_at: Some(checked_at),
                should_notify: false,
                message: Some("no published release was found".into()),
            });
        }
        Ok((Some(_), _)) => {
            return Ok(UpdateCheckView {
                state: "error".into(),
                installed,
                latest: None,
                available: false,
                reason: "the latest release is a draft".into(),
                release: None,
                last_check_at: Some(checked_at),
                should_notify: false,
                message: Some("the latest release is a draft".into()),
            });
        }
        Err(error) => {
            return Ok(UpdateCheckView {
                state: "offline".into(),
                installed,
                latest: None,
                available: false,
                reason: "could not reach GitHub; HippoShift keeps working offline".into(),
                release: None,
                last_check_at: Some(checked_at),
                should_notify: false,
                message: Some(error.to_string()),
            });
        }
    };

    let row = ReleaseNoteRow {
        version: release.tag_name.clone(),
        name: release.name.clone(),
        body: release.body.clone().unwrap_or_default(),
        published_at: release.published_at.clone(),
        prerelease: release.prerelease,
        html_url: release.html_url.clone(),
        etag: None,
        fetched_at: checked_at.clone(),
    };
    state.db.release_notes_upsert(&row).await.map_err(fail)?;
    state
        .db
        .setting_set("updates.last_check_at", &checked_at)
        .await
        .map_err(fail)?;

    let candidate = ReleaseCandidate {
        version: release.tag_name,
        name: release.name,
        body: release.body.unwrap_or_default(),
        published_at: release.published_at,
        prerelease: release.prerelease,
        html_url: release.html_url,
    };
    let decision: UpdateDecision = decide(&installed, &candidate, allow_prerelease);
    let last_notified = setting(&state, "updates.last_notified_version", "").await;
    let should_notify = decision.available
        && notify
        && decision
            .latest
            .as_deref()
            .map(|latest| latest != last_notified)
            .unwrap_or(false);

    Ok(UpdateCheckView {
        state: if decision.available {
            "available".into()
        } else {
            "up_to_date".into()
        },
        installed: decision.installed,
        latest: decision.latest,
        available: decision.available,
        reason: decision.reason,
        release: Some(row),
        last_check_at: Some(checked_at),
        should_notify,
        message: None,
    })
}

#[tauri::command]
pub async fn updates_mark_notified(
    state: State<'_, AppState>,
    version: String,
) -> Result<(), String> {
    state
        .db
        .setting_set("updates.last_notified_version", &version)
        .await
        .map_err(fail)
}

#[tauri::command]
pub async fn updates_history(
    state: State<'_, AppState>,
    limit: Option<i64>,
) -> Result<Vec<forge_storage::models::UpdateHistoryRow>, String> {
    state
        .db
        .update_history_list(limit.unwrap_or(30))
        .await
        .map_err(fail)
}

#[tauri::command]
pub async fn updates_download_install(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    approval_id: String,
) -> Result<(), String> {
    let Some((owner, repo)) = release_repo(&state).await else {
        return Err("configure github.owner and github.repository in Settings".to_string());
    };
    let endpoint = url::Url::parse(&format!(
        "https://github.com/{owner}/{repo}/releases/latest/download/latest.json"
    ))
    .map_err(fail)?;
    let updater = app
        .updater_builder()
        .endpoints(vec![endpoint])
        .map_err(fail)?
        .build()
        .map_err(fail)?;
    let update = updater
        .check()
        .await
        .map_err(fail)?
        .ok_or_else(|| "no signed update is available for this platform".to_string())?;

    let scope = serde_json::json!({
        "kind": "update_install",
        "version": update.version,
        "current_version": update.current_version,
    })
    .to_string();
    require_approval(&state.db, &approval_id, &scope).await?;

    let history_id = state
        .db
        .update_history_insert(
            &update.current_version,
            Some(&update.version),
            "downloading",
            None,
        )
        .await
        .map_err(fail)?;

    let emitter = app.clone();
    let result = update
        .download_and_install(
            move |downloaded, total| {
                let _ = emitter.emit(
                    "updates://progress",
                    serde_json::json!({
                        "phase": "downloading",
                        "downloaded": downloaded,
                        "total": total,
                    }),
                );
            },
            || {},
        )
        .await;

    match result {
        Ok(()) => {
            state
                .db
                .update_history_finish(&history_id, "restart_required", None)
                .await
                .map_err(fail)?;
            state
                .db
                .audit_record(
                    "user",
                    "update.install",
                    Some(update.version.as_str()),
                    None,
                    "installed",
                )
                .await
                .map_err(fail)?;
            let _ = app.emit(
                "updates://progress",
                serde_json::json!({ "phase": "restart_required" }),
            );
            Ok(())
        }
        Err(error) => {
            state
                .db
                .update_history_finish(&history_id, "failed", Some(&error.to_string()))
                .await
                .map_err(fail)?;
            Err(format!(
                "the update failed and the current installation was kept: {error}"
            ))
        }
    }
}

#[tauri::command]
pub fn updates_relaunch(app: tauri::AppHandle) {
    app.restart();
}

#[derive(Debug, Serialize)]
pub struct UpdatesSettingsView {
    pub installed: String,
    pub auto_check: bool,
    pub auto_download: bool,
    pub stable_only: bool,
    pub allow_prerelease: bool,
    pub notify: bool,
    pub last_check_at: Option<String>,
    pub last_notified_version: Option<String>,
}

#[tauri::command]
pub async fn updates_settings(state: State<'_, AppState>) -> Result<UpdatesSettingsView, String> {
    Ok(UpdatesSettingsView {
        installed: env!("CARGO_PKG_VERSION").to_string(),
        auto_check: setting(&state, "updates.auto_check", "true").await == "true",
        auto_download: setting(&state, "updates.auto_download", "false").await == "true",
        stable_only: setting(&state, "updates.allow_prerelease", "false").await != "true",
        allow_prerelease: setting(&state, "updates.allow_prerelease", "false").await == "true",
        notify: setting(&state, "updates.notify", "true").await == "true",
        last_check_at: state
            .db
            .setting_get("updates.last_check_at")
            .await
            .map_err(fail)?,
        last_notified_version: state
            .db
            .setting_get("updates.last_notified_version")
            .await
            .map_err(fail)?,
    })
}
