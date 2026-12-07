use std::path::Path;

use crate::adapter::{AcpAdapter, AdapterSpec, AgentProbe, probe};

const ACP_ARG: &[&str] = &["acp"];
const ACP_LONG_ARG: &[&str] = &["--acp"];

pub static SPEC: AdapterSpec = AdapterSpec {
    kind: "opencode",
    binaries: &["opencode"],
    version_args: &["--version"],
    acp_arg_candidates: &[ACP_ARG, ACP_LONG_ARG],
};

pub async fn detect(cwd: &Path) -> AgentProbe {
    probe(&SPEC, cwd).await
}

pub fn adapter(program: impl Into<String>, args: Vec<String>) -> AcpAdapter {
    AcpAdapter::new(SPEC.kind, program, args)
}
