use std::{path::PathBuf, time::Duration};

use forge_local::{ProcessSpec, Supervisor};
use tempfile::tempdir;
use tokio::time::sleep;

fn sleepy(seconds: u64, log: PathBuf, restart: bool) -> ProcessSpec {
    ProcessSpec {
        program: PathBuf::from(env!("CARGO_BIN_EXE_sleepy")),
        args: vec![seconds.to_string()],
        env: Vec::new(),
        cwd: None,
        log_path: log,
        auto_restart: restart,
    }
}

#[tokio::test]
async fn starts_stops_and_keeps_logs() {
    let dir = tempdir().expect("temp");
    let supervisor = Supervisor::new();
    let spec = sleepy(30, dir.path().join("sleepy.log"), false);
    supervisor.start("sleepy", spec).await.expect("start");
    sleep(Duration::from_millis(500)).await;

    let status = supervisor.status("sleepy").expect("status").expect("row");
    assert_eq!(status.state, "running");
    assert!(status.pid.is_some());

    supervisor
        .stop("sleepy", Duration::from_secs(10))
        .await
        .expect("stop");
    let status = supervisor.status("sleepy").expect("status").expect("row");
    assert_eq!(status.state, "stopped");
    let logs = supervisor.logs("sleepy").expect("logs");
    assert!(logs.iter().any(|line| line.line.contains("starting")));
    assert!(dir.path().join("sleepy.log").exists());
}

#[tokio::test]
async fn records_a_short_lived_exit() {
    let dir = tempdir().expect("temp");
    let supervisor = Supervisor::new();
    supervisor
        .start("short", sleepy(0, dir.path().join("short.log"), false))
        .await
        .expect("start");
    sleep(Duration::from_millis(800)).await;
    let status = supervisor.status("short").expect("status").expect("row");
    assert!(matches!(status.state.as_str(), "exited" | "error"));
}

#[tokio::test]
async fn refuses_a_duplicate_running_process() {
    let dir = tempdir().expect("temp");
    let supervisor = Supervisor::new();
    let spec = sleepy(30, dir.path().join("dup.log"), false);
    supervisor.start("dup", spec.clone()).await.expect("start");
    let error = supervisor.start("dup", spec).await.expect_err("duplicate");
    assert!(error.to_string().contains("already running"));
    let _ = supervisor.stop("dup", Duration::from_secs(10)).await;
}
