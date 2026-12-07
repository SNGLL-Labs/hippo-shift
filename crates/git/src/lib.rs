//! Local Git operations. Everything shells out to the `git` binary with an
//! argv-only command specification; there is no shell and no libgit2.

#![forbid(unsafe_code)]

use std::{path::Path, path::PathBuf};

use base64::Engine;
use forge_core::{CoreError, Result};
use forge_platform::{CommandSpec, ProcessOutput, git::Git, process::run_streaming};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct GitFileStatus {
    pub path: String,
    pub original_path: Option<String>,
    pub index_status: String,
    pub worktree_status: String,
    /// modified | added | deleted | renamed | untracked | conflict | other
    pub kind: String,
    pub staged: bool,
    pub conflict: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct GitStatus {
    pub repo_root: Option<String>,
    pub branch: Option<String>,
    pub upstream: Option<String>,
    pub ahead: i64,
    pub behind: i64,
    pub files: Vec<GitFileStatus>,
    pub clean: bool,
    pub conflicts: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct GitCommit {
    pub hash: String,
    pub author: String,
    pub email: String,
    pub date: String,
    pub message: String,
    pub files: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct GitBranch {
    pub name: String,
    pub is_remote: bool,
    pub is_current: bool,
    pub upstream: Option<String>,
    pub last_commit: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct GitRemote {
    pub name: String,
    pub url: String,
}

#[derive(Debug, Clone)]
pub struct GitRepo {
    pub root: PathBuf,
    pub git: Git,
}

impl GitRepo {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            git: Git::new(),
        }
    }

    pub async fn open(path: impl Into<PathBuf>) -> Result<Self> {
        let repo = Self::new(path);
        if !repo.git.is_repo(&repo.root).await {
            return Err(CoreError::Invalid(format!(
                "{} is not a git repository",
                repo.root.display()
            )));
        }
        let root = repo.git.root(&repo.root).await?;
        Ok(Self {
            root,
            git: repo.git,
        })
    }

    pub async fn status(&self) -> Result<GitStatus> {
        let raw = self
            .git
            .run_checked(&self.root, &["status", "--porcelain=v2", "--branch", "-z"])
            .await?;
        let mut status = parse_status(&raw);
        status.repo_root = Some(self.root.to_string_lossy().to_string());
        Ok(status)
    }

    pub async fn diff(&self, path: Option<&str>, staged: bool) -> Result<String> {
        let mut args: Vec<&str> = vec!["diff", "--no-color"];
        if staged {
            args.push("--cached");
        }
        if let Some(path) = path {
            args.push("--");
            args.push(path);
        }
        self.git.run_checked(&self.root, &args).await
    }

    pub async fn stage(&self, paths: &[String]) -> Result<()> {
        if paths.is_empty() {
            return Ok(());
        }
        let mut args = vec!["add", "--"];
        args.extend(paths.iter().map(String::as_str));
        self.git.run_checked(&self.root, &args).await?;
        Ok(())
    }

    pub async fn unstage(&self, paths: &[String]) -> Result<()> {
        if paths.is_empty() {
            return Ok(());
        }
        let mut args = vec!["restore", "--staged", "--"];
        args.extend(paths.iter().map(String::as_str));
        self.git.run_checked(&self.root, &args).await?;
        Ok(())
    }

    pub async fn discard(&self, paths: &[String], include_untracked: bool) -> Result<()> {
        if paths.is_empty() {
            return Ok(());
        }
        let status = self.status().await?;
        let tracked: Vec<&String> = paths
            .iter()
            .filter(|path| {
                status
                    .files
                    .iter()
                    .find(|file| &file.path == *path)
                    .map(|file| file.kind != "untracked")
                    .unwrap_or(false)
            })
            .collect();
        if !tracked.is_empty() {
            let mut args = vec!["restore", "--staged", "--worktree", "--"];
            args.extend(tracked.iter().map(|path| path.as_str()));
            self.git.run_checked(&self.root, &args).await?;
        }
        if include_untracked {
            let untracked: Vec<&String> = paths
                .iter()
                .filter(|path| {
                    status
                        .files
                        .iter()
                        .find(|file| &file.path == *path)
                        .map(|file| file.kind == "untracked")
                        .unwrap_or(false)
                })
                .collect();
            for path in untracked {
                let candidate = self.root.join(path);
                if candidate.starts_with(&self.root) && candidate.exists() {
                    std::fs::remove_file(&candidate).map_err(|error| {
                        CoreError::Other(format!("cannot remove {}: {error}", candidate.display()))
                    })?;
                }
            }
        }
        Ok(())
    }

    pub async fn commit(&self, message: &str) -> Result<Option<String>> {
        if message.trim().is_empty() {
            return Err(CoreError::Invalid("commit message is empty".into()));
        }
        let status = self.status().await?;
        if status.files.is_empty() {
            return Ok(None);
        }
        self.git
            .run_checked(&self.root, &["commit", "-m", message])
            .await?;
        Ok(Some(self.git.head(&self.root).await?))
    }

    pub async fn log(&self, limit: u32) -> Result<Vec<GitCommit>> {
        let limit = limit.clamp(1, 500).to_string();
        let raw = self
            .git
            .run_checked(
                &self.root,
                &[
                    "log",
                    "-n",
                    limit.as_str(),
                    "--date=iso-strict",
                    "--pretty=format:%x1e%H%x1f%an%x1f%ae%x1f%aI%x1f%s",
                    "--name-only",
                ],
            )
            .await?;
        Ok(parse_log(&raw))
    }

    pub async fn branches(&self) -> Result<Vec<GitBranch>> {
        let current = self.status().await.ok().and_then(|status| status.branch);
        let raw = self
            .git
            .run_checked(
                &self.root,
                &[
                    "for-each-ref",
                    "--format=%(refname)\t%(refname:short)\t%(upstream:short)\t%(objectname:short)",
                    "refs/heads",
                    "refs/remotes",
                ],
            )
            .await?;
        Ok(parse_branches(&raw, current.as_deref()))
    }

    pub async fn remotes(&self) -> Result<Vec<GitRemote>> {
        let raw = self.git.run_checked(&self.root, &["remote", "-v"]).await?;
        Ok(parse_remotes(&raw))
    }

    pub async fn switch(&self, name: &str) -> Result<()> {
        self.git.run_checked(&self.root, &["switch", name]).await?;
        Ok(())
    }

    pub async fn create_branch(&self, name: &str) -> Result<()> {
        self.git
            .run_checked(&self.root, &["switch", "-c", name])
            .await?;
        Ok(())
    }

    pub async fn rename_branch(&self, from: &str, to: &str) -> Result<()> {
        self.git
            .run_checked(&self.root, &["branch", "-m", from, to])
            .await?;
        Ok(())
    }

    pub async fn delete_branch(&self, name: &str, force: bool) -> Result<()> {
        let flag = if force { "-D" } else { "-d" };
        self.git
            .run_checked(&self.root, &["branch", flag, name])
            .await?;
        Ok(())
    }

    pub async fn publish_branch(&self, name: &str, remote: &str) -> Result<()> {
        self.git
            .run_checked(&self.root, &["push", "-u", remote, name])
            .await?;
        Ok(())
    }

    pub async fn fetch(&self, remote: Option<&str>) -> Result<String> {
        let mut args = vec!["fetch", "--prune"];
        if let Some(remote) = remote {
            args.push(remote);
        } else {
            args.push("--all");
        }
        self.git.run_checked(&self.root, &args).await
    }

    pub async fn pull(&self, remote: Option<&str>, branch: Option<&str>) -> Result<String> {
        let mut args = vec!["pull", "--ff-only"];
        if let Some(remote) = remote {
            args.push(remote);
            if let Some(branch) = branch {
                args.push(branch);
            }
        }
        self.git.run_checked(&self.root, &args).await
    }

    pub async fn push(
        &self,
        remote: Option<&str>,
        branch: Option<&str>,
        set_upstream: bool,
    ) -> Result<String> {
        let mut args = vec!["push"];
        if set_upstream {
            args.push("-u");
        }
        if let Some(remote) = remote {
            args.push(remote);
            if let Some(branch) = branch {
                args.push(branch);
            }
        }
        self.git.run_checked(&self.root, &args).await
    }

    pub async fn merge(&self, branch: &str, no_ff: bool) -> Result<String> {
        let mut args = vec!["merge"];
        if no_ff {
            args.push("--no-ff");
        }
        args.push(branch);
        self.git.run_checked(&self.root, &args).await
    }

    pub async fn stash(&self, message: &str) -> Result<()> {
        self.git
            .run_checked(&self.root, &["stash", "push", "-m", message])
            .await?;
        Ok(())
    }

    pub async fn stash_pop(&self) -> Result<()> {
        self.git.run_checked(&self.root, &["stash", "pop"]).await?;
        Ok(())
    }

    pub async fn default_remote(&self) -> Result<String> {
        let remotes = self.remotes().await?;
        Ok(remotes
            .first()
            .map(|remote| remote.name.clone())
            .unwrap_or_else(|| "origin".to_string()))
    }
}

/// Clones `url` into `destination`. The token, when present, is passed only in
/// the child environment through git's `http.extraheader` config.
pub async fn clone_repo<F>(
    url: &str,
    destination: &Path,
    branch: Option<&str>,
    token: Option<&str>,
    mut on_line: F,
) -> Result<ProcessOutput>
where
    F: FnMut(&str, bool) + Send,
{
    if destination.exists() {
        let mut entries = std::fs::read_dir(destination)
            .map_err(|error| CoreError::Other(format!("cannot read destination: {error}")))?;
        if entries.next().is_some() {
            return Err(CoreError::Invalid(
                "the destination directory is not empty".into(),
            ));
        }
    }
    if let Some(parent) = destination.parent() {
        std::fs::create_dir_all(parent)?;
    }

    let destination_text = destination.to_string_lossy().to_string();
    let mut spec = CommandSpec::new("git")
        .timeout(3600)
        .arg("clone")
        .arg("--progress");
    if let Some(branch) = branch {
        spec = spec.arg("--branch").arg(branch);
    }
    spec = spec.arg("--").arg(url).arg(destination_text.as_str());

    if let Some(token) = token.filter(|value| !value.trim().is_empty()) {
        let basic =
            base64::engine::general_purpose::STANDARD.encode(format!("x-access-token:{token}"));
        spec = spec
            .env("GIT_CONFIG_COUNT", "1")
            .env("GIT_CONFIG_KEY_0", "http.https://github.com/.extraheader")
            .env(
                "GIT_CONFIG_VALUE_0",
                format!("AUTHORIZATION: basic {basic}"),
            );
    }

    run_streaming(&spec, move |line, is_stderr| on_line(line, is_stderr)).await
}

fn parse_status(raw: &str) -> GitStatus {
    let mut branch = None;
    let mut upstream = None;
    let mut ahead = 0;
    let mut behind = 0;
    let mut files = Vec::new();
    let mut parts = raw.split('\0').peekable();

    while let Some(entry) = parts.next() {
        let entry = entry.trim_start_matches('\n');
        if entry.is_empty() {
            continue;
        }
        if let Some(header) = entry.strip_prefix("# ") {
            let mut fields = header.splitn(2, ' ');
            match (fields.next(), fields.next()) {
                (Some("branch.head"), Some(value)) => {
                    if value != "(detached)" {
                        branch = Some(value.to_string());
                    }
                }
                (Some("branch.upstream"), Some(value)) => upstream = Some(value.to_string()),
                (Some("branch.ab"), Some(value)) => {
                    for token in value.split_whitespace() {
                        if let Some(count) = token.strip_prefix('+') {
                            ahead = count.parse().unwrap_or(0);
                        } else if let Some(count) = token.strip_prefix('-') {
                            behind = count.parse().unwrap_or(0);
                        }
                    }
                }
                _ => {}
            }
            continue;
        }

        match entry.chars().next() {
            Some('1') => {
                let fields: Vec<&str> = entry.splitn(9, ' ').collect();
                if fields.len() == 9 {
                    files.push(file_status(fields[1], fields[8], None));
                }
            }
            Some('2') => {
                let fields: Vec<&str> = entry.splitn(10, ' ').collect();
                let original = parts.next().map(ToString::to_string);
                if fields.len() == 10 {
                    files.push(file_status(fields[1], fields[9], original));
                }
            }
            Some('u') => {
                let fields: Vec<&str> = entry.splitn(11, ' ').collect();
                if fields.len() == 11 {
                    let mut file = file_status(fields[1], fields[10], None);
                    file.kind = "conflict".to_string();
                    file.conflict = true;
                    files.push(file);
                }
            }
            Some('?') => {
                let path = entry[2..].to_string();
                files.push(GitFileStatus {
                    path,
                    original_path: None,
                    index_status: "?".into(),
                    worktree_status: "?".into(),
                    kind: "untracked".into(),
                    staged: false,
                    conflict: false,
                });
            }
            _ => {}
        }
    }

    files.sort_by(|a, b| a.path.cmp(&b.path));
    let conflicts = files.iter().any(|file| file.conflict);
    GitStatus {
        repo_root: None,
        branch,
        upstream,
        ahead,
        behind,
        clean: files.is_empty(),
        conflicts,
        files,
    }
}

fn file_status(xy: &str, path: &str, original: Option<String>) -> GitFileStatus {
    let mut chars = xy.chars();
    let index = chars.next().unwrap_or('.').to_string();
    let worktree = chars.next().unwrap_or('.').to_string();
    let staged = index != "." && index != " ";
    let conflict = matches!(xy, "DD" | "AU" | "UD" | "UA" | "DU" | "AA" | "UU")
        || index == "U"
        || worktree == "U";
    let kind = if conflict {
        "conflict"
    } else if xy.contains('R') {
        "renamed"
    } else if xy.contains('A') {
        "added"
    } else if xy.contains('D') {
        "deleted"
    } else if xy.contains('M') || xy.contains('T') {
        "modified"
    } else {
        "other"
    };
    GitFileStatus {
        path: path.to_string(),
        original_path: original,
        index_status: index,
        worktree_status: worktree,
        kind: kind.to_string(),
        staged,
        conflict,
    }
}

fn parse_log(raw: &str) -> Vec<GitCommit> {
    let mut commits = Vec::new();
    for block in raw.split('\u{1e}') {
        let block = block.trim_matches('\n');
        if block.is_empty() {
            continue;
        }
        let mut lines = block.splitn(2, '\n');
        let header = lines.next().unwrap_or_default();
        let fields: Vec<&str> = header.split('\u{1f}').collect();
        if fields.len() < 5 {
            continue;
        }
        let files = lines
            .next()
            .map(|text| {
                text.lines()
                    .map(str::trim)
                    .filter(|line| !line.is_empty())
                    .map(ToString::to_string)
                    .collect()
            })
            .unwrap_or_default();
        commits.push(GitCommit {
            hash: fields[0].to_string(),
            author: fields[1].to_string(),
            email: fields[2].to_string(),
            date: fields[3].to_string(),
            message: fields[4].to_string(),
            files,
        });
    }
    commits
}

fn parse_branches(raw: &str, current: Option<&str>) -> Vec<GitBranch> {
    let mut branches = Vec::new();
    for line in raw.lines() {
        let fields: Vec<&str> = line.split('\t').collect();
        if fields.len() < 4 {
            continue;
        }
        let full = fields[0];
        let name = fields[1];
        if name.ends_with("/HEAD") {
            continue;
        }
        let is_remote = full.starts_with("refs/remotes/");
        branches.push(GitBranch {
            name: name.to_string(),
            is_remote,
            is_current: current == Some(name),
            upstream: (!fields[2].is_empty()).then(|| fields[2].to_string()),
            last_commit: (!fields[3].is_empty()).then(|| fields[3].to_string()),
        });
    }
    branches
}

fn parse_remotes(raw: &str) -> Vec<GitRemote> {
    let mut remotes: Vec<GitRemote> = Vec::new();
    for line in raw.lines() {
        let mut fields = line.split_whitespace();
        let Some(name) = fields.next() else {
            continue;
        };
        let Some(url) = fields.next() else {
            continue;
        };
        if remotes.iter().any(|remote| remote.name == name) {
            continue;
        }
        remotes.push(GitRemote {
            name: name.to_string(),
            url: url.to_string(),
        });
    }
    remotes
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge_platform::process::find_executable;

    #[test]
    fn parses_porcelain_v2_status() {
        let raw = "# branch.oid abc\0# branch.head main\0# branch.upstream origin/main\0# branch.ab +2 -1\0\
                   1 .M N... 100644 100644 100644 abc def src/main.rs\0\
                   1 A. N... 000000 100644 100644 000 abc README.md\0\
                   2 R. N... 100644 100644 100644 abc def R100 src/new.rs\0src/old.rs\0\
                   ? notes.txt\0\
                   u UU N... 100644 100644 100644 100644 a b c src/conflict.rs\0";
        let status = parse_status(raw);
        assert_eq!(status.branch.as_deref(), Some("main"));
        assert_eq!(status.upstream.as_deref(), Some("origin/main"));
        assert_eq!((status.ahead, status.behind), (2, 1));
        assert_eq!(status.files.len(), 5);
        assert!(status.conflicts);
        assert!(
            status
                .files
                .iter()
                .any(|file| file.original_path.as_deref() == Some("src/old.rs"))
        );
        assert!(status.files.iter().any(|file| file.kind == "untracked"));
    }

    #[test]
    fn parses_commit_log_blocks() {
        let raw = "abc\u{1f}Ana\u{1f}ana@example.com\u{1f}2026-01-01T00:00:00Z\u{1f}feat: one\n\nsrc/a.rs\nsrc/b.rs\n\u{1e}\
                   def\u{1f}Luis\u{1f}luis@example.com\u{1f}2026-01-02T00:00:00Z\u{1f}fix: two\n\nsrc/c.rs\n\u{1e}";
        let commits = parse_log(raw);
        assert_eq!(commits.len(), 2);
        assert_eq!(commits[0].message, "feat: one");
        assert_eq!(commits[0].files, vec!["src/a.rs", "src/b.rs"]);
    }

    #[test]
    fn parses_remotes_once_per_name() {
        let remotes = parse_remotes(
            "origin\thttps://github.com/a/b.git (fetch)\norigin\thttps://github.com/a/b.git (push)\n",
        );
        assert_eq!(remotes.len(), 1);
        assert_eq!(remotes[0].name, "origin");
    }

    #[tokio::test]
    async fn stages_commits_and_reads_history() {
        if find_executable("git").is_none() {
            return;
        }
        let dir = tempfile::tempdir().expect("temp");
        let repo = GitRepo::new(dir.path());
        repo.git
            .run_checked(dir.path(), &["init"])
            .await
            .expect("init");
        repo.git
            .run_checked(dir.path(), &["config", "user.email", "test@example.com"])
            .await
            .expect("email");
        repo.git
            .run_checked(dir.path(), &["config", "user.name", "Test"])
            .await
            .expect("name");
        std::fs::write(dir.path().join("README.md"), "# demo").expect("write");
        repo.stage(&["README.md".into()]).await.expect("stage");
        let commit = repo
            .commit("feat: initial")
            .await
            .expect("commit")
            .expect("hash");
        assert_eq!(commit.len(), 40);
        let log = repo.log(10).await.expect("log");
        assert_eq!(log[0].message, "feat: initial");
        assert!(log[0].files.contains(&"README.md".to_string()));
        assert!(repo.status().await.expect("status").clean);

        let branches = repo.branches().await.expect("branches");
        assert!(branches.iter().any(|branch| branch.is_current));
    }
}
