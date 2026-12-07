use std::{path::PathBuf, time::Duration};

use forge_core::time::now_iso;
use forge_local::{
    catalog::{self, AdapterDef, ServiceVersion},
    install::download_and_install,
    ports,
    services::caddy,
    supervisor::{ProcessSpec, ProcessStatus},
};
use forge_storage::models::{LocalServiceRow, LocalServiceVersionRow};
use forge_updates::parse_tag;
use serde::Serialize;
use tauri::State;

use crate::{commands::helpers::fail, state::AppState};

#[derive(Debug, Serialize)]
pub struct AdapterInfo {
    pub id: &'static str,
    pub label: &'static str,
}

#[derive(Debug, Serialize)]
pub struct LocalServiceView {
    pub service: LocalServiceRow,
    pub status: Option<ProcessStatus>,
    pub versions: Vec<LocalServiceVersionRow>,
}

#[derive(Debug, Serialize)]
pub struct UpdateCheck {
    pub active: Option<String>,
    pub latest: Option<String>,
    pub available: bool,
}

fn adapter(id: &str) -> Result<&'static AdapterDef, String> {
    catalog::adapter(id).ok_or_else(|| format!("unknown service adapter: {id}"))
}

fn install_root(state: &AppState) -> PathBuf {
    state.paths.data_dir.join("services")
}

fn service_dir(state: &AppState, adapter_id: &str) -> PathBuf {
    install_root(state).join(adapter_id)
}

fn log_path(state: &AppState, service_id: &str) -> PathBuf {
    state
        .paths
        .logs_dir
        .join("services")
        .join(format!("{service_id}.log"))
}

async fn view(state: &AppState, service: LocalServiceRow) -> Result<LocalServiceView, String> {
    let versions = state
        .db
        .local_service_versions_list(&service.id)
        .await
        .map_err(fail)?;
    let status = state.supervisor.status(&service.id).map_err(fail)?;
    Ok(LocalServiceView {
        service,
        status,
        versions,
    })
}

fn platform_name() -> String {
    let (os, arch) = catalog::platform();
    format!("{os}-{arch}")
}

fn active_version(versions: &[LocalServiceVersionRow]) -> Result<&LocalServiceVersionRow, String> {
    versions
        .iter()
        .find(|row| row.status == "active")
        .ok_or_else(|| "no active version is installed".to_string())
}

fn caddy_config(service: &LocalServiceRow) -> Result<PathBuf, String> {
    let port = u16::try_from(service.port).map_err(|_| "invalid port".to_string())?;
    let admin = port
        .checked_add(1)
        .ok_or_else(|| "the port is too high to allocate an admin port".to_string())?;
    let dir = PathBuf::from(&service.data_path);
    caddy::write_config(&dir, port, admin).map_err(fail)
}

fn process_spec(
    state: &AppState,
    service: &LocalServiceRow,
    binary: &str,
) -> Result<ProcessSpec, String> {
    if service.adapter == "caddy" {
        let config = caddy_config(service)?;
        Ok(caddy::process_spec(
            &PathBuf::from(binary),
            &config,
            &PathBuf::from(&service.data_path),
            log_path(state, &service.id),
        ))
    } else {
        Err(format!(
            "the {} adapter does not have a runtime spec yet",
            service.adapter
        ))
    }
}

async fn start_service(state: &AppState, service: &LocalServiceRow) -> Result<(), String> {
    let versions = state
        .db
        .local_service_versions_list(&service.id)
        .await
        .map_err(fail)?;
    let active = active_version(&versions)?;
    if service.adapter == "caddy" {
        let admin = u16::try_from(service.port)
            .ok()
            .and_then(|port| port.checked_add(1))
            .ok_or_else(|| "invalid port".to_string())?;
        if !ports::is_free(admin).await {
            return Err(format!(
                "Caddy admin port {admin} is in use; change the service port"
            ));
        }
    }
    let spec = process_spec(state, service, &active.binary_path)?;
    state
        .supervisor
        .start(&service.id, spec)
        .await
        .map_err(fail)?;
    state
        .db
        .local_service_update_state(&service.id, "starting")
        .await
        .map_err(fail)?;
    Ok(())
}

async fn stop_service(state: &AppState, service: &LocalServiceRow) -> Result<(), String> {
    let _ = state
        .supervisor
        .stop(&service.id, Duration::from_secs(10))
        .await;
    state
        .db
        .local_service_update_state(&service.id, "stopped")
        .await
        .map_err(fail)?;
    Ok(())
}

