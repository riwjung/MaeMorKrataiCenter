mod scan;
mod semantic;
mod sql;

use async_trait::async_trait;
use backend_engine_a::knowledge::ReleaseId;
use backend_knowledge_store::{
    header_stmt, hex, parse_header,
    upload_checkpoint::UPLOAD_MAX_BYTES,
    upload_parts::{
        plan_part_append, plan_seal, AcceptPart, PartError, UploadLayout, UploadProgress,
        TRANSFER_PART_MAX_BYTES,
    },
    upload_promotion::plan_promotion,
    upload_validation::read_record_progress,
    Header, ReleaseState, Stmt, StoreError,
};
use serde::{de::DeserializeOwned, Deserialize};
use serde_json::json;
use uuid::Uuid;

use super::SqlKnowledgeStore;
use crate::{
    error::AppError,
    knowledge::{
        model::KnowledgeError,
        rules::actor,
        sql::{KnowledgeSql, SqlFailure, MAX_SAFE_INTEGER},
        upload_api::{
            upload_not_found, StartUpload, UploadDiagnostic, UploadJobs, UploadState, UploadStatus,
        },
    },
    master_data::write::WriteCtx,
};

const PART_BYTES: usize = TRANSFER_PART_MAX_BYTES;

#[derive(Clone, Copy)]
struct Scope<'a> {
    id: &'a str,
    actor: &'a str,
    now: i64,
}

impl<'a> Scope<'a> {
    fn new(ctx: &'a WriteCtx, id: &'a str) -> Self {
        Self {
            id,
            actor: &ctx.actor_user_id,
            now: now(ctx),
        }
    }
}

#[derive(Deserialize)]
struct Job {
    upload_id: String,
    key: String,
    release_id: ReleaseId,
    state: UploadState,
    expires_at: u64,
    payload_bytes: usize,
    part_bytes: usize,
    next_part: usize,
    checkpoint: u64,
    diagnostic: Option<UploadDiagnostic>,
    committed_revision: Option<u64>,
    digest: String,
    target_revision: Option<u64>,
    source: Option<ReleaseId>,
    phase: String,
    cursor: i64,
}

impl Job {
    fn layout(&self) -> Result<UploadLayout, AppError> {
        UploadLayout::new(self.payload_bytes, self.part_bytes).map_err(|_| corrupt())
    }

    fn progress(&self) -> Result<UploadProgress, AppError> {
        UploadProgress::new(self.layout()?, self.next_part).map_err(|_| corrupt())
    }

    fn state_name(&self) -> &'static str {
        match self.state {
            UploadState::Receiving => "receiving",
            UploadState::Validating => "validating",
            UploadState::Verified => "verified",
            UploadState::Committed => "committed",
            UploadState::Cancelled => "cancelled",
            UploadState::Failed => "failed",
        }
    }

    fn status(self) -> Result<UploadStatus, AppError> {
        let accepted_bytes = self.progress()?.accepted_bytes();
        Ok(UploadStatus {
            upload_id: self.upload_id,
            release_id: self.release_id,
            state: self.state,
            expires_at: self.expires_at,
            payload_bytes: self.payload_bytes,
            part_bytes: self.part_bytes,
            accepted_bytes,
            next_part: self.next_part,
            checkpoint: self.checkpoint,
            diagnostics: self.diagnostic.into_iter().collect(),
            committed_revision: self.committed_revision,
        })
    }

    fn match_start(self, input: &StartUpload) -> Result<UploadStatus, AppError> {
        if self.key != input.idempotency_key
            || self.release_id != input.release_id
            || self.payload_bytes != input.payload_bytes
            || hex::decode_digest(&self.digest) != Some(input.sha256)
            || self.target_revision != input.expected_revision
            || self.source != input.source
        {
            return Err(AppError::conflict(
                "Upload idempotency key is already in use.",
            ));
        }
        self.status()
    }

    fn conflict(&self, message: &'static str) -> AppError {
        AppError::conflict(message).with_details(json!({
            "state":self.state_name(), "checkpoint":self.checkpoint, "next_part":self.next_part,
            "committed_revision":self.committed_revision, "release_id":self.release_id,
        }))
    }
}

