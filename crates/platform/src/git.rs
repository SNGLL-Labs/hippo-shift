use std::path::{Path, PathBuf};

use forge_core::{CoreError, Result};

use crate::process::{CommandSpec, ProcessOutput, run};

/// Thin wrapper over the `git` binary. Worktrees are a first-class git feature,
/// so shelling out to git is both safer and more complete than re-implementing
/// them with libgit2.
#[derive(Debug, Clone)]
pub struct Git {
    pub program: String,
}

impl Default for Git {
    fn default() -> Self {
        Self::new()
    }
}

impl Git {
    pub fn new() -> Self {
        Self {
            program: "git".to_string(),
        }
    }

    /// Runs git with argv-only arguments in `dir`.
    pub async fn run(&self, dir: &Path, args: &[&str]) -> Result<ProcessOutput> {
        self.exec(dir, args.iter().map(|arg| (*arg).to_string()).collect())
            .await
    }

    /// Runs git and returns trimmed stdout, failing on a non-zero exit code.
    pub async fn run_checked(&self, dir: &Path, args: &[&str]) -> Result<String> {
        self.exec_checked(dir, args.iter().map(|arg| (*arg).to_string()).collect())
            .await
    }

    async fn exec(&self, dir: &Path, args: Vec<String>) -> Result<ProcessOutput> {
        let mut spec = CommandSpec::new(&self.program)
            .args(args.iter().cloned())
            .cwd(dir)
            .timeout(180);
        spec.args.shrink_to_fit();
        run(&spec).await
    }

    async fn exec_checked(&self, dir: &Path, args: Vec<String>) -> Result<String> {
        let output = self.exec(dir, args.clone()).await?;
        if !output.success {
            return Err(CoreError::Other(format!(
                "git {} failed: {}",
                args.join(" "),
                output.combined().trim()
            )));
        }
        Ok(output.stdout.trim().to_string())
    }

    pub async fn is_repo(&self, dir: &Path) -> bool {
        match self
            .exec(
                dir,
                vec!["rev-parse".into(), "--is-inside-work-tree".into()],
            )
            .await
        {
            Ok(output) => output.success && output.stdout.trim() == "true",
            Err(_) => false,
        }
    }

    pub async fn root(&self, dir: &Path) -> Result<PathBuf> {
        let text = self
            .exec_checked(dir, vec!["rev-parse".into(), "--show-toplevel".into()])
            .await?;
        Ok(PathBuf::from(text))
    }

    pub async fn status_porcelain(&self, dir: &Path) -> Result<String> {
        self.exec_checked(
            dir,
            vec!["status".into(), "--porcelain".into(), "--".into()],
        )
        .await
    }

    pub async fn current_branch(&self, dir: &Path) -> Result<String> {
        self.exec_checked(
            dir,
            vec!["rev-parse".into(), "--abbrev-ref".into(), "HEAD".into()],
        )
        .await
    }

    pub async fn head(&self, dir: &Path) -> Result<String> {
        self.exec_checked(dir, vec!["rev-parse".into(), "HEAD".into()])
            .await
    }

    pub async fn create_worktree(&self, repo: &Path, target: &Path, branch: &str) -> Result<()> {
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let target_text = target.to_string_lossy().to_string();
        self.exec_checked(
            repo,
            vec![
                "worktree".into(),
                "add".into(),
                "-b".into(),
                branch.to_string(),
                target_text,
            ],
        )
        .await?;
        Ok(())
    }

    pub async fn create_worktree_or_resume(
        &self,
        repo: &Path,
        target: &Path,
        branch: &str,
    ) -> Result<()> {
        if target.exists() {
            return Ok(());
        }
        match self.create_worktree(repo, target, branch).await {
            Ok(()) => Ok(()),
            Err(first) => {
                let branch_ref = format!("refs/heads/{branch}");
                let branch_exists = self
                    .exec(
                        repo,
                        vec!["rev-parse".into(), "--verify".into(), branch_ref],
                    )
                    .await
                    .map(|output| output.success)
                    .unwrap_or(false);
                if !branch_exists {
                    return Err(first);
                }
                if let Some(parent) = target.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                self.exec_checked(
                    repo,
                    vec![
                        "worktree".into(),
                        "add".into(),
                        target.to_string_lossy().to_string(),
                        branch.to_string(),
                    ],
                )
                .await?;
                Ok(())
            }
        }
    }

    pub async fn add_all(&self, dir: &Path) -> Result<()> {
        self.exec_checked(dir, vec!["add".into(), "-A".into()])
            .await?;
        Ok(())
    }

    pub async fn commit_all(&self, dir: &Path, message: &str) -> Result<Option<String>> {
        self.add_all(dir).await?;
        let status = self.status_porcelain(dir).await?;
        if status.trim().is_empty() {
            return Ok(None);
        }
        self.exec_checked(dir, vec!["commit".into(), "-m".into(), message.to_string()])
            .await?;
        Ok(Some(self.head(dir).await?))
    }

    pub async fn tag(&self, dir: &Path, name: &str) -> Result<()> {
        self.exec_checked(dir, vec!["tag".into(), name.to_string()])
            .await?;
        Ok(())
    }

    pub async fn restore_paths(&self, dir: &Path, paths: &[String]) -> Result<()> {
        if paths.is_empty() {
            return Ok(());
        }
        let mut args = vec!["checkout".to_string(), "--".to_string()];
        args.extend(paths.iter().cloned());
        self.exec_checked(dir, args).await?;
        Ok(())
    }

    pub async fn diff(&self, dir: &Path, path: Option<&str>) -> Result<String> {
        let mut args = vec!["diff".to_string(), "--no-color".to_string()];
        if let Some(path) = path {
            args.push("--".to_string());
            args.push(path.to_string());
        }
        self.exec_checked(dir, args).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::process::find_executable;

    #[tokio::test]
    async fn creates_and_detects_a_worktree() {
        if find_executable("git").is_none() {
            return;
        }
        let dir = tempfile::tempdir().expect("temp dir");
        let repo = dir.path().join("repo");
        std::fs::create_dir_all(&repo).expect("create repo");
        let git = Git::new();
        git.exec_checked(&repo, vec!["init".into()])
            .await
            .expect("init");
        git.exec_checked(
            &repo,
            vec!["config".into(), "user.name".into(), "Hippo Shift CI".into()],
        )
        .await
        .expect("git user name");
        git.exec_checked(
            &repo,
            vec![
                "config".into(),
                "user.email".into(),
                "ci@hipposhift.local".into(),
            ],
        )
        .await
        .expect("git user email");
        std::fs::write(repo.join("README.md"), "# demo").expect("write");
        git.commit_all(&repo, "initial").await.expect("commit");
        assert!(git.is_repo(&repo).await);

        let target = dir.path().join("worktree");
        git.create_worktree(&repo, &target, "forge/test")
            .await
            .expect("worktree");
        assert!(target.join("README.md").exists());
        assert_eq!(
            git.current_branch(&target).await.expect("branch"),
            "forge/test"
        );
    }
}
