use std::path::{Path, PathBuf};

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc::UnboundedSender;

use forge_core::{CoreError, Result};
use forge_platform::{CommandSpec, find_executable, run};

use crate::acp::AcpClient;

#[derive(Debug)]
pub struct AdapterSpec {
    pub kind: &'static str,
    pub binaries: &'static [&'static str],
    pub version_args: &'static [&'static str],
    pub acp_arg_candidates: &'static [&'static [&'static str]],
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentProbe {
    pub kind: String,
    pub executable: Option<String>,
    pub version: Option<String>,
    pub acp_supported: bool,
    pub acp_args: Option<Vec<String>>,
    pub auth_state: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone)]
pub struct AgentTask {
    pub cwd: PathBuf,
    pub prompt: String,
}

#[derive(Debug, Clone)]
pub struct AgentOutcome {
    pub text: String,
    pub stop_reason: String,
}

#[async_trait]
pub trait AgentAdapter: Send + Sync {
    fn kind(&self) -> &'static str;
    async fn run_task(
        &self,
        task: &AgentTask,
        deltas: Option<UnboundedSender<String>>,
    ) -> Result<AgentOutcome>;
}

/// Detects the executable, reads its version and tries each documented ACP
/// launch argument until one completes the protocol handshake.
pub async fn probe(spec: &'static AdapterSpec, cwd: &Path) -> AgentProbe {
    let Some(path) = spec.binaries.iter().find_map(|bin| find_executable(bin)) else {
        return AgentProbe {
            kind: spec.kind.to_string(),
            executable: None,
            version: None,
            acp_supported: false,
            acp_args: None,
            auth_state: None,
            error: None,
        };
    };

    probe_program(spec, path.to_string_lossy().to_string(), cwd).await
}

/// Probes an explicit executable, used when a platform install is not on PATH.
pub async fn probe_at(spec: &'static AdapterSpec, program: &str, cwd: &Path) -> AgentProbe {
    probe_program(spec, program.to_string(), cwd).await
}

async fn probe_program(spec: &'static AdapterSpec, program: String, cwd: &Path) -> AgentProbe {
    let version = match run(&version_command(&program, spec.version_args)).await {
        Ok(output) if output.success => forge_toolchain::Version::parse(&output.combined())
            .map(|version| version.to_string_with_patch()),
        _ => None,
    };

    for candidate in spec.acp_arg_candidates {
        let args: Vec<String> = candidate.iter().map(|arg| (*arg).to_string()).collect();
        let Ok(mut client) = AcpClient::start(&program, &args, cwd).await else {
            continue;
        };

        match client.handshake().await {
            Ok(handshake) => {
                let auth_state = if handshake.auth_required {
                    Some("required".to_string())
                } else {
                    Some("ok".to_string())
                };
                client.shutdown().await;
                return AgentProbe {
                    kind: spec.kind.to_string(),
                    executable: Some(program),
                    version,
                    acp_supported: true,
                    acp_args: Some(args),
                    auth_state,
                    error: None,
                };
            }
            Err(_) => client.shutdown().await,
        }
    }

    AgentProbe {
        kind: spec.kind.to_string(),
        executable: Some(program),
        version,
        acp_supported: false,
        acp_args: None,
        auth_state: None,
        error: None,
    }
}

fn version_command(program: &str, args: &[&str]) -> CommandSpec {
    #[cfg(windows)]
    {
        let lower = program.to_ascii_lowercase();
        if lower.ends_with(".cmd") || lower.ends_with(".bat") {
            let mut spec = CommandSpec::new("cmd.exe")
                .arg("/C")
                .arg(format!("\"{program}\""))
                .timeout(20);
            for argument in args {
                spec = spec.arg(*argument);
            }
            return spec;
        }
    }

    let mut spec = CommandSpec::new(program).timeout(20);
    for argument in args {
        spec = spec.arg(*argument);
    }
    spec
}

pub struct AcpAdapter {
    kind: &'static str,
    program: String,
    args: Vec<String>,
}

impl AcpAdapter {
    pub fn new(kind: &'static str, program: impl Into<String>, args: Vec<String>) -> Self {
        Self {
            kind,
            program: program.into(),
            args,
        }
    }

    pub fn program(&self) -> &str {
        &self.program
    }
}

#[async_trait]
impl AgentAdapter for AcpAdapter {
    fn kind(&self) -> &'static str {
        self.kind
    }

    async fn run_task(
        &self,
        task: &AgentTask,
        deltas: Option<UnboundedSender<String>>,
    ) -> Result<AgentOutcome> {
        let mut client = AcpClient::start(&self.program, &self.args, &task.cwd).await?;

        let outcome = async {
            let handshake = client.handshake().await?;
            if handshake.auth_required {
                return Err(CoreError::Unsupported(
                    "agent requires authentication; sign in with the agent CLI first".into(),
                ));
            }
            let session = client.new_session(&task.cwd).await?;
            let (text, stop_reason) = client.prompt(&session, &task.prompt, deltas).await?;
            Ok(AgentOutcome { text, stop_reason })
        }
        .await;

        client.shutdown().await;
        outcome
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    static MISSING: AdapterSpec = AdapterSpec {
        kind: "missing",
        binaries: &["lfa-agent-that-does-not-exist"],
        version_args: &["--version"],
        acp_arg_candidates: &[],
    };

    #[tokio::test]
    async fn missing_agent_is_reported_without_error_noise() {
        let report = probe(&MISSING, Path::new(".")).await;
        assert_eq!(report.kind, "missing");
        assert!(report.executable.is_none());
        assert!(!report.acp_supported);
        assert!(report.error.is_none());
    }

    #[test]
    fn adapter_keeps_its_program_and_kind() {
        let adapter = AcpAdapter::new("opencode", "/usr/bin/opencode", vec!["acp".into()]);
        assert_eq!(adapter.kind(), "opencode");
        assert_eq!(adapter.program(), "/usr/bin/opencode");
    }
}
