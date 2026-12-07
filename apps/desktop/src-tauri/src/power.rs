use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use forge_storage::Db;
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct PowerStatus {
    pub prevent_sleep: bool,
    pub shutdown_when_done: bool,
    pub running: i64,
    pub inhibiting: bool,
    pub shutdown_pending: bool,
    pub platform: String,
}

pub struct PowerManager {
    inhibit: AtomicBool,
    shutdown_pending: AtomicBool,
    platform: &'static str,
}

impl PowerManager {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            inhibit: AtomicBool::new(false),
            shutdown_pending: AtomicBool::new(false),
            platform: std::env::consts::OS,
        })
    }

    pub fn status(&self) -> (bool, bool, &'static str) {
        (
            self.inhibit.load(Ordering::Relaxed),
            self.shutdown_pending.load(Ordering::Relaxed),
            self.platform,
        )
    }

    pub fn cancel_shutdown(&self) {
        if self.shutdown_pending.swap(false, Ordering::SeqCst) {
            cancel_platform_shutdown();
        }
    }
}

/// Starts the watchdog that keeps the machine awake while a run is executing
/// and optionally shuts it down when the last running migration finishes.
pub fn start(db: Db, manager: Arc<PowerManager>) {
    start_platform_inhibitor(manager.clone());
    tauri::async_runtime::spawn(async move {
        let mut was_running = false;
        loop {
            let prevent_sleep = setting_bool(&db, "power.prevent_sleep", true).await;
            let shutdown_when_done = setting_bool(&db, "power.shutdown_when_done", false).await;
            let running = db.runs_running_count().await.unwrap_or(0);
            let should_inhibit = prevent_sleep && running > 0;
            manager.inhibit.store(should_inhibit, Ordering::Relaxed);

            if should_shutdown(was_running, running, shutdown_when_done) {
                manager.shutdown_pending.store(true, Ordering::SeqCst);
                let _ = db
                    .audit_record(
                        "system",
                        "power.shutdown_scheduled",
                        None,
                        None,
                        "the last running migration finished; shutdown requested",
                    )
                    .await;
                schedule_platform_shutdown();
            }
            if running > 0 {
                manager.shutdown_pending.store(false, Ordering::Relaxed);
            }
            was_running = running > 0;
            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        }
    });
}

async fn setting_bool(db: &Db, key: &str, fallback: bool) -> bool {
    match db.setting_get(key).await {
        Ok(Some(value)) => value != "0" && !value.eq_ignore_ascii_case("false"),
        _ => fallback,
    }
}

pub fn should_shutdown(was_running: bool, running: i64, enabled: bool) -> bool {
    was_running && running == 0 && enabled
}

#[cfg(windows)]
fn start_platform_inhibitor(manager: Arc<PowerManager>) {
    std::thread::spawn(move || {
        use windows_sys::Win32::System::Power::{
            ES_CONTINUOUS, ES_SYSTEM_REQUIRED, SetThreadExecutionState,
        };
        loop {
            let flags = if manager.inhibit.load(Ordering::Relaxed) {
                ES_CONTINUOUS | ES_SYSTEM_REQUIRED
            } else {
                ES_CONTINUOUS
            };
            // The execution state is per-thread, so this loop owns a dedicated
            // thread for the lifetime of the process.
            unsafe {
                SetThreadExecutionState(flags);
            }
            std::thread::sleep(std::time::Duration::from_secs(3));
        }
    });
}

#[cfg(target_os = "macos")]
fn start_platform_inhibitor(manager: Arc<PowerManager>) {
    std::thread::spawn(move || {
        let mut child: Option<std::process::Child> = None;
        loop {
            let wanted = manager.inhibit.load(Ordering::Relaxed);
            if wanted && child.is_none() {
                child = std::process::Command::new("caffeinate")
                    .arg("-i")
                    .spawn()
                    .ok();
            } else if !wanted {
                if let Some(mut process) = child.take() {
                    let _ = process.kill();
                }
            }
            std::thread::sleep(std::time::Duration::from_secs(3));
        }
    });
}

#[cfg(all(unix, not(target_os = "macos")))]
fn start_platform_inhibitor(manager: Arc<PowerManager>) {
    std::thread::spawn(move || {
        let mut child: Option<std::process::Child> = None;
        loop {
            let wanted = manager.inhibit.load(Ordering::Relaxed);
            if wanted && child.is_none() {
                child = std::process::Command::new("systemd-inhibit")
                    .args([
                        "--what=idle:sleep",
                        "--why=Hippo Shift migration is running",
                        "--mode=block",
                        "sleep",
                        "infinity",
                    ])
                    .spawn()
                    .ok();
            } else if !wanted {
                if let Some(mut process) = child.take() {
                    let _ = process.kill();
                }
            }
            std::thread::sleep(std::time::Duration::from_secs(3));
        }
    });
}

#[cfg(not(any(windows, unix)))]
fn start_platform_inhibitor(_manager: Arc<PowerManager>) {}

fn schedule_platform_shutdown() {
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("shutdown")
            .args(["/s", "/t", "60", "/c", "Hippo Shift: migration finished"])
            .spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("shutdown")
            .args(["-h", "+1"])
            .spawn();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = std::process::Command::new("shutdown")
            .args(["-h", "+1"])
            .spawn();
    }
}

fn cancel_platform_shutdown() {
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("shutdown").arg("/a").spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("killall")
            .arg("shutdown")
            .spawn();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = std::process::Command::new("shutdown").arg("-c").spawn();
    }
}

#[cfg(test)]
mod tests {
    use super::should_shutdown;

    #[test]
    fn only_shuts_down_on_a_running_to_idle_transition() {
        assert!(!should_shutdown(false, 0, true));
        assert!(!should_shutdown(false, 1, true));
        assert!(!should_shutdown(true, 1, true));
        assert!(!should_shutdown(true, 0, false));
        assert!(should_shutdown(true, 0, true));
    }
}
