use tauri::State;

use crate::power::PowerStatus;
use crate::state::AppState;

#[tauri::command]
pub async fn power_status(state: State<'_, AppState>) -> Result<PowerStatus, String> {
    let prevent_sleep = state
        .db
        .setting_get("power.prevent_sleep")
        .await
        .map_err(|error| error.to_string())?
        .map(|value| value != "0" && !value.eq_ignore_ascii_case("false"))
        .unwrap_or(true);
    let shutdown_when_done = state
        .db
        .setting_get("power.shutdown_when_done")
        .await
        .map_err(|error| error.to_string())?
        .map(|value| value != "0" && !value.eq_ignore_ascii_case("false"))
        .unwrap_or(false);
    let running = state
        .db
        .runs_running_count()
        .await
        .map_err(|error| error.to_string())?;
    let (inhibiting, shutdown_pending, platform) = state.power.status();
    Ok(PowerStatus {
        prevent_sleep,
        shutdown_when_done,
        running,
        inhibiting,
        shutdown_pending,
        platform: platform.to_string(),
    })
}

#[tauri::command]
pub async fn power_set(
    state: State<'_, AppState>,
    prevent_sleep: bool,
    shutdown_when_done: bool,
    confirm: bool,
) -> Result<(), String> {
    if shutdown_when_done && !confirm {
        return Err("confirm shutdown when migration finishes".into());
    }
    state
        .db
        .setting_set("power.prevent_sleep", if prevent_sleep { "1" } else { "0" })
        .await
        .map_err(|error| error.to_string())?;
    state
        .db
        .setting_set(
            "power.shutdown_when_done",
            if shutdown_when_done { "1" } else { "0" },
        )
        .await
        .map_err(|error| error.to_string())?;
    if !shutdown_when_done {
        state.power.cancel_shutdown();
    }
    state
        .db
        .audit_record(
            "user",
            "power.settings",
            None,
            None,
            &format!("prevent_sleep={prevent_sleep}; shutdown_when_done={shutdown_when_done}"),
        )
        .await
        .map_err(|error| error.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn power_cancel_shutdown(state: State<'_, AppState>) {
    state.power.cancel_shutdown();
}
