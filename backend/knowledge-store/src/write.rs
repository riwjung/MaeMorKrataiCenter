//! Upload planning and the statements shared by the write planners. Every planner is pure:
//! it checks the rules against rows the caller read, then returns one guarded batch that the
//! caller executes atomically.

use crate::audit::{Audit, AuditActor, EVENT_UPLOAD};
use crate::error::StoreError;
use crate::guard::{self, check};
use crate::release::{Header, ReleaseState, CHUNK_BYTES, MAX_RELEASE_BYTES};
use crate::stmt::{Param, Stmt};
use backend_engine_a::knowledge::{
    parse_release_json, validate_release_json, Diagnostic, DiagnosticCode, Evidence, ReleaseId,
    ReleaseSnapshot,
};
use serde::Serialize;
use sha2::{Digest, Sha256};

/// Evidence rows per bulk statement, at most. Keeps each bound JSON text and digest blob far below the
/// D1 limit of 2,000,000 bytes per value.
pub const EVIDENCE_ROWS_PER_STMT: usize = 1000;
/// D1's SQL statement length limit, in bytes. Local D1 applies it to each statement of a
/// rendered script (`statement too long: SQLITE_TOOBIG`), so every evidence upsert also fits it
/// when rendered with `Stmt::to_literal_sql()`.
pub const MAX_STATEMENT_BYTES: usize = 100_000;

pub const RELEASE_INSERT_SQL: &str = "INSERT INTO knowledge_releases (release_id, state, revision, evidence_generation, payload_bytes, payload_digest) VALUES (?1, 'draft', 1, CAST(?2 AS INTEGER), CAST(?3 AS INTEGER), ?4)";
pub const RELEASE_REPLACE_SQL: &str = "UPDATE knowledge_releases SET revision = revision + 1, evidence_generation = evidence_generation + 1, payload_bytes = CAST(?2 AS INTEGER), payload_digest = ?3 WHERE release_id = ?1";
pub const CHUNK_INSERT_SQL: &str =
    "INSERT INTO knowledge_chunks (release_id, part, payload) VALUES (?1, CAST(?2 AS INTEGER), ?3)";
pub const CHUNKS_DELETE_SQL: &str = "DELETE FROM knowledge_chunks WHERE release_id = ?1";
pub const EVIDENCE_DELETE_SQL: &str = "DELETE FROM knowledge_evidence WHERE release_id = ?1";
/// `?2` is the 32-byte value digests of all items concatenated in array order; `?3` is a JSON
/// array of `{record, field, actor_id, confirmed_at_unix_ms, review_ref}`.
pub const EVIDENCE_INSERT_SQL: &str = "INSERT INTO knowledge_evidence (release_id, record, field, value_digest, actor_id, confirmed_at_unix_ms, review_ref) SELECT ?1, json_extract(value, '$.record'), json_extract(value, '$.field'), substr(?2, CAST(key AS INTEGER) * 32 + 1, 32), json_extract(value, '$.actor_id'), CAST(json_extract(value, '$.confirmed_at_unix_ms') AS INTEGER), json_extract(value, '$.review_ref') FROM json_each(?3) WHERE true ON CONFLICT(release_id, record, field) DO UPDATE SET value_digest = excluded.value_digest, actor_id = excluded.actor_id, confirmed_at_unix_ms = excluded.confirmed_at_unix_ms, review_ref = excluded.review_ref";

#[derive(Serialize)]
struct EvidenceItem<'a> {
    record: &'a str,
    field: &'a str,
    actor_id: &'a str,
    confirmed_at_unix_ms: i64,
    review_ref: &'a str,
}

pub(crate) fn text(id: &ReleaseId) -> Param {
    Param::Text(id.as_str().to_owned())
}

pub(crate) fn int(value: u64) -> Param {
    Param::Int(i64::try_from(value).unwrap_or(i64::MAX))
}

/// Upserts `items` in order, in statements of at most `EVIDENCE_ROWS_PER_STMT` rows that each
/// render with `Stmt::to_literal_sql()` to at most `MAX_STATEMENT_BYTES` bytes.
pub fn evidence_inserts(id: &ReleaseId, items: &[Evidence]) -> Vec<Stmt> {
    let empty = evidence_stmt(id, Vec::new(), &[]).to_literal_sql().len();
    let mut stmts = Vec::new();
    let mut digests = Vec::new();
    let mut rows: Vec<String> = Vec::new();
    let mut size = empty;
    for item in items {
        let row = serde_json::to_string(&EvidenceItem {
            record: &item.field.record,
            field: &item.field.field,
            actor_id: &item.actor_id,
            confirmed_at_unix_ms: item.confirmed_at_unix_ms,
            review_ref: &item.review_ref,
        })
        .unwrap_or_else(|_| "{}".to_owned());
        // A row adds its digest (64 hex digits), its JSON (two hex digits per byte) and, after
        // the first row of a statement, a comma (two hex digits).
        let added = 64 + 2 * row.len();
        if !rows.is_empty()
            && (rows.len() == EVIDENCE_ROWS_PER_STMT || size + 2 + added > MAX_STATEMENT_BYTES)
        {
            stmts.push(evidence_stmt(id, std::mem::take(&mut digests), &rows));
            rows.clear();
            size = empty;
        }
        if !rows.is_empty() {
            size += 2;
        }
        size += added;
        digests.extend_from_slice(&item.value_digest);
        rows.push(row);
    }
    if !rows.is_empty() {
        stmts.push(evidence_stmt(id, digests, &rows));
    }
    stmts
}

