//! Detection and installation planning for every external tool the product
//! needs, with platform-specific methods and no implicit execution.

#![forbid(unsafe_code)]

pub mod detect;
pub mod install;
pub mod spec;
pub mod version;

pub use detect::{ToolReport, detect, detect_all, detect_with_override};
pub use install::{InstallPlan, current_platform, install_plan};
pub use spec::{ToolId, ToolSpec, registry};
pub use version::Version;
