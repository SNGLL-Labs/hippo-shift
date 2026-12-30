use std::path::Path;

use forge_platform::{CommandSpec, find_executable, run};
use serde::{Deserialize, Serialize};

use crate::{
    install::{Platform, current_platform, install_plan},
    spec::{ToolId, ToolSpec, registry},
    version::Version,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolReport {
    pub tool: String,
    pub required: bool,
    pub required_version: Option<String>,
    pub installed_version: Option<String>,
    pub status: String,
    pub platform: String,
    pub executable: Option<String>,
    pub install_method: Option<String>,
    pub install_command: Option<Vec<String>>,
    pub requires_privileges: bool,
    pub instructions: String,
    pub note: String,
    pub error: Option<String>,
}

pub async fn detect_all() -> Vec<ToolReport> {
    let mut reports = Vec::new();
    for spec in registry() {
        reports.push(detect(spec).await);
    }
    reports
}

fn resolve_path(spec: &ToolSpec, override_path: Option<&str>) -> Option<std::path::PathBuf> {
    if let Some(raw) = override_path.filter(|value| !value.trim().is_empty())
        && let Some(path) = find_executable(raw.trim())
    {
        return Some(path);
    }
    find_executable(spec.bin).or_else(|| known_location(spec.id))
}

pub async fn detect(spec: &ToolSpec) -> ToolReport {
    detect_with_override(spec, None).await
}

pub async fn detect_with_override(spec: &ToolSpec, override_path: Option<&str>) -> ToolReport {
    let Some(path) = resolve_path(spec, override_path) else {
        return build(spec, "missing", None, None, None);
    };
    let executable = Some(path.to_string_lossy().to_string());

    let output = run(&version_command(spec, &path)).await;

    match output {
        Ok(output) if output.timed_out => build(
            spec,
            "error",
            None,
            executable,
            Some("version check timed out".to_string()),
        ),
        Ok(output) => {
            let text = output.combined();
            let parsed = Version::parse(&text);

            if !output.success && parsed.is_none() {
                return build(
                    spec,
                    "error",
                    None,
                    executable,
                    Some(truncate(text.trim(), 400)),
                );
            }

            if matches!(spec.id, ToolId::LaravelCli) && text.contains("Laravel Installer") {
                return build(
                    spec,
                    "incomplete",
                    parsed.map(|version| version.to_string_with_patch()),
                    executable,
                    Some(
                        "Found the Herd/Composer \"Laravel Installer\", not the Laravel CLI. \
                         Install the CLI from laravel.com/install.sh or install.ps1."
                            .to_string(),
                    ),
                );
            }

            match parsed {
                Some(version) => {
                    let status = status_for(spec, &version);
                    build(
                        spec,
                        status,
                        Some(version.to_string_with_patch()),
                        executable,
                        None,
                    )
                }
                None => build(
                    spec,
                    "incomplete",
                    None,
                    executable,
                    Some(format!(
                        "could not parse a version from: {}",
                        truncate(text.trim(), 200)
                    )),
                ),
            }
        }
        Err(error) => build(spec, "error", None, executable, Some(error.to_string())),
    }
}

/// Maps an installed version to a requirement status. A major-version gap is
/// reported as `incompatible`; a smaller gap as `outdated`.
pub fn status_for(spec: &ToolSpec, installed: &Version) -> &'static str {
    let Some(required_text) = spec.min_version else {
        return "installed";
    };
    let Some(required) = Version::parse(required_text) else {
        return "installed";
    };
    if installed.major() < required.major() {
        "incompatible"
    } else if installed < &required {
        "outdated"
    } else {
        "installed"
    }
}

fn newest_first(mut names: Vec<String>) -> Vec<String> {
    names.sort_by(|left, right| {
        let parsed = Version::parse(left)
            .zip(Version::parse(right))
            .map(|(a, b)| b.cmp(&a));
        parsed.unwrap_or_else(|| right.cmp(left))
    });
    names
}

fn flutter_bin_dirs() -> Vec<std::path::PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(root) = std::env::var("FLUTTER_ROOT")
        && !root.trim().is_empty()
    {
        dirs.push(std::path::PathBuf::from(root).join("bin"));
    }
    let homes = [
        std::env::var("USERPROFILE").ok(),
        std::env::var("HOME").ok(),
    ]
    .into_iter()
    .flatten()
    .map(std::path::PathBuf::from)
    .collect::<Vec<_>>();
    for home in &homes {
        let versions_root = home.join("fvm").join("versions");
        if let Ok(entries) = std::fs::read_dir(&versions_root) {
            let names = entries
                .flatten()
                .filter_map(|entry| {
                    entry
                        .file_name()
                        .into_string()
                        .ok()
                        .filter(|_name| entry.path().is_dir())
                })
                .collect::<Vec<_>>();
            for name in newest_first(names) {
                dirs.push(versions_root.join(name).join("bin"));
            }
        }
        dirs.push(home.join("flutter").join("bin"));
        dirs.push(home.join("development").join("flutter").join("bin"));
        dirs.push(
            home.join("scoop")
                .join("apps")
                .join("flutter")
                .join("current")
                .join("bin"),
        );
    }
    dirs.push(std::path::PathBuf::from(r"C:\src\flutter\bin"));
    dirs.push(std::path::PathBuf::from(r"C:\flutter\bin"));
    dirs.push(std::path::PathBuf::from(r"C:\tools\flutter\bin"));
    dirs.push(std::path::PathBuf::from(r"D:\flutter\bin"));
    dirs.push(std::path::PathBuf::from(r"D:\src\flutter\bin"));
    dirs
}

