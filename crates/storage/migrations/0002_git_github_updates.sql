-- Git, GitHub, updates and project-library metadata.
-- Forward-only: existing rows keep their values through the column defaults.

ALTER TABLE projects ADD COLUMN project_type TEXT NOT NULL DEFAULT 'laravel-php';
ALTER TABLE projects ADD COLUMN framework TEXT;
ALTER TABLE projects ADD COLUMN remote_url TEXT;
ALTER TABLE projects ADD COLUMN branch TEXT;
ALTER TABLE projects ADD COLUMN last_activity_at TEXT;
ALTER TABLE projects ADD COLUMN migration_status TEXT;

CREATE TABLE IF NOT EXISTS project_locations (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    kind TEXT NOT NULL,
    path TEXT NOT NULL,
    is_default INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL
);
CREATE UNIQUE INDEX IF NOT EXISTS idx_project_locations_unique
    ON project_locations(project_id, kind, path);

CREATE TABLE IF NOT EXISTS update_history (
    id TEXT PRIMARY KEY,
    from_version TEXT NOT NULL,
    to_version TEXT,
    state TEXT NOT NULL,
    error TEXT,
    started_at TEXT NOT NULL,
    finished_at TEXT
);
CREATE INDEX IF NOT EXISTS idx_update_history_started ON update_history(started_at);

CREATE TABLE IF NOT EXISTS release_notes_cache (
    version TEXT PRIMARY KEY,
    name TEXT,
    body TEXT NOT NULL DEFAULT '',
    published_at TEXT,
    prerelease INTEGER NOT NULL DEFAULT 0,
    html_url TEXT,
    etag TEXT,
    fetched_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS github_accounts (
    id TEXT PRIMARY KEY,
    login TEXT NOT NULL UNIQUE,
    avatar_url TEXT,
    scopes TEXT,
    token_ref TEXT NOT NULL,
    connected_at TEXT NOT NULL,
    last_checked TEXT
);

CREATE TABLE IF NOT EXISTS github_repositories (
    id TEXT PRIMARY KEY,
    account_id TEXT NOT NULL REFERENCES github_accounts(id) ON DELETE CASCADE,
    github_id TEXT NOT NULL,
    full_name TEXT NOT NULL,
    description TEXT,
    private INTEGER NOT NULL DEFAULT 0,
    default_branch TEXT,
    clone_url TEXT,
    ssh_url TEXT,
    permissions TEXT,
    pushed_at TEXT,
    cached_at TEXT NOT NULL,
    UNIQUE(account_id, github_id)
);
CREATE INDEX IF NOT EXISTS idx_github_repositories_full_name
    ON github_repositories(full_name);

CREATE TABLE IF NOT EXISTS project_git_status (
    project_id TEXT PRIMARY KEY REFERENCES projects(id) ON DELETE CASCADE,
    branch TEXT,
    upstream TEXT,
    ahead INTEGER NOT NULL DEFAULT 0,
    behind INTEGER NOT NULL DEFAULT 0,
    dirty INTEGER NOT NULL DEFAULT 0,
    conflicts INTEGER NOT NULL DEFAULT 0,
    last_checked TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS git_commit_history (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    hash TEXT NOT NULL,
    author TEXT,
    email TEXT,
    date TEXT,
    message TEXT,
    files_json TEXT NOT NULL DEFAULT '[]',
    fetched_at TEXT NOT NULL,
    UNIQUE(project_id, hash)
);
CREATE INDEX IF NOT EXISTS idx_git_commit_history_project
    ON git_commit_history(project_id, date);

CREATE TABLE IF NOT EXISTS git_branches (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    is_remote INTEGER NOT NULL DEFAULT 0,
    is_current INTEGER NOT NULL DEFAULT 0,
    upstream TEXT,
    last_commit TEXT,
    fetched_at TEXT NOT NULL,
    UNIQUE(project_id, name, is_remote)
);

CREATE TABLE IF NOT EXISTS pull_request_cache (
    id TEXT PRIMARY KEY,
    repo_full_name TEXT NOT NULL,
    number INTEGER NOT NULL,
    title TEXT NOT NULL,
    state TEXT,
    head_ref TEXT,
    base_ref TEXT,
    author TEXT,
    draft INTEGER NOT NULL DEFAULT 0,
    payload_json TEXT NOT NULL,
    cached_at TEXT NOT NULL,
    UNIQUE(repo_full_name, number)
);

CREATE TABLE IF NOT EXISTS sync_history (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    operation TEXT NOT NULL,
    state TEXT NOT NULL,
    detail TEXT,
    created_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_sync_history_project
    ON sync_history(project_id, created_at);
