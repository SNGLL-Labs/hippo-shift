//! Everything that turns an analysis into a plan and a plan into Rust:
//! versioned target profile, deterministic converters, API allowlist checking,
//! the 16-phase planner and the plan-refinement chat.

#![forbid(unsafe_code)]

pub mod allowlist;
pub mod chat;
pub mod convert;
pub mod planner;
pub mod profile;
pub mod scaffold;
pub mod util;

pub use allowlist::{check_source, validate_paths};
pub use chat::{PlanPatch, refine_plan};
pub use convert::{
    ConversionDraft, GeneratedFile, convert_config, convert_events, convert_handler, convert_jobs,
    convert_listeners, convert_middleware, convert_model, convert_notifications, convert_policies,
    convert_request, convert_resources, convert_routes, convert_services,
};
pub use planner::{PlanDraft, PlanPhase, PlanTask, build_plan};
pub use profile::TargetProfile;
