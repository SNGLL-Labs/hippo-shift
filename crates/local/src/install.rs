use std::path::{Path, PathBuf};

use forge_core::{CoreError, Result};
use futures_util::StreamExt;
use sha2::{Digest, Sha256, Sha512};
use tokio::io::AsyncWriteExt;

use crate::catalog::{AdapterDef, ServiceVersion};

#[derive(Debug, Clone)]
pub struct InstalledService {
    pub version: String,
    pub binary_path: PathBuf,
    pub sha256: String,
    pub archive_url: String,
}

/// Downloads the platform asset, verifies its SHA-256 against the release
/// checksums, extracts it into a versioned folder and returns the binary.
pub async fn download_and_install<F>(
    def: &AdapterDef,
    version: &ServiceVersion,
    install_root: &Path,
    mut progress: F,
) -> Result<InstalledService>
where
    F: FnMut(u64, Option<u64>),
{
    let asset_url = version
        .asset_url
        .clone()
        .ok_or_else(|| CoreError::Invalid("this release has no asset for this platform".into()))?;
    let asset_name = version
        .asset_name
        .clone()
        .ok_or_else(|| CoreError::Invalid("missing asset name".into()))?;
    let checksums_url = version
        .checksums_url
        .clone()
        .ok_or_else(|| CoreError::Invalid("this release has no checksums file".into()))?;

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(600))
        .build()
        .map_err(|error| CoreError::Other(format!("http client: {error}")))?;

    let checksums = client
        .get(&checksums_url)
        .send()
        .await
        .map_err(|error| CoreError::Other(format!("checksums download: {error}")))?
        .error_for_status()
        .map_err(|error| CoreError::Other(format!("checksums status: {error}")))?
        .text()
        .await
        .map_err(|error| CoreError::Other(format!("checksums body: {error}")))?;
    let expected = checksum_for(&checksums, &asset_name)
        .ok_or_else(|| CoreError::Invalid(format!("no checksum for {asset_name}")))?;

    let dir = install_root.join(def.id).join(&version.version);
    std::fs::create_dir_all(&dir)?;
    let archive_path = dir.join(&asset_name);
    let temp_path = dir.join(format!("{asset_name}.part"));

    let response = client
        .get(&asset_url)
        .send()
        .await
        .map_err(|error| CoreError::Other(format!("download: {error}")))?
        .error_for_status()
        .map_err(|error| CoreError::Other(format!("download status: {error}")))?;
    let total = response.content_length();
    let mut stream = response.bytes_stream();
    let mut file = tokio::fs::File::create(&temp_path).await?;
    let mut hasher = Sha256::new();
    let mut hasher512 = Sha512::new();
    let mut downloaded = 0u64;
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|error| CoreError::Other(format!("download body: {error}")))?;
        hasher.update(&chunk);
        hasher512.update(&chunk);
        file.write_all(&chunk).await?;
        downloaded += chunk.len() as u64;
        progress(downloaded, total);
    }
    file.flush().await?;
    drop(file);

    let actual256 = hex::encode(hasher.finalize());
    let actual512 = hex::encode(hasher512.finalize());
    let actual = if expected.len() == 128 {
        actual512
    } else {
        actual256
    };
    if !actual.eq_ignore_ascii_case(&expected) {
        let _ = tokio::fs::remove_file(&temp_path).await;
        return Err(CoreError::Invalid(format!(
            "checksum mismatch for {asset_name}: expected {expected}, got {actual}"
        )));
    }
    tokio::fs::rename(&temp_path, &archive_path).await?;

    let destination = dir.join("bin");
    std::fs::create_dir_all(&destination)?;
    let archive = archive_path.clone();
    let destination_clone = destination.clone();
    tokio::task::spawn_blocking(move || extract(&archive, &destination_clone))
        .await
        .map_err(|error| CoreError::Other(format!("extract task: {error}")))??;

    let binary = find_binary(&destination, def.binary).ok_or_else(|| {
        CoreError::Invalid(format!(
            "{} binary was not found in the archive",
            def.binary
        ))
    })?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&binary, std::fs::Permissions::from_mode(0o755));
    }

    Ok(InstalledService {
        version: version.version.clone(),
        binary_path: binary,
        sha256: actual,
        archive_url: asset_url,
    })
}