fn evidence_stmt(id: &ReleaseId, digests: Vec<u8>, rows: &[String]) -> Stmt {
    Stmt::new(
        EVIDENCE_INSERT_SQL,
        vec![
            text(id),
            Param::Blob(digests),
            Param::Text(format!("[{}]", rows.join(","))),
        ],
    )
}

fn chunk_inserts(id: &ReleaseId, body: &[u8]) -> Vec<Stmt> {
    body.chunks(CHUNK_BYTES)
        .zip(0_i64..)
        .map(|(payload, part)| {
            Stmt::new(
                CHUNK_INSERT_SQL,
                vec![text(id), Param::Int(part), Param::Blob(payload.to_vec())],
            )
        })
        .collect()
}

/// Validates a complete release body for `target`: size, the SPEC-003a validator and the
/// release ID. Runs before any read of stored rows.
pub fn validate_upload(target: &ReleaseId, body: &[u8]) -> Result<ReleaseSnapshot, StoreError> {
    check_upload_size(body)?;
    let snapshot = parse_release_json(body).map_err(StoreError::InvalidKnowledge)?;
    check_upload_id(target, snapshot.id())?;
    Ok(snapshot)
}

fn check_upload_size(body: &[u8]) -> Result<(), StoreError> {
    if body.len() > MAX_RELEASE_BYTES {
        return Err(StoreError::InvalidKnowledge(vec![Diagnostic::new(
            DiagnosticCode::InvalidValue,
            "$",
            "input_size",
        )]));
    }
    Ok(())
}

fn check_upload_id(target: &ReleaseId, id: &ReleaseId) -> Result<(), StoreError> {
    if target != id {
        return Err(StoreError::ReleaseIdMismatch);
    }
    Ok(())
}

/// Evidence that still proves a value of `snapshot`.
fn still_valid(snapshot: &ReleaseSnapshot, evidence: &[Evidence]) -> Vec<Evidence> {
    evidence
        .iter()
        .filter(|item| snapshot.field_digest(&item.field) == Some(item.value_digest))
        .cloned()
        .collect()
}

/// Plans an upload of `body` to `target`.
///
/// - `existing` is the target's header and evidence, or `None` when no row exists.
/// - `source` is the named source release's header, snapshot and evidence. The caller returns
///   `StoreError::MissingSource` itself when the named source has no row.
/// - A new target (revision 1) must not name a revision; an existing one must name its current
///   revision, must be a `draft`, and cannot take a source.
///
/// Replace keeps evidence whose value is unchanged and drops the rest. Create from a source
/// copies the source evidence that matches both the source and the new value, keeping its
/// actor, time and review reference. The resulting revision is 1 for a create and the expected
/// revision plus 1 for a replace.
pub fn plan_upload(
    target: &ReleaseId,
    body: &[u8],
    existing: Option<(&Header, &[Evidence])>,
    source: Option<(&Header, &ReleaseSnapshot, &[Evidence])>,
    expected_revision: Option<u64>,
    audit: Option<&AuditActor>,
) -> Result<Vec<Stmt>, StoreError> {
    let has_evidence = existing.is_some_and(|(_, evidence)| !evidence.is_empty())
        || source.is_some_and(|(_, _, evidence)| !evidence.is_empty());
    let snapshot = if has_evidence {
        Some(validate_upload(target, body)?)
    } else {
        check_upload_size(body)?;
        let id = validate_release_json(body).map_err(StoreError::InvalidKnowledge)?;
        check_upload_id(target, &id)?;
        None
    };
    let carry = |evidence: &[Evidence]| {
        snapshot
            .as_ref()
            .map_or_else(Vec::new, |snapshot| still_valid(snapshot, evidence))
    };
    let digest: [u8; 32] = Sha256::digest(body).into();
    let size = int(u64::try_from(body.len()).unwrap_or(u64::MAX));
    let mut changes = Vec::new();
    let (guard, revision) = match existing {
        Some((header, evidence)) => {
            let Some(expected) = expected_revision.filter(|_| source.is_none()) else {
                return Err(StoreError::StaleRevision {
                    current: header.revision,
                });
            };
            check(header, expected, ReleaseState::Draft)?;
            changes.push(Stmt::new(CHUNKS_DELETE_SQL, vec![text(target)]));
            changes.extend(chunk_inserts(target, body));
            changes.push(Stmt::new(EVIDENCE_DELETE_SQL, vec![text(target)]));
            changes.extend(evidence_inserts(target, &carry(evidence)));
            changes.push(Stmt::new(
                RELEASE_REPLACE_SQL,
                vec![text(target), size, Param::Blob(digest.to_vec())],
            ));
            (guard::release(target, header), header.revision + 1)
        }
        None => {
            if expected_revision.is_some() {
                return Err(StoreError::MissingRelease);
            }
            let (guard, carried) = match source {
                Some((header, source, evidence)) => (
                    guard::source(target, source.id(), header),
                    carry(&still_valid(source, evidence)),
                ),
                None => (guard::absent(target), Vec::new()),
            };
            changes.push(Stmt::new(
                RELEASE_INSERT_SQL,
                vec![
                    text(target),
                    int(u64::from(!carried.is_empty())),
                    size,
                    Param::Blob(digest.to_vec()),
                ],
            ));
            changes.extend(chunk_inserts(target, body));
            changes.extend(evidence_inserts(target, &carried));
            (guard, 1)
        }
    };
    let audit = audit.map(|actor| Audit::new(actor, EVENT_UPLOAD, target, Some(revision)));
    Ok(guard::guarded(guard, changes, audit))
}
