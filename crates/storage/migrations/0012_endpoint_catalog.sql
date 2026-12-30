PRAGMA foreign_keys = ON;

CREATE TABLE IF NOT EXISTS api_endpoint_scans (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    tree_hash TEXT NOT NULL,
    route_count INTEGER NOT NULL DEFAULT 0,
    status TEXT NOT NULL DEFAULT 'completed',
    created_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS api_endpoint_scans_project
    ON api_endpoint_scans(project_id, created_at DESC);

CREATE TABLE IF NOT EXISTS api_endpoints (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    scan_id TEXT REFERENCES api_endpoint_scans(id) ON DELETE SET NULL,
    method TEXT NOT NULL,
    path TEXT NOT NULL,
    handler TEXT,
    middleware_json TEXT NOT NULL DEFAULT '[]',
    source TEXT NOT NULL DEFAULT '',
    line INTEGER NOT NULL DEFAULT 0,
    confidence REAL NOT NULL DEFAULT 0,
    params_json TEXT NOT NULL DEFAULT '[]',
    body_schema_json TEXT,
    fingerprint TEXT NOT NULL,
    is_active INTEGER NOT NULL DEFAULT 1,
    first_seen_at TEXT NOT NULL,
    last_seen_at TEXT NOT NULL,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    UNIQUE(project_id, method, path)
);

CREATE INDEX IF NOT EXISTS api_endpoints_project_active
    ON api_endpoints(project_id, is_active, method, path);

CREATE TABLE IF NOT EXISTS api_endpoint_test_runs (
    id TEXT PRIMARY KEY,
    endpoint_id TEXT NOT NULL REFERENCES api_endpoints(id) ON DELETE CASCADE,
    base_url TEXT NOT NULL,
    request_json TEXT NOT NULL DEFAULT '{}',
    response_status INTEGER,
    duration_ms INTEGER,
    response_excerpt TEXT,
    error TEXT,
    created_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS api_endpoint_test_runs_endpoint
    ON api_endpoint_test_runs(endpoint_id, created_at DESC);

CREATE TABLE IF NOT EXISTS api_auth_profiles (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    credential_ref TEXT NOT NULL,
    header_name TEXT NOT NULL DEFAULT 'Authorization',
    scheme TEXT NOT NULL DEFAULT 'Bearer',
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    UNIQUE(project_id, name)
);
