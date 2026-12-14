use backend_engine_a::knowledge::{
    upload_json::{JsonScanError, MAX_SCAN_EVENTS},
    Diagnostic, DiagnosticCode,
};
use backend_knowledge_store::{
    hex,
    upload_checkpoint::UploadHashError,
    upload_parts::sealed_payload_slice,
    upload_validation::{
        plan_record_step, read_record_progress, UploadValidation, ValidationError,
    },
    Param, Stmt,
};
use serde::Deserialize;
use serde_json::json;

use super::{corrupt, one, sql, Job, Payload, Scope, SqlKnowledgeStore};
use crate::{
    error::AppError,
    knowledge::{http_error::diagnostic_code, sql::KnowledgeSql, upload_api::UploadStatus},
};

#[derive(Deserialize)]
struct Progress {
    checkpoint: u64,
    offset: usize,
    saved: Option<String>,
}

impl<P: KnowledgeSql> SqlKnowledgeStore<P> {
    pub(super) async fn scan_upload(
        &self,
        scope: Scope<'_>,
        job: Job,
    ) -> Result<UploadStatus, AppError> {
        let rows = self
            .upload_rows(read_record_progress(scope.id, scope.actor, scope.now))
            .await?;
        let Some(progress) =
            one::<Progress>(&rows)?.filter(|progress| progress.checkpoint == job.checkpoint)
        else {
            return self.upload_job(scope).await?.status();
        };
        let mut parser = match progress.saved {
            None if progress.offset == 0 => UploadValidation::new(job.payload_bytes),
            Some(saved) => UploadValidation::resume(
                job.payload_bytes,
                progress.offset,
                &hex::decode(&saved).ok_or_else(corrupt)?,
            ),
            None => return Err(corrupt()),
        }
        .map_err(|_| corrupt())?;
        let slice = sealed_payload_slice(
            scope.id,
            scope.actor,
            scope.now,
            job.layout()?,
            progress.offset,
        );
        let Some(stmt) = slice else {
            let digest = hex::decode_digest(&job.digest).ok_or_else(corrupt)?;
            return match parser.finish(digest, &job.release_id) {
                Ok(()) => {
                    self.upload_change(scope, &job, sql::update(scope, &job, sql::BEGIN_CATALOG))
                        .await
                }
                Err(error) => self.fail_scan(scope, &job, error).await,
            };
        };
        let bytes: Option<Payload> = one(&self.upload_rows(stmt).await?)?;
        let Some(bytes) = bytes else {
            let current = self.upload_job(scope).await?;
            if current.checkpoint != job.checkpoint {
                return current.status();
            }
            return Err(corrupt());
        };
        let bytes = hex::decode(&bytes.payload).ok_or_else(corrupt)?;
        let step = match parser.advance(progress.offset, &bytes, MAX_SCAN_EVENTS) {
            Ok(step) => step,
            Err(error) => return self.fail_scan(scope, &job, error).await,
        };
        let stmts = plan_record_step(
            scope.id,
            scope.actor,
            scope.now,
            job.checkpoint as i64,
            &parser,
            &step,
        )
        .map_err(|_| corrupt())?;
        self.upload_change(scope, &job, stmts).await
    }

    async fn fail_scan(
        &self,
        scope: Scope<'_>,
        job: &Job,
        error: ValidationError,
    ) -> Result<UploadStatus, AppError> {
        let diagnostic = match error {
            ValidationError::Record(diagnostic) => diagnostic,
            ValidationError::Json(
                JsonScanError::InvalidSyntax { .. }
                | JsonScanError::Incomplete
                | JsonScanError::TokenTooLong { .. },
            ) => Diagnostic::new(DiagnosticCode::InvalidValue, "input", "json"),
            ValidationError::Hash(UploadHashError::DigestMismatch) => {
                Diagnostic::new(DiagnosticCode::InvalidValue, "input", "sha256")
            }
            ValidationError::ReleaseIdMismatch => {
                Diagnostic::new(DiagnosticCode::InvalidValue, "input", "release_id")
            }
            _ => return Err(corrupt()),
        };
        self.fail_upload(scope, job, diagnostic).await
    }

    pub(super) async fn fail_upload(
        &self,
        scope: Scope<'_>,
        job: &Job,
        diagnostic: Diagnostic,
    ) -> Result<UploadStatus, AppError> {
        let stored = json!({"code":diagnostic_code(diagnostic.code),"record":diagnostic.record,"field":diagnostic.field});
        let changes = vec![Stmt::new(
            sql::FAIL,
            vec![sql::text(scope.id), Param::Text(stored.to_string())],
        )];
        self.upload_change(scope, job, sql::guarded(scope, job, changes))
            .await
    }
}
