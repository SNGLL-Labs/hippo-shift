PRAGMA foreign_keys = ON;

CREATE TABLE IF NOT EXISTS database_endpoints (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    role TEXT NOT NULL,
    engine TEXT NOT NULL,
    host TEXT NOT NULL,
    port INTEGER NOT NULL,
    database_name TEXT NOT NULL,
    username TEXT NOT NULL,
    ssl_mode TEXT NOT NULL DEFAULT 'prefer',
    credential_ref TEXT,
    last_test_state TEXT,
    last_test_at TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS database_endpoints_project
    ON database_endpoints(project_id, role);

CREATE TABLE IF NOT EXISTS database_migrations (
    id TEXT PRIMARY KEY,
    run_id TEXT NOT NULL REFERENCES runs(id) ON DELETE CASCADE,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    source_endpoint_id TEXT REFERENCES database_endpoints(id) ON DELETE SET NULL,
    target_endpoint_id TEXT REFERENCES database_endpoints(id) ON DELETE SET NULL,
    source_version TEXT NOT NULL,
    target_version TEXT NOT NULL,
    source_fingerprint TEXT NOT NULL,
    target_fingerprint TEXT,
    options_json TEXT NOT NULL DEFAULT '{}',
    state TEXT NOT NULL,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS database_migrations_run
    ON database_migrations(run_id);

CREATE TABLE IF NOT EXISTS database_snapshots (
    id TEXT PRIMARY KEY,
    run_id TEXT NOT NULL REFERENCES runs(id) ON DELETE CASCADE,
    kind TEXT NOT NULL,
    fingerprint TEXT NOT NULL,
    payload TEXT NOT NULL,
    created_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS database_snapshots_run
    ON database_snapshots(run_id, kind);

CREATE TABLE IF NOT EXISTS database_objects (
    id TEXT PRIMARY KEY,
    run_id TEXT NOT NULL REFERENCES runs(id) ON DELETE CASCADE,
    object_type TEXT NOT NULL,
    source_name TEXT NOT NULL,
    target_name TEXT NOT NULL,
    status TEXT NOT NULL,
    risk TEXT NOT NULL,
    payload TEXT NOT NULL,
    created_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS database_objects_run
    ON database_objects(run_id);

CREATE TABLE IF NOT EXISTS database_findings (
    id TEXT PRIMARY KEY,
    run_id TEXT NOT NULL REFERENCES runs(id) ON DELETE CASCADE,
    finding_id TEXT NOT NULL,
    object_name TEXT,
    rule_id TEXT NOT NULL,
    severity TEXT NOT NULL,
    title TEXT NOT NULL,
    detail TEXT NOT NULL,
    file TEXT,
    line INTEGER,
    proposed_fix TEXT,
    decision TEXT NOT NULL DEFAULT 'pending',
    decision_note TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    UNIQUE(run_id, finding_id)
);

CREATE INDEX IF NOT EXISTS database_findings_run
    ON database_findings(run_id, severity, decision);

CREATE TABLE IF NOT EXISTS database_copy_runs (
    id TEXT PRIMARY KEY,
    migration_id TEXT NOT NULL REFERENCES database_migrations(id) ON DELETE CASCADE,
    object_name TEXT NOT NULL,
    state TEXT NOT NULL,
    source_rows INTEGER NOT NULL DEFAULT 0,
    target_rows INTEGER NOT NULL DEFAULT 0,
    rows_copied INTEGER NOT NULL DEFAULT 0,
    bytes INTEGER NOT NULL DEFAULT 0,
    checkpoint TEXT,
    error TEXT,
    started_at TEXT NOT NULL,
    finished_at TEXT
);

CREATE TABLE IF NOT EXISTS database_manual_objects (
    id TEXT PRIMARY KEY,
    migration_id TEXT NOT NULL REFERENCES database_migrations(id) ON DELETE CASCADE,
    object_type TEXT NOT NULL,
    object_name TEXT NOT NULL,
    target_sql TEXT NOT NULL,
    state TEXT NOT NULL,
    validation TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    UNIQUE(migration_id, object_type, object_name)
);

CREATE INDEX IF NOT EXISTS database_manual_objects_migration
    ON database_manual_objects(migration_id, state);

CREATE TABLE IF NOT EXISTS database_validations (
    id TEXT PRIMARY KEY,
    migration_id TEXT NOT NULL REFERENCES database_migrations(id) ON DELETE CASCADE,
    object_name TEXT,
    level INTEGER NOT NULL,
    kind TEXT NOT NULL,
    state TEXT NOT NULL,
    expected TEXT,
    actual TEXT,
    detail TEXT,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS database_code_changes (
    id TEXT PRIMARY KEY,
    migration_id TEXT NOT NULL REFERENCES database_migrations(id) ON DELETE CASCADE,
    task_id TEXT,
    source_path TEXT NOT NULL,
    line INTEGER,
    before TEXT,
    after TEXT,
    rule_id TEXT NOT NULL,
    status TEXT NOT NULL,
    notes TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS database_cutovers (
    id TEXT PRIMARY KEY,
    migration_id TEXT NOT NULL REFERENCES database_migrations(id) ON DELETE CASCADE,
    state TEXT NOT NULL,
    freeze_at TEXT,
    final_copy_at TEXT,
    switch_at TEXT,
    rollback_at TEXT,
    evidence_json TEXT NOT NULL DEFAULT '{}',
    created_at TEXT NOT NULL
);
