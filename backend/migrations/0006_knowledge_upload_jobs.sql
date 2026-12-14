-- Temporary uploads are private to their creator. Release reads join only the committed tables.
CREATE TABLE knowledge_upload_jobs (
    upload_id TEXT PRIMARY KEY NOT NULL,
    actor_user_id TEXT NOT NULL REFERENCES users (id),
    idempotency_key TEXT NOT NULL,
    release_id TEXT NOT NULL,
    payload_bytes INTEGER NOT NULL CHECK (payload_bytes BETWEEN 1 AND 2097152),
    payload_digest BLOB NOT NULL CHECK (typeof(payload_digest) = 'blob' AND length(payload_digest) = 32),
    part_bytes INTEGER NOT NULL CHECK (part_bytes BETWEEN 1 AND 8192),
    target_revision INTEGER CHECK (target_revision BETWEEN 1 AND 9007199254740991),
    target_digest BLOB,
    target_evidence_generation INTEGER,
    source_release_id TEXT,
    source_revision INTEGER,
    source_digest BLOB,
    source_evidence_generation INTEGER,
    created_at INTEGER NOT NULL,
    expires_at INTEGER NOT NULL CHECK (expires_at > created_at),
    state TEXT NOT NULL CHECK (state IN ('receiving', 'validating', 'verified', 'committed', 'cancelled', 'failed')),
    next_part INTEGER NOT NULL DEFAULT 0 CHECK (next_part BETWEEN 0 AND (payload_bytes + part_bytes - 1) / part_bytes),
    checkpoint INTEGER NOT NULL DEFAULT 0 CHECK (checkpoint BETWEEN 0 AND 9007199254740991),
    validation_offset INTEGER NOT NULL DEFAULT 0 CHECK (validation_offset BETWEEN 0 AND payload_bytes),
    validation_state BLOB CHECK (validation_state IS NULL OR typeof(validation_state) = 'blob'),
    semantic_phase TEXT NOT NULL DEFAULT 'scan' CHECK (semantic_phase IN ('scan', 'catalog', 'records', 'done')),
    semantic_cursor INTEGER NOT NULL DEFAULT -1 CHECK (semantic_cursor >= -1),
    diagnostic TEXT CHECK (diagnostic IS NULL OR json_valid(diagnostic)),
    committed_revision INTEGER CHECK (committed_revision BETWEEN 1 AND 9007199254740991),
    UNIQUE (actor_user_id, idempotency_key),
    CHECK (target_revision IS NULL OR source_release_id IS NULL),
    CHECK ((state = 'committed') = (committed_revision IS NOT NULL))
);

CREATE INDEX knowledge_upload_jobs_actor_expiry
    ON knowledge_upload_jobs (actor_user_id, expires_at, upload_id);
CREATE INDEX knowledge_upload_jobs_expiry
    ON knowledge_upload_jobs (expires_at, upload_id);

CREATE TABLE knowledge_upload_parts (
    upload_id TEXT NOT NULL REFERENCES knowledge_upload_jobs (upload_id),
    part INTEGER NOT NULL CHECK (part BETWEEN 0 AND 2097151),
    payload BLOB NOT NULL CHECK (typeof(payload) = 'blob' AND length(payload) BETWEEN 1 AND 8192),
    PRIMARY KEY (upload_id, part)
);

CREATE TABLE knowledge_upload_records (
    upload_id TEXT NOT NULL REFERENCES knowledge_upload_jobs (upload_id),
    section TEXT NOT NULL CHECK (section IN ('schema_version', 'release_id', 'rules', 'cards',
        'statuses', 'contexts', 'base_rows', 'overrides', 'templates', 'verdicts')),
    record_index INTEGER NOT NULL CHECK (record_index BETWEEN 0 AND 2097151),
    text_index INTEGER NOT NULL CHECK (text_index BETWEEN -1 AND 2097151),
    ordinal INTEGER NOT NULL DEFAULT 0 CHECK (ordinal >= 0),
    record_json TEXT NOT NULL CHECK (json_valid(record_json)),
    is_catalog INTEGER GENERATED ALWAYS AS (section IN ('cards','statuses','contexts')) STORED,
    PRIMARY KEY (upload_id, section, record_index, text_index),
    UNIQUE (upload_id, ordinal)
);

CREATE INDEX knowledge_upload_records_order
    ON knowledge_upload_records (upload_id, is_catalog, ordinal);

CREATE TABLE knowledge_upload_identities (
    upload_id TEXT NOT NULL REFERENCES knowledge_upload_jobs (upload_id),
    record TEXT NOT NULL,
    mode TEXT CHECK (mode IN ('advice','verdict')),
    PRIMARY KEY (upload_id, record)
);

CREATE TABLE knowledge_upload_fields (
    upload_id TEXT NOT NULL REFERENCES knowledge_upload_jobs (upload_id),
    record TEXT NOT NULL,
    field TEXT NOT NULL,
    value_digest BLOB NOT NULL CHECK (typeof(value_digest) = 'blob' AND length(value_digest) = 32),
    PRIMARY KEY (upload_id, record, field)
);
