-- Release data is self-contained. The store supplies the transaction guards.
CREATE TABLE IF NOT EXISTS knowledge_releases (
    release_id TEXT PRIMARY KEY NOT NULL,
    state TEXT NOT NULL CHECK (state IN ('draft', 'in_review', 'published')),
    revision INTEGER NOT NULL CHECK (revision BETWEEN 1 AND 9007199254740991),
    evidence_generation INTEGER NOT NULL CHECK (evidence_generation BETWEEN 0 AND 9007199254740991),
    payload_bytes INTEGER NOT NULL CHECK (payload_bytes BETWEEN 1 AND 16777216),
    payload_digest BLOB NOT NULL CHECK (length(payload_digest) = 32)
);

CREATE TABLE IF NOT EXISTS knowledge_chunks (
    release_id TEXT NOT NULL REFERENCES knowledge_releases (release_id),
    part INTEGER NOT NULL CHECK (part BETWEEN 0 AND 511),
    payload BLOB NOT NULL CHECK (length(payload) BETWEEN 1 AND 32768),
    PRIMARY KEY (release_id, part)
);

CREATE TABLE IF NOT EXISTS knowledge_evidence (
    release_id TEXT NOT NULL REFERENCES knowledge_releases (release_id),
    record TEXT NOT NULL,
    field TEXT NOT NULL,
    value_digest BLOB NOT NULL CHECK (length(value_digest) = 32),
    actor_id TEXT NOT NULL CHECK (length(CAST(actor_id AS BLOB)) BETWEEN 1 AND 128),
    confirmed_at_unix_ms INTEGER NOT NULL CHECK (confirmed_at_unix_ms BETWEEN 1 AND 9007199254740991),
    review_ref TEXT NOT NULL CHECK (length(CAST(review_ref AS BLOB)) BETWEEN 1 AND 128),
    PRIMARY KEY (release_id, record, field)
);

CREATE TABLE IF NOT EXISTS knowledge_active (
    singleton INTEGER PRIMARY KEY NOT NULL CHECK (singleton = 1),
    release_id TEXT NOT NULL REFERENCES knowledge_releases (release_id),
    generation INTEGER NOT NULL CHECK (generation BETWEEN 1 AND 9007199254740991)
);

CREATE TABLE IF NOT EXISTS knowledge_write_guard (
    singleton INTEGER PRIMARY KEY NOT NULL CHECK (singleton = 1),
    passed INTEGER NOT NULL CONSTRAINT knowledge_guard_passed CHECK (passed = 1)
);
