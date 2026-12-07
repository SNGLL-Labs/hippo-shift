//! Read-only Laravel project understanding: Composer metadata, structural scan,
//! PHP extraction, dependency graph, risk detection and the stepwise PHP upgrade
//! plan.

#![forbid(unsafe_code)]

pub mod analyze;
pub mod composer;
pub mod extract;
pub mod graph;
pub mod scanner;
pub mod upgrade;

pub use analyze::{ProjectAnalysis, Risk, analyze};
pub use composer::{ComposerInfo, read_composer};
pub use extract::{FormRequestInfo, MigrationInfo, ModelInfo, RouteInfo};
pub use graph::DependencyGraph;
pub use scanner::{CategoryCount, ProjectScan, scan_project};
pub use upgrade::{ComposerChange, UpgradePlan, UpgradeStep, apply_step, plan_upgrade};
