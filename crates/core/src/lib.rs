//! Domain types shared by every crate: identifiers, errors, task state machine,
//! secret redaction and application defaults.

#![forbid(unsafe_code)]

pub mod config;
pub mod domain;
pub mod error;
pub mod ids;
pub mod redact;
pub mod state;
pub mod time;

pub use error::{CoreError, Result};
