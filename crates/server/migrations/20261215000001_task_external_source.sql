ALTER TABLE tasks
    ADD COLUMN IF NOT EXISTS external_source TEXT,
    ADD COLUMN IF NOT EXISTS external_id TEXT,
    ADD COLUMN IF NOT EXISTS external_url TEXT;

CREATE UNIQUE INDEX IF NOT EXISTS idx_tasks_user_external_unique
    ON tasks (user_id, external_source, external_id)
    WHERE external_source IS NOT NULL AND external_id IS NOT NULL;
