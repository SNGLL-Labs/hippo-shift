//! Plugin manifest contract. Execution is intentionally not implemented here:
//! a plugin is a declared, reviewable capability boundary, not arbitrary code
//! loaded into the studio process.

#![forbid(unsafe_code)]

use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};

use forge_core::{CoreError, Result};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PluginManifest {
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub kind: String,
    #[serde(default)]
    pub entry: Option<String>,
    #[serde(default)]
    pub capabilities: Vec<String>,
    #[serde(default)]
    pub permissions: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginEntry {
    pub manifest: PluginManifest,
    pub path: String,
    pub valid: bool,
    pub errors: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginReport {
    pub plugins: Vec<PluginEntry>,
    pub errors: Vec<String>,
    pub summary: String,
}

const KINDS: [&str; 4] = ["converter", "validator", "reporter", "service"];
const PERMISSIONS: [&str; 5] = [
    "read_project",
    "write_target",
    "run_command",
    "network",
    "read_skills",
];

pub fn discover(root: &Path) -> Result<PluginReport> {
    if !root.is_dir() {
        return Err(CoreError::Invalid(format!(
            "plugin directory {} does not exist",
            root.display()
        )));
    }
    let mut entries = Vec::new();
    let mut errors = Vec::new();
    let mut ids = BTreeSet::new();

    for child in fs::read_dir(root)
        .map_err(|error| CoreError::Other(format!("reading {}: {error}", root.display())))?
        .flatten()
    {
        let path = child.path();
        if !path.is_dir() {
            continue;
        }
        let manifest_path = path.join("plugin.json");
        if !manifest_path.is_file() {
            continue;
        }
        let relative = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        match load_manifest(&manifest_path) {
            Ok(mut manifest) => {
                let mut entry_errors = validate(&manifest, &path);
                if !ids.insert(manifest.id.clone()) {
                    entry_errors.push(format!("duplicate plugin id: {}", manifest.id));
                }
                manifest.capabilities.sort();
                manifest.permissions.sort();
                let valid = entry_errors.is_empty();
                entries.push(PluginEntry {
                    manifest,
                    path: relative,
                    valid,
                    errors: entry_errors,
                });
            }
            Err(error) => errors.push(format!("{relative}: {error}")),
        }
    }

    entries.sort_by(|left, right| left.manifest.id.cmp(&right.manifest.id));
    let valid = entries.iter().filter(|entry| entry.valid).count();
    let summary = if entries.is_empty() && errors.is_empty() {
        "no plugin manifests found".to_string()
    } else {
        format!(
            "{valid} valid of {} manifests; {} parse errors",
            entries.len(),
            errors.len()
        )
    };
    Ok(PluginReport {
        plugins: entries,
        errors,
        summary,
    })
}

fn load_manifest(path: &Path) -> std::result::Result<PluginManifest, String> {
    let text = fs::read_to_string(path).map_err(|error| format!("reading plugin.json: {error}"))?;
    serde_json::from_str(&text).map_err(|error| format!("invalid plugin.json: {error}"))
}

fn validate(manifest: &PluginManifest, directory: &Path) -> Vec<String> {
    let mut errors = Vec::new();
    if !valid_id(&manifest.id) {
        errors.push("id must contain only lowercase letters, digits, dots and hyphens".into());
    }
    if manifest.name.trim().is_empty() {
        errors.push("name is required".into());
    }
    if !valid_version(&manifest.version) {
        errors.push("version must use MAJOR.MINOR.PATCH".into());
    }
    if !KINDS.contains(&manifest.kind.as_str()) {
        errors.push(format!("kind must be one of: {}", KINDS.join(", ")));
    }
    if manifest.description.trim().is_empty() {
        errors.push("description is required".into());
    }
    if manifest.capabilities.is_empty() {
        errors.push("at least one capability is required".into());
    }
    for permission in &manifest.permissions {
        if !PERMISSIONS.contains(&permission.as_str()) {
            errors.push(format!("unknown permission: {permission}"));
        }
    }
    if let Some(entry) = &manifest.entry {
        let entry_path = PathBuf::from(entry);
        if entry_path.is_absolute()
            || entry_path
                .components()
                .any(|component| matches!(component, std::path::Component::ParentDir))
        {
            errors.push("entry must be a relative path inside the plugin directory".into());
        } else if !directory.join(entry_path).is_file() {
            errors.push(format!("entry file does not exist: {entry}"));
        }
    }
    errors
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'.' | b'-')
        })
}

fn valid_version(version: &str) -> bool {
    let parts: Vec<&str> = version.split('.').collect();
    parts.len() == 3
        && parts
            .iter()
            .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn validates_a_plugin_manifest() {
        let dir = tempfile::tempdir().expect("temp");
        let plugin = dir.path().join("pdf");
        std::fs::create_dir_all(&plugin).expect("dir");
        std::fs::write(plugin.join("index.js"), "").expect("entry");
        std::fs::write(
            plugin.join("plugin.json"),
            serde_json::to_string(&json!({
                "id": "acme.pdf",
                "name": "PDF report",
                "version": "1.0.0",
                "description": "Adds a PDF renderer",
                "kind": "reporter",
                "entry": "index.js",
                "capabilities": ["report.pdf"],
                "permissions": ["read_project"]
            }))
            .unwrap(),
        )
        .expect("manifest");
        let report = discover(dir.path()).expect("discover");
        assert_eq!(report.plugins.len(), 1);
        assert!(report.plugins[0].valid);
    }

    #[test]
    fn rejects_unknown_permission_and_traversal() {
        let dir = tempfile::tempdir().expect("temp");
        let plugin = dir.path().join("bad");
        std::fs::create_dir_all(&plugin).expect("dir");
        std::fs::write(
            plugin.join("plugin.json"),
            serde_json::to_string(&json!({
                "id": "Bad Plugin",
                "name": "Bad",
                "version": "1",
                "description": "bad",
                "kind": "unknown",
                "entry": "../escape.js",
                "capabilities": [],
                "permissions": ["root"]
            }))
            .unwrap(),
        )
        .expect("manifest");
        let report = discover(dir.path()).expect("discover");
        assert!(!report.plugins[0].valid);
        assert!(report.plugins[0].errors.len() >= 4);
    }

    #[test]
    fn duplicate_ids_are_reported() {
        let dir = tempfile::tempdir().expect("temp");
        for name in ["a", "b"] {
            let plugin = dir.path().join(name);
            std::fs::create_dir_all(&plugin).expect("dir");
            std::fs::write(
                plugin.join("plugin.json"),
                serde_json::to_string(&json!({
                    "id": "same.plugin",
                    "name": "Same",
                    "version": "1.0.0",
                    "description": "same",
                    "kind": "validator",
                    "capabilities": ["validate"],
                    "permissions": []
                }))
                .unwrap(),
            )
            .expect("manifest");
        }
        let report = discover(dir.path()).expect("discover");
        assert!(report.plugins.iter().any(|entry| !entry.valid));
    }
}
