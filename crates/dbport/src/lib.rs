//! Database portability analysis for MySQL-backed Laravel applications.
//!
//! This crate is deliberately read-only during analysis. It turns a Laravel
//! project into a deterministic PostgreSQL migration IR, findings and plan.

#![forbid(unsafe_code)]

pub mod analysis;
pub mod codegen;
pub mod data;
pub mod ddl;
pub mod ir;
pub mod mysql;
pub mod plan;
pub mod profile;
pub mod verify;

pub use analysis::{analyze, analyze_with_catalog};
pub use codegen::{ArtifactBundle, build_artifacts};
pub use data::truncate_all_script;
pub use ddl::{generate_schema, target_index_name};
pub use ir::{
    AnalysisSummary, DatabaseAnalysis, DatabaseColumn, DatabaseFinding, DatabaseObject,
    PackageChange,
};
pub use mysql::{SourceCatalog, SourceColumn, SourceTable};
pub use plan::{DatabasePlanDraft, DatabasePlanPhase, DatabasePlanTask, build_plan};
pub use profile::{SUPPORTED_TARGETS, TargetDatabaseProfile, parse_server_version_num};
pub use verify::{CanonicalHasher, canonical_hash, source_json_query, target_json_query};