#[derive(Deserialize)]
struct Payload {
    payload: String,
}

fn now(ctx: &WriteCtx) -> i64 {
    i64::try_from(ctx.now_secs)
        .unwrap_or(MAX_SAFE_INTEGER)
        .min(MAX_SAFE_INTEGER)
}

fn corrupt() -> AppError {
    AppError::internal("Invalid stored upload data.")
}

fn store_error(error: StoreError) -> AppError {
    KnowledgeError::from(error).into()
}

fn api_sql_error(failure: SqlFailure) -> AppError {
    match failure {
        SqlFailure::Rejected => AppError::conflict("Upload changed during the request."),
        SqlFailure::Bind(_) => AppError::internal("Upload storage parameter binding failed."),
        SqlFailure::Unavailable(_) => {
            AppError::service_unavailable("Upload storage operation failed.")
        }
    }
}

fn decode<T: DeserializeOwned>(row: &str) -> Result<T, AppError> {
    serde_json::from_str(row).map_err(|_| corrupt())
}

fn one<T: DeserializeOwned>(rows: &[String]) -> Result<Option<T>, AppError> {
    match rows {
        [] => Ok(None),
        [row] => Ok(Some(decode(row)?)),
        _ => Err(corrupt()),
    }
}

impl<P: KnowledgeSql> SqlKnowledgeStore<P> {
    async fn upload_rows(&self, stmt: Stmt) -> Result<Vec<String>, AppError> {
        let [rows] = self.upload_read_batch([stmt]).await?;
        Ok(rows)
    }

    async fn upload_read_batch<const N: usize>(
        &self,
        stmts: [Stmt; N],
    ) -> Result<[Vec<String>; N], AppError> {
        self.sql()
            .batch(stmts.into())
            .await
            .map_err(api_sql_error)?
            .try_into()
            .map_err(|_| corrupt())
    }

    async fn upload_job(&self, scope: Scope<'_>) -> Result<Job, AppError> {
        one(&self
            .upload_rows(sql::jobs(scope.actor, scope.now, Some(scope.id), None))
            .await?)?
        .ok_or_else(upload_not_found)
    }

    async fn write_upload_batch(
        &self,
        scope: Scope<'_>,
        mut stmts: Vec<Stmt>,
    ) -> Result<Option<Job>, AppError> {
        stmts.push(sql::jobs(scope.actor, scope.now, Some(scope.id), None));
        match self.sql().batch(stmts).await {
            Ok(mut sets) => {
                let rows = sets.pop().ok_or_else(corrupt)?;
                Ok(Some(one(&rows)?.ok_or_else(corrupt)?))
            }
            Err(SqlFailure::Rejected) => Ok(None),
            Err(other) => Err(api_sql_error(other)),
        }
    }

    async fn upload_key(&self, ctx: &WriteCtx, key: &str) -> Result<Option<Job>, AppError> {
        one(&self
            .upload_rows(sql::jobs(&ctx.actor_user_id, now(ctx), None, Some(key)))
            .await?)
    }

    async fn upload_change(
        &self,
        scope: Scope<'_>,
        expected: &Job,
        stmts: Vec<Stmt>,
    ) -> Result<UploadStatus, AppError> {
        if let Some(job) = self.write_upload_batch(scope, stmts).await? {
            return job.status();
        }
        let current = self.upload_job(scope).await?;
        if current.checkpoint != expected.checkpoint
            || current.next_part != expected.next_part
            || current.state != expected.state
        {
            return current.status();
        }
        Err(current.conflict("Upload or release changed during the request."))
    }

