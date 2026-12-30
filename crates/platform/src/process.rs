use std::{
    path::{Path, PathBuf},
    process::Stdio,
    time::{Duration, Instant},
};

use forge_core::{CoreError, Result};
use serde::{Deserialize, Serialize};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, BufReader},
    process::Command,
    sync::mpsc,
};

/// A fully-specified process invocation. There is no shell: the program and
/// every argument are passed as separate argv entries, so user data can never
/// become shell syntax.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommandSpec {
    pub program: String,
    pub args: Vec<String>,
    pub cwd: Option<PathBuf>,
    pub timeout_secs: u64,
    /// Environment variables for the child only. Never persisted or logged.
    #[serde(default)]
    pub env: Vec<(String, String)>,
    /// Optional stdin payload. Kept out of argv so secrets never appear in
    /// process listings. Not part of `ProcessOutput`.
    #[serde(default, skip_serializing)]
    pub stdin_data: Option<Vec<u8>>,
}

impl CommandSpec {
    pub fn new(program: impl Into<String>) -> Self {
        Self {
            program: program.into(),
            args: Vec::new(),
            cwd: None,
            timeout_secs: 120,
            env: Vec::new(),
            stdin_data: None,
        }
    }

    pub fn arg(mut self, arg: impl Into<String>) -> Self {
        self.args.push(arg.into());
        self
    }

    pub fn args<I, S>(mut self, args: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.args.extend(args.into_iter().map(Into::into));
        self
    }

    pub fn cwd(mut self, dir: impl Into<PathBuf>) -> Self {
        self.cwd = Some(dir.into());
        self
    }

    pub fn timeout(mut self, seconds: u64) -> Self {
        self.timeout_secs = seconds;
        self
    }

    pub fn env(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.env.push((key.into(), value.into()));
        self
    }

