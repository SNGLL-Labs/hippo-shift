use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use forge_core::{CoreError, Result};

/// The pinned description of what the generated code may use. Parsed from
/// `target-profiles/<crate>/<version>.toml`; never inferred at runtime.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TargetProfile {
    #[serde(rename = "crate")]
    pub crate_name: String,
    pub version: String,
    pub version_req: String,
    pub rust_min: String,
    pub imports: BTreeMap<String, String>,
    pub types: BTreeMap<String, String>,
    pub api_allowlist: Vec<String>,
    pub unsupported: Vec<String>,
    pub notes: Vec<String>,
    #[serde(default)]
    pub synthetic: bool,
    #[serde(default = "default_verified")]
    pub verified: bool,
}

fn default_verified() -> bool {
    true
}

pub const SUPPORTED_VERSIONS: &[&str] = &["0.2.0", "0.3.0", "0.4.0", "0.5.0", "0.6.0", "0.7.0"];

impl TargetProfile {
    pub fn embedded() -> Result<Self> {
        Self::embedded_for("0.7.0")
    }

    pub fn embedded_for(version: &str) -> Result<Self> {
        let text = match version {
            "0.2.0" => include_str!("../../../target-profiles/laravel-rust/0.2.0.toml"),
            "0.3.0" => include_str!("../../../target-profiles/laravel-rust/0.3.0.toml"),
            "0.4.0" => include_str!("../../../target-profiles/laravel-rust/0.4.0.toml"),
            "0.5.0" => include_str!("../../../target-profiles/laravel-rust/0.5.0.toml"),
            "0.6.0" => include_str!("../../../target-profiles/laravel-rust/0.6.0.toml"),
            "0.7.0" => include_str!("../../../target-profiles/laravel-rust/0.7.0.toml"),
            other => {
                return Err(CoreError::Unsupported(format!(
                    "unknown laravel-rust target profile {other}"
                )));
            }
        };
        let profile: Self = toml::from_str(text)
            .map_err(|error| CoreError::Other(format!("invalid target profile: {error}")))?;
        Ok(profile)
    }

    pub fn available() -> Result<Vec<Self>> {
        SUPPORTED_VERSIONS
            .iter()
            .map(|version| Self::embedded_for(version))
            .collect()
    }

    /// True when `path` is the allowlisted API or one of its members.
    pub fn allows(&self, path: &str) -> bool {
        self.api_allowlist.iter().any(|entry| {
            path == entry
                || path
                    .strip_prefix(entry)
                    .is_some_and(|rest| rest.starts_with("::"))
        })
    }

    pub fn type_for(&self, column_kind: &str) -> Option<&str> {
        self.types.get(column_kind).map(String::as_str)
    }

    pub fn import_for(&self, key: &str) -> Option<&str> {
        self.imports.get(key).map(String::as_str)
    }

    pub fn is_supported_version(&self, detected: &str) -> bool {
        detected == self.version
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_the_pinned_profile() {
        let profile = TargetProfile::embedded().expect("profile");
        assert_eq!(profile.crate_name, "laravel-rust");
        assert_eq!(profile.version, "0.7.0");
        assert_eq!(profile.version_req, "=0.7.0");
        assert!(profile.synthetic);
        assert!(!profile.verified);
        assert!(profile.type_for("bigInteger").is_some());
        assert!(profile.import_for("model").is_some());
    }

    #[test]
    fn allowlist_matches_members_but_not_lookalikes() {
        let profile = TargetProfile::embedded().expect("profile");
        assert!(profile.allows("laravel::model::model"));
        assert!(profile.allows("laravel::model::BelongsTo"));
        assert!(profile.allows("laravel::prelude"));
        assert!(!profile.allows("laravel::model::magic"));
        assert!(!profile.allows("laravel::modelx::model"));
        assert!(!profile.allows("tokio::spawn"));
    }

    #[test]
    fn loads_synthetic_0_3_0_without_claiming_verification() {
        let profile = TargetProfile::embedded_for("0.3.0").expect("profile");
        assert_eq!(profile.version, "0.3.0");
        assert!(profile.synthetic);
        assert!(!profile.verified);
        assert_eq!(TargetProfile::available().expect("profiles").len(), 6);
        for version in ["0.4.0", "0.5.0", "0.6.0", "0.7.0"] {
            let profile = TargetProfile::embedded_for(version).expect("profile");
            assert_eq!(profile.version, version);
            assert_eq!(profile.version_req, format!("={version}"));
            assert!(profile.synthetic);
            assert!(!profile.verified);
        }
    }

    #[test]
    fn rejects_other_crate_versions() {
        let profile = TargetProfile::embedded().expect("profile");
        assert!(profile.is_supported_version("0.7.0"));
        assert!(!profile.is_supported_version("0.2.0"));
        assert!(!profile.is_supported_version("0.8.0"));
    }
}
