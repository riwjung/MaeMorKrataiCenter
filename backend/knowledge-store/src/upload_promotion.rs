//! Promotes one fully verified upload. D1 copies payload and evidence from stored rows.

use crate::audit::{Audit, AuditActor, EVENT_UPLOAD};
use crate::guard;
use crate::release::CHUNK_BYTES;
use crate::stmt::{Param, Stmt};
use crate::upload_parts::TRANSFER_PART_MAX_BYTES;
use crate::write::{int, text, CHUNKS_DELETE_SQL};
use backend_engine_a::knowledge::ReleaseId;

// The ordered aggregate below combines four sealed parts for each stored release BLOB.
const _: () = assert!(TRANSFER_PART_MAX_BYTES == 8192 && CHUNK_BYTES == 32768);

const PROMOTION_GUARD: &str = "
INSERT INTO knowledge_write_guard (singleton, passed)
VALUES (1, EXISTS (
    SELECT 1
    FROM knowledge_upload_jobs AS job
    JOIN users AS actor ON actor.id = job.actor_user_id
    LEFT JOIN knowledge_releases AS target ON target.release_id = job.release_id
    LEFT JOIN knowledge_releases AS source ON source.release_id = job.source_release_id
    WHERE job.upload_id = ?1 AND job.actor_user_id = ?2
      AND actor.is_active = 1 AND actor.role IN ('admin', 'owner')
      AND job.expires_at > CAST(?3 AS INTEGER)
      AND job.state = 'verified' AND job.semantic_phase = 'done'
      AND job.checkpoint = CAST(?4 AS INTEGER)
      AND job.release_id = ?5 AND COALESCE(job.target_revision + 1, 1) = CAST(?6 AS INTEGER)
      AND job.validation_offset = job.payload_bytes
      AND job.part_bytes = 8192
      AND job.next_part = (job.payload_bytes + job.part_bytes - 1) / job.part_bytes
      AND (SELECT COUNT(*) FROM knowledge_upload_parts WHERE upload_id = job.upload_id) = job.next_part
      AND NOT EXISTS (
          SELECT 1 FROM knowledge_upload_parts AS part WHERE part.upload_id = job.upload_id
            AND (part.part >= job.next_part OR length(part.payload) <> min(job.part_bytes,
                job.payload_bytes - part.part * job.part_bytes))
      )
      AND (
          (job.target_revision IS NULL AND target.release_id IS NULL)
          OR (target.state = 'draft' AND target.revision = job.target_revision
              AND target.payload_digest = job.target_digest
              AND target.evidence_generation = job.target_evidence_generation)
      )
      AND (job.source_release_id IS NULL OR (
          source.revision = job.source_revision AND source.payload_digest = job.source_digest
          AND source.evidence_generation = job.source_evidence_generation
      ))
))";

const CREATE_DRAFT: &str = "
INSERT INTO knowledge_releases (release_id, state, revision, evidence_generation, payload_bytes, payload_digest)
SELECT job.release_id, 'draft', 1, EXISTS (
    SELECT 1 FROM knowledge_evidence AS evidence
    JOIN knowledge_upload_fields AS field ON field.upload_id = job.upload_id
      AND field.record = evidence.record AND field.field = evidence.field
      AND field.value_digest = evidence.value_digest
    WHERE evidence.release_id = job.source_release_id
), job.payload_bytes, job.payload_digest
FROM knowledge_upload_jobs AS job
WHERE job.upload_id = ?1 AND job.target_revision IS NULL";

const REPLACE_DRAFT: &str = "
UPDATE knowledge_releases AS target
SET revision = target.revision + 1, evidence_generation = target.evidence_generation + 1,
    payload_bytes = job.payload_bytes, payload_digest = job.payload_digest
FROM knowledge_upload_jobs AS job
WHERE job.upload_id = ?1 AND job.target_revision IS NOT NULL AND target.release_id = job.release_id";

const COPY_CHUNKS: &str = "
INSERT INTO knowledge_chunks (release_id, part, payload)
SELECT ?2, part / 4, unhex(group_concat(hex(payload), '' ORDER BY part))
FROM knowledge_upload_parts
WHERE upload_id = ?1
GROUP BY part / 4";

// A confirmation binds its field to the source value when it is written. All release
// mutations preserve that invariant. The guard pins the evidence and payload versions.
const COPY_SOURCE_EVIDENCE: &str = "
INSERT INTO knowledge_evidence (release_id, record, field, value_digest, actor_id, confirmed_at_unix_ms, review_ref)
SELECT job.release_id, evidence.record, evidence.field, evidence.value_digest,
    evidence.actor_id, evidence.confirmed_at_unix_ms, evidence.review_ref
FROM knowledge_upload_jobs AS job
JOIN knowledge_evidence AS evidence ON evidence.release_id = job.source_release_id
JOIN knowledge_upload_fields AS field ON field.upload_id = job.upload_id
  AND field.record = evidence.record AND field.field = evidence.field
  AND field.value_digest = evidence.value_digest
WHERE job.upload_id = ?1";

const PRUNE_TARGET_EVIDENCE: &str = "
DELETE FROM knowledge_evidence AS evidence
WHERE evidence.release_id = ?2 AND NOT EXISTS (
    SELECT 1 FROM knowledge_upload_fields AS field
    WHERE field.upload_id = ?1 AND field.record = evidence.record AND field.field = evidence.field
      AND field.value_digest = evidence.value_digest
)";

const SAVE_RECEIPT: &str = "
UPDATE knowledge_upload_jobs
SET state = 'committed', committed_revision = CAST(?2 AS INTEGER), checkpoint = checkpoint + 1,
    validation_state = NULL
WHERE upload_id = ?1";

/// Advance a verified job's checkpoint while atomically creating or replacing its draft.
/// On a guard conflict the caller reads the current job or commit receipt.
pub fn plan_promotion(
    upload_id: &str,
    expected_checkpoint: i64,
    release_id: &ReleaseId,
    next_revision: u64,
    actor: &AuditActor,
) -> Vec<Stmt> {
    let job = Param::Text(upload_id.to_owned());
    let release = text(release_id);
    let revision = int(next_revision);
    let guard = Stmt::new(
        PROMOTION_GUARD,
        vec![
            job.clone(),
            Param::Text(actor.actor_user_id.clone()),
            int(actor.created_at),
            Param::Int(expected_checkpoint),
            release.clone(),
            revision.clone(),
        ],
    );
    let changes = vec![
        Stmt::new(CREATE_DRAFT, vec![job.clone()]),
        Stmt::new(REPLACE_DRAFT, vec![job.clone()]),
        Stmt::new(CHUNKS_DELETE_SQL, vec![release.clone()]),
        Stmt::new(COPY_CHUNKS, vec![job.clone(), release.clone()]),
        Stmt::new(PRUNE_TARGET_EVIDENCE, vec![job.clone(), release]),
        Stmt::new(COPY_SOURCE_EVIDENCE, vec![job.clone()]),
        Stmt::new(SAVE_RECEIPT, vec![job, revision]),
    ];
    let audit = Audit::new(actor, EVENT_UPLOAD, release_id, Some(next_revision));
    guard::guarded(guard, changes, Some(audit))
}