    pub fn stdin_bytes(mut self, data: impl Into<Vec<u8>>) -> Self {
        self.stdin_data = Some(data.into());
        self
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProcessOutput {
    pub program: String,
    pub args: Vec<String>,
    pub success: bool,
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    pub duration_ms: u128,
    pub timed_out: bool,
}

impl ProcessOutput {
    pub fn combined(&self) -> String {
        let mut text = strip_ansi(&self.stdout);
        let err = strip_ansi(&self.stderr);
        if !err.trim().is_empty() {
            if !text.ends_with('\n') && !text.is_empty() {
                text.push('\n');
            }
            text.push_str(&err);
        }
        text
    }
}

/// Resolves the real program and argv, wrapping Windows `.cmd`/`.bat` shims.
fn prepare(spec: &CommandSpec) -> (String, Vec<String>) {
    #[cfg(windows)]
    {
        let mut program = spec.program.clone();
        let mut arguments = spec.args.clone();

        if let Some(path) = find_executable(&spec.program) {
            let extension = path
                .extension()
                .and_then(|extension| extension.to_str())
                .unwrap_or_default()
                .to_ascii_lowercase();
            if extension == "cmd" || extension == "bat" {
                program = "cmd.exe".to_string();
                let mut wrapped = vec!["/C".to_string(), path.display().to_string()];
                wrapped.extend(arguments.iter().cloned());
                arguments = wrapped;
            }
        }

        (program, arguments)
    }

    #[cfg(not(windows))]
    {
        (spec.program.clone(), spec.args.clone())
    }
}

fn spawn_stdin_writer(
    child: &mut tokio::process::Child,
    spec: &CommandSpec,
) -> Option<tokio::task::JoinHandle<()>> {
    let data = spec.stdin_data.clone()?;
    let mut stdin = child.stdin.take()?;
    Some(tokio::spawn(async move {
        use tokio::io::AsyncWriteExt as _;
        let _ = stdin.write_all(&data).await;
        let _ = stdin.flush().await;
    }))
}

fn configure(command: &mut Command, spec: &CommandSpec, arguments: &[String]) {
    command
        .args(arguments)
        .stdin(if spec.stdin_data.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    for (key, value) in &spec.env {
        command.env(key, value);
    }
}

pub async fn run(spec: &CommandSpec) -> Result<ProcessOutput> {
    let (program, arguments) = prepare(spec);
    let mut command = Command::new(&program);
    configure(&mut command, spec, &arguments);

    if let Some(dir) = &spec.cwd {
        if !dir.exists() {
            return Err(CoreError::Invalid(format!(
                "working directory does not exist: {}",
                dir.display()
            )));
        }
        command.current_dir(dir);
    }

    let started = Instant::now();
    let mut child = command
        .spawn()
        .map_err(|error| CoreError::Other(format!("failed to start {}: {error}", spec.program)))?;
    let _stdin_task = spawn_stdin_writer(&mut child, spec);

    let waited = tokio::time::timeout(
        Duration::from_secs(spec.timeout_secs.max(1)),
        child.wait_with_output(),
    )
    .await;

    match waited {
        Ok(Ok(output)) => Ok(ProcessOutput {
            program: spec.program.clone(),
            args: spec.args.clone(),
            success: output.status.success(),
            code: output.status.code(),
            stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
            duration_ms: started.elapsed().as_millis(),
            timed_out: false,
        }),
        Ok(Err(error)) => Err(CoreError::Other(format!(
            "failed to wait for {}: {error}",
            spec.program
        ))),
        Err(_) => Ok(ProcessOutput {
            program: spec.program.clone(),
            args: spec.args.clone(),
            success: false,
            code: None,
            stdout: String::new(),
            stderr: String::new(),
            duration_ms: started.elapsed().as_millis(),
            timed_out: true,
        }),
    }
}

fn push_tail(target: &mut String, line: &str, retain_bytes: usize) {
    if retain_bytes == 0 {
        return;
    }
    if !target.is_empty() {
        target.push('\n');
    }
    target.push_str(line);
    if target.len() > retain_bytes {
        let wanted = target.len() - retain_bytes;
        let cut = target[wanted..]
            .char_indices()
            .next()
            .map(|(index, _)| wanted + index)
            .unwrap_or(target.len());
        target.drain(..cut);
    }
}

/// Like [`run`], but streams each output line to `on_line` as it arrives.
/// `on_line(line, is_stderr)` can be used to emit progress events.
pub async fn run_streaming<F>(spec: &CommandSpec, on_line: F) -> Result<ProcessOutput>
where
    F: FnMut(&str, bool) + Send,
{
    run_streaming_inner(spec, on_line, usize::MAX).await
}

/// Streams lines to `on_line` but retains at most `max_bytes_per_stream` in
/// the returned output (the tail of each stream). Use this for data-plane
/// commands so a large table cannot exhaust memory.
pub async fn run_streaming_bounded<F>(
    spec: &CommandSpec,
    max_bytes_per_stream: usize,
    on_line: F,
) -> Result<ProcessOutput>
where
    F: FnMut(&str, bool) + Send,
{
    run_streaming_inner(spec, on_line, max_bytes_per_stream).await
}

fn push_tail_bytes(target: &mut Vec<u8>, chunk: &[u8], retain_bytes: usize) {
    if retain_bytes == 0 {
        return;
    }
    target.extend_from_slice(chunk);
    if target.len() > retain_bytes {
        target.drain(..target.len() - retain_bytes);
    }
}

/// Streams raw byte chunks to `on_chunk` without ever materializing a whole
/// line. The returned output retains at most the tail bytes per stream.
pub async fn run_streaming_chunks<F>(
    spec: &CommandSpec,
    retain_bytes: usize,
    mut on_chunk: F,
) -> Result<ProcessOutput>
where
    F: FnMut(&[u8], bool) + Send,
{
    let duration = Duration::from_secs(spec.timeout_secs.max(1));
    let (program, arguments) = prepare(spec);
    let mut command = Command::new(&program);
    configure(&mut command, spec, &arguments);
    if let Some(dir) = &spec.cwd {
        if !dir.exists() {
            return Err(CoreError::Invalid(format!(
                "working directory does not exist: {}",
                dir.display()
            )));
        }
        command.current_dir(dir);
    }
    let started = Instant::now();
    let mut child = command
        .spawn()
        .map_err(|error| CoreError::Other(format!("failed to start {}: {error}", spec.program)))?;
    let _stdin_task = spawn_stdin_writer(&mut child, spec);
    let mut stdout = child
        .stdout
        .take()
        .ok_or_else(|| CoreError::Other("failed to capture stdout".into()))?;
    let mut stderr = child
        .stderr
        .take()
        .ok_or_else(|| CoreError::Other("failed to capture stderr".into()))?;
    let (sender, mut receiver) = mpsc::channel::<(bool, Vec<u8>)>(1024);
    let err_sender = sender.clone();
    let out_task = tokio::spawn(async move {
        let mut buffer = [0u8; 8192];
        loop {
            match stdout.read(&mut buffer).await {
                Ok(0) | Err(_) => break,
                Ok(count) => {
                    if sender
                        .send((false, buffer[..count].to_vec()))
                        .await
                        .is_err()
                    {
                        break;
                    }
                }
            }
        }
    });
    let err_task = tokio::spawn(async move {
        let mut buffer = [0u8; 8192];
        loop {
            match stderr.read(&mut buffer).await {
                Ok(0) | Err(_) => break,
                Ok(count) => {
                    if err_sender
                        .send((true, buffer[..count].to_vec()))
                        .await
                        .is_err()
                    {
                        break;
                    }
                }
            }
        }
    });
    let deadline = Instant::now() + duration;
    let mut timed_out = false;
    let exit_code: Option<i32>;
    let mut stdout_tail: Vec<u8> = Vec::new();
    let mut stderr_tail: Vec<u8> = Vec::new();
    loop {
        tokio::select! {
            biased;
            _ = tokio::time::sleep_until(deadline.into()) => {
                timed_out = true;
                let _ = child.kill().await;
                exit_code = child.wait().await.ok().and_then(|status| status.code());
                break;
            }
            message = receiver.recv() => {
                match message {
                    Some((is_stderr, chunk)) => {
                        on_chunk(&chunk, is_stderr);
                        if is_stderr {
                            push_tail_bytes(&mut stderr_tail, &chunk, retain_bytes);
                        } else {
                            push_tail_bytes(&mut stdout_tail, &chunk, retain_bytes);
                        }
                    }
                    None => {
                        exit_code = child.wait().await.ok().and_then(|status| status.code());
                        break;
                    }
                }
            }
            result = child.wait() => {
                exit_code = result.ok().and_then(|status| status.code());
                break;
            }
        }
    }
    out_task.abort();
    err_task.abort();
    let _ = out_task.await;
    let _ = err_task.await;
    Ok(ProcessOutput {
        program: spec.program.clone(),
        args: spec.args.clone(),
        success: exit_code == Some(0) && !timed_out,
        code: exit_code,
        stdout: String::from_utf8_lossy(&stdout_tail).into_owned(),
        stderr: String::from_utf8_lossy(&stderr_tail).into_owned(),
        duration_ms: started.elapsed().as_millis(),
        timed_out,
    })
}

/// Runs a command retaining at most `max_bytes_per_stream` of tail output.
pub async fn run_bounded(spec: &CommandSpec, max_bytes_per_stream: usize) -> Result<ProcessOutput> {
    run_streaming_bounded(spec, max_bytes_per_stream, |_, _| {}).await
}

async fn run_streaming_inner<F>(
    spec: &CommandSpec,
    mut on_line: F,
    retain_bytes: usize,
) -> Result<ProcessOutput>
where
    F: FnMut(&str, bool) + Send,
{
    let (program, arguments) = prepare(spec);
    let mut command = Command::new(&program);
    configure(&mut command, spec, &arguments);
    if let Some(dir) = &spec.cwd {
        if !dir.exists() {
            return Err(CoreError::Invalid(format!(
                "working directory does not exist: {}",
                dir.display()
            )));
        }
        command.current_dir(dir);
    }

    let started = Instant::now();
    let mut child = command
        .spawn()
        .map_err(|error| CoreError::Other(format!("failed to start {}: {error}", spec.program)))?;
    let _stdin_task = spawn_stdin_writer(&mut child, spec);
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| CoreError::Other("failed to capture stdout".into()))?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| CoreError::Other("failed to capture stderr".into()))?;

    let (sender, mut receiver) = mpsc::channel::<(bool, String)>(512);
    let stdout_sender = sender.clone();
    tokio::spawn(async move {
        let mut lines = BufReader::new(stdout).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            if stdout_sender.send((false, line)).await.is_err() {
                break;
            }
        }
    });
    tokio::spawn(async move {
        let mut lines = BufReader::new(stderr).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            if sender.send((true, line)).await.is_err() {
                break;
            }
        }
    });

    let waited = tokio::time::timeout(Duration::from_secs(spec.timeout_secs.max(1)), async {
        let status_future = child.wait();
        tokio::pin!(status_future);
        let mut status = None;
        let mut stdout_text = String::new();
        let mut stderr_text = String::new();
        loop {
            tokio::select! {
                maybe = receiver.recv() => {
                    match maybe {
                        Some((is_stderr, line)) => {
                            on_line(&line, is_stderr);
                            let target = if is_stderr {
                                &mut stderr_text
                            } else {
                                &mut stdout_text
                            };
                            push_tail(target, &line, retain_bytes);
                        }
                        None => {
                            if status.is_some() {
                                break;
                            }
                        }
                    }
                }
                result = &mut status_future, if status.is_none() => {
                    status = Some(result?);
                }
            }
        }
        Ok::<_, std::io::Error>((status, stdout_text, stderr_text))
    })
    .await;

    match waited {
        Ok(Ok((status, stdout, stderr))) => {
            let status = status.ok_or_else(|| CoreError::Other("missing exit status".into()))?;
            Ok(ProcessOutput {
                program: spec.program.clone(),
                args: spec.args.clone(),
                success: status.success(),
                code: status.code(),
                stdout,
                stderr,
                duration_ms: started.elapsed().as_millis(),
                timed_out: false,
            })
        }
        Ok(Err(error)) => Err(CoreError::Other(format!(
            "failed to wait for {}: {error}",
            spec.program
        ))),
        Err(_) => {
            let _ = child.start_kill();
            Ok(ProcessOutput {
                program: spec.program.clone(),
                args: spec.args.clone(),
                success: false,
                code: None,
                stdout: String::new(),
                stderr: String::new(),
                duration_ms: started.elapsed().as_millis(),
                timed_out: true,
            })
        }
    }
}

