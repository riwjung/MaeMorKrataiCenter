use backend_knowledge_store::{guard::GUARD_CLEAR_SQL, hex, Param, Stmt};

use super::{Job, Scope, StartUpload};

const JOBS: &str = "
SELECT json_object('upload_id',job.upload_id,'key',job.idempotency_key,'release_id',job.release_id,
    'state',job.state,'expires_at',job.expires_at,'payload_bytes',job.payload_bytes,
    'part_bytes',job.part_bytes,'next_part',job.next_part,'checkpoint',job.checkpoint,
    'diagnostic',json(job.diagnostic),'committed_revision',job.committed_revision,
    'digest',hex(job.payload_digest),'target_revision',job.target_revision,
    'source',job.source_release_id,'phase',job.semantic_phase,'cursor',job.semantic_cursor) AS row_json
FROM knowledge_upload_jobs AS job
JOIN users AS actor ON actor.id = job.actor_user_id
WHERE job.actor_user_id = ?1 AND job.expires_at > CAST(?2 AS INTEGER)
  AND actor.is_active = 1 AND actor.role IN ('admin','owner')
  AND (?3 IS NULL OR job.upload_id = ?3)
  AND (?4 IS NULL OR job.idempotency_key = ?4)
ORDER BY job.created_at DESC, job.upload_id
LIMIT 100";

const ADMISSION_GUARD: &str = "
INSERT INTO knowledge_write_guard (singleton, passed)
VALUES (1, EXISTS (
    SELECT 1 FROM users WHERE id = ?1 AND is_active = 1 AND role IN ('admin','owner')
) AND NOT EXISTS (
    SELECT 1 FROM knowledge_upload_jobs WHERE actor_user_id = ?1 AND idempotency_key = ?3
) AND NOT EXISTS (
    SELECT 1 FROM knowledge_upload_jobs WHERE actor_user_id = ?1 AND expires_at > CAST(?2 AS INTEGER)
      AND state IN ('receiving','validating','verified')
) AND (
    SELECT count(*) FROM (
        SELECT 1 FROM knowledge_upload_jobs WHERE expires_at > CAST(?2 AS INTEGER)
          AND state IN ('receiving','validating','verified') LIMIT 8
    )
) < 8 AND (
    (?5 IS NULL AND NOT EXISTS (SELECT 1 FROM knowledge_releases WHERE release_id = ?4))
    OR EXISTS (
        SELECT 1 FROM knowledge_releases
        WHERE release_id = ?4 AND state = 'draft' AND revision = CAST(?5 AS INTEGER)
    )
) AND (
    ?6 IS NULL OR EXISTS (SELECT 1 FROM knowledge_releases WHERE release_id = ?6)
))";

const INSERT_JOB: &str = "
INSERT INTO knowledge_upload_jobs (
    upload_id, actor_user_id, idempotency_key, release_id, payload_bytes, payload_digest,
    part_bytes, target_revision, target_digest, target_evidence_generation,
    source_release_id, source_revision, source_digest, source_evidence_generation,
    created_at, expires_at, state
)
SELECT ?1, ?2, ?3, ?4, CAST(?5 AS INTEGER), unhex(?6), CAST(?7 AS INTEGER),
    target.revision, target.payload_digest, target.evidence_generation,
    src.release_id, src.revision, src.payload_digest, src.evidence_generation,
    CAST(?8 AS INTEGER), CAST(?8 AS INTEGER) + 86400, 'receiving'
FROM (SELECT 1)
LEFT JOIN knowledge_releases AS target ON target.release_id = ?4
LEFT JOIN knowledge_releases AS src ON src.release_id = ?9";

const JOB_GUARD: &str = "
INSERT INTO knowledge_write_guard (singleton, passed)
VALUES (1, EXISTS (
    SELECT 1 FROM knowledge_upload_jobs AS job
    JOIN users AS actor ON actor.id = job.actor_user_id
    WHERE job.upload_id = ?1 AND job.actor_user_id = ?2 AND job.expires_at > CAST(?3 AS INTEGER)
      AND actor.is_active = 1 AND actor.role IN ('admin','owner')
      AND job.state = ?4 AND job.checkpoint = CAST(?5 AS INTEGER)
      AND job.semantic_phase = ?6 AND job.semantic_cursor = CAST(?7 AS INTEGER)
))";

pub(super) const BEGIN_CATALOG: &str = "
UPDATE knowledge_upload_jobs SET semantic_phase = 'catalog', checkpoint = checkpoint + 1,
    validation_state = NULL WHERE upload_id = ?1";
pub(super) const FINISH_CATALOG: &str = "
UPDATE knowledge_upload_jobs SET semantic_phase = 'records', semantic_cursor = -1,
    checkpoint = checkpoint + 1 WHERE upload_id = ?1";
pub(super) const FINISH_RECORDS: &str = "
UPDATE knowledge_upload_jobs SET semantic_phase = 'done', state = 'verified',
    checkpoint = checkpoint + 1 WHERE upload_id = ?1";
pub(super) const FAIL: &str = "
UPDATE knowledge_upload_jobs SET state = 'failed', diagnostic = ?2,
    validation_state = NULL, checkpoint = checkpoint + 1 WHERE upload_id = ?1";
