//! AI access: one `Executor` contract with provider-native implementations.
//! Keys are supplied by the caller (read from the OS keychain) and are never
//! stored here.

#![forbid(unsafe_code)]

pub mod anthropic;
pub mod client;
pub mod cost;
pub mod failover;
pub mod gemini;
pub mod openai;
pub mod provider;
pub mod sse;
pub mod types;

pub use client::ProviderClient;
pub use cost::{Price, estimate_cost};
pub use failover::{FallbackAttempt, FallbackExecutor};
pub use provider::{ProviderKind, default_base_url};
pub use types::{
    CompletionRequest, CompletionResponse, DeltaSender, Executor, ExecutorCaps, Message, Role,
    Usage,
};