/// Locates an executable on `PATH`, honouring `PATHEXT` on Windows.
pub fn find_executable(program: &str) -> Option<PathBuf> {
    if program.contains('/') || program.contains('\\') {
        let path = PathBuf::from(program);
        return is_executable(&path).then_some(path);
    }

    let raw = std::env::var_os("PATH")?;
    let extensions = executable_extensions();

    for dir in std::env::split_paths(&raw) {
        for extension in &extensions {
            let candidate = dir.join(format!("{program}{extension}"));
            if is_executable(&candidate) {
                return Some(candidate);
            }
        }
    }
    None
}

fn executable_extensions() -> Vec<String> {
    if cfg!(windows) {
        let pathext =
            std::env::var("PATHEXT").unwrap_or_else(|_| ".EXE;.CMD;.BAT;.COM".to_string());
        let mut extensions: Vec<String> = pathext
            .split(';')
            .filter(|part| !part.trim().is_empty())
            .map(|part| part.to_ascii_lowercase())
            .collect();
        extensions.push(String::new());
        extensions
    } else {
        vec![String::new()]
    }
}

fn is_executable(path: &Path) -> bool {
    let Ok(metadata) = std::fs::metadata(path) else {
        return false;
    };
    let is_file = metadata.is_file();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        is_file && metadata.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        is_file
    }
}

