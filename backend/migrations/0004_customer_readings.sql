CREATE TABLE IF NOT EXISTS reading_policy_versions (
    version TEXT PRIMARY KEY NOT NULL CHECK (length(version) BETWEEN 1 AND 64),
    digest TEXT NOT NULL CHECK (length(digest) = 43),
    material TEXT NOT NULL CHECK (length(material) BETWEEN 1 AND 87382)
);

CREATE TABLE IF NOT EXISTS reading_policy_activations (
    generation INTEGER PRIMARY KEY NOT NULL CHECK (generation BETWEEN 1 AND 9007199254740991),
    version TEXT NOT NULL REFERENCES reading_policy_versions (version),
    catalog_json TEXT NOT NULL CHECK (json_valid(catalog_json) AND length(catalog_json) <= 131072)
);

CREATE TABLE IF NOT EXISTS reading_clearances (
    intake_id TEXT PRIMARY KEY NOT NULL CHECK (length(intake_id) = 22),
    verifier TEXT NOT NULL CHECK (length(verifier) = 43),
    source_json TEXT NOT NULL CHECK (json_valid(source_json) AND length(source_json) <= 512),
    policy_generation INTEGER NOT NULL REFERENCES reading_policy_activations (generation),
    release_id TEXT NOT NULL REFERENCES knowledge_releases (release_id),
    release_generation INTEGER NOT NULL CHECK (release_generation BETWEEN 1 AND 9007199254740991),
    release_digest TEXT NOT NULL CHECK (length(release_digest) = 64),
    completed_at INTEGER NOT NULL CHECK (completed_at BETWEEN 1 AND 9007199254740991),
    expires_at INTEGER NOT NULL CHECK (expires_at = completed_at + 600)
);

CREATE INDEX IF NOT EXISTS reading_clearances_expiry ON reading_clearances (expires_at, intake_id);

CREATE TABLE IF NOT EXISTS reading_sessions (
    reading_id TEXT PRIMARY KEY NOT NULL CHECK (length(reading_id) = 22),
    intake_id TEXT UNIQUE NOT NULL CHECK (length(intake_id) = 22),
    verifier TEXT NOT NULL CHECK (length(verifier) = 43),
    release_id TEXT NOT NULL REFERENCES knowledge_releases (release_id),
    selection_json TEXT NOT NULL CHECK (json_valid(selection_json)),
    baseline_json TEXT NOT NULL CHECK (json_valid(baseline_json) AND length(baseline_json) <= 128),
    expansion_json TEXT CHECK (json_valid(expansion_json) AND length(expansion_json) <= 128),
    started_at INTEGER NOT NULL CHECK (started_at BETWEEN 1 AND 9007199254740991),
    expires_at INTEGER NOT NULL CHECK (expires_at = started_at + 2592000)
);

CREATE INDEX IF NOT EXISTS reading_sessions_expiry ON reading_sessions (expires_at, reading_id);

CREATE TABLE IF NOT EXISTS reading_stage_parts (
    reading_id TEXT NOT NULL REFERENCES reading_sessions (reading_id) ON DELETE CASCADE,
    stage INTEGER NOT NULL CHECK (stage IN (1, 2)),
    part INTEGER NOT NULL CHECK (part >= 0),
    text TEXT NOT NULL CHECK (length(CAST(text AS BLOB)) BETWEEN 1 AND 32768),
    PRIMARY KEY (reading_id, stage, part)
);

CREATE TABLE IF NOT EXISTS reading_traces (
    reading_id TEXT NOT NULL REFERENCES reading_sessions (reading_id) ON DELETE CASCADE,
    stage INTEGER NOT NULL CHECK (stage IN (1, 2)),
    trace_json TEXT NOT NULL CHECK (json_valid(trace_json) AND length(trace_json) BETWEEN 1 AND 8192),
    PRIMARY KEY (reading_id, stage)
);
