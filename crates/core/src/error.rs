use std::fmt;

/// Errors surfaced by the domain layer. Anything user-visible should map to one
/// of these variants so the UI can present a stable message.
#[derive(Debug, thiserror::Error)]
pub enum CoreError {
    #[error("invalid task transition: {from} -> {to}")]
    InvalidTransition { from: String, to: String },
    #[error("unsupported: {0}")]
    Unsupported(String),
    #[error("not found: {0}")]
    NotFound(String),
    #[error("invalid input: {0}")]
    Invalid(String),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("{0}")]
    Other(String),
}

impl CoreError {
    pub fn invalid(message: impl fmt::Display) -> Self {
        Self::Invalid(message.to_string())
    }

    pub fn unsupported(message: impl fmt::Display) -> Self {
        Self::Unsupported(message.to_string())
    }
}

pub type Result<T> = std::result::Result<T, CoreError>;
