use std::path::{Path, PathBuf};

use forge_core::{CoreError, Result};

/// Resolves where Hippo Shift stores its own data.
#[derive(Debug, Clone)]
pub struct AppPaths {
    pub data_dir: PathBuf,
    pub db_path: PathBuf,
    pub logs_dir: PathBuf,
    pub runs_dir: PathBuf,
}

impl AppPaths {
    pub fn resolve() -> Result<Self> {
        let data_dir = default_data_dir();
        if std::env::var_os("HIPPO_SHIFT_HOME").is_none()
            && std::env::var_os("LARAVEL_FORGE_AI_HOME").is_none()
        {
            migrate_legacy_data_dir(&data_dir);
        }
        let logs_dir = data_dir.join("logs");
        let runs_dir = data_dir.join("runs");
        for dir in [&data_dir, &logs_dir, &runs_dir] {
            std::fs::create_dir_all(dir)?;
        }
        Ok(Self {
            db_path: data_dir.join("forge.sqlite"),
            data_dir,
            logs_dir,
            runs_dir,
        })
    }

    pub fn with_root(root: PathBuf) -> Result<Self> {
        let logs_dir = root.join("logs");
        let runs_dir = root.join("runs");
        for dir in [&root, &logs_dir, &runs_dir] {
            std::fs::create_dir_all(dir)?;
        }
        Ok(Self {
            db_path: root.join("forge.sqlite"),
            data_dir: root,
            logs_dir,
            runs_dir,
        })
    }
}

pub fn default_data_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("HIPPO_SHIFT_HOME") {
        return PathBuf::from(dir);
    }
    if let Some(dir) = std::env::var_os("LARAVEL_FORGE_AI_HOME") {
        return PathBuf::from(dir);
    }
    #[cfg(target_os = "windows")]
    {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            return PathBuf::from(appdata).join("HippoShift");
        }
    }
    #[cfg(target_os = "macos")]
    {
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home)
                .join("Library")
                .join("Application Support")
                .join("HippoShift");
        }
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if let Some(xdg) = std::env::var_os("XDG_DATA_HOME") {
            return PathBuf::from(xdg).join("hippo-shift");
        }
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home)
                .join(".local")
                .join("share")
                .join("hippo-shift");
        }
    }
    std::env::temp_dir().join("hippo-shift")
}

fn migrate_legacy_data_dir(data_dir: &Path) {
    if data_dir.exists() {
        return;
    }
    let Some(legacy) = legacy_data_dir() else {
        return;
    };
    if legacy.exists() {
        let _ = std::fs::rename(&legacy, data_dir);
    }
}

#[cfg(target_os = "windows")]
fn legacy_data_dir() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|appdata| PathBuf::from(appdata).join("LaravelForgeAI"))
}

#[cfg(target_os = "macos")]
fn legacy_data_dir() -> Option<PathBuf> {
    std::env::var_os("HOME").map(|home| {
        PathBuf::from(home)
            .join("Library")
            .join("Application Support")
            .join("LaravelForgeAI")
    })
}

#[cfg(all(unix, not(target_os = "macos")))]
fn legacy_data_dir() -> Option<PathBuf> {
    if let Some(xdg) = std::env::var_os("XDG_DATA_HOME") {
        return Some(PathBuf::from(xdg).join("laravel-forge-ai"));
    }
    std::env::var_os("HOME").map(|home| {
        PathBuf::from(home)
            .join(".local")
            .join("share")
            .join("laravel-forge-ai")
    })
}

#[cfg(not(any(target_os = "windows", target_os = "macos", unix)))]
fn legacy_data_dir() -> Option<PathBuf> {
    None
}

/// Canonicalizes `candidate` and guarantees it stays inside `root`, defeating
/// `..` traversal and symlinks that point elsewhere.
pub fn ensure_within(root: &Path, candidate: &Path) -> Result<PathBuf> {
    let root = std::fs::canonicalize(root).map_err(|error| {
        CoreError::Invalid(format!(
            "approved root is not accessible ({}): {error}",
            root.display()
        ))
    })?;

    let resolved = if candidate.exists() {
        std::fs::canonicalize(candidate)?
    } else {
        let parent = candidate.parent().ok_or_else(|| {
            CoreError::Invalid(format!("path has no parent: {}", candidate.display()))
        })?;
        let parent = std::fs::canonicalize(parent).map_err(|error| {
            CoreError::Invalid(format!("parent directory is not accessible: {error}"))
        })?;
        match candidate.file_name() {
            Some(name) => parent.join(name),
            None => {
                return Err(CoreError::Invalid(format!(
                    "invalid path: {}",
                    candidate.display()
                )));
            }
        }
    };

    if resolved.starts_with(&root) {
        Ok(resolved)
    } else {
        Err(CoreError::Invalid(format!(
            "path escapes the approved root: {}",
            candidate.display()
        )))
    }
}

/// Returns every ancestor directory of `path`, useful for building the set of
/// roots the user has approved in this session.
pub fn ancestors(path: &Path) -> Vec<PathBuf> {
    path.ancestors().map(Path::to_path_buf).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_paths_inside_the_root() {
        let dir = tempfile::tempdir().expect("temp dir");
        let child = dir.path().join("app").join("Models");
        std::fs::create_dir_all(&child).expect("create dirs");
        let resolved = ensure_within(dir.path(), &child).expect("inside root");
        assert!(resolved.ends_with("Models"));
    }

    #[test]
    fn rejects_traversal_outside_the_root() {
        let dir = tempfile::tempdir().expect("temp dir");
        let root = dir.path().join("app");
        std::fs::create_dir_all(&root).expect("create root");
        let outside = dir.path().join("elsewhere");
        let error = ensure_within(&root, &outside).expect_err("must reject");
        assert!(matches!(error, CoreError::Invalid(_)));
    }
}
