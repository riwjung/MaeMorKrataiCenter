use super::{UploadValidation, ValidationError, ValidationStep};
use crate::{guard, Param, Stmt};
use backend_engine_a::knowledge::upload_records::Section;
use serde::Serialize;
use serde_json::Value;

const _: () = assert!(backend_engine_a::knowledge::upload_json::MAX_SCAN_EVENTS == 64);

const RECORD_STEP_GUARD: &str = "
INSERT INTO knowledge_write_guard (singleton, passed)
VALUES (1, EXISTS (
    SELECT 1
    FROM knowledge_upload_jobs AS job
    JOIN users AS actor ON actor.id = job.actor_user_id
    WHERE job.upload_id = ?1
      AND job.actor_user_id = ?2
      AND actor.is_active = 1 AND actor.role IN ('admin', 'owner')
      AND job.expires_at > CAST(?3 AS INTEGER)
      AND job.state = 'validating'
      AND job.semantic_phase = 'scan'
      AND job.checkpoint = CAST(?4 AS INTEGER)
      AND job.validation_offset = CAST(?5 AS INTEGER)
      AND CAST(?6 AS INTEGER) BETWEEN job.validation_offset AND job.payload_bytes
))";

const INSERT_RECORDS: &str = "
INSERT INTO knowledge_upload_records (upload_id, section, record_index, text_index, ordinal, record_json)
SELECT ?1, json_extract(value, '$.section'), json_extract(value, '$.index'),
    json_extract(value, '$.text_index'), CAST(?3 AS INTEGER) * 64 + key, value -> '$.record'
FROM json_each(?2)";

const SAVE_PROGRESS: &str = "
UPDATE knowledge_upload_jobs
SET checkpoint = checkpoint + 1, validation_offset = CAST(?2 AS INTEGER),
    validation_state = unhex(?3)
WHERE upload_id = ?1";

const READ_PROGRESS: &str = "
SELECT json_object('checkpoint', job.checkpoint, 'offset', job.validation_offset,
    'saved', CASE WHEN job.validation_state IS NOT NULL THEN hex(job.validation_state) END,
    'payload', hex(substr(part.payload, job.validation_offset % job.part_bytes + 1,
        CAST(?4 AS INTEGER)))) AS row_json
FROM knowledge_upload_jobs AS job
JOIN users AS actor ON actor.id = job.actor_user_id
LEFT JOIN knowledge_upload_parts AS part ON part.upload_id = job.upload_id
  AND part.part = job.validation_offset / job.part_bytes
WHERE job.upload_id = ?1
  AND job.actor_user_id = ?2
  AND actor.is_active = 1 AND actor.role IN ('admin', 'owner')
  AND job.expires_at > CAST(?3 AS INTEGER)
  AND job.state = 'validating'
  AND job.semantic_phase = 'scan'
  AND job.checkpoint = CAST(?5 AS INTEGER)";

#[derive(Serialize)]
struct PrivateRecord<'a> {
    section: Section,
    index: u32,
    text_index: i64,
    record: &'a Value,
}

/// The result is private to the server and must not be used as the public job status.
pub fn read_record_progress(
    upload_id: &str,
    actor: &str,
    now: i64,
    slice_bytes: usize,
    checkpoint: i64,
) -> Stmt {
    let mut scope = job_scope(upload_id, actor, now);
    scope.push(Param::Int(slice_bytes.min(super::MAX_SCAN_BYTES) as i64));
    scope.push(Param::Int(checkpoint));
    Stmt::new(READ_PROGRESS, scope)
}

/// Persist exactly one typed step along with its resulting parser and digest state.
/// Byte progress can stay constant when the scanner emits a token before a delimiter.
pub fn plan_record_step(
    upload_id: &str,
    actor: &str,
    now: i64,
    expected_checkpoint: i64,
    validation: &UploadValidation,
    step: &ValidationStep,
) -> Result<Vec<Stmt>, ValidationError> {
    let end = validation.offset();
    if step.start.checked_add(step.consumed) != Some(end) {
        return Err(ValidationError::InvalidCheckpoint);
    }
    let mut params = job_scope(upload_id, actor, now);
    params.extend([
        Param::Int(expected_checkpoint),
        Param::Int(step.start as i64),
        Param::Int(end as i64),
    ]);
    let mut changes = Vec::with_capacity(2);
    let job = Param::Text(upload_id.to_owned());
    if !step.records.is_empty() {
        let rows: Vec<_> = step
            .records
            .iter()
            .map(|record| PrivateRecord {
                section: record.section(),
                index: record.index(),
                text_index: record.text_index().map_or(-1, i64::from),
                record: record.value(),
            })
            .collect();
        let json = serde_json::to_string(&rows).map_err(|_| ValidationError::InvalidCheckpoint)?;
        changes.push(Stmt::new(
            INSERT_RECORDS,
            vec![
                job.clone(),
                Param::Text(json),
                Param::Int(expected_checkpoint),
            ],
        ));
    }
    let saved = validation.checkpoint()?;
    changes.push(Stmt::new(
        SAVE_PROGRESS,
        vec![job, Param::Int(end as i64), Param::HexBlob(saved)],
    ));
    Ok(guard::guarded(
        Stmt::new(RECORD_STEP_GUARD, params),
        changes,
        None,
    ))
}

fn job_scope(upload_id: &str, actor: &str, now: i64) -> Vec<Param> {
    vec![
        Param::Text(upload_id.to_owned()),
        Param::Text(actor.to_owned()),
        Param::Int(now),
    ]
}