pub(super) const CANCEL: &str = "
UPDATE knowledge_upload_jobs SET state = 'cancelled', validation_state = NULL,
    checkpoint = checkpoint + 1 WHERE upload_id = ?1";

const READ_PART: &str = "
SELECT json_object('payload',hex(part.payload)) AS row_json
FROM knowledge_upload_parts AS part
JOIN knowledge_upload_jobs AS job ON job.upload_id = part.upload_id
JOIN users AS actor ON actor.id = job.actor_user_id
WHERE job.upload_id = ?1 AND job.actor_user_id = ?2 AND job.expires_at > CAST(?3 AS INTEGER)
  AND actor.is_active = 1 AND actor.role IN ('admin','owner') AND part.part = CAST(?4 AS INTEGER)";

// Each successful admission reaps one small page from the oldest expired job.
// That job remains the candidate across the deletes until the last statement.
macro_rules! expired_job {
    () => {
        "SELECT upload_id FROM knowledge_upload_jobs
         WHERE expires_at <= CAST(?1 AS INTEGER) ORDER BY expires_at, upload_id LIMIT 1"
    };
}

macro_rules! cleanup_page {
    ($table:literal, $limit:literal) => {
        concat!(
            "DELETE FROM ",
            $table,
            " WHERE rowid IN (SELECT rowid FROM ",
            $table,
            " WHERE upload_id = (",
            expired_job!(),
            ") LIMIT ",
            $limit,
            ")"
        )
    };
}

const CLEANUP: &[&str] = &[
    cleanup_page!("knowledge_upload_parts", "16"),
    cleanup_page!("knowledge_upload_records", "32"),
    cleanup_page!("knowledge_upload_identities", "64"),
    cleanup_page!("knowledge_upload_fields", "64"),
    concat!(
        "DELETE FROM knowledge_upload_jobs AS job WHERE job.upload_id = (",
        expired_job!(),
        ")
         AND NOT EXISTS (SELECT 1 FROM knowledge_upload_parts WHERE upload_id = job.upload_id)
         AND NOT EXISTS (SELECT 1 FROM knowledge_upload_records WHERE upload_id = job.upload_id)
         AND NOT EXISTS (SELECT 1 FROM knowledge_upload_identities WHERE upload_id = job.upload_id)
         AND NOT EXISTS (SELECT 1 FROM knowledge_upload_fields WHERE upload_id = job.upload_id)"
    ),
];

pub(super) fn text(value: &str) -> Param {
    Param::Text(value.to_owned())
}

pub(super) fn scope_args(scope: Scope<'_>) -> Vec<Param> {
    vec![text(scope.id), text(scope.actor), Param::Int(scope.now)]
}

pub(super) fn read_part(scope: Scope<'_>, part: usize) -> Stmt {
    let mut args = scope_args(scope);
    args.push(Param::Int(part as i64));
    Stmt::new(READ_PART, args)
}

pub(super) fn jobs(actor: &str, now: i64, id: Option<&str>, key: Option<&str>) -> Stmt {
    Stmt::new(
        JOBS,
        vec![
            text(actor),
            Param::Int(now),
            id.map_or(Param::Null, text),
            key.map_or(Param::Null, text),
        ],
    )
}

pub(super) fn admission(scope: Scope<'_>, input: &StartUpload) -> Vec<Stmt> {
    let release = text(input.release_id.as_str());
    let key = text(&input.idempotency_key);
    let source = input
        .source
        .as_ref()
        .map(|id| id.as_str())
        .map_or(Param::Null, text);
    let guard = Stmt::new(
        ADMISSION_GUARD,
        vec![
            text(scope.actor),
            Param::Int(scope.now),
            key.clone(),
            release.clone(),
            input
                .expected_revision
                .map_or(Param::Null, |rev| Param::Int(rev as i64)),
            source.clone(),
        ],
    );
    let insert = Stmt::new(
        INSERT_JOB,
        vec![
            text(scope.id),
            text(scope.actor),
            key,
            release,
            Param::Int(input.payload_bytes as i64),
            Param::Text(hex::encode(&input.sha256)),
            Param::Int(super::PART_BYTES as i64),
            Param::Int(scope.now),
            source,
        ],
    );
    let mut stmts = vec![guard, insert];
    stmts.extend(
        CLEANUP
            .iter()
            .map(|sql| Stmt::new(sql, vec![Param::Int(scope.now)])),
    );
    stmts.push(Stmt::new(GUARD_CLEAR_SQL, vec![]));
    stmts
}

pub(super) fn guarded(scope: Scope<'_>, job: &Job, changes: Vec<Stmt>) -> Vec<Stmt> {
    let mut args = scope_args(scope);
    args.extend([
        text(job.state_name()),
        Param::Int(job.checkpoint as i64),
        text(&job.phase),
        Param::Int(job.cursor),
    ]);
    let mut stmts = Vec::with_capacity(changes.len() + 2);
    stmts.push(Stmt::new(JOB_GUARD, args));
    stmts.extend(changes);
    stmts.push(Stmt::new(GUARD_CLEAR_SQL, vec![]));
    stmts
}

pub(super) fn update(scope: Scope<'_>, job: &Job, sql: &'static str) -> Vec<Stmt> {
    guarded(scope, job, vec![Stmt::new(sql, vec![text(scope.id)])])
}
