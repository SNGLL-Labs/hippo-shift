use std::{path::Path, str::FromStr, time::Duration};

use forge_core::{CoreError, Result, ids::new_id, time::now_iso};
use sqlx::{
    SqlitePool,
    sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous},
};

use crate::models::{
    AgentPathRow, AgentRow, AiSubagentRow, ApiAuthProfileRow, ApiEndpointRow, ApprovalRow,
    AuditEntryRow, ChatAttachmentRow, ChatConversationRow, ChatMessageRow, ChatToolCallRow,
    CheckpointFileRow, CheckpointRow, ConversionRow, DashboardSummary, DatabaseCutoverRow,
    DatabaseEndpointRow, DatabaseFindingRow, DatabaseInstanceRow, DatabaseManualObjectRow,
    DatabaseMigrationRow, DatabaseObjectRow, DatabaseValidationRow, EndpointRow, EndpointScanRow,
    EndpointTestRunRow, GitBranchRow, GitCommitRow, GithubAccountRow, GithubRepositoryRow, JobRow,
    LocalServiceBackupRow, LocalServiceRow, LocalServiceVersionRow, NewPhase, PhaseRow,
    PlanVersionRow, ProjectGitStatusRow, ProjectLocationRow, ProjectRow, ProjectSkillRow,
    ProviderModelRow, ProviderRow, PullRequestRow, ReleaseNoteRow, RequirementRow, RunRow,
    SkillFileRow, SkillRow, SyncHistoryRow, TaskRow, UpdateHistoryRow, ValidationEvidenceRow,
    ValidationResultRow,
};

fn db_error(context: &str, error: sqlx::Error) -> CoreError {
    CoreError::Other(format!("{context}: {error}"))
}

async fn count_i64(pool: &SqlitePool, sql: &'static str) -> Result<i64> {
    sqlx::query_scalar::<_, i64>(sql)
        .fetch_one(pool)
        .await
        .map_err(|error| db_error("dashboard count", error))
}

#[derive(Clone)]
pub struct Db {
    pool: SqlitePool,
}

