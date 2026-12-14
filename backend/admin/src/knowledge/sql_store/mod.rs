//! `SqlKnowledgeStore`: the release store over any `KnowledgeSql` batch port. Production
//! wraps `adapters::d1_knowledge::D1KnowledgeSql`; the local-D1 tests wrap `LocalSql`, so
//! they run this code.
//!
//! Reads put header, evidence, the active pointer and the first chunk page in one batch,
//! which D1 runs as one transaction. A release over one chunk page (only possible for
//! releases imported locally; uploads are capped at 2 MiB) reads its remaining pages in
//! further batches through the shared `ChunkReader`, and `decode_release` rejects any mix
//! through the header size and digest.
//!
//! Writes (`write.rs`, `activation.rs`): read, plan with the shared crate, one guarded
//! batch whose audit insert is the last statement. A rejected batch means the stored state
//! changed after the read; the store reads again and re-plans, so the shared planner
//! reports the specific error (stale revision, wrong state, stale active release). At most
//! `WRITE_ATTEMPTS` batches are sent; then the write is `KnowledgeError::busy()` (409).

mod activation;
mod uploads;
mod write;

use crate::error::AppError;
use crate::knowledge::model::{
    ConfirmOutcome, KnowledgeError, ReleaseContent, ReleaseList, ReleaseRef, ReleaseView,
    UploadOutcome,
};
use crate::knowledge::sql::{KnowledgeSql, SqlFailure};
use crate::knowledge::store::KnowledgeAdminStore;
use crate::master_data::write::WriteCtx;
use async_trait::async_trait;
use backend_engine_a::knowledge::{
    publication_report, ConfirmSelection, Evidence, ReleaseId, ReleaseSnapshot,
};
use backend_knowledge_store::{
    active_stmt, chunks_stmt, decode_release, evidence_stmt, header_stmt, list_stmt, parse_active,
    parse_evidence, parse_header, parse_list, Active, ChunkReader, Header, Stmt, StoreError,
};

/// Batches sent per write before it is reported busy.
pub const WRITE_ATTEMPTS: usize = 2;

pub struct SqlKnowledgeStore<P> {
    sql: P,
}

/// A stored release, verified against its header.
pub struct Loaded {
    pub header: Header,
    pub snapshot: ReleaseSnapshot,
    pub bytes: Vec<u8>,
    pub evidence: Vec<Evidence>,
}

impl From<SqlFailure> for KnowledgeError {
    fn from(failure: SqlFailure) -> Self {
        match failure {
            SqlFailure::Rejected => Self::busy(),
            SqlFailure::Unavailable(detail) => Self::Infra(AppError::service_unavailable(detail)),
            SqlFailure::Bind(detail) => Self::Infra(AppError::internal(detail)),
        }
    }
}

fn result_sets<const N: usize>(sets: Vec<Vec<String>>) -> Result<[Vec<String>; N], KnowledgeError> {
    let count = sets.len();
    sets.try_into().map_err(|_| {
        KnowledgeError::Infra(AppError::internal(format!(
            "read batch returned {count} result sets, expected {N}"
        )))
    })
}

impl<P: KnowledgeSql> SqlKnowledgeStore<P> {
    pub fn new(sql: P) -> Self {
        Self { sql }
    }

    /// The batch port (tests reach the local database through it).
    pub fn sql(&self) -> &P {
        &self.sql
    }

    async fn query<const N: usize>(
        &self,
        stmts: Vec<Stmt>,
    ) -> Result<[Vec<String>; N], KnowledgeError> {
        result_sets(self.sql.batch(stmts).await?)
    }

    /// Header and active pointer; `MissingRelease` when no release has this ID.
    pub async fn header_and_active(
        &self,
        id: &ReleaseId,
    ) -> Result<(Header, Active), KnowledgeError> {
        let [header, active] = self.query(vec![header_stmt(id), active_stmt()]).await?;
        Ok((parse_header(&header)?, parse_active(&active)?))
    }

