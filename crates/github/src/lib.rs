//! GitHub OAuth device flow, REST API and release metadata.

#![forbid(unsafe_code)]

use std::{error::Error, fmt};

use reqwest::{Client, StatusCode};
use serde::{Deserialize, Serialize};

const API: &str = "https://api.github.com";
const DEVICE_CODE_URL: &str = "https://github.com/login/device/code";
const ACCESS_TOKEN_URL: &str = "https://github.com/login/oauth/access_token";

#[derive(Debug)]
pub enum GithubError {
    Http(reqwest::Error),
    Status { code: u16, message: String },
    RateLimited { reset_at: Option<String> },
    Unauthorized,
    NotFound,
}

impl fmt::Display for GithubError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GithubError::Http(error) => write!(formatter, "GitHub request failed: {error}"),
            GithubError::Status { code, message } => {
                write!(formatter, "GitHub returned {code}: {message}")
            }
            GithubError::RateLimited { reset_at } => write!(
                formatter,
                "GitHub rate limit reached{}",
                reset_at
                    .as_deref()
                    .map(|value| format!("; resets at {value}"))
                    .unwrap_or_default()
            ),
            GithubError::Unauthorized => {
                write!(formatter, "GitHub authentication is missing or expired")
            }
            GithubError::NotFound => write!(formatter, "GitHub resource was not found"),
        }
    }
}

impl Error for GithubError {}

impl From<reqwest::Error> for GithubError {
    fn from(error: reqwest::Error) -> Self {
        GithubError::Http(error)
    }
}

