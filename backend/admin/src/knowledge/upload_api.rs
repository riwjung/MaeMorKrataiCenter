//! The resumable upload route's inputs, public job status and storage port.
//! Progress exposes an ordinal checkpoint without parser state, payload or digest.

use crate::error::AppError;
use crate::master_data::write::WriteCtx;
use async_trait::async_trait;
use backend_engine_a::knowledge::ReleaseId;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StartUpload {
    pub idempotency_key: String,
    pub release_id: ReleaseId,
    pub payload_bytes: usize,
    pub sha256: [u8; 32],
    pub expected_revision: Option<u64>,
    pub source: Option<ReleaseId>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum UploadState {
    Receiving,
    Validating,
    Verified,
    Committed,
    Cancelled,
    Failed,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct UploadDiagnostic {
    pub code: String,
    pub record: String,
    pub field: String,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct UploadStatus {
    pub upload_id: String,
    pub release_id: ReleaseId,
    pub state: UploadState,
    pub expires_at: u64,
    pub payload_bytes: usize,
    pub part_bytes: usize,
    pub accepted_bytes: usize,
    pub next_part: usize,
    pub checkpoint: u64,
    pub diagnostics: Vec<UploadDiagnostic>,
    pub committed_revision: Option<u64>,
}

pub fn upload_not_found() -> AppError {
    AppError::not_found("Upload job not found.")
}

#[async_trait]
pub trait UploadJobs: Send + Sync {
    async fn start(&self, ctx: &WriteCtx, input: StartUpload) -> Result<UploadStatus, AppError>;
    async fn list(&self, ctx: &WriteCtx) -> Result<Vec<UploadStatus>, AppError>;
    async fn get(&self, ctx: &WriteCtx, id: &str) -> Result<UploadStatus, AppError>;
    async fn put_part(
        &self,
        ctx: &WriteCtx,
        id: &str,
        index: usize,
        bytes: Vec<u8>,
    ) -> Result<UploadStatus, AppError>;
    async fn seal(&self, ctx: &WriteCtx, id: &str) -> Result<UploadStatus, AppError>;
    async fn advance(
        &self,
        ctx: &WriteCtx,
        id: &str,
        checkpoint: u64,
    ) -> Result<UploadStatus, AppError>;
    async fn cancel(&self, ctx: &WriteCtx, id: &str) -> Result<UploadStatus, AppError>;
}