    /// Header and evidence of an upload target, or `None` when no release has this ID.
    pub async fn target(
        &self,
        id: &ReleaseId,
    ) -> Result<Option<(Header, Vec<Evidence>)>, KnowledgeError> {
        let [header, evidence] = self.query(vec![header_stmt(id), evidence_stmt(id)]).await?;
        match parse_header(&header) {
            Ok(header) => Ok(Some((header, parse_evidence(&evidence)?))),
            Err(StoreError::MissingRelease) => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    /// The verified release, its evidence and the active pointer; `MissingRelease` when no
    /// release has this ID.
    pub async fn load(&self, id: &ReleaseId) -> Result<(Loaded, Active), KnowledgeError> {
        let [header, evidence, active, first_page] = self
            .query(vec![
                header_stmt(id),
                evidence_stmt(id),
                active_stmt(),
                chunks_stmt(id, 0),
            ])
            .await?;
        let header = parse_header(&header)?;
        let evidence = parse_evidence(&evidence)?;
        let active = parse_active(&active)?;
        let mut reader = ChunkReader::new(id, &header);
        reader.push_page(&first_page)?;
        while let Some(stmt) = reader.next_stmt() {
            let [page] = self.query(vec![stmt]).await?;
            reader.push_page(&page)?;
        }
        let snapshot = decode_release(id, &header, reader.parts())?;
        let bytes = reader.parts().concat();
        Ok((
            Loaded {
                header,
                snapshot,
                bytes,
                evidence,
            },
            active,
        ))
    }

    pub async fn list(&self) -> Result<ReleaseList, KnowledgeError> {
        let [list, active] = self.query(vec![list_stmt(), active_stmt()]).await?;
        let mut releases = parse_list(&list)?;
        releases.sort_by(|a, b| a.release_id.cmp(&b.release_id));
        Ok(ReleaseList {
            releases,
            active: parse_active(&active)?,
        })
    }

    /// Readiness uses `first_publication = (active.generation == 0)`, the flag
    /// `plan_publish` uses, so a read and a publish report the same items.
    pub async fn view(&self, id: &ReleaseId) -> Result<ReleaseView, KnowledgeError> {
        let (loaded, active) = self.load(id).await?;
        let readiness =
            publication_report(&loaded.snapshot, &loaded.evidence, active.generation == 0);
        Ok(ReleaseView {
            release_id: id.clone(),
            state: loaded.header.state,
            revision: loaded.header.revision,
            readiness,
        })
    }

    pub async fn content(&self, id: &ReleaseId) -> Result<ReleaseContent, KnowledgeError> {
        let (loaded, _) = self.load(id).await?;
        Ok(ReleaseContent {
            release_id: id.clone(),
            state: loaded.header.state,
            revision: loaded.header.revision,
            bytes: loaded.bytes,
        })
    }
}

#[async_trait]
impl<P: KnowledgeSql> KnowledgeAdminStore for SqlKnowledgeStore<P> {
    async fn list_releases(&self) -> Result<ReleaseList, KnowledgeError> {
        self.list().await
    }

    async fn read_release(&self, id: &ReleaseId) -> Result<ReleaseView, KnowledgeError> {
        self.view(id).await
    }

    async fn read_content(&self, id: &ReleaseId) -> Result<ReleaseContent, KnowledgeError> {
        self.content(id).await
    }

    async fn upload(
        &self,
        ctx: &WriteCtx,
        id: &ReleaseId,
        body: Vec<u8>,
        expected_revision: Option<u64>,
        source: Option<ReleaseId>,
    ) -> Result<UploadOutcome, KnowledgeError> {
        SqlKnowledgeStore::upload(self, ctx, id, body, expected_revision, source).await
    }

    async fn delete_draft(
        &self,
        ctx: &WriteCtx,
        id: &ReleaseId,
        revision: u64,
    ) -> Result<(), KnowledgeError> {
        SqlKnowledgeStore::delete_draft(self, ctx, id, revision).await
    }

    async fn submit(
        &self,
        ctx: &WriteCtx,
        id: &ReleaseId,
        revision: u64,
    ) -> Result<ReleaseRef, KnowledgeError> {
        SqlKnowledgeStore::submit(self, ctx, id, revision).await
    }

    async fn reopen(
        &self,
        ctx: &WriteCtx,
        id: &ReleaseId,
        revision: u64,
    ) -> Result<ReleaseRef, KnowledgeError> {
        SqlKnowledgeStore::reopen(self, ctx, id, revision).await
    }

    async fn confirm(
        &self,
        ctx: &WriteCtx,
        id: &ReleaseId,
        revision: u64,
        selections: Vec<ConfirmSelection>,
        review_ref: String,
    ) -> Result<ConfirmOutcome, KnowledgeError> {
        SqlKnowledgeStore::confirm(self, ctx, id, revision, selections, review_ref).await
    }

    async fn publish(
        &self,
        ctx: &WriteCtx,
        id: &ReleaseId,
        revision: u64,
        expected: Active,
    ) -> Result<Active, KnowledgeError> {
        SqlKnowledgeStore::publish(self, ctx, id, revision, expected).await
    }

    async fn rollback(
        &self,
        ctx: &WriteCtx,
        id: &ReleaseId,
        expected: Active,
    ) -> Result<Active, KnowledgeError> {
        SqlKnowledgeStore::rollback(self, ctx, id, expected).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::knowledge::test_support::block_on;
    use std::sync::Mutex;

    /// Answers every batch with the same scripted result and records the batch sizes.
    struct FakeSql {
        answer: Result<Vec<Vec<String>>, SqlFailure>,
        seen: Mutex<Vec<usize>>,
    }

    impl FakeSql {
        fn new(answer: Result<Vec<Vec<String>>, SqlFailure>) -> Self {
            Self {
                answer,
                seen: Mutex::new(Vec::new()),
            }
        }
    }

    #[async_trait::async_trait]
    impl KnowledgeSql for FakeSql {
        async fn batch(&self, stmts: Vec<Stmt>) -> Result<Vec<Vec<String>>, SqlFailure> {
            self.seen.lock().unwrap().push(stmts.len());
            self.answer.clone()
        }
    }

    fn id() -> ReleaseId {
        "a".parse().unwrap()
    }

    fn infra_code<T: std::fmt::Debug>(result: Result<T, KnowledgeError>) -> &'static str {
        match result {
            Err(KnowledgeError::Infra(error)) => error.code,
            other => panic!("expected an infra error, got {other:?}"),
        }
    }

    #[test]
    fn unavailable_database_is_503_and_reads_are_one_batch() {
        let store = SqlKnowledgeStore::new(FakeSql::new(Err(SqlFailure::Unavailable(
            "down".to_string(),
        ))));
        assert_eq!(infra_code(block_on(store.list())), "SERVICE_UNAVAILABLE");
        assert_eq!(
            infra_code(block_on(store.view(&id()))),
            "SERVICE_UNAVAILABLE"
        );
        assert_eq!(*store.sql().seen.lock().unwrap(), vec![2, 4]);
    }

    #[test]
    fn bind_failure_and_a_wrong_number_of_result_sets_are_500() {
        let store = SqlKnowledgeStore::new(FakeSql::new(Err(SqlFailure::Bind("bad".to_string()))));
        assert_eq!(infra_code(block_on(store.content(&id()))), "INTERNAL_ERROR");
        let store = SqlKnowledgeStore::new(FakeSql::new(Ok(vec![Vec::new()])));
        assert_eq!(infra_code(block_on(store.list())), "INTERNAL_ERROR");
    }

    #[test]
    fn no_header_row_is_a_missing_release_and_an_absent_target() {
        let store = SqlKnowledgeStore::new(FakeSql::new(Ok(vec![Vec::new(); 4])));
        assert!(matches!(
            block_on(store.view(&id())),
            Err(KnowledgeError::Store(StoreError::MissingRelease))
        ));
        let store = SqlKnowledgeStore::new(FakeSql::new(Ok(vec![Vec::new(); 2])));
        assert!(block_on(store.target(&id())).unwrap().is_none());
        assert!(matches!(
            block_on(store.header_and_active(&id())),
            Err(KnowledgeError::Store(StoreError::MissingRelease))
        ));
    }

    #[test]
    fn a_rejected_batch_is_a_conflict() {
        assert!(matches!(
            KnowledgeError::from(SqlFailure::Rejected),
            KnowledgeError::Infra(ref error) if error.code == "CONFLICT"
        ));
    }
}
