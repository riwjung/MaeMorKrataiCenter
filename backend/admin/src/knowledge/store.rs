//! The two admin ports of SPEC-003c. The store, not the handler, decides missing release,
//! stale revision, stale active release, wrong state and readiness, inside the guarded
//! write. Every write takes `WriteCtx` for actor and time and commits exactly one audit
//! event in the same atomic batch. Signatures follow p4 request R3.

use crate::error::AppError;
use crate::knowledge::reading_model::{
    Cursor, ReadingFilter, ReadingId, ReadingPage, ReadingTrace,
};
use crate::master_data::write::WriteCtx;
use async_trait::async_trait;
use backend_engine_a::knowledge::{ConfirmSelection, ReleaseId};
use backend_knowledge_store::Active;

pub use crate::knowledge::model::{
    ConfirmOutcome, KnowledgeError, ReleaseContent, ReleaseList, ReleaseRef, ReleaseSummary,
    ReleaseView, UploadOutcome,
};

#[async_trait]
pub trait KnowledgeAdminStore: Send + Sync {
    async fn list_releases(&self) -> Result<ReleaseList, KnowledgeError>;
    async fn read_release(&self, id: &ReleaseId) -> Result<ReleaseView, KnowledgeError>;
    async fn read_content(&self, id: &ReleaseId) -> Result<ReleaseContent, KnowledgeError>;
    /// Creates a draft at revision 1 (`expected_revision` must be `None`, `source` allowed)
    /// or replaces a draft at `expected_revision` (R4: no revision on an existing release is
    /// `StaleRevision { current }`, a revision on an absent ID is `MissingRelease`).
    async fn upload(
        &self,
        ctx: &WriteCtx,
        id: &ReleaseId,
        body: Vec<u8>,
        expected_revision: Option<u64>,
        source: Option<ReleaseId>,
    ) -> Result<UploadOutcome, KnowledgeError>;
    async fn delete_draft(
        &self,
        ctx: &WriteCtx,
        id: &ReleaseId,
        revision: u64,
    ) -> Result<(), KnowledgeError>;
    async fn submit(
        &self,
        ctx: &WriteCtx,
        id: &ReleaseId,
        revision: u64,
    ) -> Result<ReleaseRef, KnowledgeError>;
    async fn reopen(
        &self,
        ctx: &WriteCtx,
        id: &ReleaseId,
        revision: u64,
    ) -> Result<ReleaseRef, KnowledgeError>;
    /// Actor and time come from `ctx`; the route validated `review_ref`, and the shared
    /// planner checks it again.
    async fn confirm(
        &self,
        ctx: &WriteCtx,
        id: &ReleaseId,
        revision: u64,
        selections: Vec<ConfirmSelection>,
        review_ref: String,
    ) -> Result<ConfirmOutcome, KnowledgeError>;
    /// Owner only (checked by the route). Returns the new active pointer.
    async fn publish(
        &self,
        ctx: &WriteCtx,
        id: &ReleaseId,
        revision: u64,
        expected: Active,
    ) -> Result<Active, KnowledgeError>;
    /// Owner only (checked by the route). `id` is the target and must have been published.
    async fn rollback(
        &self,
        ctx: &WriteCtx,
        id: &ReleaseId,
        expected: Active,
    ) -> Result<Active, KnowledgeError>;
}

#[async_trait]
pub trait ReadingAdminStore: Send + Sync {
    async fn quota(&self) -> Result<crate::knowledge::quota::Quota, AppError>;
    /// Unexpired readings newest first, at most 50. Never writes an audit event.
    async fn list_readings(
        &self,
        filter: ReadingFilter,
        cursor: Option<Cursor>,
    ) -> Result<ReadingPage, AppError>;
    /// One reading and its stage traces. `Ok` only if the trace-read audit row committed in
    /// the same batch. A missing, expired or deleted reading is the same `404`.
    async fn open_reading_trace(
        &self,
        ctx: &WriteCtx,
        id: &ReadingId,
    ) -> Result<ReadingTrace, AppError>;
}
