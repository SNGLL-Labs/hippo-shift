use serde::{Deserialize, Serialize};

use forge_core::Result;

use crate::{allowlist, profile::TargetProfile};

pub mod handler;
pub mod model;
pub mod request;
pub mod routes;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GeneratedFile {
    pub path: String,
    pub contents: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConversionDraft {
    pub source_path: String,
    pub target_files: Vec<GeneratedFile>,
    /// Explanations for the reviewer, never code comments.
    pub notes: Vec<String>,
    /// Reasons this draft needs a human before it may be approved.
    pub reasons: Vec<String>,
    pub status: String,
}

impl ConversionDraft {
    pub fn generated(
        source_path: impl Into<String>,
        target_files: Vec<GeneratedFile>,
        notes: Vec<String>,
        reasons: Vec<String>,
    ) -> Self {
        let status = if reasons.is_empty() {
            "generated"
        } else {
            "needs_review"
        };
        Self {
            source_path: source_path.into(),
            target_files,
            notes,
            reasons,
            status: status.to_string(),
        }
    }

    pub fn needs_review(source_path: impl Into<String>, reasons: Vec<String>) -> Self {
        Self {
            source_path: source_path.into(),
            target_files: Vec::new(),
            notes: Vec::new(),
            reasons,
            status: "needs_review".to_string(),
        }
    }

    pub fn is_review(&self) -> bool {
        self.status == "needs_review"
    }

    /// Every generated file must only use documented target APIs.
    pub fn check(&self, profile: &TargetProfile) -> Result<()> {
        for file in &self.target_files {
            allowlist::check_source(profile, &file.contents)?;
        }
        Ok(())
    }
}

pub use handler::convert as convert_handler;
pub use model::convert as convert_model;
pub use request::convert as convert_request;
pub use routes::convert as convert_routes;
pub mod config;

pub use config::convert as convert_config;
pub mod middleware;

pub use middleware::convert as convert_middleware;
pub mod events;

pub use events::{convert_events, convert_listeners};
pub mod jobs;

pub use jobs::convert as convert_jobs;
pub mod services;

pub use services::convert as convert_services;
pub mod notifications;

pub use notifications::convert as convert_notifications;
pub mod policies;

pub use policies::convert as convert_policies;
pub mod resources;

pub use resources::convert as convert_resources;
