use forge_core::{CoreError, Result};
use forge_github::{GithubClient, GithubRelease};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy)]
pub struct AdapterDef {
    pub id: &'static str,
    pub label: &'static str,
    pub owner: &'static str,
    pub repo: &'static str,
    pub binary: &'static str,
}

pub const CADDY: AdapterDef = AdapterDef {
    id: "caddy",
    label: "Caddy",
    owner: "caddyserver",
    repo: "caddy",
    binary: "caddy",
};

pub const RUSTFS: AdapterDef = AdapterDef {
    id: "rustfs",
    label: "RustFS",
    owner: "rustfs",
    repo: "rustfs",
    binary: "rustfs",
};

pub const SILO: AdapterDef = AdapterDef {
    id: "silo",
    label: "Silo",
    owner: "pgsty",
    repo: "silo",
    binary: "silo",
};

pub fn adapter(id: &str) -> Option<&'static AdapterDef> {
    match id {
        "caddy" => Some(&CADDY),
        "rustfs" => Some(&RUSTFS),
        "silo" => Some(&SILO),
        _ => None,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServiceVersion {
    pub version: String,
    pub tag: String,
    pub name: Option<String>,
    pub published_at: Option<String>,
    pub prerelease: bool,
    pub asset_name: Option<String>,
    pub asset_url: Option<String>,
    pub asset_size: Option<u64>,
    pub checksums_name: Option<String>,
    pub checksums_url: Option<String>,
}

pub fn platform() -> (&'static str, &'static str) {
    let os = if cfg!(target_os = "windows") {
        "windows"
    } else if cfg!(target_os = "macos") {
        "mac"
    } else {
        "linux"
    };
    let arch = if cfg!(target_arch = "aarch64") {
        "arm64"
    } else {
        "amd64"
    };
    (os, arch)
}

fn caddy_asset(version: &str, os: &str, arch: &str) -> String {
    let extension = if os == "windows" { "zip" } else { "tar.gz" };
    format!("caddy_{version}_{os}_{arch}.{extension}")
}

fn caddy_checksums(version: &str) -> String {
    format!("caddy_{version}_checksums.txt")
}

/// Fetches published versions and the matching asset for the current platform.
pub async fn list_versions(
    def: &AdapterDef,
    include_prerelease: bool,
) -> Result<Vec<ServiceVersion>> {
    let client = GithubClient::new(None);
    let releases = client
        .releases(def.owner, def.repo, 30)
        .await
        .map_err(|error| CoreError::Other(format!("github releases: {error}")))?;
    Ok(map_releases(def, releases, include_prerelease))
}

pub fn map_releases(
    def: &AdapterDef,
    releases: Vec<GithubRelease>,
    include_prerelease: bool,
) -> Vec<ServiceVersion> {
    let (os, arch) = platform();
    releases
        .into_iter()
        .filter(|release| !release.draft && (include_prerelease || !release.prerelease))
        .map(|release| {
            let version = release.tag_name.trim_start_matches(['v', 'V']).to_string();
            let (asset_name, checksums_name) = match def.id {
                "caddy" => (
                    Some(caddy_asset(&version, os, arch)),
                    Some(caddy_checksums(&version)),
                ),
                _ => (None, None),
            };
            let asset = asset_name.as_ref().and_then(|name| {
                release
                    .assets
                    .iter()
                    .find(|asset| &asset.name == name)
                    .map(|asset| {
                        (
                            asset.name.clone(),
                            asset.browser_download_url.clone(),
                            asset.size,
                        )
                    })
            });
            let checksums = checksums_name.as_ref().and_then(|name| {
                release
                    .assets
                    .iter()
                    .find(|asset| &asset.name == name)
                    .map(|asset| (asset.name.clone(), asset.browser_download_url.clone()))
            });
            ServiceVersion {
                version,
                tag: release.tag_name,
                name: release.name,
                published_at: release.published_at,
                prerelease: release.prerelease,
                asset_name: asset.as_ref().map(|(name, _, _)| name.clone()),
                asset_url: asset.as_ref().and_then(|(_, url, _)| url.clone()),
                asset_size: asset.as_ref().and_then(|(_, _, size)| *size),
                checksums_name: checksums.as_ref().map(|(name, _)| name.clone()),
                checksums_url: checksums.and_then(|(_, url)| url),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge_github::GithubReleaseAsset;

    fn release(tag: &str, name: &str, url: &str) -> GithubRelease {
        GithubRelease {
            tag_name: tag.into(),
            name: Some("release".into()),
            body: None,
            published_at: None,
            prerelease: false,
            draft: false,
            html_url: None,
            assets: vec![GithubReleaseAsset {
                name: name.into(),
                browser_download_url: Some(url.into()),
                size: Some(10),
            }],
        }
    }

    #[test]
    fn picks_the_platform_asset_and_checksums() {
        let (os, arch) = platform();
        let version = "2.10.2";
        let asset = caddy_asset(version, os, arch);
        let mut releases = vec![release("v2.10.2", &asset, "https://example/caddy.tar.gz")];
        releases[0].assets.push(GithubReleaseAsset {
            name: caddy_checksums(version),
            browser_download_url: Some("https://example/checksums.txt".into()),
            size: Some(10),
        });
        let mapped = map_releases(&CADDY, releases, false);
        assert_eq!(mapped[0].version, version);
        assert_eq!(mapped[0].asset_name.as_deref(), Some(asset.as_str()));
        assert!(mapped[0].checksums_url.is_some());
    }

    #[test]
    fn skips_prereleases_unless_enabled() {
        let mut releases = vec![release("v2.10.2", "x", "y")];
        releases[0].prerelease = true;
        assert!(map_releases(&CADDY, releases.clone(), false).is_empty());
        assert_eq!(map_releases(&CADDY, releases, true).len(), 1);
    }
}
