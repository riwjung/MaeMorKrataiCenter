CREATE TABLE IF NOT EXISTS member_readings (
    reading_id TEXT PRIMARY KEY NOT NULL REFERENCES reading_sessions (reading_id) ON DELETE CASCADE,
    member_id TEXT NOT NULL REFERENCES members (id) ON DELETE CASCADE,
    started_at INTEGER NOT NULL CHECK (started_at > 0)
);

CREATE INDEX IF NOT EXISTS member_readings_page
    ON member_readings (member_id, started_at DESC, reading_id DESC);
