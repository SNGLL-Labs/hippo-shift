use std::path::Path;

use crate::adapter::{AcpAdapter, AdapterSpec, AgentProbe, probe};

const ACP_ARG: &[&str] = &["acp"];
const ACP_LONG_ARG: &[&str] = &["--acp"];

/// Claude Code is reached through its ACP bridge when installed; the native
/// `claude` binary is probed as a fallback and reported unsupported when it
/// does not speak ACP.
pub static SPEC: AdapterSpec = AdapterSpec {
    kind: "claude",
    binaries: &["claude-code-acp", "claude"],
    version_args: &["--version"],
    acp_arg_candidates: &[ACP_ARG, ACP_LONG_ARG],
};

pub async fn detect(cwd: &Path) -> AgentProbe {
    probe(&SPEC, cwd).await
}

pub fn adapter(program: impl Into<String>, args: Vec<String>) -> AcpAdapter {
    AcpAdapter::new(SPEC.kind, program, args)
}
