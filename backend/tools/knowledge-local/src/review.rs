use crate::bridge::{self, local_actor};
use crate::storage::validate;
use crate::{ReleaseState, Store, StoreError};
use backend_engine_a::knowledge::{Evidence, FieldKey, ReleaseId, ReleaseSnapshot};
use backend_knowledge_store::release::Header;
use backend_knowledge_store::review::{plan_confirm, plan_transition};
use backend_knowledge_store::stmt::Stmt;
use backend_knowledge_store::write::plan_upload;

pub use backend_knowledge_store::review::Confirmation;

const MAX_SAFE_INTEGER: i64 = 9_007_199_254_740_991;

pub(crate) struct ReviewData {
    pub header: Header,
    pub snapshot: ReleaseSnapshot,
    pub evidence: Vec<Evidence>,
}

impl Store {
    pub fn submit(&self, id: &ReleaseId, revision: u64) -> Result<u64, StoreError> {
        self.transition(id, revision, ReleaseState::Draft, ReleaseState::InReview)
    }

    pub fn reopen(&self, id: &ReleaseId, revision: u64) -> Result<u64, StoreError> {
        self.transition(id, revision, ReleaseState::InReview, ReleaseState::Draft)
    }

    fn transition(
        &self,
        id: &ReleaseId,
        revision: u64,
        from: ReleaseState,
        to: ReleaseState,
    ) -> Result<u64, StoreError> {
        let staged = self.header(id)?;
        check(&staged, revision, from)?;
        let actor = local_actor()?;
        let batch = plan_transition(id, &staged, revision, to, Some(&actor))?;
        self.apply_release(id, &staged, &batch)?;
        Ok(revision + 1)
    }

    pub fn edit(&self, id: &ReleaseId, revision: u64, input: &[u8]) -> Result<u64, StoreError> {
        let new_snapshot = validate(input)?;
        if new_snapshot.id() != id {
            return Err(StoreError::ReleaseIdMismatch);
        }
        let staged = self.review_data(id)?;
        check(&staged.header, revision, ReleaseState::Draft)?;
        let actor = local_actor()?;
        let batch = plan_upload(
            id,
            input,
            Some((&staged.header, &staged.evidence)),
            None,
            Some(revision),
            Some(&actor),
        )?;
        self.apply_release(id, &staged.header, &batch)?;
        Ok(revision + 1)
    }

    pub fn confirm(
        &self,
        id: &ReleaseId,
        revision: u64,
        fields: &[FieldKey],
        confirmation: &Confirmation,
    ) -> Result<(), StoreError> {
        if fields.is_empty() || !valid_provenance(confirmation) {
            return Err(StoreError::InvalidConfirmation);
        }
        let (header, snapshot) = bridge::read_release(&self.db, id)?;
        check(&header, revision, ReleaseState::InReview)?;
        let actor = local_actor()?;
        let batch = plan_confirm(
            id,
            &header,
            &snapshot,
            revision,
            fields,
            confirmation,
            Some(&actor),
        )?;
        self.apply_release(id, &header, &batch)
    }

    pub fn copy_draft(&self, source: &ReleaseId, input: &[u8]) -> Result<(), StoreError> {
        let target = validate(input)?;
        let staged = self.review_data(source)?;
        let actor = local_actor()?;
        let batch = plan_upload(
            target.id(),
            input,
            None,
            Some((&staged.header, &staged.snapshot, &staged.evidence)),
            None,
            Some(&actor),
        )?;
        self.db.run_batch(&batch)?;
        Ok(())
    }

    pub fn evidence(&self, id: &ReleaseId) -> Result<Vec<Evidence>, StoreError> {
        Ok(self.review_data(id)?.evidence)
    }

    pub(crate) fn header(&self, id: &ReleaseId) -> Result<Header, StoreError> {
        bridge::read_header(&self.db, id)
    }

    pub(crate) fn review_data(&self, id: &ReleaseId) -> Result<ReviewData, StoreError> {
        let (header, snapshot, evidence) = bridge::read_review(&self.db, id)?;
        Ok(ReviewData {
            header,
            snapshot,
            evidence,
        })
    }

    /// Runs one guarded batch planned against `header`. A failed batch commits nothing; the
    /// current header then says which precondition moved. The shared guards do not compare the
    /// evidence generation, so only a publication reports `StaleEvidence` (see `activation.rs`).
    fn apply_release(
        &self,
        id: &ReleaseId,
        header: &Header,
        batch: &[Stmt],
    ) -> Result<(), StoreError> {
        if self.db.run_batch(batch).is_err() {
            let current = self.header(id)?;
            check(&current, header.revision, header.state)?;
            return Err(StoreError::Database);
        }
        Ok(())
    }
}

pub(crate) fn check(header: &Header, revision: u64, state: ReleaseState) -> Result<(), StoreError> {
    if header.revision != revision {
        return Err(StoreError::StaleRevision {
            current: header.revision,
        });
    }
    if header.state != state {
        return Err(StoreError::WrongState(header.state));
    }
    Ok(())
}

/// The local API takes the actor and time from its caller, so it checks them here. The admin
/// Worker takes both from the verified token and its clock.
fn valid_provenance(staff: &Confirmation) -> bool {
    [staff.actor_id.as_str(), staff.review_ref.as_str()]
        .into_iter()
        .all(|value| {
            !value.trim().is_empty() && value.len() <= 128 && !value.chars().any(char::is_control)
        })
        && (1..=MAX_SAFE_INTEGER).contains(&staff.confirmed_at_unix_ms)
}
