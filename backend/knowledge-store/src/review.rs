//! Draft deletion, review transitions and reader confirmation.

use crate::audit::{Audit, AuditActor, EVENT_CONFIRM, EVENT_DELETE, EVENT_REOPEN, EVENT_SUBMIT};
use crate::error::StoreError;
use crate::guard::{self, check};
use crate::release::{Header, ReleaseState, MAX_SAFE_INTEGER};
use crate::stmt::{Param, Stmt};
use crate::write::{evidence_inserts, text, CHUNKS_DELETE_SQL, EVIDENCE_DELETE_SQL};
use backend_engine_a::knowledge::{
    ConfirmSelection, Evidence, FieldKey, ReleaseId, ReleaseSnapshot,
};
use std::collections::BTreeSet;

pub const RELEASE_DELETE_SQL: &str = "DELETE FROM knowledge_releases WHERE release_id = ?1";
pub const TRANSITION_SQL: &str =
    "UPDATE knowledge_releases SET state = ?2, revision = revision + 1 WHERE release_id = ?1";
pub const EVIDENCE_BUMP_SQL: &str = "UPDATE knowledge_releases SET evidence_generation = evidence_generation + 1 WHERE release_id = ?1";

/// Staff provenance of a confirmation. Actor and time come from the verified token and the
/// clock, never from the request body.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Confirmation {
    pub actor_id: String,
    pub confirmed_at_unix_ms: i64,
    pub review_ref: String,
}

/// A provenance label: 1 to 128 bytes, not blank, no control characters.
pub fn valid_label(value: &str) -> bool {
    !value.trim().is_empty() && value.len() <= 128 && !value.chars().any(char::is_control)
}

fn valid_provenance(confirmation: &Confirmation) -> bool {
    valid_label(&confirmation.actor_id)
        && valid_label(&confirmation.review_ref)
        && (1..=MAX_SAFE_INTEGER as i64).contains(&confirmation.confirmed_at_unix_ms)
}

/// Plans deleting a `draft` at `revision`: evidence, chunks and the release row.
pub fn plan_delete(
    id: &ReleaseId,
    header: &Header,
    revision: u64,
    audit: Option<&AuditActor>,
) -> Result<Vec<Stmt>, StoreError> {
    check(header, revision, ReleaseState::Draft)?;
    let changes = vec![
        Stmt::new(EVIDENCE_DELETE_SQL, vec![text(id)]),
        Stmt::new(CHUNKS_DELETE_SQL, vec![text(id)]),
        Stmt::new(RELEASE_DELETE_SQL, vec![text(id)]),
    ];
    let audit = audit.map(|actor| Audit::new(actor, EVENT_DELETE, id, None));
    Ok(guard::guarded(guard::release(id, header), changes, audit))
}

/// Plans submit (`to = InReview`, from `draft`) or reopen (`to = Draft`, from `in_review`).
/// The revision increments; the result is `revision + 1`.
pub fn plan_transition(
    id: &ReleaseId,
    header: &Header,
    revision: u64,
    to: ReleaseState,
    audit: Option<&AuditActor>,
) -> Result<Vec<Stmt>, StoreError> {
    let (from, event) = match to {
        ReleaseState::InReview => (ReleaseState::Draft, EVENT_SUBMIT),
        ReleaseState::Draft => (ReleaseState::InReview, EVENT_REOPEN),
        ReleaseState::Published => return Err(StoreError::WrongState(header.state)),
    };
    check(header, revision, from)?;
    let changes = vec![Stmt::new(
        TRANSITION_SQL,
        vec![text(id), Param::Text(to.as_str().to_owned())],
    )];
    let audit = audit.map(|actor| Audit::new(actor, event, id, Some(header.revision + 1)));
    Ok(guard::guarded(guard::release(id, header), changes, audit))
}

/// Resolves the request's selections into a sorted list of distinct fields. Overlapping
/// selections are merged. An empty request is `InvalidConfirmation`; a record or group with no
/// field in this release is `UnconfirmableField`.
pub fn resolve_selection(
    snapshot: &ReleaseSnapshot,
    selections: &[ConfirmSelection],
) -> Result<Vec<FieldKey>, StoreError> {
    if selections.is_empty() {
        return Err(StoreError::InvalidConfirmation);
    }
    let mut fields = BTreeSet::new();
    for selection in selections {
        fields.extend(
            snapshot
                .fields_of(selection)
                .map_err(|_| StoreError::UnconfirmableField)?,
        );
    }
    Ok(fields.into_iter().collect())
}

/// Plans recording `confirmation` for exactly `fields` of an `in_review` release at
/// `revision`. Each evidence row stores the field's current value digest. The revision does not
/// change; the evidence generation increments.
pub fn plan_confirm(
    id: &ReleaseId,
    header: &Header,
    snapshot: &ReleaseSnapshot,
    revision: u64,
    fields: &[FieldKey],
    confirmation: &Confirmation,
    audit: Option<&AuditActor>,
) -> Result<Vec<Stmt>, StoreError> {
    if fields.is_empty() || !valid_provenance(confirmation) {
        return Err(StoreError::InvalidConfirmation);
    }
    check(header, revision, ReleaseState::InReview)?;
    if snapshot.id() != id {
        return Err(StoreError::Corrupt);
    }
    let mut seen = BTreeSet::new();
    let mut items = Vec::with_capacity(fields.len());
    for field in fields {
        if !seen.insert(field) {
            return Err(StoreError::InvalidConfirmation);
        }
        items.push(Evidence {
            field: field.clone(),
            value_digest: snapshot
                .field_digest(field)
                .ok_or(StoreError::UnconfirmableField)?,
            actor_id: confirmation.actor_id.clone(),
            confirmed_at_unix_ms: confirmation.confirmed_at_unix_ms,
            review_ref: confirmation.review_ref.clone(),
        });
    }
    let mut changes = evidence_inserts(id, &items);
    changes.push(Stmt::new(EVIDENCE_BUMP_SQL, vec![text(id)]));
    let audit = audit.map(|actor| Audit::new(actor, EVENT_CONFIRM, id, Some(header.revision)));
    Ok(guard::guarded(guard::release(id, header), changes, audit))
}