    async fn upload_target(&self, id: &ReleaseId) -> Result<Option<Header>, AppError> {
        match parse_header(&self.upload_rows(header_stmt(id)).await?) {
            Ok(header) => Ok(Some(header)),
            Err(StoreError::MissingRelease) => Ok(None),
            Err(other) => Err(store_error(other)),
        }
    }

    async fn check_upload_intent(&self, input: &StartUpload) -> Result<(), AppError> {
        match (
            self.upload_target(&input.release_id).await?,
            input.expected_revision,
        ) {
            (None, Some(_)) => return Err(store_error(StoreError::MissingRelease)),
            (Some(header), revision) => {
                if revision != Some(header.revision) {
                    return Err(store_error(StoreError::StaleRevision {
                        current: header.revision,
                    }));
                }
                if header.state != ReleaseState::Draft {
                    return Err(store_error(StoreError::WrongState(header.state)));
                }
            }
            (None, None) => {}
        }
        if let Some(source) = &input.source {
            if self.upload_target(source).await?.is_none() {
                return Err(store_error(StoreError::MissingSource));
            }
        }
        Ok(())
    }
}

#[async_trait]
impl<P: KnowledgeSql> UploadJobs for SqlKnowledgeStore<P> {
    async fn start(&self, ctx: &WriteCtx, input: StartUpload) -> Result<UploadStatus, AppError> {
        if input.payload_bytes > UPLOAD_MAX_BYTES {
            return Err(AppError::payload_too_large());
        }
        if input.payload_bytes == 0
            || input
                .expected_revision
                .is_some_and(|rev| rev == 0 || rev >= MAX_SAFE_INTEGER as u64)
            || (input.source.is_some() && input.expected_revision.is_some())
            || input.source.as_ref() == Some(&input.release_id)
        {
            return Err(AppError::validation_failed(
                "Invalid upload length, revision or source.",
            ));
        }
        if let Some(job) = self.upload_key(ctx, &input.idempotency_key).await? {
            return job.match_start(&input);
        }
        self.check_upload_intent(&input).await?;
        let id = Uuid::new_v4().to_string();
        let scope = Scope::new(ctx, &id);
        match self.sql().batch(sql::admission(scope, &input)).await {
            Ok(_) => self.upload_job(scope).await?.status(),
            Err(SqlFailure::Rejected) => {
                if let Some(job) = self.upload_key(ctx, &input.idempotency_key).await? {
                    return job.match_start(&input);
                }
                self.check_upload_intent(&input).await?;
                Err(AppError::conflict(
                    "Upload admission limit reached or idempotency key expired.",
                ))
            }
            Err(other) => Err(api_sql_error(other)),
        }
    }

    async fn list(&self, ctx: &WriteCtx) -> Result<Vec<UploadStatus>, AppError> {
        self.upload_rows(sql::jobs(&ctx.actor_user_id, now(ctx), None, None))
            .await?
            .iter()
            .map(|row| decode::<Job>(row)?.status())
            .collect()
    }

    async fn get(&self, ctx: &WriteCtx, id: &str) -> Result<UploadStatus, AppError> {
        self.upload_job(Scope::new(ctx, id)).await?.status()
    }

    async fn put_part(
        &self,
        ctx: &WriteCtx,
        id: &str,
        index: usize,
        bytes: Vec<u8>,
    ) -> Result<UploadStatus, AppError> {
        if bytes.len() > PART_BYTES {
            return Err(AppError::payload_too_large());
        }
        let scope = Scope::new(ctx, id);
        // The existing guard checks the current part, its size, owner and expiry atomically.
        if index < UPLOAD_MAX_BYTES {
            let append = plan_part_append(id, scope.actor, scope.now, index, &bytes);
            if let Some(job) = self.write_upload_batch(scope, append).await? {
                return job.status();
            }
        }
        let job = self.upload_job(scope).await?;
        match job.state {
            UploadState::Committed => return job.status(),
            UploadState::Cancelled | UploadState::Failed => {
                return Err(job.conflict("Upload is no longer accepting parts."))
            }
            _ => {}
        }
        let stored = if index < job.next_part {
            let row: Option<Payload> =
                one(&self.upload_rows(sql::read_part(scope, index)).await?)?;
            Some(hex::decode(&row.ok_or_else(corrupt)?.payload).ok_or_else(corrupt)?)
        } else {
            None
        };
        match job.progress()?.accept(index, &bytes, stored.as_deref()) {
            Ok(AcceptPart::Replay) => job.status(),
            Ok(AcceptPart::Append { .. })
            | Err(PartError::DifferentReplay | PartError::UnexpectedIndex { .. }) => {
                Err(job.conflict("Upload part does not match current progress."))
            }
            Err(PartError::WrongLength { expected }) => Err(AppError::validation_failed(
                "Upload part has the wrong length.",
            )
            .with_details(json!({"expected_length":expected,"next_part":job.next_part}))),
            Err(_) => Err(corrupt()),
        }
    }

