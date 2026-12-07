//! SQLite persistence. All timestamps are RFC 3339 UTC strings and every
//! identifier is a ULID, so ordering is stable across restarts.

#![forbid(unsafe_code)]

pub mod db;
pub mod models;

pub use db::Db;
