CREATE TABLE IF NOT EXISTS checkpoint_files (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    checkpoint_id TEXT NOT NULL REFERENCES checkpoints(id) ON DELETE CASCADE,
    relative_path TEXT NOT NULL,
    existed INTEGER NOT NULL,
    backup_path TEXT,
    UNIQUE(checkpoint_id, relative_path)
);
