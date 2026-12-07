use std::{
    collections::{HashMap, VecDeque},
    path::PathBuf,
    process::Stdio,
    sync::{Arc, Mutex},
    time::Duration,
};

use forge_core::{CoreError, Result};
use serde::{Deserialize, Serialize};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    process::{Child, Command},
    sync::{broadcast, mpsc},
    time::{Instant, sleep, timeout},
};

const LOG_LIMIT: usize = 2000;
const MAX_RESTARTS: u32 = 5;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProcessSpec {
    pub program: PathBuf,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub env: Vec<(String, String)>,
    pub cwd: Option<PathBuf>,
    pub log_path: PathBuf,
    #[serde(default)]
    pub auto_restart: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProcessStatus {
    pub key: String,
    pub state: String,
    pub pid: Option<u32>,
    pub started_at: Option<String>,
    pub stopped_at: Option<String>,
    pub exit_code: Option<i32>,
    pub restarts: u32,
    pub error: Option<String>,
}

impl ProcessStatus {
    fn new(key: &str) -> Self {
        Self {
            key: key.to_string(),
            state: "stopped".into(),
            pid: None,
            started_at: None,
            stopped_at: None,
            exit_code: None,
            restarts: 0,
            error: None,
        }
    }

    pub fn is_active(&self) -> bool {
        matches!(self.state.as_str(), "starting" | "running" | "restarting")
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogLine {
    pub line: String,
    pub stderr: bool,
    pub at: String,
}

struct Handle {
    status: Arc<Mutex<ProcessStatus>>,
    logs: Arc<Mutex<VecDeque<LogLine>>>,
    stop: mpsc::Sender<()>,
}

pub struct Supervisor {
    processes: Arc<Mutex<HashMap<String, Arc<Handle>>>>,
    events: broadcast::Sender<(String, LogLine)>,
}

impl Default for Supervisor {
    fn default() -> Self {
        Self::new()
    }
}

impl Supervisor {
    pub fn new() -> Self {
        let (events, _) = broadcast::channel(1024);
        Self {
            processes: Arc::new(Mutex::new(HashMap::new())),
            events,
        }
    }

    pub fn subscribe(&self) -> broadcast::Receiver<(String, LogLine)> {
        self.events.subscribe()
    }

    pub async fn start(&self, key: &str, spec: ProcessSpec) -> Result<ProcessStatus> {
        if !spec.program.exists() {
            return Err(CoreError::Invalid(format!(
                "service binary does not exist: {}",
                spec.program.display()
            )));
        }
        if let Some(cwd) = &spec.cwd {
            if !cwd.exists() {
                std::fs::create_dir_all(cwd)?;
            }
        }
        if let Some(parent) = spec.log_path.parent() {
            std::fs::create_dir_all(parent)?;
        }

        let mut processes = self
            .processes
            .lock()
            .map_err(|_| CoreError::Other("supervisor lock poisoned".into()))?;
        if let Some(handle) = processes.get(key) {
            let status = handle
                .status
                .lock()
                .map_err(|_| CoreError::Other("status lock poisoned".into()))?
                .clone();
            if status.is_active() {
                return Err(CoreError::Invalid(format!(
                    "{key} is already running (pid {:?})",
                    status.pid
                )));
            }
        }

        let mut initial = ProcessStatus::new(key);
        initial.state = "starting".into();
        let status = Arc::new(Mutex::new(initial));
        let logs = Arc::new(Mutex::new(VecDeque::with_capacity(LOG_LIMIT)));
        let (stop, stop_rx) = mpsc::channel::<()>(1);
        processes.insert(
            key.to_string(),
            Arc::new(Handle {
                status: status.clone(),
                logs: logs.clone(),
                stop,
            }),
        );
        drop(processes);

        let events = self.events.clone();
        let process_key = key.to_string();
        tauri_spawn(supervise(process_key, spec, status, logs, stop_rx, events));

        Ok(self.status(key)?.unwrap_or_else(|| ProcessStatus::new(key)))
    }

    pub fn status(&self, key: &str) -> Result<Option<ProcessStatus>> {
        let processes = self
            .processes
            .lock()
            .map_err(|_| CoreError::Other("supervisor lock poisoned".into()))?;
        let Some(handle) = processes.get(key) else {
            return Ok(None);
        };
        let status = handle
            .status
            .lock()
            .map_err(|_| CoreError::Other("status lock poisoned".into()))?
            .clone();
        Ok(Some(status))
    }

    pub fn logs(&self, key: &str) -> Result<Vec<LogLine>> {
        let processes = self
            .processes
            .lock()
            .map_err(|_| CoreError::Other("supervisor lock poisoned".into()))?;
        let Some(handle) = processes.get(key) else {
            return Ok(Vec::new());
        };
        let logs = handle
            .logs
            .lock()
            .map_err(|_| CoreError::Other("log lock poisoned".into()))?;
        Ok(logs.iter().cloned().collect())
    }

    pub async fn stop(&self, key: &str, wait: Duration) -> Result<ProcessStatus> {
        let handle = {
            let processes = self
                .processes
                .lock()
                .map_err(|_| CoreError::Other("supervisor lock poisoned".into()))?;
            processes.get(key).cloned()
        };
        let Some(handle) = handle else {
            return Err(CoreError::NotFound(format!("process {key}")));
        };
        let _ = handle.stop.send(()).await;
        let deadline = Instant::now() + wait;
        loop {
            let status = handle
                .status
                .lock()
                .map_err(|_| CoreError::Other("status lock poisoned".into()))?
                .clone();
            if !status.is_active() {
                return Ok(status);
            }
            if Instant::now() >= deadline {
                return Err(CoreError::Other(format!(
                    "process {key} did not stop within {:?}",
                    wait
                )));
            }
            sleep(Duration::from_millis(100)).await;
        }
    }

    pub async fn restart(&self, key: &str, spec: &ProcessSpec) -> Result<ProcessStatus> {
        let _ = self.stop(key, Duration::from_secs(8)).await;
        self.start(key, spec.clone()).await
    }

    pub async fn shutdown_all(&self) {
        let keys: Vec<String> = {
            let Ok(processes) = self.processes.lock() else {
                return;
            };
            processes.keys().cloned().collect()
        };
        for key in keys {
            let _ = self.stop(&key, Duration::from_secs(5)).await;
        }
    }
}

/// Bridges the non-Tauri core to the Tokio runtime used by the host.
fn tauri_spawn<F>(future: F)
where
    F: std::future::Future<Output = ()> + Send + 'static,
{
    tokio::spawn(future);
}

async fn supervise(
    key: String,
    spec: ProcessSpec,
    status: Arc<Mutex<ProcessStatus>>,
    logs: Arc<Mutex<VecDeque<LogLine>>>,
    mut stop_rx: mpsc::Receiver<()>,
    events: broadcast::Sender<(String, LogLine)>,
) {
    let mut restarts = 0u32;
    loop {
        if stop_rx.try_recv().is_ok() {
            set_state(&status, "stopped", None, None, None);
            return;
        }

        let mut command = Command::new(&spec.program);
        command
            .args(&spec.args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        for (key, value) in &spec.env {
            command.env(key, value);
        }
        if let Some(cwd) = &spec.cwd {
            command.current_dir(cwd);
        }
        #[cfg(unix)]
        {
            command.process_group(0);
        }

        let mut child = match command.spawn() {
            Ok(child) => child,
            Err(error) => {
                set_state(
                    &status,
                    "error",
                    None,
                    None,
                    Some(format!("failed to start: {error}")),
                );
                return;
            }
        };
        let pid = child.id();
        {
            let mut state = status.lock().expect("status");
            state.state = "running".into();
            state.pid = pid;
            state.started_at = Some(now_iso());
            state.stopped_at = None;
            state.exit_code = None;
            state.error = None;
            state.restarts = restarts;
        }
        push_log(
            &key,
            &logs,
            &events,
            LogLine {
                line: format!("started pid={pid:?}"),
                stderr: false,
                at: now_iso(),
            },
        );

        if let Some(stdout) = child.stdout.take() {
            let logs = logs.clone();
            let events = events.clone();
            let key = key.clone();
            let path = spec.log_path.clone();
            tokio::spawn(async move {
                read_stream(stdout, false, path, key, logs, events).await;
            });
        }
        if let Some(stderr) = child.stderr.take() {
            let logs = logs.clone();
            let events = events.clone();
            let key = key.clone();
            let path = spec.log_path.clone();
            tokio::spawn(async move {
                read_stream(stderr, true, path, key, logs, events).await;
            });
        }

        let stopped_by_user = tokio::select! {
            _ = stop_rx.recv() => true,
            result = child.wait() => {
                let code = result.ok().and_then(|status| status.code());
                let message = if code.unwrap_or(1) == 0 {
                    "exited"
                } else {
                    "error"
                };
                set_state(&status, message, None, code, None);
                push_log(
                    &key,
                    &logs,
                    &events,
                    LogLine {
                        line: format!("process exited with code {code:?}"),
                        stderr: message == "error",
                        at: now_iso(),
                    },
                );
                false
            }
        };

        if stopped_by_user {
            if let Some(pid) = pid {
                terminate_tree(pid, &mut child).await;
            } else {
                let _ = child.kill().await;
            }
            set_state(&status, "stopped", None, None, None);
            push_log(
                &key,
                &logs,
                &events,
                LogLine {
                    line: "stopped".into(),
                    stderr: false,
                    at: now_iso(),
                },
            );
            return;
        }

        if spec.auto_restart && restarts < MAX_RESTARTS {
            restarts += 1;
            set_state(&status, "restarting", None, None, None);
            let delay = Duration::from_secs(1u64 << restarts.min(4));
            tokio::select! {
                _ = stop_rx.recv() => {
                    set_state(&status, "stopped", None, None, None);
                    return;
                }
                _ = sleep(delay) => {}
            }
            continue;
        }
        return;
    }
}

async fn read_stream<R>(
    stream: R,
    stderr: bool,
    path: PathBuf,
    key: String,
    logs: Arc<Mutex<VecDeque<LogLine>>>,
    events: broadcast::Sender<(String, LogLine)>,
) where
    R: tokio::io::AsyncRead + Unpin,
{
    let mut file = tokio::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .await
        .ok();
    let mut lines = BufReader::new(stream).lines();
    while let Ok(Some(line)) = lines.next_line().await {
        if let Some(file) = &mut file {
            let _ = file.write_all(format!("{line}\n").as_bytes()).await;
        }
        push_log(
            &key,
            &logs,
            &events,
            LogLine {
                line,
                stderr,
                at: now_iso(),
            },
        );
    }
}

fn push_log(
    key: &str,
    logs: &Arc<Mutex<VecDeque<LogLine>>>,
    events: &broadcast::Sender<(String, LogLine)>,
    line: LogLine,
) {
    if let Ok(mut logs) = logs.lock() {
        if logs.len() >= LOG_LIMIT {
            logs.pop_front();
        }
        logs.push_back(line.clone());
    }
    let _ = events.send((key.to_string(), line));
}

fn set_state(
    status: &Arc<Mutex<ProcessStatus>>,
    state: &str,
    pid: Option<u32>,
    exit_code: Option<i32>,
    error: Option<String>,
) {
    if let Ok(mut status) = status.lock() {
        status.state = state.to_string();
        status.pid = pid;
        if matches!(state, "stopped" | "exited" | "error") {
            status.stopped_at = Some(now_iso());
        }
        if exit_code.is_some() {
            status.exit_code = exit_code;
        }
        status.error = error;
    }
}

async fn terminate_tree(pid: u32, child: &mut Child) {
    #[cfg(unix)]
    {
        // The child was started in its own process group, so the negative pid
        // reaches the whole tree.
        unsafe {
            libc::kill(-(pid as i32), libc::SIGTERM);
        }
        if timeout(Duration::from_secs(3), child.wait()).await.is_err() {
            unsafe {
                libc::kill(-(pid as i32), libc::SIGKILL);
            }
            let _ = timeout(Duration::from_secs(2), child.wait()).await;
        }
    }
    #[cfg(windows)]
    {
        let _ = Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .await;
        if timeout(Duration::from_secs(3), child.wait()).await.is_err() {
            let _ = Command::new("taskkill")
                .args(["/PID", &pid.to_string(), "/T", "/F"])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .await;
            let _ = timeout(Duration::from_secs(2), child.wait()).await;
        }
    }
}

fn now_iso() -> String {
    forge_core::time::now_iso()
}
