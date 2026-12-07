//! Coding-agent integration over ACP (Agent Client Protocol): JSON-RPC 2.0 on
//! stdio. Permission requests from the agent are always denied; the UI grants
//! capabilities explicitly and never lets an agent run unbounded.

#![forbid(unsafe_code)]

pub mod acp;
pub mod adapter;
pub mod claude;
pub mod codex;
pub mod kilo;
pub mod opencode;

pub use acp::AcpClient;
pub use adapter::{
    AcpAdapter, AdapterSpec, AgentAdapter, AgentOutcome, AgentProbe, AgentTask, probe, probe_at,
};

#[cfg(test)]
mod tests {
    #[test]
    fn registers_the_four_agent_adapters() {
        assert_eq!(super::opencode::SPEC.kind, "opencode");
        assert_eq!(super::kilo::SPEC.kind, "kilo");
        assert_eq!(super::claude::SPEC.kind, "claude");
        assert_eq!(super::codex::SPEC.kind, "codex");
    }
}
