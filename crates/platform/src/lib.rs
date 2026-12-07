//! Host integration: process execution without a shell, path containment,
//! git operations, filesystem hashing and the sandbox abstraction.

#![forbid(unsafe_code)]

pub mod fsx;
pub mod git;
pub mod paths;
pub mod process;
pub mod sandbox;

pub use paths::{AppPaths, ensure_within};
pub use process::{CommandSpec, ProcessOutput, find_executable, run, strip_ansi};
