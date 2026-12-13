//! Publication and rollback: one atomic switch of the active pointer.

use crate::audit::{Audit, AuditActor, EVENT_PUBLISH, EVENT_ROLLBACK};
use crate::error::StoreError;
use crate::guard::{self, check, check_active};
use crate::release::{Active, Header, ReleaseState};
use crate::stmt::Stmt;
use crate::write::{int, text};
use backend_engine_a::knowledge::{publication_report, Evidence, ReleaseId, ReleaseSnapshot};

pub const PUBLISH_SQL: &str =
    "UPDATE knowledge_releases SET state = 'published' WHERE release_id = ?1";
pub const ACTIVATE_SQL: &str = "INSERT INTO knowledge_active (singleton, release_id, generation) VALUES (1, ?1, CAST(?2 AS INTEGER)) ON CONFLICT(singleton) DO UPDATE SET release_id = excluded.release_id, generation = excluded.generation";

/// The active pointer after a switch to `target` from `current`.
pub fn switched_active(target: &ReleaseId, current: &Active) -> Active {
    Active {
        release_id: Some(target.clone()),
        generation: current.generation + 1,
    }
}

fn activate(target: &ReleaseId, current: &Active) -> Stmt {
    Stmt::new(
        ACTIVATE_SQL,
        vec![text(target), int(current.generation + 1)],
    )
}

/// Plans publishing an `in_review` release at `revision`. `staged` is the release's header,
/// decoded snapshot and evidence. Checks, in order: the active pointer the owner reviewed,
/// the revision and state, then the readiness check that release reads report (first
/// publication when no release was ever active). The release keeps its revision; the new
/// pointer is `switched_active(id, current)`.
pub fn plan_publish(
    id: &ReleaseId,
    staged: (&Header, &ReleaseSnapshot, &[Evidence]),
    revision: u64,
    current: &Active,
    expected: &Active,
    audit: Option<&AuditActor>,
) -> Result<Vec<Stmt>, StoreError> {
    let (header, snapshot, evidence) = staged;
    check_active(current, expected, header.revision)?;
    check(header, revision, ReleaseState::InReview)?;
    if snapshot.id() != id {
        return Err(StoreError::Corrupt);
    }
    let report = publication_report(snapshot, evidence, current.generation == 0);
    if !report.is_ready() {
        return Err(StoreError::NotReady(report));
    }
    let changes = vec![
        Stmt::new(PUBLISH_SQL, vec![text(id)]),
        activate(id, current),
    ];
    let audit = audit.map(|actor| Audit::new(actor, EVENT_PUBLISH, id, Some(header.revision)));
    Ok(guard::guarded(
        guard::switch(id, header, current),
        changes,
        audit,
    ))
}

/// Plans making a previously published `target` active again. A target that is not
/// `published` is `NeverPublished`. The new pointer is `switched_active(target, current)`.
pub fn plan_rollback(
    target: &ReleaseId,
    header: &Header,
    current: &Active,
    expected: &Active,
    audit: Option<&AuditActor>,
) -> Result<Vec<Stmt>, StoreError> {
    check_active(current, expected, header.revision)?;
    if header.state != ReleaseState::Published {
        return Err(StoreError::NeverPublished);
    }
    let audit = audit.map(|actor| Audit::new(actor, EVENT_ROLLBACK, target, Some(header.revision)));
    Ok(guard::guarded(
        guard::switch(target, header, current),
        vec![activate(target, current)],
        audit,
    ))
}
