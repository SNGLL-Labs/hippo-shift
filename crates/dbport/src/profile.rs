use std::collections::BTreeMap;

use forge_core::Result;
use serde::{Deserialize, Serialize};

/// A pinned PostgreSQL target. Version 19 is preview until its integration
/// matrix is verified; the UI must never silently select it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TargetDatabaseProfile {
    pub version: String,
    pub server_version_num_min: i64,
    pub server_version_num_max: i64,
    pub verified: bool,
    #[serde(default)]
    pub synthetic: bool,
    #[serde(default)]
    pub preview: bool,
    #[serde(default)]
    pub extensions: Vec<String>,
    #[serde(default)]
    pub features: Vec<String>,
    #[serde(default)]
    pub notes: Vec<String>,
}

pub const SUPPORTED_TARGETS: &[&str] = &["18", "19"];

/// Parses `server_version_num` from unaligned psql output
/// (`version<TAB>180002<TAB>UTF8`, tolerating the default `|` separator).
pub fn parse_server_version_num(output: &str) -> Option<i64> {
    for part in output.trim().split(['\t', '|']) {
        if let Ok(value) = part.trim().parse::<i64>()
            && (100000..=999999).contains(&value)
        {
            return Some(value);
        }
    }
    None
}

impl TargetDatabaseProfile {
    pub fn embedded(version: &str) -> Result<Self> {
        let text = match version {
            "18" => include_str!("../../../target-profiles/postgresql/18.toml"),
            "19" => include_str!("../../../target-profiles/postgresql/19.toml"),
            other => {
                return Err(forge_core::CoreError::Unsupported(format!(
                    "unsupported PostgreSQL target version {other}"
                )));
            }
        };
        let profile: Self = toml::from_str(text).map_err(|error| {
            forge_core::CoreError::Other(format!("invalid PostgreSQL profile: {error}"))
        })?;
        Ok(profile)
    }

    pub fn available() -> Result<Vec<Self>> {
        SUPPORTED_TARGETS
            .iter()
            .map(|version| Self::embedded(version))
            .collect()
    }

    pub fn supports_server_version(&self, server_version_num: i64) -> bool {
        (self.server_version_num_min..=self.server_version_num_max).contains(&server_version_num)
    }

    pub fn extension_available(&self, extension: &str) -> bool {
        self.extensions.iter().any(|item| item == extension)
    }

    pub fn extension_map(&self) -> BTreeMap<String, bool> {
        self.extensions
            .iter()
            .cloned()
            .map(|extension| (extension, true))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_stable_and_preview_profiles() {
        let stable = TargetDatabaseProfile::embedded("18").expect("18 profile");
        assert!(stable.verified);
        assert!(!stable.preview);
        assert!(stable.supports_server_version(180002));
        assert!(stable.extension_available("citext"));

        let preview = TargetDatabaseProfile::embedded("19").expect("19 profile");
        assert!(!preview.verified);
        assert!(preview.synthetic);
        assert!(preview.preview);
        assert!(preview.supports_server_version(190001));
    }

    #[test]
    fn parses_psql_server_version_num_with_tab_or_pipe_separators() {
        assert_eq!(
            parse_server_version_num("PostgreSQL 18.0 on x86_64\t180002\tUTF8"),
            Some(180002)
        );
        assert_eq!(
            parse_server_version_num("PostgreSQL 17.4 on x86_64|170004|UTF8"),
            Some(170004)
        );
        assert_eq!(parse_server_version_num("PostgreSQL 18.0"), None);
    }

    #[test]
    fn rejects_unknown_targets() {
        assert!(TargetDatabaseProfile::embedded("17").is_err());
        assert_eq!(
            TargetDatabaseProfile::available().expect("profiles").len(),
            2
        );
    }
}