#[tauri::command]
pub fn local_adapters() -> Vec<AdapterInfo> {
    vec![
        AdapterInfo {
            id: catalog::CADDY.id,
            label: catalog::CADDY.label,
        },
        AdapterInfo {
            id: catalog::RUSTFS.id,
            label: catalog::RUSTFS.label,
        },
        AdapterInfo {
            id: catalog::SILO.id,
            label: catalog::SILO.label,
        },
    ]
}

#[tauri::command]
pub async fn local_catalog(
    adapter_id: String,
    include_prerelease: Option<bool>,
) -> Result<Vec<ServiceVersion>, String> {
    let def = adapter(&adapter_id)?;
    catalog::list_versions(def, include_prerelease.unwrap_or(false))
        .await
        .map_err(fail)
}

#[tauri::command]
pub async fn local_services_list(
    state: State<'_, AppState>,
) -> Result<Vec<LocalServiceView>, String> {
    let services = state.db.local_services_list().await.map_err(fail)?;
    let mut views = Vec::new();
    for service in services {
        views.push(view(&state, service).await?);
    }
    Ok(views)
}

#[tauri::command]
pub async fn local_service_install(
    state: State<'_, AppState>,
    adapter_id: String,
    version: String,
    port: u16,
    include_prerelease: Option<bool>,
) -> Result<LocalServiceView, String> {
    let def = adapter(&adapter_id)?;
    if port == 0 {
        return Err("choose a port between 1 and 65535".into());
    }
    if state
        .db
        .local_services_list()
        .await
        .map_err(fail)?
        .iter()
        .any(|service| service.adapter == adapter_id)
    {
        return Err(format!("{} is already installed", def.label));
    }
    if !ports::is_free(port).await {
        return Err(format!("port {port} is already in use"));
    }
    let admin_port = port
        .checked_add(1)
        .ok_or_else(|| "choose a port below 65535".to_string())?;
    if def.id == "caddy" && !ports::is_free(admin_port).await {
        return Err(format!("Caddy needs port {admin_port} for its admin API"));
    }

    let versions = catalog::list_versions(def, include_prerelease.unwrap_or(false))
        .await
        .map_err(fail)?;
    let selected = versions
        .into_iter()
        .find(|candidate| candidate.version == version)
        .ok_or_else(|| format!("version {version} is not available for this platform"))?;
    if selected.asset_url.is_none() || selected.checksums_url.is_none() {
        return Err(format!(
            "{} {version} has no verified asset for {}",
            def.label,
            platform_name()
        ));
    }

    let installed = download_and_install(def, &selected, &install_root(&state), |_, _| {})
        .await
        .map_err(fail)?;
    let directory = service_dir(&state, def.id);
    let config = if def.id == "caddy" {
        Some(
            caddy::write_config(&directory, port, admin_port)
                .map_err(fail)?
                .to_string_lossy()
                .to_string(),
        )
    } else {
        None
    };

    let service = state
        .db
        .local_service_create(
            def.id,
            def.label,
            i64::from(port),
            &directory.to_string_lossy(),
            config.as_deref(),
        )
        .await
        .map_err(fail)?;
    state
        .db
        .local_service_version_insert(
            &service.id,
            &selected.version,
            &platform_name(),
            &installed.binary_path.to_string_lossy(),
            Some(&installed.archive_url),
            Some(&installed.sha256),
            true,
        )
        .await
        .map_err(fail)?;
    state
        .db
        .local_service_versions_activate(&service.id, &selected.version)
        .await
        .map_err(fail)?;
    let service = state
        .db
        .local_service_get(&service.id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "service not found after install".to_string())?;
    view(&state, service).await
}

#[tauri::command]
pub async fn local_service_start(
    state: State<'_, AppState>,
    service_id: String,
) -> Result<LocalServiceView, String> {
    let service = state
        .db
        .local_service_get(&service_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "service not found".to_string())?;
    start_service(&state, &service).await?;
    let service = state
        .db
        .local_service_get(&service_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "service not found".to_string())?;
    view(&state, service).await
}

#[tauri::command]
pub async fn local_service_stop(
    state: State<'_, AppState>,
    service_id: String,
) -> Result<LocalServiceView, String> {
    let service = state
        .db
        .local_service_get(&service_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "service not found".to_string())?;
    stop_service(&state, &service).await?;
    let service = state
        .db
        .local_service_get(&service_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "service not found".to_string())?;
    view(&state, service).await
}