pub type Result<T> = std::result::Result<T, GithubError>;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GithubUser {
    pub login: String,
    pub id: u64,
    pub avatar_url: Option<String>,
    pub name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GithubRepository {
    pub id: u64,
    pub full_name: String,
    pub name: String,
    pub description: Option<String>,
    pub private: bool,
    pub default_branch: Option<String>,
    pub clone_url: Option<String>,
    pub ssh_url: Option<String>,
    pub pushed_at: Option<String>,
    pub permissions: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GithubReleaseAsset {
    pub name: String,
    pub browser_download_url: Option<String>,
    pub size: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GithubRelease {
    pub tag_name: String,
    pub name: Option<String>,
    pub body: Option<String>,
    pub published_at: Option<String>,
    pub prerelease: bool,
    pub draft: bool,
    pub html_url: Option<String>,
    #[serde(default)]
    pub assets: Vec<GithubReleaseAsset>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GithubPullUser {
    pub login: String,
    pub avatar_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GithubPullRef {
    #[serde(rename = "ref")]
    pub ref_name: String,
    pub sha: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GithubPullRequest {
    pub number: u64,
    pub title: String,
    pub body: Option<String>,
    pub state: String,
    pub draft: bool,
    pub html_url: Option<String>,
    pub user: GithubPullUser,
    pub head: GithubPullRef,
    pub base: GithubPullRef,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
    pub merged: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GithubPullReview {
    pub id: u64,
    pub state: String,
    pub body: Option<String>,
    pub submitted_at: Option<String>,
    pub user: GithubPullUser,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GithubPullComment {
    pub id: u64,
    pub body: Option<String>,
    pub path: Option<String>,
    pub line: Option<u64>,
    pub created_at: Option<String>,
    pub user: GithubPullUser,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceCode {
    pub device_code: String,
    pub user_code: String,
    pub verification_uri: String,
    pub expires_in: u64,
    pub interval: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OAuthToken {
    pub access_token: String,
    pub token_type: Option<String>,
    pub scope: Option<String>,
}

#[derive(Debug, Clone)]
pub enum DevicePoll {
    Pending,
    SlowDown,
    Token(OAuthToken),
    Failed(String),
}

#[derive(Debug, Deserialize)]
struct OAuthError {
    error: String,
    error_description: Option<String>,
}

/// Starts the GitHub device flow. `client_id` is the public OAuth App id.
pub async fn start_device_flow(client_id: &str, scopes: &str) -> Result<DeviceCode> {
    let response = Client::new()
        .post(DEVICE_CODE_URL)
        .header("Accept", "application/json")
        .header("User-Agent", "HippoShift")
        .form(&[("client_id", client_id), ("scope", scopes)])
        .send()
        .await?;
    parse_status(response).await
}

/// Polls the device flow. GitHub uses HTTP 200 with an `error` field for
/// `authorization_pending` and `slow_down`.
pub async fn poll_device_token(client_id: &str, device_code: &str) -> Result<DevicePoll> {
    let response = Client::new()
        .post(ACCESS_TOKEN_URL)
        .header("Accept", "application/json")
        .header("User-Agent", "HippoShift")
        .form(&[
            ("client_id", client_id),
            ("device_code", device_code),
            ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
        ])
        .send()
        .await?;
    let status = response.status();
    let text = response.text().await?;
    if !status.is_success() {
        return Err(GithubError::Status {
            code: status.as_u16(),
            message: text,
        });
    }
    if let Ok(token) = serde_json::from_str::<OAuthToken>(&text) {
        return Ok(DevicePoll::Token(token));
    }
    let error: OAuthError = serde_json::from_str(&text).map_err(|_| GithubError::Status {
        code: 200,
        message: text.clone(),
    })?;
    Ok(match error.error.as_str() {
        "authorization_pending" => DevicePoll::Pending,
        "slow_down" => DevicePoll::SlowDown,
        other => DevicePoll::Failed(error.error_description.unwrap_or_else(|| other.to_string())),
    })
}

#[derive(Clone)]
pub struct GithubClient {
    http: Client,
    token: Option<String>,
}

impl GithubClient {
    pub fn new(token: Option<String>) -> Self {
        Self {
            http: Client::builder()
                .timeout(std::time::Duration::from_secs(30))
                .build()
                .unwrap_or_default(),
            token,
        }
    }

    pub fn with_token(token: impl Into<String>) -> Self {
        Self::new(Some(token.into()))
    }

    async fn request<T: for<'de> Deserialize<'de>>(
        &self,
        path: &str,
        etag: Option<&str>,
    ) -> Result<(Option<T>, Option<String>)> {
        let mut request = self
            .http
            .get(format!("{API}{path}"))
            .header("Accept", "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2022-11-28")
            .header("User-Agent", "HippoShift");
        if let Some(token) = &self.token {
            request = request.bearer_auth(token);
        }
        if let Some(etag) = etag {
            request = request.header("If-None-Match", etag);
        }
        let response = request.send().await?;
        if response.status() == StatusCode::NOT_MODIFIED {
            return Ok((None, etag.map(ToString::to_string)));
        }
        let etag_header = response
            .headers()
            .get("etag")
            .and_then(|value| value.to_str().ok())
            .map(ToString::to_string);
        let value = parse_status(response).await?;
        Ok((Some(value), etag_header))
    }

    pub async fn user(&self) -> Result<GithubUser> {
        let (user, _) = self.request::<GithubUser>("/user", None).await?;
        user.ok_or(GithubError::NotFound)
    }

    pub async fn repositories(&self, page: u32, per_page: u32) -> Result<Vec<GithubRepository>> {
        let (repos, _) = self
            .request::<Vec<GithubRepository>>(
                &format!(
                    "/user/repos?affiliation=owner,collaborator,organization_member&sort=updated&page={page}&per_page={per_page}"
                ),
                None,
            )
            .await?;
        Ok(repos.unwrap_or_default())
    }

    pub async fn latest_release(
        &self,
        owner: &str,
        repo: &str,
        etag: Option<&str>,
    ) -> Result<(Option<GithubRelease>, Option<String>)> {
        self.request::<GithubRelease>(&format!("/repos/{owner}/{repo}/releases/latest"), etag)
            .await
    }

    pub async fn releases(
        &self,
        owner: &str,
        repo: &str,
        per_page: u32,
    ) -> Result<Vec<GithubRelease>> {
        let (releases, _) = self
            .request::<Vec<GithubRelease>>(
                &format!("/repos/{owner}/{repo}/releases?per_page={per_page}"),
                None,
            )
            .await?;
        Ok(releases.unwrap_or_default())
    }

    pub async fn pull_requests(
        &self,
        owner: &str,
        repo: &str,
        state: &str,
    ) -> Result<Vec<GithubPullRequest>> {
        let (pulls, _) = self
            .request::<Vec<GithubPullRequest>>(
                &format!("/repos/{owner}/{repo}/pulls?state={state}&per_page=100"),
                None,
            )
            .await?;
        Ok(pulls.unwrap_or_default())
    }

    pub async fn pull_request(
        &self,
        owner: &str,
        repo: &str,
        number: u64,
    ) -> Result<GithubPullRequest> {
        let (pull, _) = self
            .request::<GithubPullRequest>(&format!("/repos/{owner}/{repo}/pulls/{number}"), None)
            .await?;
        pull.ok_or(GithubError::NotFound)
    }

    pub async fn pull_reviews(
        &self,
        owner: &str,
        repo: &str,
        number: u64,
    ) -> Result<Vec<GithubPullReview>> {
        let (rows, _) = self
            .request::<Vec<GithubPullReview>>(
                &format!("/repos/{owner}/{repo}/pulls/{number}/reviews"),
                None,
            )
            .await?;
        Ok(rows.unwrap_or_default())
    }

    pub async fn pull_comments(
        &self,
        owner: &str,
        repo: &str,
        number: u64,
    ) -> Result<Vec<GithubPullComment>> {
        let (rows, _) = self
            .request::<Vec<GithubPullComment>>(
                &format!("/repos/{owner}/{repo}/pulls/{number}/comments"),
                None,
            )
            .await?;
        Ok(rows.unwrap_or_default())
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn create_pull_request(
        &self,
        owner: &str,
        repo: &str,
        title: &str,
        head: &str,
        base: &str,
        body: &str,
        draft: bool,
    ) -> Result<GithubPullRequest> {
        let token = self.token.as_ref().ok_or(GithubError::Unauthorized)?;
        let response = self
            .http
            .post(format!("{API}/repos/{owner}/{repo}/pulls"))
            .bearer_auth(token)
            .header("Accept", "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2022-11-28")
            .header("User-Agent", "HippoShift")
            .json(&serde_json::json!({
                "title": title,
                "head": head,
                "base": base,
                "body": body,
                "draft": draft,
            }))
            .send()
            .await?;
        parse_status(response).await
    }
}

async fn parse_status<T: for<'de> Deserialize<'de>>(response: reqwest::Response) -> Result<T> {
    let status = response.status();
    if status == StatusCode::NOT_FOUND {
        return Err(GithubError::NotFound);
    }
    let text = response.text().await?;
    if status == StatusCode::UNAUTHORIZED {
        return Err(GithubError::Unauthorized);
    }
    if status.is_success() {
        return serde_json::from_str(&text).map_err(|error| GithubError::Status {
            code: status.as_u16(),
            message: format!("invalid JSON: {error}"),
        });
    }
    if text.contains("rate limit") {
        return Err(GithubError::RateLimited { reset_at: None });
    }
    let message = serde_json::from_str::<serde_json::Value>(&text)
        .ok()
        .and_then(|value| {
            value
                .get("message")
                .and_then(serde_json::Value::as_str)
                .map(ToString::to_string)
        })
        .unwrap_or(text);
    Err(GithubError::Status {
        code: status.as_u16(),
        message: truncate(&message, 400),
    })
}

fn truncate(text: &str, limit: usize) -> String {
    if text.len() <= limit {
        return text.to_string();
    }
    let mut end = limit;
    while !text.is_char_boundary(end) && end > 0 {
        end -= 1;
    }
    format!("{}Ã¢â‚¬Â¦", &text[..end])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_release_payload() {
        let release: GithubRelease = serde_json::from_str(
            r###"{
              "tag_name": "v1.2.0",
              "name": "Hippo Shift 1.2.0",
              "body": "## Changes",
              "published_at": "2026-12-01T10:00:00Z",
              "prerelease": false,
              "draft": false,
              "html_url": "https://github.com/acme/hippo/releases/tag/v1.2.0",
              "assets": [{"name":"latest.json","browser_download_url":"https://example/latest.json","size":10}]
            }"###,
        )
        .expect("release");
        assert_eq!(release.tag_name, "v1.2.0");
        assert_eq!(release.assets.len(), 1);
        assert!(!release.prerelease);
    }

    #[test]
    fn parses_device_token_and_error() {
        let token: OAuthToken = serde_json::from_str(
            r#"{"access_token":"gho_x","token_type":"bearer","scope":"read:user"}"#,
        )
        .expect("token");
        assert_eq!(token.access_token, "gho_x");
        let error: OAuthError =
            serde_json::from_str(r#"{"error":"authorization_pending"}"#).expect("error");
        assert_eq!(error.error, "authorization_pending");
    }
}
