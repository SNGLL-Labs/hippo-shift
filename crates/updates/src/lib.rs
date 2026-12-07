//! Semantic-version comparison and update decisions.

#![forbid(unsafe_code)]

use semver::Version;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ReleaseCandidate {
    pub version: String,
    pub name: Option<String>,
    pub body: String,
    pub published_at: Option<String>,
    pub prerelease: bool,
    pub html_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UpdateDecision {
    pub installed: String,
    pub latest: Option<String>,
    pub available: bool,
    pub reason: String,
}

/// Normalizes tags such as `v1.2.3`, `1.2`, `1.2.3-beta.1` to a semver value.
pub fn parse_tag(raw: &str) -> Option<Version> {
    let trimmed = raw.trim().trim_start_matches(['v', 'V']);
    if trimmed.is_empty() {
        return None;
    }
    if Version::parse(trimmed).is_ok() {
        return Version::parse(trimmed).ok();
    }
    let parts: Vec<&str> = trimmed.split('-').collect();
    let core = parts[0];
    let dots = core.matches('.').count();
    let normalized = match dots {
        0 => format!("{core}.0.0"),
        1 => format!("{core}.0"),
        _ => core.to_string(),
    };
    let candidate = if parts.len() > 1 {
        format!("{normalized}-{}", parts[1..].join("-"))
    } else {
        normalized
    };
    Version::parse(&candidate).ok()
}

/// Stable releases are preferred by default. Prereleases only win when the
/// caller explicitly allows them and the version is actually newer.
pub fn decide(
    installed: &str,
    candidate: &ReleaseCandidate,
    allow_prerelease: bool,
) -> UpdateDecision {
    let installed_version = parse_tag(installed);
    let latest_version = parse_tag(&candidate.version);
    let (Some(installed_version), Some(latest_version)) =
        (installed_version.as_ref(), latest_version.as_ref())
    else {
        return UpdateDecision {
            installed: installed.to_string(),
            latest: Some(candidate.version.clone()),
            available: false,
            reason: "a version could not be parsed".to_string(),
        };
    };
    if candidate.prerelease && !allow_prerelease {
        return UpdateDecision {
            installed: installed_version.to_string(),
            latest: Some(latest_version.to_string()),
            available: false,
            reason: "the latest release is a prerelease and prereleases are disabled".to_string(),
        };
    }
    let available = latest_version > installed_version;
    UpdateDecision {
        installed: installed_version.to_string(),
        latest: Some(latest_version.to_string()),
        available,
        reason: if available {
            "a newer version is published".to_string()
        } else {
            "the installed version is current".to_string()
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(version: &str, prerelease: bool) -> ReleaseCandidate {
        ReleaseCandidate {
            version: version.into(),
            name: None,
            body: String::new(),
            published_at: None,
            prerelease,
            html_url: None,
        }
    }

    #[test]
    fn parses_common_tags() {
        assert_eq!(parse_tag("v1.2.3").unwrap().to_string(), "1.2.3");
        assert_eq!(parse_tag("1.2").unwrap().to_string(), "1.2.0");
        assert_eq!(parse_tag("1").unwrap().to_string(), "1.0.0");
        assert_eq!(
            parse_tag("v2.0.0-beta.1").unwrap().to_string(),
            "2.0.0-beta.1"
        );
        assert!(parse_tag("latest").is_none());
    }

    #[test]
    fn detects_newer_patch_minor_and_major() {
        assert!(decide("1.0.0", &release("v1.0.1", false), false).available);
        assert!(decide("1.0.0", &release("v1.1.0", false), false).available);
        assert!(decide("1.9.0", &release("v2.0.0", false), false).available);
        assert!(!decide("2.0.0", &release("v2.0.0", false), false).available);
        assert!(!decide("2.1.0", &release("v2.0.9", false), false).available);
    }

    #[test]
    fn prereleases_are_opt_in() {
        assert!(!decide("1.0.0", &release("v2.0.0-rc.1", true), false).available);
        assert!(decide("1.0.0", &release("v2.0.0-rc.1", true), true).available);
        assert!(!decide("2.0.0-rc.2", &release("v2.0.0-rc.1", true), true).available);
    }

    #[test]
    fn malformed_versions_never_update() {
        let decision = decide("0.1.0", &release("not-a-version", false), true);
        assert!(!decision.available);
        assert!(decision.reason.contains("could not be parsed"));
    }
}
