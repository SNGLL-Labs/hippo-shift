use std::sync::LazyLock;

use regex::Regex;

use forge_core::CoreError;

static VERSION: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(\d+)\.(\d+)(?:\.(\d+))?").expect("valid version pattern"));

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version {
    parts: Vec<u64>,
}

impl Version {
    pub fn parse(text: &str) -> Option<Self> {
        let captures = VERSION.captures(text)?;
        let major = captures.get(1)?.as_str().parse::<u64>().ok()?;
        let minor = captures.get(2)?.as_str().parse::<u64>().ok()?;
        let patch = captures
            .get(3)
            .and_then(|value| value.as_str().parse::<u64>().ok())
            .unwrap_or(0);
        Some(Self {
            parts: vec![major, minor, patch],
        })
    }

    pub fn major(&self) -> u64 {
        self.parts.first().copied().unwrap_or(0)
    }

    pub fn minor(&self) -> u64 {
        self.parts.get(1).copied().unwrap_or(0)
    }

    pub fn patch(&self) -> u64 {
        self.parts.get(2).copied().unwrap_or(0)
    }

    pub fn to_string_with_patch(&self) -> String {
        format!("{}.{}.{}", self.major(), self.minor(), self.patch())
    }
}

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.to_string_with_patch())
    }
}

impl std::str::FromStr for Version {
    type Err = CoreError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        Version::parse(text).ok_or_else(|| CoreError::Invalid(format!("not a version: {text}")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_common_version_banners() {
        assert_eq!(
            Version::parse("PHP 8.3.12 (cli) (built: Nov 2026)").expect("php"),
            Version::parse("8.3.12").expect("plain")
        );
        assert_eq!(
            Version::parse("git version 2.43.0.windows.1").expect("git"),
            Version::parse("2.43.0").expect("plain")
        );
        assert_eq!(
            Version::parse("cargo 1.99.0-nightly").expect("cargo"),
            Version::parse("1.99.0").expect("plain")
        );
    }

    #[test]
    fn orders_numerically_not_lexically() {
        let newer = Version::parse("1.10.0").expect("newer");
        let older = Version::parse("1.9.9").expect("older");
        assert!(newer > older);
    }

    #[test]
    fn rejects_text_without_a_version() {
        assert!(Version::parse("command not found").is_none());
    }
}