#[tauri::command]
pub async fn local_service_restart(
    state: State<'_, AppState>,
    service_id: String,
) -> Result<LocalServiceView, String> {
    let service = state
        .db
        .local_service_get(&service_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "service not found".to_string())?;
    stop_service(&state, &service).await?;
    start_service(&state, &service).await?;
    let service = state
        .db
        .local_service_get(&service_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "service not found".to_string())?;
    view(&state, service).await
}

#[tauri::command]
pub async fn local_service_set_port(
    state: State<'_, AppState>,
    service_id: String,
    port: u16,
) -> Result<LocalServiceView, String> {
    let service = state
        .db
        .local_service_get(&service_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "service not found".to_string())?;
    if port == 0 {
        return Err("choose a port between 1 and 65535".into());
    }
    if u16::try_from(service.port).ok() == Some(port) {
        return view(&state, service).await;
    }
    if !ports::is_free(port).await {
        return Err(format!("port {port} is already in use"));
    }
    let admin_port = port
        .checked_add(1)
        .ok_or_else(|| "choose a port below 65535".to_string())?;
    if service.adapter == "caddy" && !ports::is_free(admin_port).await {
        return Err(format!("port {admin_port} is needed for Caddy's admin API"));
    }
    let was_running = state
        .supervisor
        .status(&service.id)
        .map_err(fail)?
        .map(|status| status.is_active())
        .unwrap_or(false);
    if was_running {
        stop_service(&state, &service).await?;
    }
    state
        .db
        .local_service_set_port(&service.id, i64::from(port))
        .await
        .map_err(fail)?;
    let updated = state
        .db
        .local_service_get(&service_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "service not found".to_string())?;
    if updated.adapter == "caddy" {
        caddy_config(&updated)?;
    }
    if was_running {
        if let Err(error) = start_service(&state, &updated).await {
            let _ = state
                .db
                .local_service_set_port(&service.id, service.port)
                .await;
            if let Ok(Some(old_service)) = state.db.local_service_get(&service_id).await {
                let _ = start_service(&state, &old_service).await;
            }
            return Err(format!("the new port failed; reverted: {error}"));
        }
    }
    let updated = state
        .db
        .local_service_get(&service_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "service not found".to_string())?;
    view(&state, updated).await
}

#[tauri::command]
pub async fn local_service_check_updates(
    state: State<'_, AppState>,
    service_id: String,
) -> Result<UpdateCheck, String> {
    let service = state
        .db
        .local_service_get(&service_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "service not found".to_string())?;
    let def = adapter(&service.adapter)?;
    let versions = catalog::list_versions(def, false).await.map_err(fail)?;
    let latest = versions
        .iter()
        .filter(|version| version.asset_url.is_some())
        .filter_map(|version| {
            parse_tag(&version.version).map(|parsed| (parsed, version.version.clone()))
        })
        .max_by(|left, right| left.0.cmp(&right.0))
        .map(|(_, version)| version);
    let active = service.active_version.clone();
    let available = match (&active, &latest) {
        (Some(active), Some(latest)) => match (parse_tag(active), parse_tag(latest)) {
            (Some(active), Some(latest)) => latest > active,
            _ => false,
        },
        (None, Some(_)) => true,
        _ => false,
    };
    let state_label = if available { "available" } else { "up_to_date" };
    state
        .db
        .local_service_set_update_state(
            &service.id,
            Some(state_label),
            latest.as_deref(),
            Some(&now_iso()),
        )
        .await
        .map_err(fail)?;
    Ok(UpdateCheck {
        active,
        latest,
        available,
    })
}

