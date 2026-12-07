use std::path::Path;

use forge_core::Result;
use forge_platform::{CommandSpec, run};

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct CompileReport {
    pub success: bool,
    pub command: String,
    pub output: String,
    pub duration_ms: u128,
}

/// Runs `cargo <args>` in a Rust project. The command is shown to the user as
/// argv, not as a shell string.
pub async fn run_cargo(
    target_dir: &Path,
    args: &[&str],
    timeout_secs: u64,
) -> Result<CompileReport> {
    let mut spec = CommandSpec::new("cargo")
        .cwd(target_dir)
        .timeout(timeout_secs);
    for argument in args {
        spec = spec.arg(*argument);
    }

    let command = format!("cargo {}", args.join(" "));
    let output = run(&spec).await?;

    Ok(CompileReport {
        success: output.success,
        command,
        output: output.combined(),
        duration_ms: output.duration_ms,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn reports_a_missing_directory_instead_of_running() {
        let dir = tempfile::tempdir().expect("temp dir");
        let missing = dir.path().join("does-not-exist");
        assert!(run_cargo(&missing, &["check"], 5).await.is_err());
    }
}
