-- Studio Local: managed services, installed versions and process metadata.
-- Additive only; existing tables are untouched.

CREATE TABLE IF NOT EXISTS local_services (
    id TEXT PRIMARY KEY,
    adapter TEXT NOT NULL,
    name TEXT NOT NULL,
    active_version TEXT,
    port INTEGER NOT NULL,
    data_path TEXT NOT NULL,
    config_path TEXT,
    state TEXT NOT NULL DEFAULT 'stopped',
    autostart INTEGER NOT NULL DEFAULT 0,
    update_state TEXT,
    last_checked TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
CREATE UNIQUE INDEX IF NOT EXISTS idx_local_services_adapter_port
    ON local_services(adapter, port);

CREATE TABLE IF NOT EXISTS local_service_versions (
    id TEXT PRIMARY KEY,
    service_id TEXT NOT NULL REFERENCES local_services(id) ON DELETE CASCADE,
    version TEXT NOT NULL,
    platform TEXT NOT NULL,
    binary_path TEXT NOT NULL,
    archive_url TEXT,
    sha256 TEXT,
    status TEXT NOT NULL,
    installed_at TEXT NOT NULL,
    UNIQUE(service_id, version)
);

CREATE TABLE IF NOT EXISTS local_service_backups (
    id TEXT PRIMARY KEY,
    service_id TEXT NOT NULL REFERENCES local_services(id) ON DELETE CASCADE,
    version TEXT NOT NULL,
    path TEXT NOT NULL,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS local_processes (
    id TEXT PRIMARY KEY,
    service_id TEXT REFERENCES local_services(id) ON DELETE CASCADE,
    project_id TEXT,
    pid INTEGER,
    state TEXT NOT NULL,
    command_json TEXT NOT NULL DEFAULT '[]',
    log_path TEXT,
    started_at TEXT,
    stopped_at TEXT,
    exit_code INTEGER
);

CREATE TABLE IF NOT EXISTS local_log_sources (
    id TEXT PRIMARY KEY,
    subject_type TEXT NOT NULL,
    subject_id TEXT NOT NULL,
    path TEXT NOT NULL,
    created_at TEXT NOT NULL
);
