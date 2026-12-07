//! Skills are folders anchored by a `SKILL.md` file. Import is deliberately
//! data-only: validation rejects traversal, links and oversized trees, and no
//! script from a skill is ever executed.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};

use forge_core::{CoreError, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub const MAX_FILES: usize = 1000;
pub const MAX_FILE_BYTES: u64 = 10 * 1024 * 1024;
pub const MAX_TOTAL_BYTES: u64 = 50 * 1024 * 1024;
pub const MAX_INSTRUCTIONS_BYTES: usize = 512 * 1024;
pub const MAX_ZIP_BYTES: u64 = 100 * 1024 * 1024;
const MAX_DEPTH: usize = 4;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SkillFileEntry {
    pub relative_path: String,
    pub sha256: String,
    pub size: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScannedSkill {
    pub slug: String,
    pub name: String,
    pub description: String,
    pub version: Option<String>,
    pub license: Option<String>,
    pub checksum: String,
    pub instructions: String,
    pub files: Vec<SkillFileEntry>,
    #[serde(skip)]
    pub root: PathBuf,
}

/// Parses the small YAML subset used by `SKILL.md` frontmatter. Values are the
/// only thing supported: nested metadata provides no value to the UI and would
/// require pulling a YAML parser into the data path.
pub fn parse_manifest(text: &str) -> (BTreeMap<String, String>, String) {
    let normalized = text.trim_start_matches('\u{feff}').replace("\r\n", "\n");
    let mut map = BTreeMap::new();
    if !normalized.starts_with("---") {
        return (map, normalized.trim().to_string());
    }
    let mut lines = normalized.lines();
    let Some(first) = lines.next() else {
        return (map, normalized.trim().to_string());
    };
    if first.trim() != "---" {
        return (map, normalized.trim().to_string());
    }
    let mut body = Vec::new();
    let mut closed = false;
    for line in lines.by_ref() {
        if line.trim() == "---" {
            closed = true;
            break;
        }
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some((key, value)) = line.split_once(':') {
            let key = key.trim().to_ascii_lowercase();
            if key.is_empty() || key.contains(' ') {
                continue;
            }
            map.insert(key, unquote(value.trim()));
        }
    }
    if closed {
        body.extend(lines);
    }
    (map, body.join("\n").trim().to_string())
}

fn unquote(value: &str) -> String {
    if value.len() >= 2 {
        let bytes = value.as_bytes();
        if (bytes[0] == b'"' && bytes[value.len() - 1] == b'"')
            || (bytes[0] == b'\'' && bytes[value.len() - 1] == b'\'')
        {
            return value[1..value.len() - 1].to_string();
        }
    }
    value.to_string()
}

pub fn slugify(value: &str) -> String {
    let mut slug = String::new();
    let mut dash = false;
    for ch in value.chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
            dash = false;
        } else if !dash && !slug.is_empty() {
            slug.push('-');
            dash = true;
        }
        if slug.len() >= 64 {
            break;
        }
    }
    slug.trim_matches('-').to_string()
}

fn fallback_description(body: &str) -> String {
    body.lines()
        .map(str::trim)
        .find(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| line.trim_matches('*').trim().to_string())
        .unwrap_or_default()
        .chars()
        .take(400)
        .collect()
}

fn read_instructions(path: &Path) -> Result<String> {
    let metadata = std::fs::metadata(path)?;
    if metadata.len() > MAX_INSTRUCTIONS_BYTES as u64 {
        return Err(CoreError::Invalid(format!(
            "SKILL.md is larger than {} KiB",
            MAX_INSTRUCTIONS_BYTES / 1024
        )));
    }
    std::fs::read_to_string(path)
        .map_err(|error| CoreError::Invalid(format!("SKILL.md must be UTF-8 text: {error}")))
}