#[allow(clippy::too_many_arguments)]
impl Db {
    pub async fn connect(path: &Path) -> Result<Self> {
        let options = SqliteConnectOptions::new()
            .filename(path)
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal)
            .synchronous(SqliteSynchronous::Normal)
            .foreign_keys(true)
            .busy_timeout(Duration::from_secs(10));
        let pool = SqlitePoolOptions::new()
            .max_connections(5)
            .connect_with(options)
            .await
            .map_err(|error| db_error("opening database", error))?;
        Self::migrate(pool).await
    }

    pub async fn in_memory() -> Result<Self> {
        let options = SqliteConnectOptions::from_str("sqlite::memory:")
            .map_err(|error| db_error("parsing in-memory url", error))?
            .foreign_keys(true);
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(options)
            .await
            .map_err(|error| db_error("opening in-memory database", error))?;
        Self::migrate(pool).await
    }

    async fn migrate(pool: SqlitePool) -> Result<Self> {
        sqlx::migrate!("./migrations")
            .run(&pool)
            .await
            .map_err(|error| CoreError::Other(format!("running migrations: {error}")))?;
        Ok(Self { pool })
    }

    pub fn pool(&self) -> &SqlitePool {
        &self.pool
    }

    pub async fn ping(&self) -> Result<()> {
        sqlx::query("SELECT 1")
            .execute(&self.pool)
            .await
            .map_err(|error| db_error("ping", error))?;
        Ok(())
    }

    // ---------------------------------------------------------------- settings

    pub async fn setting_get(&self, key: &str) -> Result<Option<String>> {
        let value = sqlx::query_scalar::<_, String>("SELECT value FROM settings WHERE key = ?")
            .bind(key)
            .fetch_optional(&self.pool)
            .await
            .map_err(|error| db_error("reading setting", error))?;
        Ok(value)
    }

    pub async fn setting_set(&self, key: &str, value: &str) -> Result<()> {
        sqlx::query(
            "INSERT INTO settings (key, value) VALUES (?, ?)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        )
        .bind(key)
        .bind(value)
        .execute(&self.pool)
        .await
        .map_err(|error| db_error("writing setting", error))?;
        Ok(())
    }

    // ---------------------------------------------------------------- projects

    pub async fn project_create(
        &self,
        name: &str,
        root_path: &str,
        resolved_path: &str,
        is_git: bool,
        laravel_version: Option<&str>,
        php_constraint: Option<&str>,
    ) -> Result<ProjectRow> {
        let id = new_id();
        let timestamp = now_iso();
        sqlx::query(
            "INSERT INTO projects
             (id, name, root_path, resolved_path, is_git, laravel_version, php_constraint, status, created_at, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, 'active', ?, ?)",
        )
        .bind(&id)
        .bind(name)
        .bind(root_path)
        .bind(resolved_path)
        .bind(is_git)
        .bind(laravel_version)
        .bind(php_constraint)
        .bind(&timestamp)
        .bind(&timestamp)
        .execute(&self.pool)
        .await
        .map_err(|error| db_error("creating project", error))?;
        self.project_get(&id)
            .await?
            .ok_or_else(|| CoreError::NotFound("project after insert".into()))
    }

    pub async fn project_list(&self) -> Result<Vec<ProjectRow>> {
        sqlx::query_as::<_, ProjectRow>(
            "SELECT id, name, root_path, resolved_path, is_git, laravel_version, php_constraint,
                    status, last_scan_at, project_type, framework, remote_url, branch,
                    last_activity_at, migration_status, created_at, updated_at
             FROM projects ORDER BY updated_at DESC",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|error| db_error("listing projects", error))
    }

    pub async fn project_get(&self, id: &str) -> Result<Option<ProjectRow>> {
        sqlx::query_as::<_, ProjectRow>(
            "SELECT id, name, root_path, resolved_path, is_git, laravel_version, php_constraint,
                    status, last_scan_at, project_type, framework, remote_url, branch,
                    last_activity_at, migration_status, created_at, updated_at
             FROM projects WHERE id = ?",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| db_error("reading project", error))
    }

    pub async fn project_update_scan(
        &self,
        id: &str,
        laravel_version: Option<&str>,
        php_constraint: Option<&str>,
    ) -> Result<()> {
        let timestamp = now_iso();
        sqlx::query(
            "UPDATE projects SET laravel_version = ?, php_constraint = ?, last_scan_at = ?, updated_at = ? WHERE id = ?",
        )
        .bind(laravel_version)
        .bind(php_constraint)
        .bind(&timestamp)
        .bind(&timestamp)
        .bind(id)
        .execute(&self.pool)
        .await
        .map_err(|error| db_error("updating project", error))?;
        Ok(())
    }

    pub async fn project_delete(&self, id: &str) -> Result<()> {
        sqlx::query("DELETE FROM projects WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|error| db_error("deleting project", error))?;
        Ok(())
    }

    pub async fn project_update(
        &self,
        id: &str,
        name: &str,
        root_path: &str,
        resolved_path: &str,
        project_type: &str,
        framework: Option<&str>,
        remote_url: Option<&str>,
        branch: Option<&str>,
        migration_status: Option<&str>,
    ) -> Result<()> {
        let timestamp = now_iso();
        sqlx::query(
            "UPDATE projects SET name = ?, root_path = ?, resolved_path = ?, project_type = ?,
                    framework = ?, remote_url = ?, branch = ?, migration_status = ?,
                    last_activity_at = ?, updated_at = ? WHERE id = ?",
        )
        .bind(name)
        .bind(root_path)
        .bind(resolved_path)
        .bind(project_type)
        .bind(framework)
        .bind(remote_url)
        .bind(branch)
        .bind(migration_status)
        .bind(&timestamp)
        .bind(&timestamp)
        .bind(id)
        .execute(&self.pool)
        .await
        .map_err(|error| db_error("updating project metadata", error))?;
        Ok(())
    }

    pub async fn project_touch(&self, id: &str) -> Result<()> {
        let timestamp = now_iso();
        sqlx::query("UPDATE projects SET last_activity_at = ?, updated_at = ? WHERE id = ?")
            .bind(&timestamp)
            .bind(&timestamp)
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|error| db_error("touching project", error))?;
        Ok(())
    }

    // ------------------------------------------------------- project locations

    pub async fn project_locations_list(
        &self,
        project_id: &str,
    ) -> Result<Vec<ProjectLocationRow>> {
        sqlx::query_as::<_, ProjectLocationRow>(
            "SELECT id, project_id, kind, path, is_default, created_at
             FROM project_locations WHERE project_id = ? ORDER BY kind, created_at",
        )
        .bind(project_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| db_error("listing project locations", error))
    }

    pub async fn project_location_set(
        &self,
        project_id: &str,
        kind: &str,
        path: &str,
        is_default: bool,
    ) -> Result<ProjectLocationRow> {
        if !matches!(
            kind,
            "original" | "work" | "target" | "backups" | "logs" | "export"
        ) {
            return Err(CoreError::Invalid(format!("unknown location kind: {kind}")));
        }
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|error| db_error("starting location transaction", error))?;
        if is_default {
            sqlx::query(
                "UPDATE project_locations SET is_default = 0
                 WHERE project_id = ? AND kind = ?",
            )
            .bind(project_id)
            .bind(kind)
            .execute(&mut *tx)
            .await
            .map_err(|error| db_error("clearing default location", error))?;
        }
        let id = new_id();
        let timestamp = now_iso();
        sqlx::query(
            "INSERT INTO project_locations (id, project_id, kind, path, is_default, created_at)
             VALUES (?, ?, ?, ?, ?, ?)
             ON CONFLICT(project_id, kind, path) DO UPDATE SET is_default = excluded.is_default",
        )
        .bind(&id)
        .bind(project_id)
        .bind(kind)
        .bind(path)
        .bind(is_default)
        .bind(&timestamp)
        .execute(&mut *tx)
        .await
        .map_err(|error| db_error("saving project location", error))?;
        tx.commit()
            .await
            .map_err(|error| db_error("committing location", error))?;
        self.project_locations_list(project_id)
            .await?
            .into_iter()
            .find(|row| row.kind == kind && row.path == path)
            .ok_or_else(|| CoreError::NotFound("project location after insert".into()))
    }

    pub async fn project_location_delete(&self, project_id: &str, id: &str) -> Result<()> {
        sqlx::query("DELETE FROM project_locations WHERE id = ? AND project_id = ?")
            .bind(id)
            .bind(project_id)
            .execute(&self.pool)
            .await
            .map_err(|error| db_error("deleting project location", error))?;
        Ok(())
    }

    // ---------------------------------------------------------- update history

    pub async fn update_history_insert(
        &self,
        from_version: &str,
        to_version: Option<&str>,
        state: &str,
        error: Option<&str>,
    ) -> Result<String> {
        let id = new_id();
        let timestamp = now_iso();
        let finished = if matches!(state, "downloading" | "installing") {
            None
        } else {
            Some(timestamp.as_str())
        };
        sqlx::query(
            "INSERT INTO update_history
             (id, from_version, to_version, state, error, started_at, finished_at)
             VALUES (?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&id)
        .bind(from_version)
        .bind(to_version)
        .bind(state)
        .bind(error)
        .bind(&timestamp)
        .bind(finished)
        .execute(&self.pool)
        .await
        .map_err(|error| db_error("recording update", error))?;
        Ok(id)
    }

    pub async fn update_history_finish(
        &self,
        id: &str,
        state: &str,
        error: Option<&str>,
    ) -> Result<()> {
        sqlx::query("UPDATE update_history SET state = ?, error = ?, finished_at = ? WHERE id = ?")
            .bind(state)
            .bind(error)
            .bind(now_iso())
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|error| db_error("finishing update", error))?;
        Ok(())
    }

    pub async fn update_history_list(&self, limit: i64) -> Result<Vec<UpdateHistoryRow>> {
        sqlx::query_as::<_, UpdateHistoryRow>(
            "SELECT id, from_version, to_version, state, error, started_at, finished_at
             FROM update_history ORDER BY started_at DESC LIMIT ?",
        )
        .bind(limit)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| db_error("listing updates", error))
    }

    // ------------------------------------------------------- release notes cache

    pub async fn release_notes_upsert(&self, note: &ReleaseNoteRow) -> Result<()> {
        sqlx::query(
            "INSERT INTO release_notes_cache
             (version, name, body, published_at, prerelease, html_url, etag, fetched_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT(version) DO UPDATE SET
               name = excluded.name,
               body = excluded.body,
               published_at = excluded.published_at,
               prerelease = excluded.prerelease,
               html_url = excluded.html_url,
               etag = excluded.etag,
               fetched_at = excluded.fetched_at",
        )
        .bind(&note.version)
        .bind(&note.name)
        .bind(&note.body)
        .bind(&note.published_at)
        .bind(note.prerelease)
        .bind(&note.html_url)
        .bind(&note.etag)
        .bind(&note.fetched_at)
        .execute(&self.pool)
        .await
        .map_err(|error| db_error("caching release notes", error))?;
        Ok(())
    }

    pub async fn release_notes_list(&self, limit: i64) -> Result<Vec<ReleaseNoteRow>> {
        sqlx::query_as::<_, ReleaseNoteRow>(
            "SELECT version, name, body, published_at, prerelease, html_url, etag, fetched_at
             FROM release_notes_cache ORDER BY published_at DESC LIMIT ?",
        )
        .bind(limit)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| db_error("listing release notes", error))
    }

    pub async fn release_notes_get(&self, version: &str) -> Result<Option<ReleaseNoteRow>> {
        sqlx::query_as::<_, ReleaseNoteRow>(
            "SELECT version, name, body, published_at, prerelease, html_url, etag, fetched_at
             FROM release_notes_cache WHERE version = ?",
        )
        .bind(version)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| db_error("reading release notes", error))
    }

    // ------------------------------------------------------------- github auth

    pub async fn github_account_upsert(
        &self,
        login: &str,
        avatar_url: Option<&str>,
        scopes: Option<&str>,
        token_ref: &str,
    ) -> Result<GithubAccountRow> {
        let timestamp = now_iso();
        sqlx::query(
            "INSERT INTO github_accounts
             (id, login, avatar_url, scopes, token_ref, connected_at, last_checked)
             VALUES (?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT(login) DO UPDATE SET
               avatar_url = excluded.avatar_url,
               scopes = excluded.scopes,
               token_ref = excluded.token_ref,
               last_checked = excluded.last_checked",
        )
        .bind(new_id())
        .bind(login)
        .bind(avatar_url)
        .bind(scopes)
        .bind(token_ref)
        .bind(&timestamp)
        .bind(&timestamp)
        .execute(&self.pool)
        .await
        .map_err(|error| db_error("saving github account", error))?;
        self.github_account_get()
            .await?
            .ok_or_else(|| CoreError::NotFound("github account after insert".into()))
    }

    pub async fn github_account_get(&self) -> Result<Option<GithubAccountRow>> {
        sqlx::query_as::<_, GithubAccountRow>(
            "SELECT id, login, avatar_url, scopes, token_ref, connected_at, last_checked
             FROM github_accounts ORDER BY connected_at DESC LIMIT 1",
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| db_error("reading github account", error))
    }

    pub async fn github_account_delete(&self) -> Result<()> {
        sqlx::query("DELETE FROM github_accounts")
            .execute(&self.pool)
            .await
            .map_err(|error| db_error("deleting github account", error))?;
        Ok(())
    }

    pub async fn github_repositories_replace(
        &self,
        account_id: &str,
        rows: &[GithubRepositoryRow],
    ) -> Result<()> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|error| db_error("starting repositories transaction", error))?;
        sqlx::query("DELETE FROM github_repositories WHERE account_id = ?")
            .bind(account_id)
            .execute(&mut *tx)
            .await
            .map_err(|error| db_error("clearing repositories", error))?;
        for row in rows {
            sqlx::query(
                "INSERT INTO github_repositories
                 (id, account_id, github_id, full_name, description, private, default_branch,
                  clone_url, ssh_url, permissions, pushed_at, cached_at)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
            )
            .bind(&row.id)
            .bind(account_id)
            .bind(&row.github_id)
            .bind(&row.full_name)
            .bind(&row.description)
            .bind(row.private)
            .bind(&row.default_branch)
            .bind(&row.clone_url)
            .bind(&row.ssh_url)
            .bind(&row.permissions)
            .bind(&row.pushed_at)
            .bind(&row.cached_at)
            .execute(&mut *tx)
            .await
            .map_err(|error| db_error("saving github repository", error))?;
        }
        tx.commit()
            .await
            .map_err(|error| db_error("committing repositories", error))?;
        Ok(())
    }

    pub async fn github_repositories_list(
        &self,
        account_id: Option<&str>,
    ) -> Result<Vec<GithubRepositoryRow>> {
        match account_id {
            Some(account_id) => sqlx::query_as::<_, GithubRepositoryRow>(
                "SELECT id, account_id, github_id, full_name, description, private,
                        default_branch, clone_url, ssh_url, permissions, pushed_at, cached_at
                 FROM github_repositories WHERE account_id = ? ORDER BY full_name",
            )
            .bind(account_id)
            .fetch_all(&self.pool)
            .await
            .map_err(|error| db_error("listing github repositories", error)),
            None => sqlx::query_as::<_, GithubRepositoryRow>(
                "SELECT id, account_id, github_id, full_name, description, private,
                        default_branch, clone_url, ssh_url, permissions, pushed_at, cached_at
                 FROM github_repositories ORDER BY full_name",
            )
            .fetch_all(&self.pool)
            .await
            .map_err(|error| db_error("listing github repositories", error)),
        }
    }

    // -------------------------------------------------------------- git caches

    pub async fn project_git_status_set(&self, status: &ProjectGitStatusRow) -> Result<()> {
        sqlx::query(
            "INSERT INTO project_git_status
             (project_id, branch, upstream, ahead, behind, dirty, conflicts, last_checked)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT(project_id) DO UPDATE SET
               branch = excluded.branch,
               upstream = excluded.upstream,
               ahead = excluded.ahead,
               behind = excluded.behind,
               dirty = excluded.dirty,
               conflicts = excluded.conflicts,
               last_checked = excluded.last_checked",
        )
        .bind(&status.project_id)
        .bind(&status.branch)
        .bind(&status.upstream)
        .bind(status.ahead)
        .bind(status.behind)
        .bind(status.dirty)
        .bind(status.conflicts)
        .bind(&status.last_checked)
        .execute(&self.pool)
        .await
        .map_err(|error| db_error("saving git status", error))?;
        Ok(())
    }

    pub async fn project_git_status_get(
        &self,
        project_id: &str,
    ) -> Result<Option<ProjectGitStatusRow>> {
        sqlx::query_as::<_, ProjectGitStatusRow>(
            "SELECT project_id, branch, upstream, ahead, behind, dirty, conflicts, last_checked
             FROM project_git_status WHERE project_id = ?",
        )
        .bind(project_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| db_error("reading git status", error))
    }

    pub async fn git_commits_replace(
        &self,
        project_id: &str,
        commits: &[GitCommitRow],
    ) -> Result<()> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|error| db_error("starting commits transaction", error))?;
        sqlx::query("DELETE FROM git_commit_history WHERE project_id = ?")
            .bind(project_id)
            .execute(&mut *tx)
            .await
            .map_err(|error| db_error("clearing commits", error))?;
        for commit in commits {
            sqlx::query(
                "INSERT INTO git_commit_history
                 (id, project_id, hash, author, email, date, message, files_json, fetched_at)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
            )
            .bind(&commit.id)
            .bind(project_id)
            .bind(&commit.hash)
            .bind(&commit.author)
            .bind(&commit.email)
            .bind(&commit.date)
            .bind(&commit.message)
            .bind(&commit.files_json)
            .bind(&commit.fetched_at)
            .execute(&mut *tx)
            .await
            .map_err(|error| db_error("saving commit", error))?;
        }
        tx.commit()
            .await
            .map_err(|error| db_error("committing commit cache", error))?;
        Ok(())
    }

    pub async fn git_commits_list(
        &self,
        project_id: &str,
        limit: i64,
    ) -> Result<Vec<GitCommitRow>> {
        sqlx::query_as::<_, GitCommitRow>(
            "SELECT id, project_id, hash, author, email, date, message, files_json, fetched_at
             FROM git_commit_history WHERE project_id = ? ORDER BY date DESC LIMIT ?",
        )
        .bind(project_id)
        .bind(limit)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| db_error("listing commits", error))
    }

    pub async fn git_branches_replace(
        &self,
        project_id: &str,
        branches: &[GitBranchRow],
    ) -> Result<()> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|error| db_error("starting branches transaction", error))?;
        sqlx::query("DELETE FROM git_branches WHERE project_id = ?")
            .bind(project_id)
            .execute(&mut *tx)
            .await
            .map_err(|error| db_error("clearing branches", error))?;
        for branch in branches {
            sqlx::query(
                "INSERT INTO git_branches
                 (id, project_id, name, is_remote, is_current, upstream, last_commit, fetched_at)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
            )
            .bind(&branch.id)
            .bind(project_id)
            .bind(&branch.name)
            .bind(branch.is_remote)
            .bind(branch.is_current)
            .bind(&branch.upstream)
            .bind(&branch.last_commit)
            .bind(&branch.fetched_at)
            .execute(&mut *tx)
            .await
            .map_err(|error| db_error("saving branch", error))?;
        }
        tx.commit()
            .await
            .map_err(|error| db_error("committing branch cache", error))?;
        Ok(())
    }

    pub async fn git_branches_list(&self, project_id: &str) -> Result<Vec<GitBranchRow>> {
        sqlx::query_as::<_, GitBranchRow>(
            "SELECT id, project_id, name, is_remote, is_current, upstream, last_commit, fetched_at
             FROM git_branches WHERE project_id = ? ORDER BY is_remote, name",
        )
        .bind(project_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| db_error("listing branches", error))
    }

    pub async fn pull_requests_replace(
        &self,
        repo_full_name: &str,
        rows: &[PullRequestRow],
    ) -> Result<()> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|error| db_error("starting pull requests transaction", error))?;
        sqlx::query("DELETE FROM pull_request_cache WHERE repo_full_name = ?")
            .bind(repo_full_name)
            .execute(&mut *tx)
            .await
            .map_err(|error| db_error("clearing pull requests", error))?;
        for row in rows {
            sqlx::query(
                "INSERT INTO pull_request_cache
                 (id, repo_full_name, number, title, state, head_ref, base_ref, author, draft,
                  payload_json, cached_at)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
            )
            .bind(&row.id)
            .bind(repo_full_name)
            .bind(row.number)
            .bind(&row.title)
            .bind(&row.state)
            .bind(&row.head_ref)
            .bind(&row.base_ref)
            .bind(&row.author)
            .bind(row.draft)
            .bind(&row.payload_json)
            .bind(&row.cached_at)
            .execute(&mut *tx)
            .await
            .map_err(|error| db_error("saving pull request", error))?;
        }
        tx.commit()
            .await
            .map_err(|error| db_error("committing pull request cache", error))?;
        Ok(())
    }

    pub async fn pull_requests_list(&self, repo_full_name: &str) -> Result<Vec<PullRequestRow>> {
        sqlx::query_as::<_, PullRequestRow>(
            "SELECT id, repo_full_name, number, title, state, head_ref, base_ref, author, draft,
                    payload_json, cached_at
             FROM pull_request_cache WHERE repo_full_name = ? ORDER BY number DESC",
        )
        .bind(repo_full_name)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| db_error("listing pull requests", error))
    }

    // -------------------------------------------------------------- sync history

    pub async fn sync_history_insert(
        &self,
        project_id: &str,
        operation: &str,
        state: &str,
        detail: Option<&str>,
    ) -> Result<String> {
        let id = new_id();
        sqlx::query(
            "INSERT INTO sync_history (id, project_id, operation, state, detail, created_at)
             VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(&id)
        .bind(project_id)
        .bind(operation)
        .bind(state)
        .bind(detail)
        .bind(now_iso())
        .execute(&self.pool)
        .await
        .map_err(|error| db_error("recording sync", error))?;
        Ok(id)
    }

    pub async fn sync_history_list(
        &self,
        project_id: &str,
        limit: i64,
    ) -> Result<Vec<SyncHistoryRow>> {
        sqlx::query_as::<_, SyncHistoryRow>(
            "SELECT id, project_id, operation, state, detail, created_at
             FROM sync_history WHERE project_id = ? ORDER BY created_at DESC LIMIT ?",
        )
        .bind(project_id)
        .bind(limit)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| db_error("listing sync history", error))
    }

    // ------------------------------------------------------------ local services

    pub async fn local_services_list(&self) -> Result<Vec<LocalServiceRow>> {
        sqlx::query_as::<_, LocalServiceRow>(
            "SELECT id, adapter, name, active_version, port, data_path, config_path, state,
                    autostart, update_state, last_checked, created_at, updated_at
             FROM local_services ORDER BY name",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|error| db_error("listing local services", error))
    }

    pub async fn local_service_get(&self, id: &str) -> Result<Option<LocalServiceRow>> {
        sqlx::query_as::<_, LocalServiceRow>(
            "SELECT id, adapter, name, active_version, port, data_path, config_path, state,
                    autostart, update_state, last_checked, created_at, updated_at
             FROM local_services WHERE id = ?",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| db_error("reading local service", error))
    }

    pub async fn local_service_create(
        &self,
        adapter: &str,
        name: &str,
        port: i64,
        data_path: &str,
        config_path: Option<&str>,
    ) -> Result<LocalServiceRow> {
        let id = new_id();
        let timestamp = now_iso();
        sqlx::query(
            "INSERT INTO local_services
             (id, adapter, name, port, data_path, config_path, state, autostart, created_at, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, 'stopped', 0, ?, ?)",
        )
        .bind(&id)
        .bind(adapter)
        .bind(name)
        .bind(port)
        .bind(data_path)
        .bind(config_path)
        .bind(&timestamp)
        .bind(&timestamp)
        .execute(&self.pool)
        .await
        .map_err(|error| db_error("creating local service", error))?;
        self.local_service_get(&id)
            .await?
            .ok_or_else(|| CoreError::NotFound("local service after insert".into()))
    }

    pub async fn local_service_update_state(&self, id: &str, state: &str) -> Result<()> {
        sqlx::query("UPDATE local_services SET state = ?, updated_at = ? WHERE id = ?")
            .bind(state)
            .bind(now_iso())
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|error| db_error("updating service state", error))?;
        Ok(())
    }

    pub async fn local_service_set_active_version(&self, id: &str, version: &str) -> Result<()> {
        sqlx::query("UPDATE local_services SET active_version = ?, updated_at = ? WHERE id = ?")
            .bind(version)
            .bind(now_iso())
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|error| db_error("updating active service version", error))?;
        Ok(())
    }

    pub async fn local_service_set_port(&self, id: &str, port: i64) -> Result<()> {
        sqlx::query("UPDATE local_services SET port = ?, updated_at = ? WHERE id = ?")
            .bind(port)
            .bind(now_iso())
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|error| db_error("updating service port", error))?;
        Ok(())
    }

    pub async fn local_service_set_update_state(
        &self,
        id: &str,
        state: Option<&str>,
        latest_version: Option<&str>,
        last_checked: Option<&str>,
    ) -> Result<()> {
        sqlx::query(
            "UPDATE local_services SET update_state = ?, latest_version = ?, last_checked = ?, updated_at = ? WHERE id = ?",
        )
        .bind(state)
        .bind(latest_version)
        .bind(last_checked)
        .bind(now_iso())
        .bind(id)
        .execute(&self.pool)
        .await
        .map_err(|error| db_error("updating service update state", error))?;
        Ok(())
    }

    pub async fn local_services_reset_active(&self) -> Result<()> {
        sqlx::query(
            "UPDATE local_services SET state = 'stopped', updated_at = ?
             WHERE state IN ('running', 'starting', 'restarting', 'stopping')",
        )
        .bind(now_iso())
        .execute(&self.pool)
        .await
        .map_err(|error| db_error("resetting stale local services", error))?;
        Ok(())
    }

    pub async fn local_service_delete(&self, id: &str) -> Result<()> {
        sqlx::query("DELETE FROM local_services WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|error| db_error("deleting local service", error))?;
        Ok(())
    }

    pub async fn local_service_versions_list(
        &self,
        service_id: &str,
    ) -> Result<Vec<LocalServiceVersionRow>> {
        sqlx::query_as::<_, LocalServiceVersionRow>(
            "SELECT id, service_id, version, platform, binary_path, archive_url, sha256, status,
                    installed_at
             FROM local_service_versions WHERE service_id = ? ORDER BY installed_at DESC",
        )
        .bind(service_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| db_error("listing service versions", error))
    }

    pub async fn local_service_version_insert(
        &self,
        service_id: &str,
        version: &str,
        platform: &str,
        binary_path: &str,
        archive_url: Option<&str>,
        sha256: Option<&str>,
        active: bool,
    ) -> Result<LocalServiceVersionRow> {
        let id = new_id();
        sqlx::query(
            "INSERT INTO local_service_versions
             (id, service_id, version, platform, binary_path, archive_url, sha256, status, installed_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&id)
        .bind(service_id)
        .bind(version)
        .bind(platform)
        .bind(binary_path)
        .bind(archive_url)
        .bind(sha256)
        .bind(if active { "active" } else { "installed" })
        .bind(now_iso())
        .execute(&self.pool)
        .await
        .map_err(|error| db_error("saving service version", error))?;
        self.local_service_versions_list(service_id)
            .await?
            .into_iter()
            .find(|row| row.id == id)
            .ok_or_else(|| CoreError::NotFound("service version after insert".into()))
    }

    pub async fn local_service_versions_activate(
        &self,
        service_id: &str,
        version: &str,
    ) -> Result<()> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|error| db_error("starting version transaction", error))?;
        sqlx::query(
            "UPDATE local_service_versions SET status = 'installed'
             WHERE service_id = ? AND status = 'active'",
        )
        .bind(service_id)
        .execute(&mut *tx)
        .await
        .map_err(|error| db_error("deactivating service version", error))?;
        sqlx::query(
            "UPDATE local_service_versions SET status = 'active'
             WHERE service_id = ? AND version = ?",
        )
        .bind(service_id)
        .bind(version)
        .execute(&mut *tx)
        .await
        .map_err(|error| db_error("activating service version", error))?;
        sqlx::query("UPDATE local_services SET active_version = ?, updated_at = ? WHERE id = ?")
            .bind(version)
            .bind(now_iso())
            .bind(service_id)
            .execute(&mut *tx)
            .await
            .map_err(|error| db_error("updating active version pointer", error))?;
        tx.commit()
            .await
            .map_err(|error| db_error("committing version activation", error))?;
        Ok(())
    }

    pub async fn local_service_version_delete(
        &self,
        service_id: &str,
        version: &str,
    ) -> Result<()> {
        sqlx::query("DELETE FROM local_service_versions WHERE service_id = ? AND version = ?")
            .bind(service_id)
            .bind(version)
            .execute(&self.pool)
            .await
            .map_err(|error| db_error("deleting service version", error))?;
        Ok(())
    }

    pub async fn local_service_backup_insert(
        &self,
        service_id: &str,
        version: &str,
        path: &str,
    ) -> Result<LocalServiceBackupRow> {
        let id = new_id();
        sqlx::query(
            "INSERT INTO local_service_backups (id, service_id, version, path, created_at)
             VALUES (?, ?, ?, ?, ?)",
        )
        .bind(&id)
        .bind(service_id)
        .bind(version)
        .bind(path)
        .bind(now_iso())
        .execute(&self.pool)
        .await
        .map_err(|error| db_error("recording service backup", error))?;
        Ok(LocalServiceBackupRow {
            id,
            service_id: service_id.to_string(),
            version: version.to_string(),
            path: path.to_string(),
            created_at: now_iso(),
        })
    }

    // ------------------------------------------------------------- chat rail

    pub async fn chat_conversations_list(
        &self,
        project_id: Option<&str>,
    ) -> Result<Vec<ChatConversationRow>> {
        let query = match project_id {
            Some(_) => {
                "SELECT id, project_id, title, mode, engine_kind, strategy, provider_id, model_id,
                        agent_kind, agent_session_ref, created_at, updated_at, archived_at
                 FROM chat_conversations
                 WHERE archived_at IS NULL AND (project_id = ? OR project_id IS NULL)
                 ORDER BY updated_at DESC"
            }
            None => {
                "SELECT id, project_id, title, mode, engine_kind, strategy, provider_id, model_id,
                        agent_kind, agent_session_ref, created_at, updated_at, archived_at
                 FROM chat_conversations WHERE archived_at IS NULL
                 ORDER BY updated_at DESC"
            }
        };
        let mut request = sqlx::query_as::<_, ChatConversationRow>(query);
        if let Some(project_id) = project_id {
            request = request.bind(project_id);
        }
        request
            .fetch_all(&self.pool)
            .await
            .map_err(|error| db_error("listing chat conversations", error))
    }

    pub async fn chat_conversation_get(&self, id: &str) -> Result<Option<ChatConversationRow>> {
        sqlx::query_as::<_, ChatConversationRow>(
            "SELECT id, project_id, title, mode, engine_kind, strategy, provider_id, model_id,
                    agent_kind, agent_session_ref, created_at, updated_at, archived_at
             FROM chat_conversations WHERE id = ?",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| db_error("reading chat conversation", error))
    }

    pub async fn chat_conversation_create(
        &self,
        project_id: Option<&str>,
        title: &str,
        mode: &str,
        engine_kind: &str,
        strategy: &str,
        provider_id: Option<&str>,
        model_id: Option<&str>,
        agent_kind: Option<&str>,
    ) -> Result<ChatConversationRow> {
        let id = new_id();
        let timestamp = now_iso();
        sqlx::query(
            "INSERT INTO chat_conversations
             (id, project_id, title, mode, engine_kind, strategy, provider_id, model_id, agent_kind,
              created_at, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&id)
        .bind(project_id)
        .bind(title)
        .bind(mode)
        .bind(engine_kind)
        .bind(strategy)
        .bind(provider_id)
        .bind(model_id)
        .bind(agent_kind)
        .bind(&timestamp)
        .bind(&timestamp)
        .execute(&self.pool)
        .await
        .map_err(|error| db_error("creating chat conversation", error))?;
        self.chat_conversation_get(&id)
            .await?
            .ok_or_else(|| CoreError::NotFound("chat conversation after insert".into()))
    }

    pub async fn chat_conversation_update(
        &self,
        id: &str,
        title: &str,
        mode: &str,
        engine_kind: &str,
        strategy: &str,
        provider_id: Option<&str>,
        model_id: Option<&str>,
        agent_kind: Option<&str>,
        agent_session_ref: Option<&str>,
    ) -> Result<()> {
        sqlx::query(
            "UPDATE chat_conversations SET title = ?, mode = ?, engine_kind = ?, strategy = ?,
                    provider_id = ?, model_id = ?, agent_kind = ?, agent_session_ref = ?,
                    updated_at = ? WHERE id = ?",
        )
        .bind(title)
        .bind(mode)
        .bind(engine_kind)
        .bind(strategy)
        .bind(provider_id)
        .bind(model_id)
        .bind(agent_kind)
        .bind(agent_session_ref)
        .bind(now_iso())
        .bind(id)
        .execute(&self.pool)
        .await
        .map_err(|error| db_error("updating chat conversation", error))?;
        Ok(())
    }

    pub async fn chat_conversation_touch(&self, id: &str) -> Result<()> {
        sqlx::query("UPDATE chat_conversations SET updated_at = ? WHERE id = ?")
            .bind(now_iso())
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|error| db_error("touching chat conversation", error))?;
        Ok(())
    }

    pub async fn chat_conversation_delete(&self, id: &str) -> Result<()> {
        sqlx::query("DELETE FROM chat_conversations WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|error| db_error("deleting chat conversation", error))?;
        Ok(())
    }

    pub async fn chat_messages_list(&self, conversation_id: &str) -> Result<Vec<ChatMessageRow>> {
        sqlx::query_as::<_, ChatMessageRow>(
            "SELECT id, conversation_id, role, content, content_format, status, engine_kind,
                    model_id, error, created_at
             FROM chat_messages WHERE conversation_id = ? ORDER BY created_at",
        )
        .bind(conversation_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| db_error("listing chat messages", error))
    }

    pub async fn chat_message_create(
        &self,
        conversation_id: &str,
        role: &str,
        content: &str,
        status: &str,
        engine_kind: Option<&str>,
        model_id: Option<&str>,
        error: Option<&str>,
    ) -> Result<ChatMessageRow> {
        let id = new_id();
        let timestamp = now_iso();
        sqlx::query(
            "INSERT INTO chat_messages
             (id, conversation_id, role, content, status, engine_kind, model_id, error, created_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&id)
        .bind(conversation_id)
        .bind(role)
        .bind(content)
        .bind(status)
        .bind(engine_kind)
        .bind(model_id)
        .bind(error)
        .bind(&timestamp)
        .execute(&self.pool)
        .await
        .map_err(|error| db_error("creating chat message", error))?;
        self.chat_messages_list(conversation_id)
            .await?
            .into_iter()
            .find(|row| row.id == id)
            .ok_or_else(|| CoreError::NotFound("chat message after insert".into()))
    }

    pub async fn chat_message_update(
        &self,
        id: &str,
        content: &str,
        status: &str,
        error: Option<&str>,
    ) -> Result<()> {
        sqlx::query("UPDATE chat_messages SET content = ?, status = ?, error = ? WHERE id = ?")
            .bind(content)
            .bind(status)
            .bind(error)
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|error| db_error("updating chat message", error))?;
        Ok(())
    }

    pub async fn chat_attachment_create(
        &self,
        conversation_id: &str,
        message_id: Option<&str>,
        kind: &str,
        path: &str,
        sha256: Option<&str>,
        width: Option<i64>,
        height: Option<i64>,
        annotations_json: Option<&str>,
    ) -> Result<ChatAttachmentRow> {
        let id = new_id();
        let timestamp = now_iso();
        sqlx::query(
            "INSERT INTO chat_attachments
             (id, conversation_id, message_id, kind, path, sha256, width, height,
              annotations_json, created_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&id)
        .bind(conversation_id)
        .bind(message_id)
        .bind(kind)
        .bind(path)
        .bind(sha256)
        .bind(width)
        .bind(height)
        .bind(annotations_json)
        .bind(&timestamp)
        .execute(&self.pool)
        .await
        .map_err(|error| db_error("creating chat attachment", error))?;
        self.chat_attachments_list(conversation_id)
            .await?
            .into_iter()
            .find(|row| row.id == id)
            .ok_or_else(|| CoreError::NotFound("chat attachment after insert".into()))
    }

    pub async fn chat_attachments_attach(
        &self,
        conversation_id: &str,
        message_id: &str,
        attachment_ids: &[String],
    ) -> Result<()> {
        for attachment_id in attachment_ids {
            sqlx::query(
                "UPDATE chat_attachments SET message_id = ?
                 WHERE id = ? AND conversation_id = ? AND message_id IS NULL",
            )
            .bind(message_id)
            .bind(attachment_id)
            .bind(conversation_id)
            .execute(&self.pool)
            .await
            .map_err(|error| db_error("attaching chat attachment", error))?;
        }
        Ok(())
    }

    pub async fn chat_attachment_get(&self, id: &str) -> Result<Option<ChatAttachmentRow>> {
        sqlx::query_as::<_, ChatAttachmentRow>(
            "SELECT id, conversation_id, message_id, kind, path, thumb_path, sha256, width,
                    height, annotations_json, created_at
             FROM chat_attachments WHERE id = ?",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| db_error("reading chat attachment", error))
    }

    pub async fn chat_attachments_list(
        &self,
        conversation_id: &str,
    ) -> Result<Vec<ChatAttachmentRow>> {
        sqlx::query_as::<_, ChatAttachmentRow>(
            "SELECT id, conversation_id, message_id, kind, path, thumb_path, sha256, width,
                    height, annotations_json, created_at
             FROM chat_attachments WHERE conversation_id = ? ORDER BY created_at",
        )
        .bind(conversation_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| db_error("listing chat attachments", error))
    }

    pub async fn chat_tool_calls_list(&self, message_id: &str) -> Result<Vec<ChatToolCallRow>> {
        sqlx::query_as::<_, ChatToolCallRow>(
            "SELECT id, message_id, tool_name, arguments_json, status, approval_id, result_json,
                    created_at, finished_at
             FROM chat_tool_calls WHERE message_id = ? ORDER BY created_at",
        )
        .bind(message_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| db_error("listing chat tool calls", error))
    }

    pub async fn agent_paths_list(&self) -> Result<Vec<AgentPathRow>> {
        sqlx::query_as::<_, AgentPathRow>(
            "SELECT agent_kind, path, updated_at FROM agent_paths ORDER BY agent_kind",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|error| db_error("listing agent paths", error))
    }

    pub async fn agent_path_get(&self, kind: &str) -> Result<Option<AgentPathRow>> {
        sqlx::query_as::<_, AgentPathRow>(
            "SELECT agent_kind, path, updated_at FROM agent_paths WHERE agent_kind = ?",
        )
        .bind(kind)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| db_error("reading agent path", error))
    }

    pub async fn agent_path_set(&self, kind: &str, path: &str) -> Result<()> {
        if path.trim().is_empty() {
            sqlx::query("DELETE FROM agent_paths WHERE agent_kind = ?")
                .bind(kind)
                .execute(&self.pool)
                .await
                .map_err(|error| db_error("clearing agent path", error))?;
            return Ok(());
        }
        sqlx::query(
            "INSERT INTO agent_paths (agent_kind, path, updated_at) VALUES (?, ?, ?)
             ON CONFLICT(agent_kind) DO UPDATE SET path = excluded.path, updated_at = excluded.updated_at",
        )
        .bind(kind)
        .bind(path.trim())
        .bind(now_iso())
        .execute(&self.pool)
        .await
        .map_err(|error| db_error("saving agent path", error))?;
        Ok(())
    }
    // ------------------------------------------------------------- databases

    pub async fn database_instance_list(&self) -> Result<Vec<DatabaseInstanceRow>> {
        sqlx::query_as::<_, DatabaseInstanceRow>(
            "SELECT id, engine, version, container_name, port, database_name, username,
                    data_path, state, created_at, updated_at
             FROM database_instances ORDER BY created_at DESC",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|error| db_error("listing database instances", error))
    }

    pub async fn database_instance_get(&self, id: &str) -> Result<Option<DatabaseInstanceRow>> {
        sqlx::query_as::<_, DatabaseInstanceRow>(
            "SELECT id, engine, version, container_name, port, database_name, username,
                    data_path, state, created_at, updated_at
             FROM database_instances WHERE id = ?",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| db_error("reading database instance", error))
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn database_instance_create(
        &self,
        id: &str,
        engine: &str,
        version: &str,
        container_name: &str,
        port: i64,
        database_name: &str,
        username: &str,
        data_path: &str,
        state: &str,
    ) -> Result<DatabaseInstanceRow> {
        let timestamp = now_iso();
        sqlx::query(
            "INSERT INTO database_instances
             (id, engine, version, container_name, port, database_name, username, data_path,
              state, created_at, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(id)
        .bind(engine)
        .bind(version)
        .bind(container_name)
        .bind(port)
        .bind(database_name)
        .bind(username)
        .bind(data_path)
        .bind(state)
        .bind(&timestamp)
        .bind(&timestamp)
        .execute(&self.pool)
        .await
        .map_err(|error| db_error("creating database instance", error))?;
        self.database_instance_get(id)
            .await?
            .ok_or_else(|| CoreError::NotFound("database instance after insert".into()))
    }

    pub async fn database_instance_set_state(&self, id: &str, state: &str) -> Result<()> {
        sqlx::query("UPDATE database_instances SET state = ?, updated_at = ? WHERE id = ?")
            .bind(state)
            .bind(now_iso())
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|error| db_error("updating database state", error))?;
        Ok(())
    }

    pub async fn database_instance_delete(&self, id: &str) -> Result<()> {
        sqlx::query("DELETE FROM database_instances WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|error| db_error("deleting database instance", error))?;
        Ok(())
    }

    // ------------------------------------------------------------------ skills

    pub async fn skill_list(&self) -> Result<Vec<SkillRow>> {
        sqlx::query_as::<_, SkillRow>(
            "SELECT s.id, s.slug, s.name, s.description, s.version, s.source_kind,
                    s.source_ref, s.license, s.checksum, s.path,
                    (SELECT COUNT(*) FROM skill_files f WHERE f.skill_id = s.id) AS file_count,
                    s.created_at, s.updated_at
             FROM skills s ORDER BY s.name COLLATE NOCASE",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|error| db_error("listing skills", error))
    }

    pub async fn skill_get(&self, id: &str) -> Result<Option<SkillRow>> {
        sqlx::query_as::<_, SkillRow>(
            "SELECT s.id, s.slug, s.name, s.description, s.version, s.source_kind,
                    s.source_ref, s.license, s.checksum, s.path,
                    (SELECT COUNT(*) FROM skill_files f WHERE f.skill_id = s.id) AS file_count,
                    s.created_at, s.updated_at
             FROM skills s WHERE s.id = ?",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| db_error("reading skill", error))
    }

    pub async fn skill_get_by_slug(&self, slug: &str) -> Result<Option<SkillRow>> {
        sqlx::query_as::<_, SkillRow>(
            "SELECT s.id, s.slug, s.name, s.description, s.version, s.source_kind,
                    s.source_ref, s.license, s.checksum, s.path,
                    (SELECT COUNT(*) FROM skill_files f WHERE f.skill_id = s.id) AS file_count,
                    s.created_at, s.updated_at
             FROM skills s WHERE s.slug = ?",
        )
        .bind(slug)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| db_error("reading skill by slug", error))
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn skill_create(
        &self,
        slug: &str,
        name: &str,
        description: &str,
        version: Option<&str>,
        source_kind: &str,
        source_ref: Option<&str>,
        license: Option<&str>,
        checksum: &str,
        path: &str,
        files: &[(String, Option<String>, i64)],
    ) -> Result<SkillRow> {
        let id = new_id();
        let timestamp = now_iso();
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|error| db_error("starting skill import", error))?;
        sqlx::query(
            "INSERT INTO skills
             (id, slug, name, description, version, source_kind, source_ref, license,
              checksum, path, created_at, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&id)
        .bind(slug)
        .bind(name)
        .bind(description)
        .bind(version)
        .bind(source_kind)
        .bind(source_ref)
        .bind(license)
        .bind(checksum)
        .bind(path)
        .bind(&timestamp)
        .bind(&timestamp)
        .execute(&mut *tx)
        .await
        .map_err(|error| db_error("creating skill", error))?;
        for (relative_path, sha256, size) in files {
            sqlx::query(
                "INSERT INTO skill_files (skill_id, relative_path, sha256, size)
                 VALUES (?, ?, ?, ?)",
            )
            .bind(&id)
            .bind(relative_path)
            .bind(sha256)
            .bind(size)
            .execute(&mut *tx)
            .await
            .map_err(|error| db_error("recording skill file", error))?;
        }
        tx.commit()
            .await
            .map_err(|error| db_error("committing skill import", error))?;
        self.skill_get(&id)
            .await?
            .ok_or_else(|| CoreError::NotFound("skill after insert".into()))
    }

    pub async fn skill_files_list(&self, skill_id: &str) -> Result<Vec<SkillFileRow>> {
        sqlx::query_as::<_, SkillFileRow>(
            "SELECT skill_id, relative_path, sha256, size FROM skill_files
             WHERE skill_id = ? ORDER BY relative_path",
        )
        .bind(skill_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| db_error("listing skill files", error))
    }

    pub async fn skill_delete(&self, id: &str) -> Result<()> {
        sqlx::query("DELETE FROM skills WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|error| db_error("deleting skill", error))?;
        Ok(())
    }

    pub async fn project_skills_list(&self, project_id: &str) -> Result<Vec<ProjectSkillRow>> {
        sqlx::query_as::<_, ProjectSkillRow>(
            "SELECT project_id, skill_id, enabled, materialized, materialized_path, created_at
             FROM project_skills WHERE project_id = ? ORDER BY created_at",
        )
        .bind(project_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| db_error("listing project skills", error))
    }

    pub async fn project_skills_active(&self, project_id: &str) -> Result<Vec<SkillRow>> {
        sqlx::query_as::<_, SkillRow>(
            "SELECT s.id, s.slug, s.name, s.description, s.version, s.source_kind,
                    s.source_ref, s.license, s.checksum, s.path,
                    (SELECT COUNT(*) FROM skill_files f WHERE f.skill_id = s.id) AS file_count,
                    s.created_at, s.updated_at
             FROM skills s
             JOIN project_skills p ON p.skill_id = s.id
             WHERE p.project_id = ? AND p.enabled = 1
             ORDER BY s.name COLLATE NOCASE",
        )
        .bind(project_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| db_error("listing active project skills", error))
    }

    pub async fn project_skill_set(
        &self,
        project_id: &str,
        skill_id: &str,
        enabled: bool,
    ) -> Result<ProjectSkillRow> {
        let timestamp = now_iso();
        sqlx::query(
            "INSERT INTO project_skills (project_id, skill_id, enabled, materialized, created_at)
             VALUES (?, ?, ?, 0, ?)
             ON CONFLICT(project_id, skill_id) DO UPDATE SET enabled = excluded.enabled",
        )
        .bind(project_id)
        .bind(skill_id)
        .bind(enabled)
        .bind(&timestamp)
        .execute(&self.pool)
        .await
        .map_err(|error| db_error("saving project skill", error))?;
        self.project_skill_get(project_id, skill_id)
            .await?
            .ok_or_else(|| CoreError::NotFound("project skill after insert".into()))
    }

    pub async fn project_skill_get(
        &self,
        project_id: &str,
        skill_id: &str,
    ) -> Result<Option<ProjectSkillRow>> {
        sqlx::query_as::<_, ProjectSkillRow>(
            "SELECT project_id, skill_id, enabled, materialized, materialized_path, created_at
             FROM project_skills WHERE project_id = ? AND skill_id = ?",
        )
        .bind(project_id)
        .bind(skill_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| db_error("reading project skill", error))
    }

    pub async fn project_skill_materialized(
        &self,
        project_id: &str,
        skill_id: &str,
        path: &str,
    ) -> Result<()> {
        sqlx::query(
            "UPDATE project_skills SET materialized = 1, materialized_path = ?
             WHERE project_id = ? AND skill_id = ?",
        )
        .bind(path)
        .bind(project_id)
        .bind(skill_id)
        .execute(&self.pool)
        .await
        .map_err(|error| db_error("recording materialized skill", error))?;
        Ok(())
    }

    // -------------------------------------------------------------- dashboard

    pub async fn dashboard_summary(&self) -> Result<DashboardSummary> {
        let projects = count_i64(&self.pool, "SELECT COUNT(*) FROM projects").await?;
        let runs_running = count_i64(
            &self.pool,
            "SELECT COUNT(*) FROM runs WHERE state = 'running'",
        )
        .await?;
        let runs_paused = count_i64(
            &self.pool,
            "SELECT COUNT(*) FROM runs WHERE state = 'paused'",
        )
        .await?;
        let runs_completed = count_i64(
            &self.pool,
            "SELECT COUNT(*) FROM runs WHERE state = 'completed'",
        )
        .await?;
        let runs_failed = count_i64(
            &self.pool,
            "SELECT COUNT(*) FROM runs WHERE state = 'failed'",
        )
        .await?;
        let healthy_agents = count_i64(
            &self.pool,
            "SELECT COUNT(*) FROM agents WHERE acp_supported = 1 AND executable_path IS NOT NULL",
        )
        .await?;
        let configured_providers = count_i64(
            &self.pool,
            "SELECT COUNT(*) FROM providers WHERE credential_ref IS NOT NULL AND enabled = 1",
        )
        .await?;
        let tokens_in = count_i64(
            &self.pool,
            "SELECT COALESCE(SUM(tokens_in), 0) FROM task_attempts",
        )
        .await?;
        let tokens_out = count_i64(
            &self.pool,
            "SELECT COALESCE(SUM(tokens_out), 0) FROM task_attempts",
        )
        .await?;

        let estimated_cost_usd =
            sqlx::query_scalar::<_, f64>("SELECT COALESCE(SUM(cost_usd), 0.0) FROM task_attempts")
                .fetch_one(&self.pool)
                .await
                .map_err(|error| db_error("dashboard cost", error))?;

        let last_analysis_at =
            sqlx::query_scalar::<_, Option<String>>("SELECT MAX(created_at) FROM analysis_reports")
                .fetch_one(&self.pool)
                .await
                .map_err(|error| db_error("dashboard analysis", error))?;

        let last_activity_at =
            sqlx::query_scalar::<_, Option<String>>("SELECT MAX(updated_at) FROM runs")
                .fetch_one(&self.pool)
                .await
                .map_err(|error| db_error("dashboard activity", error))?;

        Ok(DashboardSummary {
            projects,
            runs_running,
            runs_paused,
            runs_completed,
            runs_failed,
            last_analysis_at,
            last_activity_at,
            healthy_agents,
            configured_providers,
            tokens_in,
            tokens_out,
            estimated_cost_usd,
        })
    }

    // ------------------------------------------------------------ requirements

    pub async fn requirement_upsert(
        &self,
        tool: &str,
        required: Option<&str>,
        installed: Option<&str>,
        status: &str,
        platform: &str,
        install_method: Option<&str>,
        error: Option<&str>,
    ) -> Result<()> {
        let id = new_id();
        let timestamp = now_iso();
        sqlx::query(
            "INSERT INTO requirements
             (id, tool, required, installed, status, platform, install_method, error, checked_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT(tool) DO UPDATE SET
               required = excluded.required,
               installed = excluded.installed,
               status = excluded.status,
               platform = excluded.platform,
               install_method = excluded.install_method,
               error = excluded.error,
               checked_at = excluded.checked_at",
        )
        .bind(&id)
        .bind(tool)
        .bind(required)
        .bind(installed)
        .bind(status)
        .bind(platform)
        .bind(install_method)
        .bind(error)
        .bind(&timestamp)
        .execute(&self.pool)
        .await
        .map_err(|error| db_error("upserting requirement", error))?;
        Ok(())
    }

    pub async fn requirement_list(&self) -> Result<Vec<RequirementRow>> {
        sqlx::query_as::<_, RequirementRow>(
            "SELECT id, tool, required, installed, status, platform, install_method, error, checked_at
             FROM requirements ORDER BY tool",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|error| db_error("listing requirements", error))
    }

    // --------------------------------------------------------------- providers

    pub async fn provider_create(
        &self,
        kind: &str,
        label: &str,
        base_url: &str,
        credential_ref: Option<&str>,
    ) -> Result<ProviderRow> {
        let id = new_id();
        let timestamp = now_iso();
        sqlx::query(
            "INSERT INTO providers (id, kind, label, base_url, credential_ref, enabled, created_at, updated_at)
             VALUES (?, ?, ?, ?, ?, 1, ?, ?)",
        )
        .bind(&id)
        .bind(kind)
        .bind(label)
        .bind(base_url)
        .bind(credential_ref)
        .bind(&timestamp)
        .bind(&timestamp)
        .execute(&self.pool)
        .await
        .map_err(|error| db_error("creating provider", error))?;
        self.provider_get(&id)
            .await?
            .ok_or_else(|| CoreError::NotFound("provider after insert".into()))
    }

    pub async fn provider_update(
        &self,
        id: &str,
        kind: &str,
        label: &str,
        base_url: &str,
        enabled: bool,
    ) -> Result<()> {
        sqlx::query(
            "UPDATE providers SET kind = ?, label = ?, base_url = ?, enabled = ?, updated_at = ? WHERE id = ?",
        )
        .bind(kind)
        .bind(label)
        .bind(base_url)
        .bind(enabled)
        .bind(now_iso())
        .bind(id)
        .execute(&self.pool)
        .await
        .map_err(|error| db_error("updating provider", error))?;
        Ok(())
    }

    pub async fn provider_set_credential(&self, id: &str, reference: Option<&str>) -> Result<()> {
        sqlx::query("UPDATE providers SET credential_ref = ?, updated_at = ? WHERE id = ?")
            .bind(reference)
            .bind(now_iso())
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|error| db_error("setting provider credential", error))?;
        Ok(())
    }

    pub async fn provider_list(&self) -> Result<Vec<ProviderRow>> {
        sqlx::query_as::<_, ProviderRow>(
            "SELECT id, kind, label, base_url, credential_ref, enabled, created_at, updated_at
             FROM providers ORDER BY created_at",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|error| db_error("listing providers", error))
    }

    pub async fn provider_get(&self, id: &str) -> Result<Option<ProviderRow>> {
        sqlx::query_as::<_, ProviderRow>(
            "SELECT id, kind, label, base_url, credential_ref, enabled, created_at, updated_at
             FROM providers WHERE id = ?",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| db_error("reading provider", error))
    }

    pub async fn provider_delete(&self, id: &str) -> Result<()> {
        sqlx::query("DELETE FROM providers WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|error| db_error("deleting provider", error))?;
        Ok(())
    }

    pub async fn provider_models_replace(
        &self,
        provider_id: &str,
        models: &[ProviderModelRow],
    ) -> Result<()> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|error| db_error("beginning transaction", error))?;
        sqlx::query("DELETE FROM provider_models WHERE provider_id = ?")
            .bind(provider_id)
            .execute(&mut *tx)
            .await
            .map_err(|error| db_error("clearing provider models", error))?;
        for model in models {
            sqlx::query(
                "INSERT INTO provider_models
                 (id, provider_id, model_id, purpose, context_window, input_price, output_price, available)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
            )
            .bind(if model.id.is_empty() { new_id() } else { model.id.clone() })
            .bind(provider_id)
            .bind(&model.model_id)
            .bind(&model.purpose)
            .bind(model.context_window)
            .bind(model.input_price)
            .bind(model.output_price)
            .bind(model.available)
            .execute(&mut *tx)
            .await
            .map_err(|error| db_error("inserting provider model", error))?;
        }
        tx.commit()
            .await
            .map_err(|error| db_error("committing provider models", error))?;
        Ok(())
    }

    pub async fn provider_models_list(&self, provider_id: &str) -> Result<Vec<ProviderModelRow>> {
        sqlx::query_as::<_, ProviderModelRow>(
            "SELECT id, provider_id, model_id, purpose, context_window, input_price, output_price, available
             FROM provider_models WHERE provider_id = ? ORDER BY model_id, purpose",
        )
        .bind(provider_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| db_error("listing provider models", error))
    }

    pub async fn model_id_for_purpose(
        &self,
        provider_id: &str,
        purpose: &str,
    ) -> Result<Option<String>> {
        let value = sqlx::query_scalar::<_, String>(
            "SELECT model_id FROM provider_models
             WHERE provider_id = ? AND purpose = ? AND available = 1
             ORDER BY model_id LIMIT 1",
        )
        .bind(provider_id)
        .bind(purpose)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| db_error("selecting model for purpose", error))?;
        Ok(value)
    }

    // --------------------------------------------------------------- sub-agents

    pub async fn ai_subagents_enabled(&self) -> Result<bool> {
        Ok(self
            .setting_get("ai.subagents_enabled")
            .await?
            .is_some_and(|value| matches!(value.as_str(), "1" | "true" | "yes")))
    }

    pub async fn ai_subagents_set_enabled(&self, enabled: bool) -> Result<()> {
        self.setting_set("ai.subagents_enabled", if enabled { "1" } else { "0" })
            .await
    }

    pub async fn ai_subagents_list(&self) -> Result<Vec<AiSubagentRow>> {
        sqlx::query_as::<_, AiSubagentRow>(
            "SELECT id, name, role, provider_id, model_id, system_prompt, enabled, position,
                    created_at, updated_at
             FROM ai_subagents ORDER BY position, created_at",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|error| db_error("listing AI sub-agents", error))
    }

    pub async fn ai_subagent_create(
        &self,
        name: &str,
        role: &str,
        provider_id: &str,
        model_id: &str,
        system_prompt: Option<&str>,
    ) -> Result<AiSubagentRow> {
        let id = new_id();
        let timestamp = now_iso();
        let position: i64 =
            sqlx::query_scalar::<_, Option<i64>>("SELECT MAX(position) FROM ai_subagents")
                .fetch_one(&self.pool)
                .await
                .map_err(|error| db_error("reading sub-agent position", error))?
                .unwrap_or(0)
                + 1;
        sqlx::query(
            "INSERT INTO ai_subagents
             (id, name, role, provider_id, model_id, system_prompt, enabled, position,
              created_at, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, 1, ?, ?, ?)",
        )
        .bind(&id)
        .bind(name)
        .bind(role)
        .bind(provider_id)
        .bind(model_id)
        .bind(system_prompt)
        .bind(position)
        .bind(&timestamp)
        .bind(&timestamp)
        .execute(&self.pool)
        .await
        .map_err(|error| db_error("creating AI sub-agent", error))?;
        self.ai_subagent_get(&id)
            .await?
            .ok_or_else(|| CoreError::NotFound("AI sub-agent after insert".into()))
    }

    pub async fn ai_subagent_get(&self, id: &str) -> Result<Option<AiSubagentRow>> {
        sqlx::query_as::<_, AiSubagentRow>(
            "SELECT id, name, role, provider_id, model_id, system_prompt, enabled, position,
                    created_at, updated_at
             FROM ai_subagents WHERE id = ?",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| db_error("reading AI sub-agent", error))
    }

    pub async fn ai_subagent_update(
        &self,
        id: &str,
        name: &str,
        role: &str,
        provider_id: &str,
        model_id: &str,
        system_prompt: Option<&str>,
        enabled: bool,
    ) -> Result<()> {
        sqlx::query(
            "UPDATE ai_subagents SET name = ?, role = ?, provider_id = ?, model_id = ?,
                    system_prompt = ?, enabled = ?, updated_at = ? WHERE id = ?",
        )
        .bind(name)
        .bind(role)
        .bind(provider_id)
        .bind(model_id)
        .bind(system_prompt)
        .bind(enabled)
        .bind(now_iso())
        .bind(id)
        .execute(&self.pool)
        .await
        .map_err(|error| db_error("updating AI sub-agent", error))?;
        Ok(())
    }

    pub async fn ai_subagent_delete(&self, id: &str) -> Result<()> {
        sqlx::query("DELETE FROM ai_subagents WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|error| db_error("deleting AI sub-agent", error))?;
        Ok(())
    }

    // ------------------------------------------------------------------ agents

    pub async fn agent_upsert(
        &self,
        kind: &str,
        executable_path: Option<&str>,
        version: Option<&str>,
        acp_supported: bool,
        acp_args: Option<&str>,
        auth_state: Option<&str>,
    ) -> Result<AgentRow> {
        let id = new_id();
        let timestamp = now_iso();
        sqlx::query(
            "INSERT INTO agents (id, kind, executable_path, version, acp_supported, acp_args, auth_state, last_probe)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT(kind) DO UPDATE SET
               executable_path = excluded.executable_path,
               version = excluded.version,
               acp_supported = excluded.acp_supported,
               acp_args = excluded.acp_args,
               auth_state = excluded.auth_state,
               last_probe = excluded.last_probe",
        )
        .bind(&id)
        .bind(kind)
        .bind(executable_path)
        .bind(version)
        .bind(acp_supported)
        .bind(acp_args)
        .bind(auth_state)
        .bind(&timestamp)
        .execute(&self.pool)
        .await
        .map_err(|error| db_error("upserting agent", error))?;
        self.agent_get(kind)
            .await?
            .ok_or_else(|| CoreError::NotFound("agent after upsert".into()))
    }

    pub async fn agent_get(&self, kind: &str) -> Result<Option<AgentRow>> {
        sqlx::query_as::<_, AgentRow>(
            "SELECT id, kind, executable_path, version, acp_supported, acp_args, auth_state, last_probe
             FROM agents WHERE kind = ?",
        )
        .bind(kind)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| db_error("reading agent", error))
    }

    pub async fn agent_list(&self) -> Result<Vec<AgentRow>> {
        sqlx::query_as::<_, AgentRow>(
            "SELECT id, kind, executable_path, version, acp_supported, acp_args, auth_state, last_probe
             FROM agents ORDER BY kind",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|error| db_error("listing agents", error))
    }

    // -------------------------------------------------------------------- runs

    pub async fn run_create(
        &self,
        project_id: &str,
        kind: &str,
        budget_usd: Option<f64>,
    ) -> Result<RunRow> {
        let id = new_id();
        let timestamp = now_iso();
        sqlx::query(
            "INSERT INTO runs (id, project_id, kind, state, budget_usd, spent_usd, created_at, updated_at)
             VALUES (?, ?, ?, 'queued', ?, 0, ?, ?)",
        )
        .bind(&id)
        .bind(project_id)
        .bind(kind)
        .bind(budget_usd)
        .bind(&timestamp)
        .bind(&timestamp)
        .execute(&self.pool)
        .await
        .map_err(|error| db_error("creating run", error))?;
        self.run_get(&id)
            .await?
            .ok_or_else(|| CoreError::NotFound("run after insert".into()))
    }

    pub async fn runs_running_count(&self) -> Result<i64> {
        let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM runs WHERE state = 'running'")
            .fetch_one(&self.pool)
            .await
            .map_err(|error| db_error("counting running runs", error))?;
        Ok(count)
    }

    pub async fn run_get(&self, id: &str) -> Result<Option<RunRow>> {
        sqlx::query_as::<_, RunRow>(
            "SELECT id, project_id, kind, state, strategy, plan_version_id, worktree_path, target_path,
                    budget_usd, spent_usd, error, created_at, updated_at
             FROM runs WHERE id = ?",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| db_error("reading run", error))
    }

    pub async fn run_list(&self, project_id: Option<&str>) -> Result<Vec<RunRow>> {
        match project_id {
            Some(project_id) => sqlx::query_as::<_, RunRow>(
                "SELECT id, project_id, kind, state, strategy, plan_version_id, worktree_path, target_path,
                        budget_usd, spent_usd, error, created_at, updated_at
                 FROM runs WHERE project_id = ? ORDER BY created_at DESC",
            )
            .bind(project_id)
            .fetch_all(&self.pool)
            .await
            .map_err(|error| db_error("listing runs", error)),
            None => sqlx::query_as::<_, RunRow>(
                "SELECT id, project_id, kind, state, strategy, plan_version_id, worktree_path, target_path,
                        budget_usd, spent_usd, error, created_at, updated_at
                 FROM runs ORDER BY created_at DESC LIMIT 100",
            )
            .fetch_all(&self.pool)
            .await
            .map_err(|error| db_error("listing runs", error)),
        }
    }

    pub async fn run_update_state(&self, id: &str, state: &str, error: Option<&str>) -> Result<()> {
        sqlx::query("UPDATE runs SET state = ?, error = ?, updated_at = ? WHERE id = ?")
            .bind(state)
            .bind(error)
            .bind(now_iso())
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|error| db_error("updating run state", error))?;
        Ok(())
    }

    pub async fn run_set_strategy(&self, id: &str, strategy: &str) -> Result<()> {
        sqlx::query("UPDATE runs SET strategy = ?, updated_at = ? WHERE id = ?")
            .bind(strategy)
            .bind(now_iso())
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|error| db_error("updating run strategy", error))?;
        Ok(())
    }

    pub async fn run_set_paths(
        &self,
        id: &str,
        worktree_path: Option<&str>,
        target_path: Option<&str>,
    ) -> Result<()> {
        sqlx::query(
            "UPDATE runs SET worktree_path = COALESCE(?, worktree_path),
                             target_path = COALESCE(?, target_path),
                             updated_at = ? WHERE id = ?",
        )
        .bind(worktree_path)
        .bind(target_path)
        .bind(now_iso())
        .bind(id)
        .execute(&self.pool)
        .await
        .map_err(|error| db_error("updating run paths", error))?;
        Ok(())
    }

    pub async fn run_set_plan_version(&self, id: &str, plan_version_id: &str) -> Result<()> {
        sqlx::query("UPDATE runs SET plan_version_id = ?, updated_at = ? WHERE id = ?")
            .bind(plan_version_id)
            .bind(now_iso())
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|error| db_error("linking plan version", error))?;
        Ok(())
    }

    pub async fn run_add_spend(&self, id: &str, usd: f64) -> Result<()> {
        sqlx::query("UPDATE runs SET spent_usd = spent_usd + ?, updated_at = ? WHERE id = ?")
            .bind(usd)
            .bind(now_iso())
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|error| db_error("adding run spend", error))?;
        Ok(())
    }

    pub async fn requeue_interrupted_runs(&self) -> Result<u64> {
        let result = sqlx::query(
            "UPDATE runs SET state = 'interrupted', updated_at = ? WHERE state = 'running'",
        )
        .bind(now_iso())
        .execute(&self.pool)
        .await
        .map_err(|error| db_error("requeuing interrupted runs", error))?;
        Ok(result.rows_affected())
    }

    // -------------------------------------------------------------------- jobs

    pub async fn job_create(
        &self,
        run_id: Option<&str>,
        kind: &str,
        payload: &str,
    ) -> Result<JobRow> {
        let id = new_id();
        let timestamp = now_iso();
        sqlx::query(
            "INSERT INTO jobs (id, run_id, kind, payload, state, attempts, created_at, updated_at)
             VALUES (?, ?, ?, ?, 'queued', 0, ?, ?)",
        )
        .bind(&id)
        .bind(run_id)
        .bind(kind)
        .bind(payload)
        .bind(&timestamp)
        .bind(&timestamp)
        .execute(&self.pool)
        .await
        .map_err(|error| db_error("creating job", error))?;
        self.job_get(&id)
            .await?
            .ok_or_else(|| CoreError::NotFound("job after insert".into()))
    }

    pub async fn job_get(&self, id: &str) -> Result<Option<JobRow>> {
        sqlx::query_as::<_, JobRow>(
            "SELECT id, run_id, kind, payload, state, attempts, lease_until, error, created_at, updated_at
             FROM jobs WHERE id = ?",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| db_error("reading job", error))
    }

    pub async fn job_list(&self, limit: i64) -> Result<Vec<JobRow>> {
        sqlx::query_as::<_, JobRow>(
            "SELECT id, run_id, kind, payload, state, attempts, lease_until, error, created_at, updated_at
             FROM jobs ORDER BY created_at DESC LIMIT ?",
        )
        .bind(limit)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| db_error("listing jobs", error))
    }

    pub async fn job_claim(&self, id: &str, lease_until: &str) -> Result<()> {
        sqlx::query(
            "UPDATE jobs SET state = 'running', attempts = attempts + 1, lease_until = ?, updated_at = ?
             WHERE id = ?",
        )
        .bind(lease_until)
        .bind(now_iso())
        .bind(id)
        .execute(&self.pool)
        .await
        .map_err(|error| db_error("claiming job", error))?;
        Ok(())
    }

    pub async fn job_finish(&self, id: &str, state: &str, error: Option<&str>) -> Result<()> {
        sqlx::query(
            "UPDATE jobs SET state = ?, error = ?, lease_until = NULL, updated_at = ? WHERE id = ?",
        )
        .bind(state)
        .bind(error)
        .bind(now_iso())
        .bind(id)
        .execute(&self.pool)
        .await
        .map_err(|error| db_error("finishing job", error))?;
        Ok(())
    }

    pub async fn job_requeue_expired(&self) -> Result<u64> {
        let result = sqlx::query(
            "UPDATE jobs SET state = 'queued', lease_until = NULL, updated_at = ?
             WHERE state = 'running' AND (lease_until IS NULL OR lease_until < ?)",
        )
        .bind(now_iso())
        .bind(now_iso())
        .execute(&self.pool)
        .await
        .map_err(|error| db_error("requeuing expired jobs", error))?;
        Ok(result.rows_affected())
    }

    // --------------------------------------------------------------- analysis

    pub async fn analysis_insert(&self, run_id: &str, payload: &str) -> Result<()> {
        sqlx::query(
            "INSERT INTO analysis_reports (id, run_id, payload, created_at) VALUES (?, ?, ?, ?)",
        )
        .bind(new_id())
        .bind(run_id)
        .bind(payload)
        .bind(now_iso())
        .execute(&self.pool)
        .await
        .map_err(|error| db_error("storing analysis", error))?;
        Ok(())
    }

    pub async fn analysis_latest(&self, run_id: &str) -> Result<Option<(String, String)>> {
        let row = sqlx::query_as::<_, (String, String)>(
            "SELECT id, payload FROM analysis_reports WHERE run_id = ? ORDER BY created_at DESC LIMIT 1",
        )
        .bind(run_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| db_error("reading analysis", error))?;
        Ok(row)
    }

    pub async fn endpoints_replace(
        &self,
        project_id: &str,
        endpoints: &[EndpointRow],
    ) -> Result<()> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|error| db_error("beginning transaction", error))?;
        sqlx::query("DELETE FROM endpoints WHERE project_id = ?")
            .bind(project_id)
            .execute(&mut *tx)
            .await
            .map_err(|error| db_error("clearing endpoints", error))?;
        for endpoint in endpoints {
            sqlx::query(
                "INSERT INTO endpoints (id, project_id, method, path, handler, middleware, source)
                 VALUES (?, ?, ?, ?, ?, ?, ?)",
            )
            .bind(if endpoint.id.is_empty() {
                new_id()
            } else {
                endpoint.id.clone()
            })
            .bind(project_id)
            .bind(&endpoint.method)
            .bind(&endpoint.path)
            .bind(&endpoint.handler)
            .bind(&endpoint.middleware)
            .bind(&endpoint.source)
            .execute(&mut *tx)
            .await
            .map_err(|error| db_error("inserting endpoint", error))?;
        }
        tx.commit()
            .await
            .map_err(|error| db_error("committing endpoints", error))?;
        Ok(())
    }

    pub async fn endpoints_list(&self, project_id: &str) -> Result<Vec<EndpointRow>> {
        sqlx::query_as::<_, EndpointRow>(
            "SELECT id, project_id, method, path, handler, middleware, source
             FROM endpoints WHERE project_id = ? ORDER BY path, method",
        )
        .bind(project_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| db_error("listing endpoints", error))
    }

    // ------------------------------------------------------------------- plans

    pub async fn plan_create(
        &self,
        run_id: &str,
        payload: &str,
        phases: &[NewPhase],
    ) -> Result<PlanVersionRow> {
        let plan_id = new_id();
        let version_id = new_id();
        let timestamp = now_iso();
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|error| db_error("beginning transaction", error))?;

        sqlx::query("INSERT INTO plans (id, run_id, created_at) VALUES (?, ?, ?)")
            .bind(&plan_id)
            .bind(run_id)
            .bind(&timestamp)
            .execute(&mut *tx)
            .await
            .map_err(|error| db_error("creating plan", error))?;

        sqlx::query(
            "INSERT INTO plan_versions (id, plan_id, version, payload, created_at)
             VALUES (?, ?, 1, ?, ?)",
        )
        .bind(&version_id)
        .bind(&plan_id)
        .bind(payload)
        .bind(&timestamp)
        .execute(&mut *tx)
        .await
        .map_err(|error| db_error("creating plan version", error))?;

        insert_phases(&mut tx, &version_id, phases).await?;

        tx.commit()
            .await
            .map_err(|error| db_error("committing plan", error))?;

        self.plan_version_get(&version_id)
            .await?
            .ok_or_else(|| CoreError::NotFound("plan version after insert".into()))
    }

    pub async fn plan_version_create(
        &self,
        plan_id: &str,
        payload: &str,
        phases: &[NewPhase],
    ) -> Result<PlanVersionRow> {
        let version_id = new_id();
        let timestamp = now_iso();
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|error| db_error("beginning transaction", error))?;

        let next: i64 = sqlx::query_scalar::<_, Option<i64>>(
            "SELECT MAX(version) FROM plan_versions WHERE plan_id = ?",
        )
        .bind(plan_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(|error| db_error("reading plan version", error))?
        .unwrap_or(0)
            + 1;

        sqlx::query(
            "INSERT INTO plan_versions (id, plan_id, version, payload, created_at)
             VALUES (?, ?, ?, ?, ?)",
        )
        .bind(&version_id)
        .bind(plan_id)
        .bind(next)
        .bind(payload)
        .bind(&timestamp)
        .execute(&mut *tx)
        .await
        .map_err(|error| db_error("creating plan version", error))?;

        insert_phases(&mut tx, &version_id, phases).await?;

        tx.commit()
            .await
            .map_err(|error| db_error("committing plan version", error))?;

        self.plan_version_get(&version_id)
            .await?
            .ok_or_else(|| CoreError::NotFound("plan version after insert".into()))
    }

    pub async fn plan_version_get(&self, id: &str) -> Result<Option<PlanVersionRow>> {
        sqlx::query_as::<_, PlanVersionRow>(
            "SELECT id, plan_id, version, payload, approved_at, approved_by, created_at
             FROM plan_versions WHERE id = ?",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| db_error("reading plan version", error))
    }

    pub async fn plan_latest_for_run(&self, run_id: &str) -> Result<Option<PlanVersionRow>> {
        sqlx::query_as::<_, PlanVersionRow>(
            "SELECT pv.id, pv.plan_id, pv.version, pv.payload, pv.approved_at, pv.approved_by, pv.created_at
             FROM plan_versions pv
             JOIN plans p ON p.id = pv.plan_id
             WHERE p.run_id = ?
             ORDER BY pv.version DESC LIMIT 1",
        )
        .bind(run_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| db_error("reading latest plan", error))
    }

    pub async fn plan_versions_list(&self, plan_id: &str) -> Result<Vec<PlanVersionRow>> {
        sqlx::query_as::<_, PlanVersionRow>(
            "SELECT id, plan_id, version, payload, approved_at, approved_by, created_at
             FROM plan_versions WHERE plan_id = ? ORDER BY version DESC",
        )
        .bind(plan_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| db_error("listing plan versions", error))
    }

    pub async fn plan_approve(&self, version_id: &str, approved_by: &str) -> Result<()> {
        sqlx::query("UPDATE plan_versions SET approved_at = ?, approved_by = ? WHERE id = ?")
            .bind(now_iso())
            .bind(approved_by)
            .bind(version_id)
            .execute(&self.pool)
            .await
            .map_err(|error| db_error("approving plan", error))?;
        Ok(())
    }

    pub async fn plan_message_add(
        &self,
        version_id: &str,
        role: &str,
        content: &str,
    ) -> Result<()> {
        sqlx::query(
            "INSERT INTO plan_messages (id, plan_version_id, role, content, created_at)
             VALUES (?, ?, ?, ?, ?)",
        )
        .bind(new_id())
        .bind(version_id)
        .bind(role)
        .bind(content)
        .bind(now_iso())
        .execute(&self.pool)
        .await
        .map_err(|error| db_error("storing plan message", error))?;
        Ok(())
    }

    pub async fn plan_messages_list(
        &self,
        version_id: &str,
    ) -> Result<Vec<(String, String, String)>> {
        sqlx::query_as::<_, (String, String, String)>(
            "SELECT id, role, content FROM plan_messages WHERE plan_version_id = ? ORDER BY created_at, id",
        )
        .bind(version_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| db_error("listing plan messages", error))
    }

    pub async fn phases_list(&self, version_id: &str) -> Result<Vec<PhaseRow>> {
        sqlx::query_as::<_, PhaseRow>(
            "SELECT id, plan_version_id, idx, name, weight, state
             FROM phases WHERE plan_version_id = ? ORDER BY idx",
        )
        .bind(version_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| db_error("listing phases", error))
    }

    pub async fn tasks_list(&self, version_id: &str) -> Result<Vec<TaskRow>> {
        sqlx::query_as::<_, TaskRow>(
            "SELECT t.id, t.phase_id, t.kind, t.title, t.source_file, t.target_files, t.depends_on,
                    t.state, t.complexity, t.risk, t.attempts, t.model_id, t.agent_id,
                    t.created_at, t.updated_at
             FROM tasks t JOIN phases p ON p.id = t.phase_id
             WHERE p.plan_version_id = ? ORDER BY p.idx, t.created_at, t.id",
        )
        .bind(version_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| db_error("listing tasks", error))
    }

    pub async fn task_get(&self, id: &str) -> Result<Option<TaskRow>> {
        sqlx::query_as::<_, TaskRow>(
            "SELECT id, phase_id, kind, title, source_file, target_files, depends_on,
                    state, complexity, risk, attempts, model_id, agent_id, created_at, updated_at
             FROM tasks WHERE id = ?",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| db_error("reading task", error))
    }

    pub async fn task_update_state(&self, id: &str, state: &str) -> Result<()> {
        sqlx::query("UPDATE tasks SET state = ?, updated_at = ? WHERE id = ?")
            .bind(state)
            .bind(now_iso())
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|error| db_error("updating task state", error))?;
        Ok(())
    }

    // ------------------------------------------------------------- conversions

    pub async fn conversion_create(
        &self,
        run_id: &str,
        task_id: Option<&str>,
        source_path: &str,
        target_path: &str,
        php: &str,
        rust: &str,
        status: &str,
        notes: Option<&str>,
    ) -> Result<ConversionRow> {
        let id = new_id();
        let timestamp = now_iso();
        sqlx::query(
            "INSERT INTO conversions
             (id, run_id, task_id, source_path, target_path, php, rust, status, notes, created_at, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&id)
        .bind(run_id)
        .bind(task_id)
        .bind(source_path)
        .bind(target_path)
        .bind(php)
        .bind(rust)
        .bind(status)
        .bind(notes)
        .bind(&timestamp)
        .bind(&timestamp)
        .execute(&self.pool)
        .await
        .map_err(|error| db_error("creating conversion", error))?;
        self.conversion_get(&id)
            .await?
            .ok_or_else(|| CoreError::NotFound("conversion after insert".into()))
    }

    pub async fn conversion_get(&self, id: &str) -> Result<Option<ConversionRow>> {
        sqlx::query_as::<_, ConversionRow>(
            "SELECT id, run_id, task_id, source_path, target_path, php, rust, status, notes, created_at, updated_at
             FROM conversions WHERE id = ?",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| db_error("reading conversion", error))
    }

    pub async fn conversion_list(&self, run_id: &str) -> Result<Vec<ConversionRow>> {
        sqlx::query_as::<_, ConversionRow>(
            "SELECT id, run_id, task_id, source_path, target_path, php, rust, status, notes, created_at, updated_at
             FROM conversions WHERE run_id = ? ORDER BY created_at",
        )
        .bind(run_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| db_error("listing conversions", error))
    }

    pub async fn conversion_set_status(
        &self,
        id: &str,
        status: &str,
        notes: Option<&str>,
    ) -> Result<()> {
        sqlx::query("UPDATE conversions SET status = ?, notes = ?, updated_at = ? WHERE id = ?")
            .bind(status)
            .bind(notes)
            .bind(now_iso())
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|error| db_error("updating conversion", error))?;
        Ok(())
    }

    // --------------------------------------------------------------- approvals

    pub async fn approval_create(
        &self,
        run_id: Option<&str>,
        kind: &str,
        scope_json: &str,
        scope_hash: &str,
    ) -> Result<ApprovalRow> {
        let id = new_id();
        let timestamp = now_iso();
        sqlx::query(
            "INSERT INTO approvals (id, run_id, kind, scope_json, scope_hash, state, created_at)
             VALUES (?, ?, ?, ?, ?, 'pending', ?)",
        )
        .bind(&id)
        .bind(run_id)
        .bind(kind)
        .bind(scope_json)
        .bind(scope_hash)
        .bind(&timestamp)
        .execute(&self.pool)
        .await
        .map_err(|error| db_error("creating approval", error))?;
        self.approval_get(&id)
            .await?
            .ok_or_else(|| CoreError::NotFound("approval after insert".into()))
    }

    pub async fn approval_get(&self, id: &str) -> Result<Option<ApprovalRow>> {
        sqlx::query_as::<_, ApprovalRow>(
            "SELECT id, run_id, kind, scope_json, scope_hash, state, created_at, decided_at
             FROM approvals WHERE id = ?",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| db_error("reading approval", error))
    }

    pub async fn approval_decide(&self, id: &str, state: &str) -> Result<()> {
        sqlx::query("UPDATE approvals SET state = ?, decided_at = ? WHERE id = ?")
            .bind(state)
            .bind(now_iso())
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|error| db_error("deciding approval", error))?;
        Ok(())
    }

    pub async fn approval_list(&self, limit: i64) -> Result<Vec<ApprovalRow>> {
        sqlx::query_as::<_, ApprovalRow>(
            "SELECT id, run_id, kind, scope_json, scope_hash, state, created_at, decided_at
             FROM approvals ORDER BY created_at DESC LIMIT ?",
        )
        .bind(limit)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| db_error("listing approvals", error))
    }

    pub async fn approval_is_approved(&self, scope_hash: &str) -> Result<bool> {
        let found = sqlx::query_scalar::<_, i64>(
            "SELECT COUNT(*) FROM approvals WHERE scope_hash = ? AND state = 'approved'",
        )
        .bind(scope_hash)
        .fetch_one(&self.pool)
        .await
        .map_err(|error| db_error("checking approval", error))?;
        Ok(found > 0)
    }

    // ------------------------------------------------------------------- audit

    pub async fn audit_record(
        &self,
        actor: &str,
        action: &str,
        target: Option<&str>,
        scope_hash: Option<&str>,
        result: &str,
    ) -> Result<()> {
        sqlx::query(
            "INSERT INTO audit_log (id, actor, action, target, scope_hash, result, created_at)
             VALUES (?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(new_id())
        .bind(actor)
        .bind(action)
        .bind(target)
        .bind(scope_hash)
        .bind(result)
        .bind(now_iso())
        .execute(&self.pool)
        .await
        .map_err(|error| db_error("writing audit entry", error))?;
        Ok(())
    }

    pub async fn audit_list(&self, limit: i64) -> Result<Vec<AuditEntryRow>> {
        sqlx::query_as::<_, AuditEntryRow>(
            "SELECT id, actor, action, target, scope_hash, result, created_at
             FROM audit_log ORDER BY created_at DESC LIMIT ?",
        )
        .bind(limit)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| db_error("listing audit entries", error))
    }

    // ------------------------------------------------------------- checkpoints

    pub async fn checkpoint_create(
        &self,
        run_id: &str,
        git_commit: Option<&str>,
        fs_manifest_hash: Option<&str>,
        label: &str,
    ) -> Result<CheckpointRow> {
        let id = new_id();
        let timestamp = now_iso();
        sqlx::query(
            "INSERT INTO checkpoints (id, run_id, git_commit, fs_manifest_hash, label, created_at)
             VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(&id)
        .bind(run_id)
        .bind(git_commit)
        .bind(fs_manifest_hash)
        .bind(label)
        .bind(&timestamp)
        .execute(&self.pool)
        .await
        .map_err(|error| db_error("creating checkpoint", error))?;
        Ok(CheckpointRow {
            id,
            run_id: run_id.to_string(),
            git_commit: git_commit.map(ToString::to_string),
            fs_manifest_hash: fs_manifest_hash.map(ToString::to_string),
            label: label.to_string(),
            created_at: timestamp,
        })
    }

    pub async fn checkpoint_get(&self, id: &str) -> Result<Option<CheckpointRow>> {
        sqlx::query_as::<_, CheckpointRow>(
            "SELECT id, run_id, git_commit, fs_manifest_hash, label, created_at
             FROM checkpoints WHERE id = ?",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| db_error("reading checkpoint", error))
    }

    pub async fn checkpoint_file_add(
        &self,
        checkpoint_id: &str,
        relative_path: &str,
        existed: bool,
        backup_path: Option<&str>,
    ) -> Result<()> {
        sqlx::query(
            "INSERT OR REPLACE INTO checkpoint_files (checkpoint_id, relative_path, existed, backup_path)
             VALUES (?, ?, ?, ?)",
        )
        .bind(checkpoint_id)
        .bind(relative_path)
        .bind(existed)
        .bind(backup_path)
        .execute(&self.pool)
        .await
        .map_err(|error| db_error("saving checkpoint file", error))?;
        Ok(())
    }

    pub async fn checkpoint_files_list(
        &self,
        checkpoint_id: &str,
    ) -> Result<Vec<CheckpointFileRow>> {
        sqlx::query_as::<_, CheckpointFileRow>(
            "SELECT checkpoint_id, relative_path, existed, backup_path
             FROM checkpoint_files WHERE checkpoint_id = ? ORDER BY relative_path",
        )
        .bind(checkpoint_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| db_error("listing checkpoint files", error))
    }
    pub async fn checkpoint_list(&self, run_id: &str) -> Result<Vec<CheckpointRow>> {
        sqlx::query_as::<_, CheckpointRow>(
            "SELECT id, run_id, git_commit, fs_manifest_hash, label, created_at
             FROM checkpoints WHERE run_id = ? ORDER BY created_at DESC",
        )
        .bind(run_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| db_error("listing checkpoints", error))
    }

    // -------------------------------------------------------------- validation

    pub async fn validation_run_create(
        &self,
        run_id: &str,
        level: i64,
        state: &str,
        summary: Option<&str>,
    ) -> Result<String> {
        let id = new_id();
        sqlx::query(
            "INSERT INTO validation_runs (id, run_id, level, state, summary, created_at)
             VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(&id)
        .bind(run_id)
        .bind(level)
        .bind(state)
        .bind(summary)
        .bind(now_iso())
        .execute(&self.pool)
        .await
        .map_err(|error| db_error("creating validation run", error))?;
        Ok(id)
    }

    pub async fn validation_run_update(
        &self,
        id: &str,
        state: &str,
        summary: Option<&str>,
    ) -> Result<()> {
        sqlx::query("UPDATE validation_runs SET state = ?, summary = ? WHERE id = ?")
            .bind(state)
            .bind(summary)
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|error| db_error("updating validation run", error))?;
        Ok(())
    }

    pub async fn validation_result_insert(
        &self,
        validation_run_id: &str,
        case_name: &str,
        level: i64,
        verdict: &str,
        expected: Option<&str>,
        actual: Option<&str>,
        detail: Option<&str>,
    ) -> Result<()> {
        sqlx::query(
            "INSERT INTO validation_results
             (id, validation_run_id, case_name, level, verdict, expected, actual, detail, created_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(new_id())
        .bind(validation_run_id)
        .bind(case_name)
        .bind(level)
        .bind(verdict)
        .bind(expected)
        .bind(actual)
        .bind(detail)
        .bind(now_iso())
        .execute(&self.pool)
        .await
        .map_err(|error| db_error("storing validation result", error))?;
        Ok(())
    }

    pub async fn validation_results_list(
        &self,
        validation_run_id: &str,
    ) -> Result<Vec<ValidationResultRow>> {
        sqlx::query_as::<_, ValidationResultRow>(
            "SELECT id, validation_run_id, case_name, level, verdict, expected, actual, detail, created_at
             FROM validation_results WHERE validation_run_id = ? ORDER BY created_at, id",
        )
        .bind(validation_run_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| db_error("listing validation results", error))
    }

    pub async fn validation_evidence_insert(
        &self,
        project_id: Option<&str>,
        target_dir: &str,
        level: i64,
        name: &str,
        state: &str,
        summary: &str,
        evidence: &str,
    ) -> Result<()> {
        sqlx::query(
            "INSERT INTO validation_evidence
             (id, project_id, target_dir, level, name, state, summary, evidence, created_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(new_id())
        .bind(project_id)
        .bind(target_dir)
        .bind(level)
        .bind(name)
        .bind(state)
        .bind(summary)
        .bind(evidence)
        .bind(now_iso())
        .execute(&self.pool)
        .await
        .map_err(|error| db_error("storing validation evidence", error))?;
        Ok(())
    }

    pub async fn validation_evidence_list(
        &self,
        project_id: Option<&str>,
        target_dir: &str,
    ) -> Result<Vec<ValidationEvidenceRow>> {
        let rows = match project_id {
            Some(project_id) => {
                sqlx::query_as::<_, ValidationEvidenceRow>(
                    "SELECT id, project_id, target_dir, level, name, state, summary, evidence, created_at
                     FROM validation_evidence
                     WHERE project_id = ? AND target_dir = ?
                     ORDER BY created_at, id",
                )
                .bind(project_id)
                .bind(target_dir)
                .fetch_all(&self.pool)
                .await
            }
            None => {
                sqlx::query_as::<_, ValidationEvidenceRow>(
                    "SELECT id, project_id, target_dir, level, name, state, summary, evidence, created_at
                     FROM validation_evidence
                     WHERE target_dir = ?
                     ORDER BY created_at, id",
                )
                .bind(target_dir)
                .fetch_all(&self.pool)
                .await
            }
        };

        rows.map_err(|error| db_error("listing validation evidence", error))
    }
}

async fn insert_phases(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    version_id: &str,
    phases: &[NewPhase],
) -> Result<()> {
    for (index, phase) in phases.iter().enumerate() {
        let phase_id = new_id();
        sqlx::query(
            "INSERT INTO phases (id, plan_version_id, idx, name, weight, state)
             VALUES (?, ?, ?, ?, ?, 'pending')",
        )
        .bind(&phase_id)
        .bind(version_id)
        .bind(index as i64)
        .bind(&phase.name)
        .bind(phase.weight)
        .execute(&mut **tx)
        .await
        .map_err(|error| db_error("inserting phase", error))?;

        for task in &phase.tasks {
            let timestamp = now_iso();
            sqlx::query(
                "INSERT INTO tasks
                 (id, phase_id, kind, title, source_file, target_files, depends_on, state,
                  complexity, risk, attempts, created_at, updated_at)
                 VALUES (?, ?, ?, ?, ?, ?, ?, 'pending', ?, ?, 0, ?, ?)",
            )
            .bind(if task.id.is_empty() {
                new_id()
            } else {
                task.id.clone()
            })
            .bind(&phase_id)
            .bind(&task.kind)
            .bind(&task.title)
            .bind(&task.source_file)
            .bind(serde_json::to_string(&task.target_files).unwrap_or_else(|_| "[]".into()))
            .bind(serde_json::to_string(&task.depends_on).unwrap_or_else(|_| "[]".into()))
            .bind(&task.complexity)
            .bind(&task.risk)
            .bind(&timestamp)
            .bind(&timestamp)
            .execute(&mut **tx)
            .await
            .map_err(|error| db_error("inserting task", error))?;
        }
    }
    Ok(())
}

impl Db {
    // ------------------------------------------------------- database portability

    #[allow(clippy::too_many_arguments)]
    pub async fn database_endpoint_create(
        &self,
        id: &str,
        project_id: &str,
        role: &str,
        engine: &str,
        host: &str,
        port: i64,
        database_name: &str,
        username: &str,
        ssl_mode: &str,
        credential_ref: Option<&str>,
    ) -> Result<DatabaseEndpointRow> {
        let timestamp = now_iso();
        sqlx::query(
            "INSERT INTO database_endpoints
             (id, project_id, role, engine, host, port, database_name, username, ssl_mode,
              credential_ref, created_at, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(id)
        .bind(project_id)
        .bind(role)
        .bind(engine)
        .bind(host)
        .bind(port)
        .bind(database_name)
        .bind(username)
        .bind(ssl_mode)
        .bind(credential_ref)
        .bind(&timestamp)
        .bind(&timestamp)
        .execute(&self.pool)
        .await
        .map_err(|error| db_error("creating database endpoint", error))?;
        self.database_endpoint_get(id)
            .await?
            .ok_or_else(|| CoreError::NotFound("database endpoint".into()))
    }

    pub async fn database_endpoint_get(&self, id: &str) -> Result<Option<DatabaseEndpointRow>> {
        sqlx::query_as::<_, DatabaseEndpointRow>(
            "SELECT id, project_id, role, engine, host, port, database_name, username, ssl_mode,
                    credential_ref, last_test_state, last_test_at, created_at, updated_at
             FROM database_endpoints WHERE id = ?",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| db_error("reading database endpoint", error))
    }

    pub async fn database_endpoint_list(
        &self,
        project_id: &str,
    ) -> Result<Vec<DatabaseEndpointRow>> {
        sqlx::query_as::<_, DatabaseEndpointRow>(
            "SELECT id, project_id, role, engine, host, port, database_name, username, ssl_mode,
                    credential_ref, last_test_state, last_test_at, created_at, updated_at
             FROM database_endpoints WHERE project_id = ? ORDER BY role, created_at",
        )
        .bind(project_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| db_error("listing database endpoints", error))
    }

    pub async fn database_endpoint_delete(&self, id: &str) -> Result<()> {
        sqlx::query("DELETE FROM database_endpoints WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|error| db_error("deleting database endpoint", error))?;
        Ok(())
    }

    pub async fn database_endpoint_set_test(&self, id: &str, state: &str, at: &str) -> Result<()> {
        sqlx::query(
            "UPDATE database_endpoints SET last_test_state = ?, last_test_at = ?, updated_at = ?
             WHERE id = ?",
        )
        .bind(state)
        .bind(at)
        .bind(now_iso())
        .bind(id)
        .execute(&self.pool)
        .await
        .map_err(|error| db_error("updating database endpoint test", error))?;
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn database_migration_create(
        &self,
        run_id: &str,
        project_id: &str,
        source_endpoint_id: Option<&str>,
        target_endpoint_id: Option<&str>,
        source_version: &str,
        target_version: &str,
        source_fingerprint: &str,
        options_json: &str,
    ) -> Result<DatabaseMigrationRow> {
        let id = new_id();
        let timestamp = now_iso();
        sqlx::query(
            "INSERT INTO database_migrations
             (id, run_id, project_id, source_endpoint_id, target_endpoint_id, source_version,
              target_version, source_fingerprint, options_json, state, created_at, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, 'planned', ?, ?)",
        )
        .bind(&id)
        .bind(run_id)
        .bind(project_id)
        .bind(source_endpoint_id)
        .bind(target_endpoint_id)
        .bind(source_version)
        .bind(target_version)
        .bind(source_fingerprint)
        .bind(options_json)
        .bind(&timestamp)
        .bind(&timestamp)
        .execute(&self.pool)
        .await
        .map_err(|error| db_error("creating database migration", error))?;
        self.database_migration_get(&id)
            .await?
            .ok_or_else(|| CoreError::NotFound("database migration".into()))
    }

    pub async fn database_migration_get(&self, id: &str) -> Result<Option<DatabaseMigrationRow>> {
        sqlx::query_as::<_, DatabaseMigrationRow>(
            "SELECT id, run_id, project_id, source_endpoint_id, target_endpoint_id, source_version,
                    target_version, source_fingerprint, target_fingerprint, options_json, state,
                    created_at, updated_at
             FROM database_migrations WHERE id = ?",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| db_error("reading database migration", error))
    }

    pub async fn run_for_plan_version(&self, version_id: &str) -> Result<Option<RunRow>> {
        sqlx::query_as::<_, RunRow>(
            "SELECT r.id, r.project_id, r.kind, r.state, r.strategy, r.plan_version_id,
                    r.worktree_path, r.target_path, r.budget_usd, r.spent_usd, r.error,
                    r.created_at, r.updated_at
             FROM runs r
             JOIN plans p ON p.run_id = r.id
             JOIN plan_versions pv ON pv.plan_id = p.id
             WHERE pv.id = ?",
        )
        .bind(version_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| db_error("reading run for plan version", error))
    }

    pub async fn database_migration_for_run(
        &self,
        run_id: &str,
    ) -> Result<Option<DatabaseMigrationRow>> {
        sqlx::query_as::<_, DatabaseMigrationRow>(
            "SELECT id, run_id, project_id, source_endpoint_id, target_endpoint_id, source_version,
                    target_version, source_fingerprint, target_fingerprint, options_json, state,
                    created_at, updated_at
             FROM database_migrations WHERE run_id = ? ORDER BY created_at DESC LIMIT 1",
        )
        .bind(run_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| db_error("reading database migration by run", error))
    }

    pub async fn database_migration_set_state(&self, id: &str, state: &str) -> Result<()> {
        sqlx::query("UPDATE database_migrations SET state = ?, updated_at = ? WHERE id = ?")
            .bind(state)
            .bind(now_iso())
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|error| db_error("updating database migration state", error))?;
        Ok(())
    }

    pub async fn database_objects_replace(
        &self,
        run_id: &str,
        objects: &[(String, String, String, String, String, String, String)],
    ) -> Result<()> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|error| db_error("beginning database objects transaction", error))?;
        sqlx::query("DELETE FROM database_objects WHERE run_id = ?")
            .bind(run_id)
            .execute(&mut *tx)
            .await
            .map_err(|error| db_error("clearing database objects", error))?;
        for (id, object_type, source_name, target_name, status, risk, payload) in objects {
            sqlx::query(
                "INSERT INTO database_objects
                 (id, run_id, object_type, source_name, target_name, status, risk, payload, created_at)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
            )
            .bind(id)
            .bind(run_id)
            .bind(object_type)
            .bind(source_name)
            .bind(target_name)
            .bind(status)
            .bind(risk)
            .bind(payload)
            .bind(now_iso())
            .execute(&mut *tx)
            .await
            .map_err(|error| db_error("creating database object", error))?;
        }
        tx.commit()
            .await
            .map_err(|error| db_error("committing database objects", error))?;
        Ok(())
    }

    pub async fn database_objects_list(&self, run_id: &str) -> Result<Vec<DatabaseObjectRow>> {
        sqlx::query_as::<_, DatabaseObjectRow>(
            "SELECT id, run_id, object_type, source_name, target_name, status, risk, payload, created_at
             FROM database_objects WHERE run_id = ? ORDER BY source_name",
        )
        .bind(run_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| db_error("listing database objects", error))
    }

    pub async fn database_snapshot_save(
        &self,
        run_id: &str,
        kind: &str,
        fingerprint: &str,
        payload: &str,
    ) -> Result<String> {
        let id = new_id();
        sqlx::query(
            "INSERT INTO database_snapshots (id, run_id, kind, fingerprint, payload, created_at)
             VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(&id)
        .bind(run_id)
        .bind(kind)
        .bind(fingerprint)
        .bind(payload)
        .bind(now_iso())
        .execute(&self.pool)
        .await
        .map_err(|error| db_error("saving database snapshot", error))?;
        Ok(id)
    }

    pub async fn database_snapshot_latest(
        &self,
        run_id: &str,
        kind: &str,
    ) -> Result<Option<(String, String)>> {
        sqlx::query_as::<_, (String, String)>(
            "SELECT fingerprint, payload FROM database_snapshots
             WHERE run_id = ? AND kind = ? ORDER BY created_at DESC LIMIT 1",
        )
        .bind(run_id)
        .bind(kind)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| db_error("reading database snapshot", error))
    }

    #[allow(clippy::too_many_arguments, clippy::type_complexity)]
    pub async fn database_findings_replace(
        &self,
        run_id: &str,
        findings: &[(
            String,
            Option<String>,
            String,
            String,
            String,
            String,
            Option<String>,
            Option<i64>,
            Option<String>,
        )],
    ) -> Result<()> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|error| db_error("beginning findings transaction", error))?;
        sqlx::query("DELETE FROM database_findings WHERE run_id = ?")
            .bind(run_id)
            .execute(&mut *tx)
            .await
            .map_err(|error| db_error("clearing database findings", error))?;
        for (finding_id, object_name, rule_id, severity, title, detail, file, line, proposed_fix) in
            findings
        {
            let timestamp = now_iso();
            sqlx::query(
                "INSERT INTO database_findings
                 (id, run_id, finding_id, object_name, rule_id, severity, title, detail, file, line,
                  proposed_fix, decision, created_at, updated_at)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 'pending', ?, ?)",
            )
            .bind(new_id())
            .bind(run_id)
            .bind(finding_id)
            .bind(object_name)
            .bind(rule_id)
            .bind(severity)
            .bind(title)
            .bind(detail)
            .bind(file)
            .bind(line)
            .bind(proposed_fix)
            .bind(&timestamp)
            .bind(&timestamp)
            .execute(&mut *tx)
            .await
            .map_err(|error| db_error("creating database finding", error))?;
        }
        tx.commit()
            .await
            .map_err(|error| db_error("committing findings", error))?;
        Ok(())
    }

    pub async fn database_findings_list(&self, run_id: &str) -> Result<Vec<DatabaseFindingRow>> {
        sqlx::query_as::<_, DatabaseFindingRow>(
            "SELECT id, run_id, finding_id, object_name, rule_id, severity, title, detail, file,
                    line, proposed_fix, decision, decision_note, created_at, updated_at
             FROM database_findings WHERE run_id = ?
             ORDER BY CASE severity WHEN 'blocker' THEN 0 WHEN 'high' THEN 1 WHEN 'medium' THEN 2 ELSE 3 END,
                      rule_id, file, line",
        )
        .bind(run_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| db_error("listing database findings", error))
    }

    pub async fn database_finding_decide(
        &self,
        id: &str,
        decision: &str,
        note: Option<&str>,
    ) -> Result<()> {
        sqlx::query(
            "UPDATE database_findings SET decision = ?, decision_note = ?, updated_at = ? WHERE id = ?",
        )
        .bind(decision)
        .bind(note)
        .bind(now_iso())
        .bind(id)
        .execute(&self.pool)
        .await
        .map_err(|error| db_error("deciding database finding", error))?;
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn database_validation_insert(
        &self,
        migration_id: &str,
        object_name: Option<&str>,
        level: i64,
        kind: &str,
        state: &str,
        expected: Option<&str>,
        actual: Option<&str>,
        detail: Option<&str>,
    ) -> Result<DatabaseValidationRow> {
        let id = new_id();
        sqlx::query(
            "INSERT INTO database_validations
             (id, migration_id, object_name, level, kind, state, expected, actual, detail, created_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&id)
        .bind(migration_id)
        .bind(object_name)
        .bind(level)
        .bind(kind)
        .bind(state)
        .bind(expected)
        .bind(actual)
        .bind(detail)
        .bind(now_iso())
        .execute(&self.pool)
        .await
        .map_err(|error| db_error("recording database validation", error))?;
        sqlx::query_as::<_, DatabaseValidationRow>(
            "SELECT id, migration_id, object_name, level, kind, state, expected, actual, detail, created_at
             FROM database_validations WHERE id = ?",
        )
        .bind(&id)
        .fetch_one(&self.pool)
        .await
        .map_err(|error| db_error("reading database validation", error))
    }

    pub async fn database_validations_list(
        &self,
        migration_id: &str,
    ) -> Result<Vec<DatabaseValidationRow>> {
        sqlx::query_as::<_, DatabaseValidationRow>(
            "SELECT id, migration_id, object_name, level, kind, state, expected, actual, detail, created_at
             FROM database_validations WHERE migration_id = ? ORDER BY created_at, id, level",
        )
        .bind(migration_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| db_error("listing database validations", error))
    }

    pub async fn database_manual_object_save(
        &self,
        migration_id: &str,
        object_type: &str,
        object_name: &str,
        target_sql: &str,
    ) -> Result<DatabaseManualObjectRow> {
        let timestamp = now_iso();
        sqlx::query(
            "INSERT INTO database_manual_objects
             (id, migration_id, object_type, object_name, target_sql, state, created_at, updated_at)
             VALUES (?, ?, ?, ?, ?, 'draft', ?, ?)
             ON CONFLICT(migration_id, object_type, object_name) DO UPDATE SET
               target_sql = excluded.target_sql,
               state = 'draft',
               validation = NULL,
               updated_at = excluded.updated_at",
        )
        .bind(new_id())
        .bind(migration_id)
        .bind(object_type)
        .bind(object_name)
        .bind(target_sql)
        .bind(&timestamp)
        .bind(&timestamp)
        .execute(&self.pool)
        .await
        .map_err(|error| db_error("saving manual database object", error))?;
        sqlx::query_as::<_, DatabaseManualObjectRow>(
            "SELECT id, migration_id, object_type, object_name, target_sql, state, validation,
                    created_at, updated_at
             FROM database_manual_objects
             WHERE migration_id = ? AND object_type = ? AND object_name = ?",
        )
        .bind(migration_id)
        .bind(object_type)
        .bind(object_name)
        .fetch_one(&self.pool)
        .await
        .map_err(|error| db_error("reading manual database object", error))
    }

    pub async fn database_manual_object_get(
        &self,
        id: &str,
    ) -> Result<Option<DatabaseManualObjectRow>> {
        sqlx::query_as::<_, DatabaseManualObjectRow>(
            "SELECT id, migration_id, object_type, object_name, target_sql, state, validation,
                    created_at, updated_at
             FROM database_manual_objects WHERE id = ?",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| db_error("reading manual database object", error))
    }

    pub async fn database_manual_objects_list(
        &self,
        migration_id: &str,
    ) -> Result<Vec<DatabaseManualObjectRow>> {
        sqlx::query_as::<_, DatabaseManualObjectRow>(
            "SELECT id, migration_id, object_type, object_name, target_sql, state, validation,
                    created_at, updated_at
             FROM database_manual_objects WHERE migration_id = ? ORDER BY object_type, object_name",
        )
        .bind(migration_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| db_error("listing manual database objects", error))
    }

    pub async fn database_manual_object_set_state(
        &self,
        id: &str,
        state: &str,
        validation: &str,
    ) -> Result<()> {
        sqlx::query(
            "UPDATE database_manual_objects SET state = ?, validation = ?, updated_at = ? WHERE id = ?",
        )
        .bind(state)
        .bind(validation)
        .bind(now_iso())
        .bind(id)
        .execute(&self.pool)
        .await
        .map_err(|error| db_error("updating manual database object", error))?;
        Ok(())
    }

    pub async fn endpoint_scan_create(
        &self,
        project_id: &str,
        tree_hash: &str,
        route_count: i64,
    ) -> Result<EndpointScanRow> {
        let id = new_id();
        sqlx::query(
            "INSERT INTO api_endpoint_scans (id, project_id, tree_hash, route_count, status, created_at)
             VALUES (?, ?, ?, ?, 'completed', ?)",
        )
        .bind(&id)
        .bind(project_id)
        .bind(tree_hash)
        .bind(route_count)
        .bind(now_iso())
        .execute(&self.pool)
        .await
        .map_err(|error| db_error("creating endpoint scan", error))?;
        sqlx::query_as::<_, EndpointScanRow>(
            "SELECT id, project_id, tree_hash, route_count, status, created_at
             FROM api_endpoint_scans WHERE id = ?",
        )
        .bind(&id)
        .fetch_one(&self.pool)
        .await
        .map_err(|error| db_error("reading endpoint scan", error))
    }

    pub async fn endpoint_scan_latest(&self, project_id: &str) -> Result<Option<EndpointScanRow>> {
        sqlx::query_as::<_, EndpointScanRow>(
            "SELECT id, project_id, tree_hash, route_count, status, created_at
             FROM api_endpoint_scans WHERE project_id = ? ORDER BY created_at DESC, id DESC LIMIT 1",
        )
        .bind(project_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| db_error("reading latest endpoint scan", error))
    }

    #[allow(clippy::too_many_arguments, clippy::type_complexity)]
    pub async fn endpoints_upsert_scan(
        &self,
        project_id: &str,
        scan_id: &str,
        endpoints: &[(
            String,
            String,
            Option<String>,
            String,
            String,
            i64,
            f64,
            String,
            Option<String>,
            String,
        )],
    ) -> Result<()> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|error| db_error("beginning endpoint scan transaction", error))?;
        let timestamp = now_iso();
        sqlx::query("UPDATE api_endpoints SET is_active = 0, updated_at = ? WHERE project_id = ?")
            .bind(&timestamp)
            .bind(project_id)
            .execute(&mut *tx)
            .await
            .map_err(|error| db_error("deactivating endpoints from previous scan", error))?;
        for (
            method,
            path,
            handler,
            middleware_json,
            source,
            line,
            confidence,
            params_json,
            body_schema_json,
            fingerprint,
        ) in endpoints
        {
            sqlx::query(
                "INSERT INTO api_endpoints
                 (id, project_id, scan_id, method, path, handler, middleware_json, source, line,
                  confidence, params_json, body_schema_json, fingerprint, is_active,
                  first_seen_at, last_seen_at, created_at, updated_at)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 1, ?, ?, ?, ?)
                 ON CONFLICT(project_id, method, path) DO UPDATE SET
                   scan_id = excluded.scan_id,
                   handler = excluded.handler,
                   middleware_json = excluded.middleware_json,
                   source = excluded.source,
                   line = excluded.line,
                   confidence = excluded.confidence,
                   params_json = excluded.params_json,
                   body_schema_json = excluded.body_schema_json,
                   fingerprint = excluded.fingerprint,
                   is_active = 1,
                   last_seen_at = excluded.last_seen_at,
                   updated_at = excluded.updated_at",
            )
            .bind(new_id())
            .bind(project_id)
            .bind(scan_id)
            .bind(method)
            .bind(path)
            .bind(handler)
            .bind(middleware_json)
            .bind(source)
            .bind(line)
            .bind(confidence)
            .bind(params_json)
            .bind(body_schema_json)
            .bind(fingerprint)
            .bind(&timestamp)
            .bind(&timestamp)
            .bind(&timestamp)
            .bind(&timestamp)
            .execute(&mut *tx)
            .await
            .map_err(|error| db_error("upserting endpoint", error))?;
        }
        tx.commit()
            .await
            .map_err(|error| db_error("committing endpoint scan", error))?;
        Ok(())
    }

    pub async fn api_endpoints_list(
        &self,
        project_id: &str,
        active_only: bool,
    ) -> Result<Vec<ApiEndpointRow>> {
        let query = if active_only {
            "SELECT id, project_id, scan_id, method, path, handler, middleware_json, source, line,
                    confidence, params_json, body_schema_json, fingerprint, is_active,
                    first_seen_at, last_seen_at, created_at, updated_at
             FROM api_endpoints WHERE project_id = ? AND is_active = 1
             ORDER BY method, path"
        } else {
            "SELECT id, project_id, scan_id, method, path, handler, middleware_json, source, line,
                    confidence, params_json, body_schema_json, fingerprint, is_active,
                    first_seen_at, last_seen_at, created_at, updated_at
             FROM api_endpoints WHERE project_id = ?
             ORDER BY is_active DESC, method, path"
        };
        sqlx::query_as::<_, ApiEndpointRow>(query)
            .bind(project_id)
            .fetch_all(&self.pool)
            .await
            .map_err(|error| db_error("listing endpoints", error))
    }

    pub async fn api_endpoint_get(&self, id: &str) -> Result<Option<ApiEndpointRow>> {
        sqlx::query_as::<_, ApiEndpointRow>(
            "SELECT id, project_id, scan_id, method, path, handler, middleware_json, source, line,
                    confidence, params_json, body_schema_json, fingerprint, is_active,
                    first_seen_at, last_seen_at, created_at, updated_at
             FROM api_endpoints WHERE id = ?",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| db_error("reading endpoint", error))
    }

    pub async fn endpoint_test_run_insert(
        &self,
        endpoint_id: &str,
        base_url: &str,
        request_json: &str,
        response_status: Option<i64>,
        duration_ms: Option<i64>,
        response_excerpt: Option<String>,
        error: Option<String>,
    ) -> Result<EndpointTestRunRow> {
        let id = new_id();
        sqlx::query(
            "INSERT INTO api_endpoint_test_runs
             (id, endpoint_id, base_url, request_json, response_status, duration_ms,
              response_excerpt, error, created_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&id)
        .bind(endpoint_id)
        .bind(base_url)
        .bind(request_json)
        .bind(response_status)
        .bind(duration_ms)
        .bind(response_excerpt)
        .bind(error)
        .bind(now_iso())
        .execute(&self.pool)
        .await
        .map_err(|error| db_error("recording endpoint test run", error))?;
        sqlx::query_as::<_, EndpointTestRunRow>(
            "SELECT id, endpoint_id, base_url, request_json, response_status, duration_ms,
                    response_excerpt, error, created_at
             FROM api_endpoint_test_runs WHERE id = ?",
        )
        .bind(&id)
        .fetch_one(&self.pool)
        .await
        .map_err(|error| db_error("reading endpoint test run", error))
    }

    pub async fn api_endpoint_test_runs_list(
        &self,
        endpoint_id: &str,
        limit: i64,
    ) -> Result<Vec<EndpointTestRunRow>> {
        sqlx::query_as::<_, EndpointTestRunRow>(
            "SELECT id, endpoint_id, base_url, request_json, response_status, duration_ms,
                    response_excerpt, error, created_at
             FROM api_endpoint_test_runs WHERE endpoint_id = ?
             ORDER BY created_at DESC, id DESC LIMIT ?",
        )
        .bind(endpoint_id)
        .bind(limit.clamp(1, 200))
        .fetch_all(&self.pool)
        .await
        .map_err(|error| db_error("listing endpoint test runs", error))
    }

    pub async fn api_auth_profile_create(
        &self,
        project_id: &str,
        name: &str,
        credential_ref: &str,
        header_name: &str,
        scheme: &str,
    ) -> Result<ApiAuthProfileRow> {
        let timestamp = now_iso();
        sqlx::query(
            "INSERT INTO api_auth_profiles
             (id, project_id, name, credential_ref, header_name, scheme, created_at, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT(project_id, name) DO UPDATE SET
               credential_ref = excluded.credential_ref,
               header_name = excluded.header_name,
               scheme = excluded.scheme,
               updated_at = excluded.updated_at",
        )
        .bind(new_id())
        .bind(project_id)
        .bind(name)
        .bind(credential_ref)
        .bind(header_name)
        .bind(scheme)
        .bind(&timestamp)
        .bind(&timestamp)
        .execute(&self.pool)
        .await
        .map_err(|error| db_error("creating api auth profile", error))?;
        sqlx::query_as::<_, ApiAuthProfileRow>(
            "SELECT id, project_id, name, credential_ref, header_name, scheme, created_at, updated_at
             FROM api_auth_profiles WHERE project_id = ? AND name = ?",
        )
        .bind(project_id)
        .bind(name)
        .fetch_one(&self.pool)
        .await
        .map_err(|error| db_error("reading api auth profile", error))
    }

    pub async fn api_auth_profiles_list(&self, project_id: &str) -> Result<Vec<ApiAuthProfileRow>> {
        sqlx::query_as::<_, ApiAuthProfileRow>(
            "SELECT id, project_id, name, credential_ref, header_name, scheme, created_at, updated_at
             FROM api_auth_profiles WHERE project_id = ? ORDER BY name",
        )
        .bind(project_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| db_error("listing api auth profiles", error))
    }

    pub async fn api_auth_profile_get(&self, id: &str) -> Result<Option<ApiAuthProfileRow>> {
        sqlx::query_as::<_, ApiAuthProfileRow>(
            "SELECT id, project_id, name, credential_ref, header_name, scheme, created_at, updated_at
             FROM api_auth_profiles WHERE id = ?",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| db_error("reading api auth profile", error))
    }

    pub async fn api_auth_profile_delete(&self, id: &str) -> Result<()> {
        sqlx::query("DELETE FROM api_auth_profiles WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|error| db_error("deleting api auth profile", error))?;
        Ok(())
    }

    pub async fn database_cutover_create(
        &self,
        migration_id: &str,
        state: &str,
        evidence_json: &str,
    ) -> Result<DatabaseCutoverRow> {
        let id = new_id();
        sqlx::query(
            "INSERT INTO database_cutovers
             (id, migration_id, state, evidence_json, created_at)
             VALUES (?, ?, ?, ?, ?)",
        )
        .bind(&id)
        .bind(migration_id)
        .bind(state)
        .bind(evidence_json)
        .bind(now_iso())
        .execute(&self.pool)
        .await
        .map_err(|error| db_error("creating database cutover", error))?;
        self.database_cutover_latest(migration_id)
            .await?
            .ok_or_else(|| CoreError::NotFound("database cutover".into()))
    }

    pub async fn database_cutover_latest(
        &self,
        migration_id: &str,
    ) -> Result<Option<DatabaseCutoverRow>> {
        sqlx::query_as::<_, DatabaseCutoverRow>(
            "SELECT id, migration_id, state, freeze_at, final_copy_at, switch_at, rollback_at,
                    evidence_json, created_at
             FROM database_cutovers WHERE migration_id = ? ORDER BY created_at DESC LIMIT 1",
        )
        .bind(migration_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| db_error("reading database cutover", error))
    }

    pub async fn database_cutover_set_state(
        &self,
        id: &str,
        state: &str,
        evidence_json: &str,
    ) -> Result<()> {
        sqlx::query("UPDATE database_cutovers SET state = ?, evidence_json = ? WHERE id = ?")
            .bind(state)
            .bind(evidence_json)
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|error| db_error("updating database cutover", error))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::NewTask;

    fn task(title: &str) -> NewTask {
        NewTask {
            id: new_id(),
            kind: "model".into(),
            title: title.into(),
            source_file: Some("app/Models/Post.php".into()),
            target_files: vec!["src/models/post.rs".into()],
            depends_on: vec![],
            complexity: Some("low".into()),
            risk: Some("low".into()),
        }
    }

    #[tokio::test]
    async fn stores_projects_and_reports_dashboard_counts() {
        let db = Db::in_memory().await.expect("db");
        let project = db
            .project_create(
                "demo",
                "/tmp/demo",
                "/tmp/demo",
                true,
                Some("11.0"),
                Some("^8.2"),
            )
            .await
            .expect("project");
        assert_eq!(project.name, "demo");
        db.run_create(&project.id, "analysis", Some(2.0))
            .await
            .expect("run");
        let summary = db.dashboard_summary().await.expect("summary");
        assert_eq!(summary.projects, 1);
    }

    #[tokio::test]
    async fn stores_a_plan_with_phases_and_tasks() {
        let db = Db::in_memory().await.expect("db");
        let project = db
            .project_create("demo", "/tmp/demo", "/tmp/demo", true, None, None)
            .await
            .expect("project");
        let run = db
            .run_create(&project.id, "migration", None)
            .await
            .expect("run");
        let phases = vec![NewPhase {
            name: "Phase 1".into(),
            weight: 1.0,
            tasks: vec![task("Convert Post model")],
        }];
        let version = db.plan_create(&run.id, "{}", &phases).await.expect("plan");
        assert_eq!(version.version, 1);
        let phases = db.phases_list(&version.id).await.expect("phases");
        assert_eq!(phases.len(), 1);
        let tasks = db.tasks_list(&version.id).await.expect("tasks");
        assert_eq!(tasks.len(), 1);
        assert_eq!(tasks[0].state, "pending");
    }

    #[tokio::test]
    async fn approvals_are_scoped_by_hash() {
        let db = Db::in_memory().await.expect("db");
        let approval = db
            .approval_create(
                None,
                "run_command",
                "{\"argv\":[\"composer\",\"update\"]}",
                "hash-1",
            )
            .await
            .expect("approval");
        assert!(!db.approval_is_approved("hash-1").await.expect("check"));
        db.approval_decide(&approval.id, "approved")
            .await
            .expect("decide");
        assert!(db.approval_is_approved("hash-1").await.expect("check"));
        assert!(!db.approval_is_approved("hash-2").await.expect("check"));
    }

    #[tokio::test]
    async fn interrupted_runs_are_marked_on_startup() {
        let db = Db::in_memory().await.expect("db");
        let project = db
            .project_create("demo", "/tmp/demo", "/tmp/demo", false, None, None)
            .await
            .expect("project");
        let run = db
            .run_create(&project.id, "analysis", None)
            .await
            .expect("run");
        db.run_update_state(&run.id, "running", None)
            .await
            .expect("state");
        let changed = db.requeue_interrupted_runs().await.expect("requeue");
        assert_eq!(changed, 1);
        let reloaded = db.run_get(&run.id).await.expect("get").expect("run");
        assert_eq!(reloaded.state, "interrupted");
    }

    #[tokio::test]
    async fn stores_subagents_and_chat_strategy() {
        let db = Db::in_memory().await.expect("db");
        let provider = db
            .provider_create("meta", "Meta AI", "https://api.meta.ai/v1", None)
            .await
            .expect("provider");
        let subagent = db
            .ai_subagent_create(
                "Reviewer",
                "reviewer",
                &provider.id,
                "muse-spark-1.3",
                Some("review"),
            )
            .await
            .expect("subagent");
        db.ai_subagents_set_enabled(true).await.expect("enabled");
        assert!(db.ai_subagents_enabled().await.expect("flag"));
        assert_eq!(db.ai_subagents_list().await.expect("list").len(), 1);
        assert_eq!(subagent.model_id, "muse-spark-1.3");

        let chat = db
            .chat_conversation_create(
                None,
                "chat",
                "ask",
                "provider",
                "multi",
                Some(&provider.id),
                Some("muse-spark-1.3"),
                None,
            )
            .await
            .expect("chat");
        assert_eq!(chat.strategy, "multi");
    }

    #[tokio::test]
    async fn stores_skills_and_project_activation() {
        let db = Db::in_memory().await.expect("db");
        let project = db
            .project_create("demo", "/tmp/demo", "/tmp/demo", false, None, None)
            .await
            .expect("project");
        let files = vec![("SKILL.md".to_string(), Some("abc".to_string()), 10i64)];
        let skill = db
            .skill_create(
                "demo-skill",
                "Demo Skill",
                "Does demo things",
                Some("1.0.0"),
                "folder",
                Some("/tmp/demo-skill"),
                Some("MIT"),
                "checksum",
                "/tmp/skills/demo-skill",
                &files,
            )
            .await
            .expect("skill");
        assert_eq!(skill.file_count, 1);
        assert_eq!(db.skill_list().await.expect("skills").len(), 1);
        assert_eq!(
            db.skill_get_by_slug("demo-skill")
                .await
                .expect("slug")
                .expect("skill")
                .id,
            skill.id
        );

        let disabled = db
            .project_skill_set(&project.id, &skill.id, false)
            .await
            .expect("disable");
        assert!(!disabled.enabled);
        assert!(
            db.project_skills_active(&project.id)
                .await
                .expect("active")
                .is_empty()
        );
        db.project_skill_set(&project.id, &skill.id, true)
            .await
            .expect("enable");
        assert_eq!(
            db.project_skills_active(&project.id)
                .await
                .expect("active")
                .len(),
            1
        );
        db.project_skill_materialized(
            &project.id,
            &skill.id,
            "/tmp/demo/.hipposhift/skills/demo-skill",
        )
        .await
        .expect("materialize");
        let row = db
            .project_skill_get(&project.id, &skill.id)
            .await
            .expect("row")
            .expect("row");
        assert!(row.materialized);

        db.skill_delete(&skill.id).await.expect("delete");
        assert!(db.skill_list().await.expect("skills").is_empty());
        assert!(
            db.project_skills_list(&project.id)
                .await
                .expect("project skills")
                .is_empty()
        );
    }

    #[tokio::test]
    async fn stores_database_endpoints_migrations_and_finding_decisions() {
        let db = Db::in_memory().await.expect("db");
        let project = db
            .project_create("demo", "/tmp/demo", "/tmp/demo", true, None, None)
            .await
            .expect("project");
        let source = db
            .database_endpoint_create(
                "endpoint-source",
                &project.id,
                "source",
                "mysql",
                "127.0.0.1",
                3306,
                "app",
                "reader",
                "prefer",
                Some("endpoint-source"),
            )
            .await
            .expect("source");
        assert_eq!(source.engine, "mysql");
        assert_eq!(
            db.database_endpoint_list(&project.id)
                .await
                .expect("list")
                .len(),
            1
        );

        let run = db
            .run_create(&project.id, "db_migration", None)
            .await
            .expect("run");
        let migration = db
            .database_migration_create(
                &run.id,
                &project.id,
                Some(&source.id),
                None,
                "mysql 8.4",
                "18",
                "fingerprint",
                "{}",
            )
            .await
            .expect("migration");
        assert_eq!(migration.state, "planned");
        assert_eq!(
            db.database_migration_for_run(&run.id)
                .await
                .expect("by run")
                .expect("migration")
                .id,
            migration.id
        );

        let findings = vec![(
            "finding-1".to_string(),
            Some("posts".to_string()),
            "enum".to_string(),
            "high".to_string(),
            "Enum".to_string(),
            "Needs mapping".to_string(),
            Some("app/Models/Post.php".to_string()),
            Some(3),
            Some("Use text + CHECK".to_string()),
        )];
        db.database_findings_replace(&run.id, &findings)
            .await
            .expect("findings");
        let rows = db
            .database_findings_list(&run.id)
            .await
            .expect("list findings");
        assert_eq!(rows.len(), 1);
        db.database_finding_decide(&rows[0].id, "deviation", Some("approved by reviewer"))
            .await
            .expect("decision");
        assert_eq!(
            db.database_findings_list(&run.id)
                .await
                .expect("list findings")[0]
                .decision,
            "deviation"
        );
    }
}
