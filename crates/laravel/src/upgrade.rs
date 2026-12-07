use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use forge_core::{CoreError, Result};
use forge_platform::fsx::atomic_write;

use crate::composer::ComposerInfo;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ComposerChange {
    pub package: String,
    pub from: Option<String>,
    pub to: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpgradeStep {
    pub from: String,
    pub to: String,
    pub guide: String,
    pub notes: Vec<String>,
    pub changes: Vec<ComposerChange>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpgradePlan {
    pub current: Option<String>,
    pub target: String,
    pub steps: Vec<UpgradeStep>,
    pub blocked: Vec<String>,
}

pub const TARGET_MAJOR: u64 = 13;

/// Laravel upgrades are stepwise: 10 → 11 → 12 → 13. A version jump is never
/// planned as a single step.
pub fn plan_upgrade(composer: &ComposerInfo) -> UpgradePlan {
    let current = composer.laravel_major();

    let Some(current_major) = current else {
        return UpgradePlan {
            current: None,
            target: format!("{TARGET_MAJOR}.x"),
            steps: Vec::new(),
            blocked: vec![
                "could not determine the Laravel major version from composer.json or composer.lock"
                    .to_string(),
            ],
        };
    };

    if current_major > TARGET_MAJOR {
        return UpgradePlan {
            current: Some(format!("{current_major}.x")),
            target: format!("{TARGET_MAJOR}.x"),
            steps: Vec::new(),
            blocked: vec![format!(
                "project already targets Laravel {current_major}.x, newer than the supported target {TARGET_MAJOR}.x"
            )],
        };
    }

    if current_major < 10 {
        return UpgradePlan {
            current: Some(format!("{current_major}.x")),
            target: format!("{TARGET_MAJOR}.x"),
            steps: Vec::new(),
            blocked: vec![
                "automatic upgrades start at Laravel 10; upgrade older projects manually first"
                    .to_string(),
            ],
        };
    }

    let mut steps = Vec::new();
    let mut laravel_from = composer.laravel_constraint.clone();
    let mut php_from = composer.php_constraint.clone();
    for target in (current_major + 1)..=TARGET_MAJOR {
        let laravel_to = format!("^{target}.0");
        let php_to = php_constraint_for(target).to_string();
        steps.push(UpgradeStep {
            from: format!("{}.x", target - 1),
            to: format!("{target}.x"),
            guide: format!("https://laravel.com/docs/{target}.x/upgrade"),
            notes: notes_for(target),
            changes: vec![
                ComposerChange {
                    package: "laravel/framework".to_string(),
                    from: laravel_from.clone(),
                    to: laravel_to.clone(),
                },
                ComposerChange {
                    package: "php".to_string(),
                    from: php_from.clone(),
                    to: php_to.clone(),
                },
            ],
        });
        laravel_from = Some(laravel_to);
        php_from = Some(php_to);
    }

    UpgradePlan {
        current: Some(format!("{current_major}.x")),
        target: format!("{TARGET_MAJOR}.x"),
        steps,
        blocked: Vec::new(),
    }
}

fn php_constraint_for(major: u64) -> &'static str {
    if major >= 13 { "^8.3" } else { "^8.2" }
}

fn notes_for(major: u64) -> Vec<String> {
    match major {
        12 => vec![
            "Laravel 12 keeps the Laravel 11 application structure; review the official upgrade guide for changed defaults.".to_string(),
            "Run the project test suite after composer update before moving to the next step.".to_string(),
        ],
        13 => vec![
            "Laravel 13 requires PHP 8.3+ and documents Eloquent attributes as the default model configuration.".to_string(),
            "Review removed APIs and middleware changes in the official upgrade guide before converting to Rust.".to_string(),
        ],
        _ => vec!["Review the official upgrade guide before proceeding.".to_string()],
    }
}

/// Rewrites only the two constraints a step owns, preserving every other
/// composer.json key. Returns a human-readable list of changes.
pub fn apply_step(root: &Path, step: &UpgradeStep) -> Result<Vec<String>> {
    let path = root.join("composer.json");
    let text = std::fs::read_to_string(&path)
        .map_err(|error| CoreError::Invalid(format!("cannot read composer.json: {error}")))?;
    let mut json: Value = serde_json::from_str(&text)
        .map_err(|error| CoreError::Invalid(format!("composer.json is not valid JSON: {error}")))?;

    let require = json
        .get_mut("require")
        .and_then(Value::as_object_mut)
        .ok_or_else(|| CoreError::Invalid("composer.json has no require object".into()))?;

    let mut applied = Vec::new();
    for change in &step.changes {
        if change.package == "php" {
            require.insert("php".to_string(), json!(change.to));
            applied.push(format!(
                "php: {} -> {}",
                change.from.clone().unwrap_or_else(|| "unset".into()),
                change.to
            ));
        } else {
            require.insert(change.package.clone(), json!(change.to));
            applied.push(format!(
                "{}: {} -> {}",
                change.package,
                change.from.clone().unwrap_or_else(|| "unset".into()),
                change.to
            ));
        }
    }

    let mut rendered = serde_json::to_string_pretty(&json)
        .map_err(|error| CoreError::Other(format!("serializing composer.json: {error}")))?;
    rendered.push('\n');
    atomic_write(&path, rendered.as_bytes())?;

    Ok(applied)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn composer(major: u64) -> ComposerInfo {
        ComposerInfo {
            name: "acme/blog".into(),
            laravel_constraint: Some(format!("^{major}.0")),
            laravel_version: Some(format!("{major}.1.0")),
            php_constraint: Some("^8.2".into()),
            ..ComposerInfo::default()
        }
    }

    #[test]
    fn plans_stepwise_from_laravel_11() {
        let plan = plan_upgrade(&composer(11));
        assert!(plan.blocked.is_empty());
        assert_eq!(plan.steps.len(), 2);
        assert_eq!(plan.steps[0].from, "11.x");
        assert_eq!(plan.steps[0].to, "12.x");
        assert_eq!(plan.steps[1].to, "13.x");
        assert_eq!(plan.steps[1].changes[0].to, "^13.0");
        assert_eq!(plan.steps[1].changes[0].from.as_deref(), Some("^12.0"));
        assert_eq!(plan.steps[1].changes[1].from.as_deref(), Some("^8.2"));
        assert_eq!(plan.steps[1].changes[1].to, "^8.3");
    }

    #[test]
    fn plans_three_steps_from_laravel_10() {
        let plan = plan_upgrade(&composer(10));
        assert_eq!(plan.steps.len(), 3);
        assert_eq!(plan.steps[0].to, "11.x");
    }

    #[test]
    fn a_laravel_13_project_needs_no_steps() {
        let plan = plan_upgrade(&composer(13));
        assert!(plan.blocked.is_empty());
        assert!(plan.steps.is_empty());
    }

    #[test]
    fn blocks_unknown_and_too_new_versions() {
        let unknown = plan_upgrade(&ComposerInfo::default());
        assert!(!unknown.blocked.is_empty());

        let too_new = plan_upgrade(&composer(14));
        assert!(!too_new.blocked.is_empty());
    }

    #[test]
    fn applies_only_the_owned_constraints() {
        let dir = tempfile::tempdir().expect("temp dir");
        std::fs::write(
            dir.path().join("composer.json"),
            r#"{
              "name": "acme/blog",
              "require": { "php": "^8.2", "laravel/framework": "^11.0", "monolog/monolog": "^3.0" },
              "scripts": { "test": "phpunit" }
            }"#,
        )
        .expect("composer");

        let plan = plan_upgrade(&composer(11));
        let applied = apply_step(dir.path(), &plan.steps[0]).expect("apply");
        assert_eq!(applied.len(), 2);

        let text = std::fs::read_to_string(dir.path().join("composer.json")).expect("read");
        let json: Value = serde_json::from_str(&text).expect("json");
        assert_eq!(json["require"]["laravel/framework"], "^12.0");
        assert_eq!(json["require"]["monolog/monolog"], "^3.0");
        assert_eq!(json["scripts"]["test"], "phpunit");
    }
}