fn walk(
    root: &Path,
    directory: &Path,
    files: &mut Vec<SkillFileEntry>,
    total: &mut u64,
) -> Result<()> {
    let mut entries = std::fs::read_dir(directory)?.collect::<std::io::Result<Vec<_>>>()?;
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let path = entry.path();
        let name = entry.file_name();
        if name == ".git" || name == ".hipposhift" {
            continue;
        }
        let metadata = std::fs::symlink_metadata(&path)?;
        if metadata.file_type().is_symlink() {
            return Err(CoreError::Invalid(format!(
                "skills cannot contain links: {}",
                path.display()
            )));
        }
        if metadata.is_dir() {
            walk(root, &path, files, total)?;
            continue;
        }
        if !metadata.is_file() {
            return Err(CoreError::Invalid(format!(
                "unsupported entry in skill: {}",
                path.display()
            )));
        }
        if metadata.len() > MAX_FILE_BYTES {
            return Err(CoreError::Invalid(format!(
                "{} is larger than {} MiB",
                path.display(),
                MAX_FILE_BYTES / 1024 / 1024
            )));
        }
        *total = total.saturating_add(metadata.len());
        if *total > MAX_TOTAL_BYTES {
            return Err(CoreError::Invalid(format!(
                "skill is larger than {} MiB",
                MAX_TOTAL_BYTES / 1024 / 1024
            )));
        }
        if files.len() >= MAX_FILES {
            return Err(CoreError::Invalid(format!(
                "skill has more than {MAX_FILES} files"
            )));
        }
        let relative = path.strip_prefix(root).map_err(|_| {
            CoreError::Invalid(format!("{} is outside the skill root", path.display()))
        })?;
        let relative_path = relative
            .to_str()
            .ok_or_else(|| CoreError::Invalid("skill paths must be UTF-8".into()))?
            .replace('\\', "/");
        if relative_path
            .split('/')
            .any(|part| part == ".." || part.is_empty())
        {
            return Err(CoreError::Invalid(format!(
                "invalid skill path: {relative_path}"
            )));
        }
        let bytes = std::fs::read(&path)?;
        files.push(SkillFileEntry {
            relative_path,
            sha256: hex::encode(Sha256::digest(&bytes)),
            size: metadata.len(),
        });
    }
    Ok(())
}

/// Scans one skill folder and builds its manifest and content checksum.
pub fn scan_root(root: &Path) -> Result<ScannedSkill> {
    let root = std::fs::canonicalize(root).map_err(|error| {
        CoreError::Invalid(format!(
            "cannot open skill folder {}: {error}",
            root.display()
        ))
    })?;
    let skill_file = root.join("SKILL.md");
    if !skill_file.is_file() {
        return Err(CoreError::Invalid(format!(
            "{} has no SKILL.md",
            root.display()
        )));
    }
    let text = read_instructions(&skill_file)?;
    let (meta, body) = parse_manifest(&text);
    let folder_name = root
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("skill");
    let name = meta
        .get("name")
        .filter(|value| !value.trim().is_empty())
        .cloned()
        .unwrap_or_else(|| folder_name.to_string());
    let slug = meta
        .get("slug")
        .filter(|value| !value.trim().is_empty())
        .map(|value| slugify(value))
        .unwrap_or_else(|| slugify(&name));
    if slug.is_empty() {
        return Err(CoreError::Invalid(
            "the skill needs a name that produces a valid slug".into(),
        ));
    }
    let description = meta
        .get("description")
        .filter(|value| !value.trim().is_empty())
        .cloned()
        .unwrap_or_else(|| fallback_description(&body));

    let mut files = Vec::new();
    let mut total = 0u64;
    walk(&root, &root, &mut files, &mut total)?;
    files.sort_by(|left, right| left.relative_path.cmp(&right.relative_path));
    let mut hasher = Sha256::new();
    for file in &files {
        hasher.update(file.relative_path.as_bytes());
        hasher.update([0]);
        hasher.update(file.sha256.as_bytes());
        hasher.update([0]);
    }
    let instructions = if body.is_empty() {
        text.trim().to_string()
    } else {
        body
    };

    Ok(ScannedSkill {
        slug,
        name,
        description,
        version: meta
            .get("version")
            .cloned()
            .filter(|value| !value.is_empty()),
        license: meta
            .get("license")
            .cloned()
            .filter(|value| !value.is_empty()),
        checksum: hex::encode(hasher.finalize()),
        instructions,
        files,
        root,
    })
}

/// Finds every `SKILL.md` in a folder or repository, without descending into a
/// skill once found. Depth is bounded so an accidental clone cannot make this
/// walk the whole disk.
pub fn find_skill_roots(root: &Path) -> Result<Vec<PathBuf>> {
    let root = std::fs::canonicalize(root)
        .map_err(|error| CoreError::Invalid(format!("cannot open {}: {error}", root.display())))?;
    let mut roots = Vec::new();
    find_roots(&root, 0, &mut roots)?;
    roots.sort();
    Ok(roots)
}

