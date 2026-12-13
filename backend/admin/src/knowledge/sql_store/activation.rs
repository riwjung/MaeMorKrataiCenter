//! Publish and rollback: the atomic active-pointer switch (D23, D28). The shared planners
//! check the owner's reviewed pointer against the one just read, then revision, state and
//! readiness; the guard re-checks state, revision, digest and pointer inside the batch.

use super::{SqlKnowledgeStore, WRITE_ATTEMPTS};
use crate::knowledge::model::KnowledgeError;
use crate::knowledge::rules::actor;
use crate::knowledge::sql::KnowledgeSql;
use crate::master_data::write::WriteCtx;
use backend_engine_a::knowledge::ReleaseId;
use backend_knowledge_store::{plan_publish, plan_rollback, switched_active, Active};

impl<P: KnowledgeSql> SqlKnowledgeStore<P> {
    pub async fn publish(
        &self,
        ctx: &WriteCtx,
        id: &ReleaseId,
        revision: u64,
        expected: Active,
    ) -> Result<Active, KnowledgeError> {
        for _ in 0..WRITE_ATTEMPTS {
            let (loaded, current) = self.load(id).await?;
            let stmts = plan_publish(
                id,
                (&loaded.header, &loaded.snapshot, &loaded.evidence),
                revision,
                &current,
                &expected,
                Some(&actor(ctx)),
            )?;
            if self.commit(stmts).await? {
                return Ok(switched_active(id, &current));
            }
        }
        Err(KnowledgeError::busy())
    }

    pub async fn rollback(
        &self,
        ctx: &WriteCtx,
        id: &ReleaseId,
        expected: Active,
    ) -> Result<Active, KnowledgeError> {
        for _ in 0..WRITE_ATTEMPTS {
            let (header, current) = self.header_and_active(id).await?;
            let stmts = plan_rollback(id, &header, &current, &expected, Some(&actor(ctx)))?;
            if self.commit(stmts).await? {
                return Ok(switched_active(id, &current));
            }
        }
        Err(KnowledgeError::busy())
    }
}
