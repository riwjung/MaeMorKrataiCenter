//! Upload, delete, submit, reopen and confirm: read, plan with the shared crate, one
//! guarded batch, re-read on rejection (see the module doc of `sql_store`).

use super::{SqlKnowledgeStore, WRITE_ATTEMPTS};
use crate::knowledge::model::{ConfirmOutcome, KnowledgeError, ReleaseRef, UploadOutcome};
use crate::knowledge::rules::{actor, confirmation};
use crate::knowledge::sql::{KnowledgeSql, SqlFailure};
use crate::master_data::write::WriteCtx;
use backend_engine_a::knowledge::{ConfirmSelection, ReleaseId};
use backend_knowledge_store::{
    plan_confirm, plan_delete, plan_transition, plan_upload, resolve_selection, ReleaseState, Stmt,
    StoreError,
};

impl<P: KnowledgeSql> SqlKnowledgeStore<P> {
    /// Sends one guarded batch. `Ok(true)`: committed with its audit row. `Ok(false)`: the
    /// guard rejected it and nothing was written.
    pub(super) async fn commit(&self, stmts: Vec<Stmt>) -> Result<bool, KnowledgeError> {
        match self.sql.batch(stmts).await {
            Ok(_) => Ok(true),
            Err(SqlFailure::Rejected) => Ok(false),
            Err(other) => Err(other.into()),
        }
    }

    pub async fn upload(
        &self,
        ctx: &WriteCtx,
        id: &ReleaseId,
        body: Vec<u8>,
        expected_revision: Option<u64>,
        source: Option<ReleaseId>,
    ) -> Result<UploadOutcome, KnowledgeError> {
        for _ in 0..WRITE_ATTEMPTS {
            let target = self.target(id).await?;
            let origin = match &source {
                Some(source_id) => match self.load(source_id).await {
                    Ok((loaded, _)) => Some(loaded),
                    Err(KnowledgeError::Store(StoreError::MissingRelease)) => {
                        return Err(StoreError::MissingSource.into())
                    }
                    Err(error) => return Err(error),
                },
                None => None,
            };
            let stmts = plan_upload(
                id,
                &body,
                target
                    .as_ref()
                    .map(|(header, evidence)| (header, evidence.as_slice())),
                origin
                    .as_ref()
                    .map(|loaded| (&loaded.header, &loaded.snapshot, loaded.evidence.as_slice())),
                expected_revision,
                Some(&actor(ctx)),
            )?;
            if self.commit(stmts).await? {
                let revision = target
                    .as_ref()
                    .map_or(1, |(header, _)| header.revision.saturating_add(1));
                return Ok(UploadOutcome {
                    created: target.is_none(),
                    release: ReleaseRef {
                        release_id: id.clone(),
                        state: ReleaseState::Draft,
                        revision,
                    },
                });
            }
        }
        Err(KnowledgeError::busy())
    }

    pub async fn delete_draft(
        &self,
        ctx: &WriteCtx,
        id: &ReleaseId,
        revision: u64,
    ) -> Result<(), KnowledgeError> {
        for _ in 0..WRITE_ATTEMPTS {
            let (header, _) = self.header_and_active(id).await?;
            let stmts = plan_delete(id, &header, revision, Some(&actor(ctx)))?;
            if self.commit(stmts).await? {
                return Ok(());
            }
        }
        Err(KnowledgeError::busy())
    }

    async fn transition(
        &self,
        ctx: &WriteCtx,
        id: &ReleaseId,
        revision: u64,
        to: ReleaseState,
    ) -> Result<ReleaseRef, KnowledgeError> {
        for _ in 0..WRITE_ATTEMPTS {
            let (header, _) = self.header_and_active(id).await?;
            let stmts = plan_transition(id, &header, revision, to, Some(&actor(ctx)))?;
            if self.commit(stmts).await? {
                return Ok(ReleaseRef {
                    release_id: id.clone(),
                    state: to,
                    revision: revision.saturating_add(1),
                });
            }
        }
        Err(KnowledgeError::busy())
    }

    pub async fn submit(
        &self,
        ctx: &WriteCtx,
        id: &ReleaseId,
        revision: u64,
    ) -> Result<ReleaseRef, KnowledgeError> {
        self.transition(ctx, id, revision, ReleaseState::InReview)
            .await
    }

    pub async fn reopen(
        &self,
        ctx: &WriteCtx,
        id: &ReleaseId,
        revision: u64,
    ) -> Result<ReleaseRef, KnowledgeError> {
        self.transition(ctx, id, revision, ReleaseState::Draft)
            .await
    }

    pub async fn confirm(
        &self,
        ctx: &WriteCtx,
        id: &ReleaseId,
        revision: u64,
        selections: Vec<ConfirmSelection>,
        review_ref: String,
    ) -> Result<ConfirmOutcome, KnowledgeError> {
        let made = confirmation(ctx, review_ref);
        for _ in 0..WRITE_ATTEMPTS {
            let (loaded, _) = self.load(id).await?;
            let fields = resolve_selection(&loaded.snapshot, &selections)?;
            let stmts = plan_confirm(
                id,
                &loaded.header,
                &loaded.snapshot,
                revision,
                &fields,
                &made,
                Some(&actor(ctx)),
            )?;
            if self.commit(stmts).await? {
                return Ok(ConfirmOutcome {
                    release_id: id.clone(),
                    revision,
                    confirmed: u32::try_from(fields.len()).unwrap_or(u32::MAX),
                });
            }
        }
        Err(KnowledgeError::busy())
    }
}