fn find_roots(directory: &Path, depth: usize, roots: &mut Vec<PathBuf>) -> Result<()> {
    if directory.join("SKILL.md").is_file() {
        roots.push(directory.to_path_buf());
        return Ok(());
    }
    if depth >= MAX_DEPTH {
        return Ok(());
    }
    let mut entries = std::fs::read_dir(directory)?.collect::<std::io::Result<Vec<_>>>()?;
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let name = entry.file_name();
        if name == ".git" || name == ".hipposhift" || name == "target" || name == "node_modules" {
            continue;
        }
        let metadata = std::fs::symlink_metadata(entry.path())?;
        if metadata.is_dir() && !metadata.file_type().is_symlink() {
            find_roots(&entry.path(), depth + 1, roots)?;
        }
    }
    Ok(())
}

/// Copies a scanned skill tree to `destination`. The destination must not
/// exist; the caller decides the slug-based path.
pub fn copy_tree(root: &Path, destination: &Path) -> Result<()> {
    if destination.exists() {
        return Err(CoreError::Invalid(format!(
            "{} already exists",
            destination.display()
        )));
    }
    if destination.starts_with(root) {
        return Err(CoreError::Invalid(
            "the skill cannot be copied inside itself".into(),
        ));
    }
    std::fs::create_dir_all(destination)?;
    copy_entries(root, root, destination)
}

fn copy_entries(root: &Path, directory: &Path, destination: &Path) -> Result<()> {
    for entry in std::fs::read_dir(directory)? {
        let entry = entry?;
        let name = entry.file_name();
        if name == ".git" || name == ".hipposhift" {
            continue;
        }
        let source = entry.path();
        let metadata = std::fs::symlink_metadata(&source)?;
        if metadata.file_type().is_symlink() {
            return Err(CoreError::Invalid(format!(
                "skills cannot contain links: {}",
                source.display()
            )));
        }
        let relative = source.strip_prefix(root).map_err(|_| {
            CoreError::Invalid(format!("{} is outside the skill root", source.display()))
        })?;
        let target = destination.join(relative);
        if metadata.is_dir() {
            std::fs::create_dir_all(&target)?;
            copy_entries(root, &source, destination)?;
        } else if metadata.is_file() {
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::copy(&source, &target)?;
        }
    }
    Ok(())
}

/// Extracts a ZIP with entry-count and uncompressed-size limits. Symlinked
/// entries and entries escaping the destination are refused.
pub fn extract_zip(archive: &Path, destination: &Path) -> Result<()> {
    let file = std::fs::File::open(archive)?;
    let mut zip = zip::ZipArchive::new(file)
        .map_err(|error| CoreError::Invalid(format!("invalid ZIP: {error}")))?;
    if zip.len() > 2000 {
        return Err(CoreError::Invalid("ZIP has too many entries".into()));
    }
    std::fs::create_dir_all(destination)?;
    let mut total = 0u64;
    for index in 0..zip.len() {
        let mut entry = zip
            .by_index(index)
            .map_err(|error| CoreError::Invalid(format!("ZIP entry: {error}")))?;
        if entry
            .unix_mode()
            .is_some_and(|mode| mode & 0o170000 == 0o120000)
        {
            return Err(CoreError::Invalid("ZIP contains a symbolic link".into()));
        }
        let Some(relative) = entry.enclosed_name() else {
            return Err(CoreError::Invalid("ZIP contains an unsafe path".into()));
        };
        let output = destination.join(relative);
        if entry.is_dir() {
            std::fs::create_dir_all(&output)?;
            continue;
        }
        total = total.saturating_add(entry.size());
        if total > MAX_ZIP_BYTES {
            return Err(CoreError::Invalid(format!(
                "ZIP expands beyond {} MiB",
                MAX_ZIP_BYTES / 1024 / 1024
            )));
        }
        if let Some(parent) = output.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut file = std::fs::File::create(&output)?;
        let copied = std::io::copy(&mut entry, &mut file)?;
        if copied > MAX_ZIP_BYTES {
            return Err(CoreError::Invalid("ZIP entry is too large".into()));
        }
    }
    Ok(())
}

