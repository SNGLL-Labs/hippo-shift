use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    sync::LazyLock,
};

use forge_core::{CoreError, Result};
use regex::Regex;
use serde::{Deserialize, Serialize};

static ROUTE_CALL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"route\.(get|post|put|patch|delete|options|any)\(\s*"([^"]+)""#)
        .expect("route regex")
});
static AXUM_ROUTE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"\.route\(\s*"([^"]+)"\s*,\s*(get|post|put|patch|delete|options|any)\s*\("#)
        .expect("axum route regex")
});

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ContractRoute {
    pub method: String,
    pub path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiCompatibilityReport {
    pub passed: bool,
    pub expected: Vec<ContractRoute>,
    pub generated: Vec<ContractRoute>,
    pub missing: Vec<ContractRoute>,
    pub unexpected: Vec<ContractRoute>,
    pub summary: String,
}

/// Compares the analysed Laravel contract with routes compiled into the Rust
/// target. It checks method and path only; payload schemas remain level 7/8
/// evidence to be extended by contract tests.
pub fn check(root: &Path, expected: &[ContractRoute]) -> Result<ApiCompatibilityReport> {
    if !root.is_dir() {
        return Err(CoreError::Other(format!(
            "target directory {} does not exist",
            root.display()
        )));
    }

    let generated: BTreeSet<ContractRoute> = generated_routes(root)?.into_iter().collect();

    let expected: BTreeSet<ContractRoute> = expected
        .iter()
        .map(|route| ContractRoute {
            method: normalize_method(&route.method),
            path: normalize_expected_path(&route.path),
        })
        .collect();

    let missing: Vec<ContractRoute> = expected
        .iter()
        .filter(|route| !contains_route(&generated, route))
        .cloned()
        .collect();
    let unexpected: Vec<ContractRoute> = generated
        .iter()
        .filter(|route| !contains_route(&expected, route))
        .cloned()
        .collect();

    let passed = !expected.is_empty() && !generated.is_empty() && missing.is_empty();
    let summary = if expected.is_empty() {
        "no routes were found in the stored analysis".to_string()
    } else if generated.is_empty() {
        "no generated routes were found under src/routes".to_string()
    } else if passed {
        format!(
            "all {} analysed routes are present ({} generated routes)",
            expected.len(),
            generated.len()
        )
    } else {
        format!(
            "{} of {} analysed routes are missing",
            missing.len(),
            expected.len()
        )
    };

    Ok(ApiCompatibilityReport {
        passed,
        expected: expected.into_iter().collect(),
        generated: generated.into_iter().collect(),
        missing,
        unexpected,
        summary,
    })
}

/// Reads route calls from `src/routes` without running the comparison. Used by
/// other compatibility surfaces that need the generated contract.
pub fn generated_routes(root: &Path) -> Result<Vec<ContractRoute>> {
    if !root.is_dir() {
        return Err(CoreError::Other(format!(
            "target directory {} does not exist",
            root.display()
        )));
    }
    let mut generated = BTreeSet::new();
    for file in route_files(root)? {
        let text = fs::read_to_string(&file)
            .map_err(|error| CoreError::Other(format!("reading {}: {error}", file.display())))?;
        for capture in ROUTE_CALL.captures_iter(&text) {
            generated.insert(ContractRoute {
                method: normalize_method(&capture[1]),
                path: normalize_path(&capture[2]),
            });
        }
        for capture in AXUM_ROUTE.captures_iter(&text) {
            generated.insert(ContractRoute {
                method: normalize_method(&capture[2]),
                path: normalize_path(&capture[1]),
            });
        }
    }
    Ok(generated.into_iter().collect())
}

fn contains_route(routes: &BTreeSet<ContractRoute>, route: &ContractRoute) -> bool {
    routes.iter().any(|candidate| {
        candidate.path == route.path
            && (candidate.method == route.method
                || route.method == "ANY"
                || candidate.method == "ANY")
    })
}

fn route_files(root: &Path) -> Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    let directory = root.join("src").join("routes");
    if !directory.is_dir() {
        return Ok(files);
    }
    collect(&directory, &mut files)?;
    files.sort();
    Ok(files)
}

fn collect(directory: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
    for entry in fs::read_dir(directory)
        .map_err(|error| CoreError::Other(format!("reading {}: {error}", directory.display())))?
        .flatten()
    {
        let path = entry.path();
        let Ok(metadata) = fs::symlink_metadata(&path) else {
            continue;
        };
        if metadata.file_type().is_symlink() {
            continue;
        }
        if metadata.is_dir() {
            collect(&path, out)?;
        } else if path.extension().and_then(|extension| extension.to_str()) == Some("rs") {
            out.push(path);
        }
    }
    Ok(())
}

fn normalize_method(method: &str) -> String {
    method.trim().to_ascii_uppercase()
}

fn normalize_path(path: &str) -> String {
    let trimmed = path.trim();
    if trimmed == "/" || trimmed.is_empty() {
        return "/".to_string();
    }
    format!("/{}", trimmed.trim_matches('/'))
}

fn normalize_expected_path(path: &str) -> String {
    let normalized = normalize_path(path);
    if normalized == "/api" {
        return "/".to_string();
    }
    if let Some(rest) = normalized.strip_prefix("/api/") {
        return normalize_path(rest);
    }
    normalized
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_the_api_mount_prefix() {
        assert_eq!(
            normalize_expected_path("/api/posts/{post}/"),
            "/posts/{post}"
        );
        assert_eq!(normalize_expected_path("/webhooks"), "/webhooks");
    }

    #[test]
    fn finds_missing_and_unexpected_routes() {
        let dir = tempfile::tempdir().expect("temp dir");
        std::fs::create_dir_all(dir.path().join("src/routes")).expect("routes");
        std::fs::write(
            dir.path().join("src/routes/api.rs"),
            "route.get(\"/posts/{post}\", show);\nroute.post(\"/posts\", store);\n",
        )
        .expect("write");

        let report = check(
            dir.path(),
            &[
                route("GET", "/api/posts/{post}"),
                route("POST", "/api/posts"),
                route("PATCH", "/api/posts/{post}"),
            ],
        )
        .expect("check");

        assert!(!report.passed);
        assert_eq!(report.missing.len(), 1);
        assert_eq!(report.missing[0].method, "PATCH");
        assert!(report.unexpected.is_empty());
    }

    fn route(method: &str, path: &str) -> ContractRoute {
        ContractRoute {
            method: method.to_string(),
            path: path.to_string(),
        }
    }
}
