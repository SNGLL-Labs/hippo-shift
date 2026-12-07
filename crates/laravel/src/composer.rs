use std::{collections::BTreeMap, path::Path};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use forge_core::{CoreError, Result};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ComposerInfo {
    pub name: String,
    pub laravel_constraint: Option<String>,
    pub laravel_version: Option<String>,
    pub php_constraint: Option<String>,
    pub require: BTreeMap<String, String>,
    pub require_dev: BTreeMap<String, String>,
    pub scripts: Vec<String>,
    pub psr4: BTreeMap<String, String>,
    pub lock_package_count: usize,
}

impl ComposerInfo {
    /// Major version as an integer when a version or constraint is known.
    pub fn laravel_major(&self) -> Option<u64> {
        self.laravel_version
            .as_deref()
            .or(self.laravel_constraint.as_deref())
            .and_then(major_of)
    }

    pub fn has_package(&self, name: &str) -> bool {
        self.require.contains_key(name) || self.require_dev.contains_key(name)
    }
}

pub fn read_composer(root: &Path) -> Result<ComposerInfo> {
    let path = root.join("composer.json");
    let text = std::fs::read_to_string(&path).map_err(|error| {
        CoreError::Invalid(format!("{} is not readable: {error}", path.display()))
    })?;
    let json: Value = serde_json::from_str(&text)
        .map_err(|error| CoreError::Invalid(format!("composer.json is not valid JSON: {error}")))?;

    let require = string_map(&json, "require");
    let require_dev = string_map(&json, "require-dev");

    let laravel_constraint = require.get("laravel/framework").cloned();
    let php_constraint = require.get("php").cloned();

    let scripts = json
        .get("scripts")
        .and_then(Value::as_object)
        .map(|scripts| scripts.keys().cloned().collect())
        .unwrap_or_default();

    let psr4 = json
        .get("autoload")
        .and_then(|autoload| autoload.get("psr-4"))
        .and_then(Value::as_object)
        .map(|map| {
            map.iter()
                .filter_map(|(key, value)| {
                    value.as_str().map(|value| (key.clone(), value.to_string()))
                })
                .collect()
        })
        .unwrap_or_default();

    let (laravel_version, lock_package_count) = read_lock(root);

    let info = ComposerInfo {
        name: json
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("laravel/application")
            .to_string(),
        laravel_constraint,
        laravel_version,
        php_constraint,
        require,
        require_dev,
        scripts,
        psr4,
        lock_package_count,
    };

    if !info.has_package("laravel/framework") {
        return Err(CoreError::Invalid(
            "composer.json does not require laravel/framework; this is not a Laravel application"
                .into(),
        ));
    }

    Ok(info)
}

fn read_lock(root: &Path) -> (Option<String>, usize) {
    let Ok(text) = std::fs::read_to_string(root.join("composer.lock")) else {
        return (None, 0);
    };
    let Ok(json) = serde_json::from_str::<Value>(&text) else {
        return (None, 0);
    };

    let mut count = 0usize;
    let mut laravel_version = None;

    for key in ["packages", "packages-dev"] {
        if let Some(packages) = json.get(key).and_then(Value::as_array) {
            count += packages.len();
            for package in packages {
                if package.get("name").and_then(Value::as_str) == Some("laravel/framework") {
                    laravel_version = package
                        .get("version")
                        .and_then(Value::as_str)
                        .map(|version| version.trim_start_matches('v').to_string());
                }
            }
        }
    }

    (laravel_version, count)
}

fn string_map(json: &Value, key: &str) -> BTreeMap<String, String> {
    json.get(key)
        .and_then(Value::as_object)
        .map(|map| {
            map.iter()
                .filter_map(|(key, value)| {
                    value.as_str().map(|value| (key.clone(), value.to_string()))
                })
                .collect()
        })
        .unwrap_or_default()
}

pub fn major_of(version: &str) -> Option<u64> {
    let digits: String = version
        .trim_start_matches(|character: char| !character.is_ascii_digit())
        .chars()
        .take_while(|character| character.is_ascii_digit())
        .collect();
    if digits.is_empty() {
        None
    } else {
        digits.parse().ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_versions_from_lock_and_constraints() {
        let dir = tempfile::tempdir().expect("temp dir");
        std::fs::write(
            dir.path().join("composer.json"),
            r#"{
              "name": "acme/blog",
              "require": {
                "php": "^8.2",
                "laravel/framework": "^11.0"
              },
              "autoload": { "psr-4": { "App\\": "app/" } },
              "scripts": { "test": "phpunit" }
            }"#,
        )
        .expect("composer.json");
        std::fs::write(
            dir.path().join("composer.lock"),
            r#"{
              "packages": [
                { "name": "laravel/framework", "version": "v11.30.0" },
                { "name": "monolog/monolog", "version": "3.7.0" }
              ],
              "packages-dev": [ { "name": "phpunit/phpunit", "version": "11.0.0" } ]
            }"#,
        )
        .expect("composer.lock");

        let info = read_composer(dir.path()).expect("composer");
        assert_eq!(info.laravel_version.as_deref(), Some("11.30.0"));
        assert_eq!(info.laravel_constraint.as_deref(), Some("^11.0"));
        assert_eq!(info.php_constraint.as_deref(), Some("^8.2"));
        assert_eq!(info.laravel_major(), Some(11));
        assert_eq!(info.lock_package_count, 3);
        assert!(info.has_package("laravel/framework"));
    }

    #[test]
    fn rejects_non_laravel_projects() {
        let dir = tempfile::tempdir().expect("temp dir");
        std::fs::write(
            dir.path().join("composer.json"),
            r#"{ "require": { "symfony/console": "^7.0" } }"#,
        )
        .expect("composer.json");
        assert!(read_composer(dir.path()).is_err());
    }

    #[test]
    fn parses_majors_from_common_constraints() {
        assert_eq!(major_of("^11.0"), Some(11));
        assert_eq!(major_of("11.*"), Some(11));
        assert_eq!(major_of("v12.3.1"), Some(12));
        assert_eq!(major_of("dev-main"), None);
    }
}