/// Reads a resource file only when it belongs to the skill folder and stays in
/// the declared relative path space.
pub fn read_resource(root: &Path, relative_path: &str) -> Result<String> {
    let candidate = root.join(relative_path);
    let root = std::fs::canonicalize(root)?;
    let candidate = std::fs::canonicalize(&candidate)?;
    if !candidate.starts_with(&root) {
        return Err(CoreError::Invalid("resource is outside the skill".into()));
    }
    let mut buffer = String::new();
    std::fs::File::open(candidate)?.read_to_string(&mut buffer)?;
    Ok(buffer)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_skill(root: &Path, frontmatter: &str) {
        std::fs::create_dir_all(root).expect("skill dir");
        std::fs::write(root.join("SKILL.md"), frontmatter).expect("skill file");
    }

    #[test]
    fn parses_quoted_frontmatter_and_body() {
        let (meta, body) = parse_manifest(
            "---\nname: \"PDF Tools\"\ndescription: 'Extract text'\nversion: 1.2.0\n---\n# Use\nDo it.",
        );
        assert_eq!(meta.get("name").map(String::as_str), Some("PDF Tools"));
        assert_eq!(
            meta.get("description").map(String::as_str),
            Some("Extract text")
        );
        assert_eq!(meta.get("version").map(String::as_str), Some("1.2.0"));
        assert!(body.starts_with("# Use"));
    }

    #[test]
    fn ignores_a_utf8_bom() {
        let (meta, body) = parse_manifest("\u{feff}---\nname: BOM Skill\n---\nBody");
        assert_eq!(meta.get("name").map(String::as_str), Some("BOM Skill"));
        assert_eq!(body, "Body");
    }

    #[test]
    fn slugifies_names_without_traversal() {
        assert_eq!(slugify(" ../../PDF Tools!! "), "pdf-tools");
        assert_eq!(slugify("---"), "");
    }

    #[test]
    fn scans_files_and_checksums() {
        let dir = tempfile::tempdir().expect("temp");
        write_skill(
            dir.path(),
            "---\nname: Report Builder\ndescription: Build reports\n---\n# Report Builder\nDo it.",
        );
        std::fs::create_dir_all(dir.path().join("templates")).expect("templates");
        std::fs::write(dir.path().join("templates/a.txt"), "hello").expect("file");
        let skill = scan_root(dir.path()).expect("scan");
        assert_eq!(skill.slug, "report-builder");
        assert_eq!(skill.description, "Build reports");
        assert_eq!(skill.files.len(), 2);
        assert_eq!(skill.checksum.len(), 64);
        assert!(skill.instructions.contains("# Report Builder"));
    }

    #[test]
    fn fallback_description_skips_headings() {
        let dir = tempfile::tempdir().expect("temp");
        write_skill(dir.path(), "# Title\n\nA useful skill.\nMore.");
        let skill = scan_root(dir.path()).expect("scan");
        assert_eq!(skill.description, "A useful skill.");
        assert_eq!(
            skill.name,
            dir.path().file_name().unwrap().to_string_lossy()
        );
    }

    #[test]
    fn finds_multiple_skills_without_nesting() {
        let dir = tempfile::tempdir().expect("temp");
        write_skill(&dir.path().join("one"), "---\nname: One\n---\n");
        write_skill(&dir.path().join("nested/two"), "---\nname: Two\n---\n");
        let roots = find_skill_roots(dir.path()).expect("roots");
        assert_eq!(roots.len(), 2);
    }

    #[test]
    fn copies_a_tree_without_links() {
        let dir = tempfile::tempdir().expect("temp");
        write_skill(dir.path(), "---\nname: Copy Me\n---\n");
        let outside = tempfile::tempdir().expect("outside");
        let destination = outside.path().join("copy");
        copy_tree(dir.path(), &destination).expect("copy");
        assert!(destination.join("SKILL.md").is_file());
        assert!(copy_tree(dir.path(), &destination).is_err());
        assert!(copy_tree(dir.path(), &dir.path().join("inside")).is_err());
    }

    #[test]
    fn rejects_traversal_in_zip() {
        let dir = tempfile::tempdir().expect("temp");
        let archive = dir.path().join("bad.zip");
        {
            let file = std::fs::File::create(&archive).expect("zip");
            let mut zip = zip::ZipWriter::new(file);
            zip.start_file("../escape.txt", zip::write::SimpleFileOptions::default())
                .expect("entry");
            use std::io::Write;
            zip.write_all(b"nope").expect("write");
            zip.finish().expect("finish");
        }
        let destination = dir.path().join("out");
        assert!(extract_zip(&archive, &destination).is_err());
    }
}
