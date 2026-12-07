CREATE TABLE IF NOT EXISTS agent_paths (
    agent_kind TEXT PRIMARY KEY,
    path TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