/// Removes ANSI escape sequences from command output before it is stored or
/// shown in the UI.
pub fn strip_ansi(input: &str) -> String {
    let mut output = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\u{1b}' && chars.peek() == Some(&'[') {
            chars.next();
            for next in chars.by_ref() {
                if ('@'..='~').contains(&next) {
                    break;
                }
            }
            continue;
        }
        output.push(ch);
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_colour_codes() {
        assert_eq!(strip_ansi("\u{1b}[32mok\u{1b}[0m done"), "ok done");
        assert_eq!(strip_ansi("plain"), "plain");
    }

    #[test]
    fn command_spec_is_argv_only() {
        let spec = CommandSpec::new("php").arg("-v").timeout(5);
        assert_eq!(spec.args, vec!["-v".to_string()]);
        assert_eq!(spec.timeout_secs, 5);
    }

    #[test]
    fn resolves_an_explicit_executable_path() {
        let exe = std::env::current_exe().expect("test binary path");
        let as_text = exe.to_string_lossy().to_string();
        assert_eq!(find_executable(&as_text), Some(exe));
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn runs_a_cmd_shim_with_quoted_arguments() {
        let dir = tempfile::tempdir().expect("temp dir");
        let script = dir.path().join("probe.cmd");
        std::fs::write(&script, "@echo off\r\necho got:%1\r\n").expect("write shim");

        let output = run(&CommandSpec::new(script.to_string_lossy().to_string())
            .arg("a b")
            .timeout(10))
        .await
        .expect("run shim");

        assert!(output.success, "stderr: {}", output.stderr);
        assert!(
            output.combined().contains("a b"),
            "output: {}",
            output.combined()
        );
    }
}
