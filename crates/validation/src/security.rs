use std::{
    fs,
    path::{Path, PathBuf},
    sync::LazyLock,
};

use forge_core::{CoreError, Result};
use regex::Regex;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SecurityFinding {
    pub severity: String,
    pub rule: String,
    pub file: String,
    pub line: usize,
    pub excerpt: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SecurityReport {
    pub passed: bool,
    pub scanned_files: usize,
    pub high: usize,
    pub medium: usize,
    pub findings: Vec<SecurityFinding>,
    pub summary: String,
}

static SECRET_ASSIGNMENT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?i)(password|passwd|secret|api[_-]?key|access[_-]?token|auth[_-]?token)\s*[:=]\s*["']([^"']{8,})["']"#,
    )
    .expect("secret regex")
});
static UNSAFE_CODE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)^\s*(?:pub\s+)?unsafe\s+(?:fn|impl|trait)|unsafe\s*\{").expect("unsafe regex")
});

/// Scans source and configuration for high-signal security problems in a
/// generated Rust target. This is a static policy scan, not a penetration test.
pub fn scan(root: &Path) -> Result<SecurityReport> {
    if !root.is_dir() {
        return Err(CoreError::Other(format!(
            "target directory {} does not exist",
            root.display()
        )));
    }

    let mut files = Vec::new();
    collect(root, &mut files)?;
    files.sort();

    let mut findings = Vec::new();
    let mut scanned = 0;

    for path in files {
        let relative = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        let metadata = match fs::metadata(&path) {
            Ok(metadata) => metadata,
            Err(_) => continue,
        };
        if metadata.len() > 1_500_000 {
            continue;
        }
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(_) => continue,
        };
        if bytes.iter().take(4096).any(|byte| *byte == 0) {
            continue;
        }
        let Ok(text) = String::from_utf8(bytes) else {
            continue;
        };
        scanned += 1;

        for (index, line) in text.lines().enumerate() {
            let number = index + 1;
            let trimmed = line.trim();
            let lower = trimmed.to_ascii_lowercase();
            if trimmed.is_empty() {
                continue;
            }

            if lower.contains("begin rsa private key")
                || lower.contains("begin private key")
                || lower.contains("begin openssh private key")
            {
                findings.push(finding(
                    "high",
                    "private-key",
                    &relative,
                    number,
                    "private key material is present in the generated tree",
                ));
            }

            if let Some(captures) = SECRET_ASSIGNMENT.captures(trimmed) {
                let value = captures.get(2).map(|item| item.as_str()).unwrap_or("");
                if !is_placeholder(value) {
                    findings.push(finding(
                        "high",
                        "hardcoded-secret",
                        &relative,
                        number,
                        "a credential-like assignment contains a literal value",
                    ));
                }
            }

            if UNSAFE_CODE.is_match(line) {
                findings.push(finding(
                    "high",
                    "unsafe-code",
                    &relative,
                    number,
                    "unsafe Rust requires explicit review",
                ));
            }

            let cors_wildcard = (lower.contains("access-control-allow-origin")
                && lower.contains('*'))
                || lower.contains("allow_origin(any)")
                || lower.contains("corslayer::permissive")
                || lower.contains("cors::permissive");
            if cors_wildcard {
                findings.push(finding(
                    "high",
                    "cors-wildcard",
                    &relative,
                    number,
                    "permissive CORS exposes the API to any origin",
                ));
            }

            let tls_disabled = lower.contains("danger_accept_invalid_certs(true)")
                || lower.contains("danger_accept_invalid_hostnames(true)");
            if tls_disabled {
                findings.push(finding(
                    "high",
                    "tls-verification-disabled",
                    &relative,
                    number,
                    "TLS certificate or hostname verification is disabled",
                ));
            }

            if lower == "debug = true" || lower == "app_debug=true" || lower == "app_debug = true" {
                findings.push(finding(
                    "medium",
                    "debug-enabled",
                    &relative,
                    number,
                    "debug mode must not be enabled in a production configuration",
                ));
            }
        }
    }

    let high = findings
        .iter()
        .filter(|finding| finding.severity == "high")
        .count();
    let medium = findings
        .iter()
        .filter(|finding| finding.severity == "medium")
        .count();
    let passed = high == 0;
    let summary = if passed {
        format!("scanned {scanned} files; no high-severity findings ({medium} warnings)")
    } else {
        format!("scanned {scanned} files; {high} high and {medium} medium findings")
    };

    Ok(SecurityReport {
        passed,
        scanned_files: scanned,
        high,
        medium,
        findings,
        summary,
    })
}

fn finding(severity: &str, rule: &str, file: &str, line: usize, excerpt: &str) -> SecurityFinding {
    SecurityFinding {
        severity: severity.to_string(),
        rule: rule.to_string(),
        file: file.to_string(),
        line,
        excerpt: excerpt.to_string(),
    }
}

fn is_placeholder(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    [
        "${",
        "{{",
        "env(",
        "std::env",
        "example",
        "placeholder",
        "changeme",
        "replace",
        "your-",
        "your_",
        "dummy",
        "redacted",
        "***",
        "xxx",
    ]
    .iter()
    .any(|marker| lower.contains(marker))
}

fn collect(directory: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
    if out.len() >= 5_000 {
        return Ok(());
    }
    let entries = match fs::read_dir(directory) {
        Ok(entries) => entries,
        Err(error) => {
            return Err(CoreError::Other(format!(
                "reading {}: {error}",
                directory.display()
            )));
        }
    };

    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(metadata) = fs::symlink_metadata(&path) else {
            continue;
        };
        if metadata.file_type().is_symlink() {
            continue;
        }
        if metadata.is_dir() {
            let name = path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or_default();
            if matches!(
                name,
                "target" | ".git" | "node_modules" | "vendor" | "dist" | "build" | ".next"
            ) {
                continue;
            }
            collect(&path, out)?;
        } else if metadata.is_file() && is_scannable(&path) {
            out.push(path);
        }
    }
    Ok(())
}

fn is_scannable(path: &Path) -> bool {
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default();
    if matches!(
        name,
        ".env" | ".env.local" | ".env.production" | "Dockerfile"
    ) {
        return true;
    }
    matches!(
        path.extension().and_then(|extension| extension.to_str()),
        Some("rs" | "toml" | "json" | "yaml" | "yml" | "env" | "conf" | "config" | "lock")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flags_unsafe_and_literal_secrets() {
        let dir = tempfile::tempdir().expect("temp dir");
        std::fs::create_dir_all(dir.path().join("src")).expect("src");
        std::fs::write(
            dir.path().join("src/main.rs"),
            "let password = \"correct-horse-battery\";\nunsafe { danger(); }\n",
        )
        .expect("write");
        let report = scan(dir.path()).expect("scan");
        assert!(!report.passed);
        assert!(
            report
                .findings
                .iter()
                .any(|item| item.rule == "hardcoded-secret")
        );
        assert!(
            report
                .findings
                .iter()
                .any(|item| item.rule == "unsafe-code")
        );
    }

    #[test]
    fn accepts_env_placeholders() {
        let dir = tempfile::tempdir().expect("temp dir");
        std::fs::create_dir_all(dir.path().join("src")).expect("src");
        std::fs::write(
            dir.path().join("src/main.rs"),
            "let password = std::env::var(\"DB_PASSWORD\").unwrap();\n",
        )
        .expect("write");
        let report = scan(dir.path()).expect("scan");
        assert!(report.passed);
    }
}
