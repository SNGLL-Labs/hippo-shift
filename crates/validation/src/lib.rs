//! Validation that never equates "compiles" with "migrated": compile, static
//! analysis, tests and HTTP behaviour comparison are separate levels.

#![forbid(unsafe_code)]

pub mod api;
pub mod compare;
pub mod compile;
pub mod evidence;
pub mod levels;
pub mod security;

pub use api::{ApiCompatibilityReport, ContractRoute, check as check_api, generated_routes};
pub use compare::{Comparison, Difference, Normalization, NormalizedResponse, compare};
pub use compile::{CompileReport, run_cargo};
pub use evidence::{EvidenceEntry, GateReport, LEVEL_NAMES, gate};
pub use levels::Level;
pub use security::{SecurityFinding, SecurityReport, scan as scan_security};