pub fn checksum_for(checksums: &str, asset_name: &str) -> Option<String> {
    for line in checksums.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.split_whitespace();
        let hash = parts.next()?;
        let name = parts.next()?.trim_start_matches('*');
        if name == asset_name && (hash.len() == 64 || hash.len() == 128) {
            return Some(hash.to_string());
        }
    }
    None
}

fn extract(archive: &Path, destination: &Path) -> Result<()> {
    let name = archive
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if name.ends_with(".zip") {
        extract_zip(archive, destination)
    } else if name.ends_with(".tar.gz") || name.ends_with(".tgz") {
        let file = std::fs::File::open(archive)?;
        let decoder = flate2::read::GzDecoder::new(file);
        let mut tar = tar::Archive::new(decoder);
        tar.unpack(destination)?;
        Ok(())
    } else {
        Err(CoreError::Invalid(format!(
            "unsupported archive format: {}",
            archive.display()
        )))
    }
}

fn extract_zip(archive: &Path, destination: &Path) -> Result<()> {
    let file = std::fs::File::open(archive)?;
    let mut zip =
        zip::ZipArchive::new(file).map_err(|error| CoreError::Other(format!("zip: {error}")))?;
    for index in 0..zip.len() {
        let mut entry = zip
            .by_index(index)
            .map_err(|error| CoreError::Other(format!("zip entry: {error}")))?;
        let Some(relative) = entry.enclosed_name() else {
            continue;
        };
        let output = destination.join(relative);
        if entry.is_dir() {
            std::fs::create_dir_all(&output)?;
            continue;
        }
        if let Some(parent) = output.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut file = std::fs::File::create(&output)?;
        std::io::copy(&mut entry, &mut file)?;
    }
    Ok(())
}

fn find_binary(root: &Path, name: &str) -> Option<PathBuf> {
    let direct = root.join(name);
    if direct.is_file() {
        return Some(direct);
    }
    let windows_name = format!("{name}.exe");
    let direct_exe = root.join(&windows_name);
    if direct_exe.is_file() {
        return Some(direct_exe);
    }
    for entry in std::fs::read_dir(root).ok()? {
        let entry = entry.ok()?;
        let path = entry.path();
        if path.is_dir() {
            if let Some(found) = find_binary(&path, name) {
                return Some(found);
            }
        } else if path
            .file_name()
            .and_then(|value| value.to_str())
            .map(|value| value == name || value == windows_name)
            .unwrap_or(false)
        {
            return Some(path);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn parses_sha256sum_lines() {
        let text = "aaaa  caddy_1_linux_amd64.tar.gz\nbbbb *other.zip\n";
        assert_eq!(
            checksum_for(text, "caddy_1_linux_amd64.tar.gz"),
            None,
            "short hashes are rejected"
        );
        let long = format!("{}  caddy_1_linux_amd64.tar.gz\n", "a".repeat(64));
        assert_eq!(
            checksum_for(&long, "caddy_1_linux_amd64.tar.gz").unwrap(),
            "a".repeat(64)
        );
    }

    #[test]
    fn extracts_a_zip_and_finds_the_binary() {
        let dir = tempfile::tempdir().expect("temp");
        let archive = dir.path().join("caddy_test.zip");
        {
            let file = std::fs::File::create(&archive).expect("zip file");
            let mut zip = zip::ZipWriter::new(file);
            zip.start_file("caddy", zip::write::SimpleFileOptions::default())
                .expect("entry");
            zip.write_all(b"binary").expect("write");
            zip.finish().expect("finish");
        }
        let out = dir.path().join("out");
        std::fs::create_dir_all(&out).expect("out");
        extract(&archive, &out).expect("extract");
        assert!(find_binary(&out, "caddy").is_some());
    }
}