fn common_bin_dirs(tool: ToolId) -> Vec<std::path::PathBuf> {
    let mut dirs = Vec::new();
    let homes = [
        std::env::var("USERPROFILE").ok(),
        std::env::var("HOME").ok(),
    ]
    .into_iter()
    .flatten()
    .map(std::path::PathBuf::from)
    .collect::<Vec<_>>();
    for home in &homes {
        for relative in [
            ".local/bin",
            ".cargo/bin",
            ".bun/bin",
            ".config/herd/bin",
            "go/bin",
            ".laravel/bin",
        ] {
            dirs.push(home.join(relative));
        }
        let bin = tool.as_str();
        let scoop_apps = if bin == "node" {
            vec!["nodejs".to_string(), bin.to_string()]
        } else {
            vec![bin.to_string()]
        };
        for app in scoop_apps {
            dirs.push(
                home.join("scoop")
                    .join("apps")
                    .join(app)
                    .join("current")
                    .join("bin"),
            );
        }
    }
    dirs.push(std::path::PathBuf::from(r"C:\Program Files\Git\bin"));
    dirs.push(std::path::PathBuf::from(r"C:\ProgramData\chocolatey\bin"));
    dirs
}

fn known_location(tool: ToolId) -> Option<std::path::PathBuf> {
    let bin = tool.as_str();
    let dirs = if tool == ToolId::Flutter {
        flutter_bin_dirs()
    } else {
        common_bin_dirs(tool)
    };
    for dir in dirs {
        for name in [
            format!("{bin}.bat"),
            format!("{bin}.exe"),
            format!("{bin}.cmd"),
            bin.to_string(),
        ] {
            let candidate = dir.join(&name);
            if find_executable(&candidate.to_string_lossy()).is_some() {
                return Some(candidate);
            }
        }
    }
    None
}

fn version_command(spec: &ToolSpec, path: &Path) -> CommandSpec {
    #[cfg(windows)]
    {
        let extension = path
            .extension()
            .and_then(|extension| extension.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        if extension == "cmd" || extension == "bat" {
            let mut command = CommandSpec::new("cmd.exe")
                .arg("/C")
                .arg(path.display().to_string())
                .timeout(if spec.id == ToolId::Flutter { 120 } else { 20 });
            for argument in spec.version_args {
                command = command.arg(*argument);
            }
            return command;
        }
    }

    let mut command = CommandSpec::new(path.to_string_lossy().to_string())
        .timeout(if spec.id == ToolId::Flutter { 120 } else { 20 });
    for argument in spec.version_args {
        command = command.arg(*argument);
    }
    command
}

fn build(
    spec: &ToolSpec,
    status: &str,
    installed_version: Option<String>,
    executable: Option<String>,
    error: Option<String>,
) -> ToolReport {
    let plan = install_plan(spec);
    let platform = match current_platform() {
        Platform::Windows => "windows",
        Platform::MacOs => "macos",
        Platform::Linux => "linux",
    };

    let install_command = plan.program.map(|program| {
        let mut argv = vec![program];
        argv.extend(plan.argv.clone());
        argv
    });

    ToolReport {
        tool: spec.id.as_str().to_string(),
        required: spec.required,
        required_version: spec.min_version.map(ToString::to_string),
        installed_version,
        status: status.to_string(),
        platform: platform.to_string(),
        executable,
        install_method: Some(plan.method),
        install_command,
        requires_privileges: plan.requires_privileges,
        instructions: plan.instructions,
        note: spec.note.to_string(),
        error,
    }
}

fn truncate(text: &str, limit: usize) -> String {
    if text.len() <= limit {
        return text.to_string();
    }
    let mut end = limit;
    while !text.is_char_boundary(end) && end > 0 {
        end -= 1;
    }
    format!("{}…", &text[..end])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spec::registry;

    fn spec(id: ToolId) -> &'static ToolSpec {
        registry()
            .iter()
            .find(|entry| entry.id == id)
            .expect("tool")
    }

    #[test]
    fn major_gap_is_incompatible() {
        let php = spec(ToolId::Php);
        let installed = Version::parse("7.4.33").expect("version");
        assert_eq!(status_for(php, &installed), "incompatible");
    }

    #[test]
    fn minor_gap_is_outdated() {
        let php = spec(ToolId::Php);
        let installed = Version::parse("8.1.20").expect("version");
        assert_eq!(status_for(php, &installed), "outdated");
    }

    #[test]
    fn sufficient_version_is_installed() {
        let php = spec(ToolId::Php);
        let installed = Version::parse("8.3.12").expect("version");
        assert_eq!(status_for(php, &installed), "installed");
    }

    #[test]
    fn rust_requires_one_ninety_nine() {
        let rust = spec(ToolId::Rustc);
        assert_eq!(
            status_for(rust, &Version::parse("1.98.0").expect("version")),
            "outdated"
        );
        assert_eq!(
            status_for(rust, &Version::parse("1.99.0").expect("version")),
            "installed"
        );
    }

    #[test]
    fn override_path_wins_over_path_lookup() {
        let php = spec(ToolId::Php);
        let current = std::env::current_exe().expect("current exe");
        let resolved = resolve_path(php, Some(&current.to_string_lossy()));
        assert_eq!(resolved, Some(current));
        assert!(
            resolve_path(php, Some("/definitely/not/here/tool-xyz")).is_none()
                || resolve_path(php, None).is_some()
        );
    }

    #[test]
    fn fvm_versions_sort_numerically_descending() {
        let sorted = newest_first(vec![
            "3.9.0".to_string(),
            "3.35.1".to_string(),
            "3.24.0".to_string(),
        ]);
        assert_eq!(sorted, vec!["3.35.1", "3.24.0", "3.9.0"]);
    }

    #[test]
    fn truncation_respects_utf8_boundaries() {
        assert_eq!(truncate("abcdef", 3), "abc…");
        assert_eq!(truncate("añb", 2), "a…");
    }
}
