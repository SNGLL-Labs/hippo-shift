CREATE TABLE IF NOT EXISTS validation_evidence (
    id TEXT PRIMARY KEY,
    project_id TEXT REFERENCES projects(id) ON DELETE CASCADE,
    target_dir TEXT NOT NULL,
    level INTEGER NOT NULL,
    name TEXT NOT NULL,
    state TEXT NOT NULL,
    summary TEXT NOT NULL,
    evidence TEXT NOT NULL,
    created_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_validation_evidence_target
    ON validation_evidence(project_id, target_dir, level, created_at);
