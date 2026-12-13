//! Values of the knowledge release admin port (p4 request R2). Only `ReleaseContent::bytes`
//! carries release content; every other value holds identifiers, states, counts and digests.

use crate::error::AppError;
use backend_engine_a::knowledge::{PublicationReport, ReleaseId};
use backend_knowledge_store::{Active, ReleaseState, StoreError};

/// One row of the release list, as the shared crate decodes it.
pub use backend_knowledge_store::ReleaseSummary;

/// Every stored release ordered by release ID, and the active pointer
/// (`release_id: None, generation: 0` before the first publication).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseList {
    pub releases: Vec<ReleaseSummary>,
    pub active: Active,
}

/// One release with the readiness report of the same check publication enforces.
#[derive(Debug, Clone, PartialEq)]
pub struct ReleaseView {
    pub release_id: ReleaseId,
    pub state: ReleaseState,
    pub revision: u64,
    pub readiness: PublicationReport,
}

/// The stored release JSON exactly as uploaded, verified against its size and digest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseContent {
    pub release_id: ReleaseId,
    pub state: ReleaseState,
    pub revision: u64,
    pub bytes: Vec<u8>,
}

/// A release's identity after a write.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseRef {
    pub release_id: ReleaseId,
    pub state: ReleaseState,
    pub revision: u64,
}

/// `created` is true for a new draft at revision 1 (HTTP 201) and false for a replaced
/// draft (HTTP 200).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UploadOutcome {
    pub created: bool,
    pub release: ReleaseRef,
}

/// `confirmed` counts the distinct fields that received evidence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfirmOutcome {
    pub release_id: ReleaseId,
    pub revision: u64,
    pub confirmed: u32,
}

/// The port error (p4 request R1). Every rule failure is `Store`; `Infra` is a transport,
/// decode or contention failure already classified as an `AppError`. p4 owns the one
/// `From<KnowledgeError> for AppError`; this plan never maps `StoreError` to `AppError`.
#[derive(Debug, Clone)]
pub enum KnowledgeError {
    Store(StoreError),
    Infra(AppError),
}

impl KnowledgeError {
    /// Every guarded batch was rejected although each re-read allowed the write
    /// (concurrent writers): 409 `CONFLICT`.
    pub fn busy() -> Self {
        Self::Infra(AppError::conflict(
            "The release changed while the request ran; reload it and retry.",
        ))
    }
}

impl From<StoreError> for KnowledgeError {
    fn from(error: StoreError) -> Self {
        Self::Store(error)
    }
}

impl From<AppError> for KnowledgeError {
    fn from(error: AppError) -> Self {
        Self::Infra(error)
    }
}
