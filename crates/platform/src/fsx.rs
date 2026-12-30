use std::path::{Path, PathBuf};

use forge_core::Result;
use ignore::WalkBuilder;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub fn sha256_bytes(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex::encode(hasher.finalize())
}

pub fn sha256_file(path: &Path) -> Result<String> {
    let bytes = std::fs::read(path)?;
    Ok(sha256_bytes(&bytes))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileHash {
    pub path: String,
    pub sha256: String,
    pub size: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TreeHash {
    pub combined: String,
    pub file_count: usize,
    pub files: Vec<FileHash>,
}

#[derive(Debug, Clone)]
pub struct HashOptions {
    pub skip_dir_names: Vec<String>,
}

impl Default for HashOptions {
    fn default() -> Self {
        Self {
            skip_dir_names: vec![
                ".git".to_string(),
                "vendor".to_string(),
                "node_modules".to_string(),
                "target".to_string(),
                "dist".to_string(),
                "storage".to_string(),
            ],
        }
    }
}

/// Deterministic hash of a directory tree, used to prove the original project
/// was not modified and that generated artifacts still exist unchanged.
pub fn hash_tree(root: &Path, options: &HashOptions) -> Result<TreeHash> {
    let skip = options.skip_dir_names.clone();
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
                .map(|name| !skip.iter().any(|candidate| candidate == name))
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
        let path = entry.path();
        let relative = path
            .strip_prefix(root)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/");
        let bytes = std::fs::read(path)?;
        files.push(FileHash {
            path: relative,
            sha256: sha256_bytes(&bytes),
            size: bytes.len() as u64,
        });
    }

    files.sort_by(|left, right| left.path.cmp(&right.path));

    let mut hasher = Sha256::new();
    for file in &files {
        hasher.update(file.path.as_bytes());
        hasher.update(b"\0");
        hasher.update(file.sha256.as_bytes());
        hasher.update(b"\n");
    }

    Ok(TreeHash {
        combined: hex::encode(hasher.finalize()),
        file_count: files.len(),
        files,
    })
}

pub fn safe_file_stem(name: &str) -> String {
    let slug = name
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || matches!(character, '-' | '_') {
                character.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect::<String>()
        .trim_matches('_')
        .chars()
        .take(48)
        .collect::<String>();
    let base = if slug.is_empty() { "item" } else { &slug };
    let suffix = &sha256_bytes(name.as_bytes())[..8];
    format!("{base}-{suffix}")
}

/// Writes through a temporary file so a crash never leaves a half-written file.
pub fn atomic_write(path: &Path, contents: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let temporary: PathBuf = path.with_extension(format!("tmp-{}", forge_core::ids::new_id()));
    {
        let mut file = std::fs::File::create(&temporary)?;
        use std::io::Write as _;
        file.write_all(contents)?;
        file.sync_all()?;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&temporary, std::fs::Permissions::from_mode(0o600));
    }
    if path.exists() {
        std::fs::remove_file(path)?;
    }
    std::fs::rename(&temporary, path)?;
    #[cfg(unix)]
    if let Some(parent) = path.parent() {
        let _ = std::fs::File::open(parent).and_then(|dir| dir.sync_all());
    }
    Ok(())
}

/// Recursive copy that never follows symlinks and skips the given directory
/// names. Used when a project is not a git repository.
pub fn copy_dir_filtered(source: &Path, destination: &Path, skip: &[&str]) -> Result<()> {
    std::fs::create_dir_all(destination)?;
    for entry in std::fs::read_dir(source)? {
        let entry = entry?;
        let name = entry.file_name();
        let name_text = name.to_string_lossy();
        if skip.iter().any(|candidate| *candidate == name_text) {
            continue;
        }
        let file_type = entry.file_type()?;
        if file_type.is_symlink() {
            continue;
        }
        let target = destination.join(&name);
        if file_type.is_dir() {
            copy_dir_filtered(&entry.path(), &target, skip)?;
        } else if file_type.is_file() {
            std::fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tree_hash_changes_when_a_file_changes() {
        let dir = tempfile::tempdir().expect("temp dir");
        std::fs::write(dir.path().join("a.php"), "<?php echo 1;").expect("write");
        let first = hash_tree(dir.path(), &HashOptions::default()).expect("hash");
        std::fs::write(dir.path().join("a.php"), "<?php echo 2;").expect("write");
        let second = hash_tree(dir.path(), &HashOptions::default()).expect("hash");
        assert_ne!(first.combined, second.combined);
        assert_eq!(first.file_count, 1);
    }

    #[test]
    fn safe_file_stem_neutralizes_traversal() {
        let stem = safe_file_stem("../../evil/table");
        assert!(!stem.contains('/') && !stem.contains('\\') && !stem.contains(".."));
        assert!(stem.len() <= 57);
        assert_eq!(safe_file_stem("posts"), safe_file_stem("posts"));
        assert_ne!(safe_file_stem("a/b"), safe_file_stem("a-b"));
    }

    #[test]
    fn atomic_write_replaces_contents() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("nested").join("file.txt");
        atomic_write(&path, b"one").expect("first write");
        atomic_write(&path, b"two").expect("second write");
        assert_eq!(std::fs::read_to_string(path).expect("read"), "two");
    }
}
