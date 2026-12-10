-- AI routing: ordered sub-agents and a per-chat/per-run strategy.

ALTER TABLE chat_conversations ADD COLUMN strategy TEXT NOT NULL DEFAULT 'single';
ALTER TABLE runs ADD COLUMN strategy TEXT NOT NULL DEFAULT 'single';

CREATE TABLE IF NOT EXISTS ai_subagents (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    role TEXT NOT NULL DEFAULT 'reviewer',
    provider_id TEXT NOT NULL REFERENCES providers(id) ON DELETE CASCADE,
    model_id TEXT NOT NULL,
    system_prompt TEXT,
    enabled INTEGER NOT NULL DEFAULT 1,
    position INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_ai_subagents_position
    ON ai_subagents(enabled, position, created_at);
