use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

use ignore::WalkBuilder;
use serde::{Deserialize, Serialize};

use forge_core::Result;
use forge_platform::fsx::{HashOptions, hash_tree};

use crate::composer::ComposerInfo;

pub const SKIP_DIRS: &[&str] = &[
    ".git",
    "vendor",
    "node_modules",
    "storage",
    "target",
    "dist",
    ".idea",
    ".vscode",
    ".phpunit.cache",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CategoryCount {
    pub category: String,
    pub count: usize,
    pub files: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectScan {
    pub name: String,
    pub root: String,
    pub laravel_version: Option<String>,
    pub laravel_constraint: Option<String>,
    pub php_constraint: Option<String>,
    pub is_git: bool,
    pub file_count: usize,
    pub total_bytes: u64,
    pub tree_hash: String,
    pub categories: Vec<CategoryCount>,
    pub excluded: Vec<String>,
    pub warnings: Vec<String>,
}

pub fn walk_files(root: &Path) -> Result<Vec<PathBuf>> {
    let skip = SKIP_DIRS.to_vec();
    let walker = WalkBuilder::new(root)
        .hidden(false)
        .git_ignore(false)
        .git_global(false)
        .git_exclude(false)
        .parents(false)
        .filter_entry(move |entry| {
            entry
                .file_name()
                .to_str()
                .map(|name| !skip.contains(&name))
                .unwrap_or(true)
        })
        .build();

    let mut files = Vec::new();
    for entry in walker {
        let entry = match entry {
            Ok(entry) => entry,
            Err(_) => continue,
        };
        if !entry
            .file_type()
            .map(|kind| kind.is_file())
            .unwrap_or(false)
        {
            continue;
        }
        if let Ok(relative) = entry.path().strip_prefix(root) {
            files.push(relative.to_path_buf());
        }
    }
    files.sort();
    Ok(files)
}

pub fn read_text(root: &Path, relative: &Path) -> Result<Option<String>> {
    let path = root.join(relative);
    let metadata = match std::fs::metadata(&path) {
        Ok(metadata) => metadata,
        Err(_) => return Ok(None),
    };
    if metadata.len() > 1_048_576 {
        return Ok(None);
    }
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(_) => return Ok(None),
    };
    Ok(Some(String::from_utf8_lossy(&bytes).into_owned()))
}

pub fn category_of(relative: &str) -> &'static str {
    let path = relative.replace('\\', "/");
    let path = path.as_str();
    if path.starts_with("app/Http/Controllers/") {
        "controllers"
    } else if path.starts_with("app/Models/") {
        "models"
    } else if path.starts_with("app/Services/") {
        "services"
    } else if path.starts_with("app/Actions/") {
        "actions"
    } else if path.starts_with("app/Http/Middleware/") {
        "middleware"
    } else if path.starts_with("app/Jobs/") {
        "jobs"
    } else if path.starts_with("app/Events/") {
        "events"
    } else if path.starts_with("app/Listeners/") {
        "listeners"
    } else if path.starts_with("app/Policies/") {
        "policies"
    } else if path.starts_with("app/Notifications/") {
        "notifications"
    } else if path.starts_with("app/Http/Requests/") {
        "requests"
    } else if path.starts_with("app/Http/Resources/") {
        "resources"
    } else if path.starts_with("app/Http/") {
        "http"
    } else if path.starts_with("app/") {
        "app"
    } else if path.starts_with("database/migrations/") {
        "migrations"
    } else if path.starts_with("database/seeders/") {
        "seeders"
    } else if path.starts_with("database/factories/") {
        "factories"
    } else if path.starts_with("config/") {
        "config"
    } else if path.starts_with("routes/") {
        "routes"
    } else if path.starts_with("tests/") {
        "tests"
    } else if path.starts_with("resources/views/") {
        "views"
    } else if path.starts_with("resources/") {
        "frontend"
    } else {
        "other"
    }
}

pub fn scan_project(root: &Path, composer: &ComposerInfo, is_git: bool) -> Result<ProjectScan> {
    let files = walk_files(root)?;
    let mut categories: BTreeMap<&'static str, Vec<String>> = BTreeMap::new();
    let mut total_bytes = 0u64;

    for relative in &files {
        let relative_text = relative.to_string_lossy().replace('\\', "/");
        if let Ok(metadata) = std::fs::metadata(root.join(relative)) {
            total_bytes += metadata.len();
        }
        if relative_text.ends_with(".php")
            || relative_text.ends_with(".blade.php")
            || relative_text.ends_with(".json")
            || relative_text.ends_with(".env.example")
        {
            categories
                .entry(category_of(&relative_text))
                .or_default()
                .push(relative_text);
        }
    }

    let mut warnings = Vec::new();
    if !root.join("app").exists() {
        warnings.push("no app/ directory found".to_string());
    }
    if !root.join("routes").exists() {
        warnings.push("no routes/ directory found".to_string());
    }
    if composer.laravel_version.is_none() {
        warnings.push(
            "composer.lock is missing or does not pin laravel/framework; version detection uses the constraint"
                .to_string(),
        );
    }

    let tree = hash_tree(root, &HashOptions::default())?;

    Ok(ProjectScan {
        name: composer.name.clone(),
        root: root.to_string_lossy().to_string(),
        laravel_version: composer.laravel_version.clone(),
        laravel_constraint: composer.laravel_constraint.clone(),
        php_constraint: composer.php_constraint.clone(),
        is_git,
        file_count: files.len(),
        total_bytes,
        tree_hash: tree.combined,
        categories: categories
            .into_iter()
            .map(|(category, files)| CategoryCount {
                category: category.to_string(),
                count: files.len(),
                files,
            })
            .collect(),
        excluded: SKIP_DIRS.iter().map(ToString::to_string).collect(),
        warnings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn composer() -> ComposerInfo {
        ComposerInfo {
            name: "acme/blog".into(),
            laravel_constraint: Some("^11.0".into()),
            laravel_version: Some("11.30.0".into()),
            php_constraint: Some("^8.2".into()),
            ..ComposerInfo::default()
        }
    }

    #[test]
    fn classifies_laravel_paths() {
        assert_eq!(
            category_of("app/Http/Controllers/PostController.php"),
            "controllers"
        );
        assert_eq!(category_of("app/Models/Post.php"), "models");
        assert_eq!(
            category_of("app/Http/Requests/StorePostRequest.php"),
            "requests"
        );
        assert_eq!(
            category_of("database/migrations/2024_01_01_create_posts.php"),
            "migrations"
        );
        assert_eq!(category_of("routes/api.php"), "routes");
        assert_eq!(category_of("README.md"), "other");
    }

    #[test]
    fn scans_and_hashes_without_leaving_the_root() {
        let dir = tempfile::tempdir().expect("temp dir");
        std::fs::create_dir_all(dir.path().join("app/Models")).expect("dirs");
        std::fs::write(
            dir.path().join("app/Models/Post.php"),
            "<?php class Post {}",
        )
        .expect("write");
        std::fs::create_dir_all(dir.path().join("vendor/pkg")).expect("dirs");
        std::fs::write(dir.path().join("vendor/pkg/x.php"), "<?php").expect("write");

        let scan = scan_project(dir.path(), &composer(), true).expect("scan");
        assert!(
            scan.categories
                .iter()
                .any(|entry| entry.category == "models")
        );
        assert!(!scan.excluded.is_empty());
        assert_eq!(scan.laravel_version.as_deref(), Some("11.30.0"));
    }
}
