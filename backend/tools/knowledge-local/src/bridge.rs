//! Runs `backend-knowledge-store` statements against local D1 and maps the results to CLI types.

use crate::d1::{Db, Row};
use crate::storage::{Active, StoreError};
use backend_engine_a::knowledge::{Evidence, ReleaseId, ReleaseSnapshot};
use backend_knowledge_store::audit::AuditActor;
use backend_knowledge_store::error::StoreError as SharedError;
use backend_knowledge_store::read::{
    active_stmt, chunks_stmt, decode_release, evidence_stmt, header_stmt, parse_active,
    parse_evidence, parse_header, ChunkReader,
};
use backend_knowledge_store::release::Header;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// Actor recorded in local `audit_events` rows. Local rows are not authoritative and never leave local D1.
pub(crate) const LOCAL_ACTOR: &str = "knowledge-local";
static NEXT_AUDIT: AtomicU64 = AtomicU64::new(0);

#[cfg(test)]
mod tests;

/// The actor every local write passes as `Some(&actor)`. The planner builds the audit row
/// (event type, release ID, resulting revision) from it, so the CLI never names an event.
pub(crate) fn local_actor() -> Result<AuditActor, StoreError> {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| StoreError::Database)?;
    let serial = NEXT_AUDIT.fetch_add(1, Ordering::Relaxed);
    Ok(AuditActor {
        id: format!(
            "knowledge-local-{}-{}-{serial}",
            std::process::id(),
            now.as_nanos()
        ),
        actor_user_id: LOCAL_ACTOR.to_owned(),
        created_at: now.as_secs(),
    })
}

impl From<SharedError> for StoreError {
    fn from(error: SharedError) -> Self {
        match error {
            SharedError::MissingRelease | SharedError::MissingSource => Self::MissingRelease,
            SharedError::ReleaseIdMismatch => Self::ReleaseIdMismatch,
            SharedError::InvalidKnowledge(issues) => Self::InvalidKnowledge(issues),
            SharedError::StaleRevision { current } => Self::StaleRevision { current },
            SharedError::StaleActive { active, .. } => Self::StaleActive(active),
            SharedError::WrongState(state) => Self::WrongState(state),
            SharedError::InvalidConfirmation => Self::InvalidConfirmation,
            SharedError::UnconfirmableField => Self::UnconfirmableField,
            SharedError::NotReady(report) => Self::NotReady(report.issues),
            // The CLI checks the target state before planning a rollback, so this is not reached.
            SharedError::NeverPublished => Self::Database,
            SharedError::Corrupt => Self::Corrupt,
        }
    }
}

fn rows(sets: &[Vec<Row>], index: usize) -> Result<&[Row], StoreError> {
    sets.get(index)
        .map(Vec::as_slice)
        .ok_or(StoreError::Corrupt)
}

/// The `row_json` column of each row, which is what p1's decoders take.
fn row_json(rows: &[Row]) -> Result<Vec<String>, StoreError> {
    rows.iter()
        .map(|row| {
            row.get("row_json")
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned)
                .ok_or(StoreError::Corrupt)
        })
        .collect()
}

/// Collects every chunk part: the first page came with the combined read script, later pages
/// are one script each. A concurrent change between pages fails the digest check later.
fn collect_chunks(
    db: &Db,
    id: &ReleaseId,
    header: &Header,
    first_page: &[Row],
) -> Result<Vec<Vec<u8>>, StoreError> {
    let mut reader = ChunkReader::new(id, header);
    if reader.next_stmt().is_some() {
        reader.push_page(&row_json(first_page)?)?;
    }
    while let Some(stmt) = reader.next_stmt() {
        let sets = db.run_batch(&[stmt])?;
        reader.push_page(&row_json(rows(&sets, 0)?)?)?;
    }
    Ok(reader.parts().to_vec())
}

pub(crate) fn read_header(db: &Db, id: &ReleaseId) -> Result<Header, StoreError> {
    let sets = db.run_batch(&[header_stmt(id)])?;
    Ok(parse_header(&row_json(rows(&sets, 0)?)?)?)
}

pub(crate) fn read_release(
    db: &Db,
    id: &ReleaseId,
) -> Result<(Header, ReleaseSnapshot), StoreError> {
    let sets = db.run_batch(&[header_stmt(id), chunks_stmt(id, 0)])?;
    let header = parse_header(&row_json(rows(&sets, 0)?)?)?;
    let parts = collect_chunks(db, id, &header, rows(&sets, 1)?)?;
    let snapshot = decode_release(id, &header, &parts)?;
    Ok((header, snapshot))
}

pub(crate) fn read_review(
    db: &Db,
    id: &ReleaseId,
) -> Result<(Header, ReleaseSnapshot, Vec<Evidence>), StoreError> {
    let sets = db.run_batch(&[header_stmt(id), chunks_stmt(id, 0), evidence_stmt(id)])?;
    let header = parse_header(&row_json(rows(&sets, 0)?)?)?;
    let evidence = parse_evidence(&row_json(rows(&sets, 2)?)?)?;
    let parts = collect_chunks(db, id, &header, rows(&sets, 1)?)?;
    let snapshot = decode_release(id, &header, &parts)?;
    Ok((header, snapshot, evidence))
}

pub(crate) fn read_active(db: &Db) -> Result<Active, StoreError> {
    let sets = db.run_batch(&[active_stmt()])?;
    Ok(parse_active(&row_json(rows(&sets, 0)?)?)?)
}
