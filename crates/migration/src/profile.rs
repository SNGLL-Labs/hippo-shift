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
}

impl TargetProfile {
    pub fn embedded() -> Result<Self> {
        let text = include_str!("../../../target-profiles/laravel-rust/0.2.0.toml");
        toml::from_str(text)
            .map_err(|error| CoreError::Other(format!("invalid target profile: {error}")))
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
        assert_eq!(profile.version, "0.2.0");
        assert_eq!(profile.version_req, "=0.2.0");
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
    fn rejects_other_crate_versions() {
        let profile = TargetProfile::embedded().expect("profile");
        assert!(profile.is_supported_version("0.2.0"));
        assert!(!profile.is_supported_version("0.3.0"));
    }
}