    async fn seal(&self, ctx: &WriteCtx, id: &str) -> Result<UploadStatus, AppError> {
        let scope = Scope::new(ctx, id);
        let job = self.upload_job(scope).await?;
        match job.state {
            UploadState::Receiving if job.progress()?.complete() => {
                self.upload_change(scope, &job, plan_seal(id, scope.actor, scope.now))
                    .await
            }
            UploadState::Receiving => Err(job.conflict("Upload is missing parts.")),
            UploadState::Cancelled => Err(job.conflict("Upload was cancelled.")),
            _ => job.status(),
        }
    }

    async fn advance(
        &self,
        ctx: &WriteCtx,
        id: &str,
        checkpoint: u64,
    ) -> Result<UploadStatus, AppError> {
        let scope = Scope::new(ctx, id);
        // Read the status and private scanner input from one D1 snapshot.
        // Only a matching scan checkpoint can return payload bytes.
        let [jobs, scan] = self
            .upload_read_batch([
                sql::jobs(scope.actor, scope.now, Some(scope.id), None),
                read_record_progress(
                    scope.id,
                    scope.actor,
                    scope.now,
                    scan::SCAN_BYTES,
                    checkpoint as i64,
                ),
            ])
            .await?;
        let job: Job = one(&jobs)?.ok_or_else(upload_not_found)?;
        if checkpoint < job.checkpoint {
            return job.status();
        }
        if checkpoint > job.checkpoint {
            return Err(job.conflict("Upload checkpoint does not match current progress."));
        }
        match job.state {
            UploadState::Receiving => Err(job.conflict("Seal the upload before validation.")),
            UploadState::Validating if job.phase == "scan" => {
                self.scan_upload(scope, job, &scan).await
            }
            UploadState::Validating => self.validate_upload_records(scope, job).await,
            UploadState::Verified => {
                let revision = job.target_revision.map_or(1, |rev| rev + 1);
                let stmts = plan_promotion(
                    id,
                    checkpoint as i64,
                    &job.release_id,
                    revision,
                    &actor(ctx),
                );
                self.upload_change(scope, &job, stmts).await
            }
            UploadState::Cancelled => Err(job.conflict("Upload was cancelled.")),
            UploadState::Committed | UploadState::Failed => job.status(),
        }
    }

    async fn cancel(&self, ctx: &WriteCtx, id: &str) -> Result<UploadStatus, AppError> {
        let scope = Scope::new(ctx, id);
        let job = self.upload_job(scope).await?;
        match job.state {
            UploadState::Committed => Err(job.conflict("Upload is already committed.")),
            UploadState::Cancelled | UploadState::Failed => job.status(),
            _ => {
                let outcome = self
                    .upload_change(scope, &job, sql::update(scope, &job, sql::CANCEL))
                    .await?;
                match outcome.state {
                    UploadState::Cancelled | UploadState::Failed => Ok(outcome),
                    _ => Err(AppError::conflict("Upload changed during cancellation.")
                        .with_details(json!(outcome))),
                }
            }
        }
    }
}