#[tauri::command]
pub async fn local_service_update(
    state: State<'_, AppState>,
    service_id: String,
    version: String,
) -> Result<LocalServiceView, String> {
    let service = state
        .db
        .local_service_get(&service_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "service not found".to_string())?;
    let def = adapter(&service.adapter)?;
    let versions = catalog::list_versions(def, false).await.map_err(fail)?;
    let selected = versions
        .into_iter()
        .find(|candidate| candidate.version == version)
        .ok_or_else(|| format!("version {version} is not available"))?;
    let old_version = service.active_version.clone();
    let was_running = state
        .supervisor
        .status(&service.id)
        .map_err(fail)?
        .map(|status| status.is_active())
        .unwrap_or(false);

    let installed_versions = state
        .db
        .local_service_versions_list(&service.id)
        .await
        .map_err(fail)?;
    if installed_versions
        .iter()
        .any(|row| row.status == "active" && row.version == version)
    {
        return view(&state, service).await;
    }
    let installed = if installed_versions.iter().any(|row| row.version == version) {
        None
    } else {
        Some(
            download_and_install(def, &selected, &install_root(&state), |_, _| {})
                .await
                .map_err(fail)?,
        )
    };

    if let Some(config) = &service.config_path {
        let source = PathBuf::from(config);
        if source.exists() {
            let backup_dir = service_dir(&state, def.id).join("backups");
            std::fs::create_dir_all(&backup_dir).map_err(fail)?;
            let backup = backup_dir.join(format!(
                "{}-{}.{}",
                old_version.as_deref().unwrap_or("unknown"),
                now_iso().replace([':', '.'], "-"),
                source
                    .extension()
                    .and_then(|value| value.to_str())
                    .unwrap_or("bak")
            ));
            std::fs::copy(&source, &backup).map_err(fail)?;
            state
                .db
                .local_service_backup_insert(
                    &service.id,
                    old_version.as_deref().unwrap_or("unknown"),
                    &backup.to_string_lossy(),
                )
                .await
                .map_err(fail)?;
        }
    }

    if was_running {
        stop_service(&state, &service).await?;
    }
    if let Some(installed) = &installed {
        state
            .db
            .local_service_version_insert(
                &service.id,
                &selected.version,
                &platform_name(),
                &installed.binary_path.to_string_lossy(),
                Some(&installed.archive_url),
                Some(&installed.sha256),
                false,
            )
            .await
            .map_err(fail)?;
    }
    state
        .db
        .local_service_versions_activate(&service.id, &selected.version)
        .await
        .map_err(fail)?;

    let updated = state
        .db
        .local_service_get(&service_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "service not found".to_string())?;
    if updated.adapter == "caddy" {
        caddy_config(&updated)?;
    }
    if was_running {
        if let Err(error) = start_service(&state, &updated).await {
            if let Some(old) = &old_version {
                let _ = state
                    .db
                    .local_service_versions_activate(&service.id, old)
                    .await;
                if let Ok(Some(old_service)) = state.db.local_service_get(&service_id).await {
                    let _ = start_service(&state, &old_service).await;
                }
            }
            return Err(format!("update failed and was rolled back: {error}"));
        }
    }
    let updated = state
        .db
        .local_service_get(&service_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "service not found".to_string())?;
    view(&state, updated).await
}

#[tauri::command]
pub async fn local_service_rollback(
    state: State<'_, AppState>,
    service_id: String,
) -> Result<LocalServiceView, String> {
    let service = state
        .db
        .local_service_get(&service_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "service not found".to_string())?;
    let versions = state
        .db
        .local_service_versions_list(&service_id)
        .await
        .map_err(fail)?;
    let previous = versions
        .iter()
        .find(|row| row.status != "active")
        .ok_or_else(|| "there is no previous version to roll back to".to_string())?;
    let was_running = state
        .supervisor
        .status(&service.id)
        .map_err(fail)?
        .map(|status| status.is_active())
        .unwrap_or(false);
    if was_running {
        stop_service(&state, &service).await?;
    }
    state
        .db
        .local_service_versions_activate(&service_id, &previous.version)
        .await
        .map_err(fail)?;
    let updated = state
        .db
        .local_service_get(&service_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "service not found".to_string())?;
    if was_running {
        start_service(&state, &updated).await?;
    }
    view(&state, updated).await
}

#[tauri::command]
pub async fn local_service_uninstall_version(
    state: State<'_, AppState>,
    service_id: String,
    version: String,
) -> Result<(), String> {
    let service = state
        .db
        .local_service_get(&service_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "service not found".to_string())?;
    if service.active_version.as_deref() == Some(version.as_str()) {
        return Err("switch to another version before uninstalling the active one".into());
    }
    let directory = install_root(&state).join(&service.adapter).join(&version);
    if directory.exists() {
        std::fs::remove_dir_all(&directory).map_err(fail)?;
    }
    state
        .db
        .local_service_version_delete(&service_id, &version)
        .await
        .map_err(fail)
}

#[tauri::command]
pub async fn local_service_logs(
    state: State<'_, AppState>,
    service_id: String,
) -> Result<Vec<forge_local::LogLine>, String> {
    state.supervisor.logs(&service_id).map_err(fail)
}

#[tauri::command]
pub async fn local_service_delete(
    state: State<'_, AppState>,
    service_id: String,
) -> Result<(), String> {
    let service = state
        .db
        .local_service_get(&service_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "service not found".to_string())?;
    stop_service(&state, &service).await?;
    state
        .db
        .local_service_delete(&service_id)
        .await
        .map_err(fail)
}
