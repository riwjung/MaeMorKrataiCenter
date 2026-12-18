//! Staff-only resumable release uploads. The storage port owns job state and replay.

use crate::error::AppError;
use crate::knowledge::dto::MAX_SAFE_INTEGER;
use crate::knowledge::upload_api::{upload_not_found, StartUpload};
use crate::master_data::extract::MasterJson;
use crate::master_data::routes::{respond, write_ctx};
use crate::master_data::validate::{Validate, Violation};
use crate::middleware::auth::RequireAdmin;
use crate::middleware::security::RequestId;
use crate::ports::AppPorts;
use axum::body::Bytes;
use axum::extract::rejection::PathRejection;
use axum::extract::{Path, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::Response;
use axum::routing::{get, post, put};
use axum::{Extension, Router};
use backend_engine_a::knowledge::ReleaseId;
use backend_knowledge_store::{hex::decode_digest, upload_checkpoint::UPLOAD_MAX_BYTES};
use serde::Deserialize;
use uuid::Uuid;

pub const UPLOADS: &str = "/v1/admin/knowledge/uploads";

pub fn routes() -> Router<AppPorts> {
    Router::new()
        .route(UPLOADS, get(list).post(start))
        .route(
            "/v1/admin/knowledge/uploads/{upload_id}",
            get(get_job).delete(cancel),
        )
        .route(
            "/v1/admin/knowledge/uploads/{upload_id}/parts/{index}",
            put(put_part),
        )
        .route("/v1/admin/knowledge/uploads/{upload_id}/seal", post(seal))
        .route(
            "/v1/admin/knowledge/uploads/{upload_id}/advance",
            post(advance),
        )
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StartInput {
    idempotency_key: String,
    release_id: ReleaseId,
    payload_bytes: usize,
    sha256: String,
    revision: Option<u64>,
    source: Option<ReleaseId>,
}

impl Validate for StartInput {
    fn validate(&self) -> Result<(), Violation> {
        if !(1..=64).contains(&self.idempotency_key.len())
            || !self
                .idempotency_key
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        {
            return Err(Violation {
                field: "idempotency_key",
                rule: "upload_idempotency_key",
            });
        }
        if self.payload_bytes == 0 {
            return Err(Violation {
                field: "payload_bytes",
                rule: "upload_size",
            });
        }
        if self.sha256.len() != 64 || !self.sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(Violation {
                field: "sha256",
                rule: "sha256_hex",
            });
        }
        if self
            .revision
            .is_some_and(|r| !(1..MAX_SAFE_INTEGER).contains(&r))
        {
            return Err(Violation {
                field: "revision",
                rule: "incrementable_revision",
            });
        }
        if self.revision.is_some() && self.source.is_some() {
            return Err(Violation {
                field: "source",
                rule: "revision_or_source",
            });
        }
        if self.source.as_ref() == Some(&self.release_id) {
            return Err(Violation {
                field: "source",
                rule: "different_release",
            });
        }
        Ok(())
    }
}

impl TryFrom<StartInput> for StartUpload {
    type Error = AppError;

    fn try_from(input: StartInput) -> Result<Self, Self::Error> {
        if input.payload_bytes > UPLOAD_MAX_BYTES {
            return Err(AppError::payload_too_large());
        }
        let sha256 = decode_digest(&input.sha256).ok_or_else(|| {
            AppError::validation_failed("Field `sha256` violates rule `sha256_hex`.")
        })?;
        Ok(Self {
            idempotency_key: input.idempotency_key,
            release_id: input.release_id,
            payload_bytes: input.payload_bytes,
            sha256,
            expected_revision: input.revision,
            source: input.source,
        })
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AdvanceInput {
    checkpoint: u64,
}

impl Validate for AdvanceInput {
    fn validate(&self) -> Result<(), Violation> {
        if self.checkpoint > MAX_SAFE_INTEGER {
            return Err(Violation {
                field: "checkpoint",
                rule: "safe_integer",
            });
        }
        Ok(())
    }
}

fn check_id(id: &str) -> Result<(), AppError> {
    if id.len() == 36 && Uuid::parse_str(id).is_ok() {
        Ok(())
    } else {
        Err(upload_not_found())
    }
}

fn job_path(path: Result<Path<String>, PathRejection>) -> Result<String, AppError> {
    let Path(id) = path.map_err(|_| upload_not_found())?;
    check_id(&id)?;
    Ok(id)
}

async fn start(
    RequireAdmin(caller): RequireAdmin,
    State(ports): State<AppPorts>,
    Extension(request_id): Extension<RequestId>,
    MasterJson(input): MasterJson<StartInput>,
) -> Response {
    let ctx = write_ctx(&ports, &caller, &request_id);
    let result = async {
        let input = StartUpload::try_from(input)?;
        let limit_key = format!("knowledge-upload-start:{}", ctx.actor_user_id);
        if !ports.rate_limiter.check_limit(&limit_key).await? {
            return Err(AppError::rate_limited());
        }
        ports.uploads.start(&ctx, input).await
    }
    .await;
    respond(StatusCode::OK, result, &request_id)
}

async fn list(
    RequireAdmin(caller): RequireAdmin,
    State(ports): State<AppPorts>,
    Extension(request_id): Extension<RequestId>,
) -> Response {
    let result = ports
        .uploads
        .list(&write_ctx(&ports, &caller, &request_id))
        .await;
    respond(StatusCode::OK, result, &request_id)
}

async fn get_job(
    RequireAdmin(caller): RequireAdmin,
    State(ports): State<AppPorts>,
    Extension(request_id): Extension<RequestId>,
    path: Result<Path<String>, PathRejection>,
) -> Response {
    let result = async {
        let id = job_path(path)?;
        ports
            .uploads
            .get(&write_ctx(&ports, &caller, &request_id), &id)
            .await
    }
    .await;
    respond(StatusCode::OK, result, &request_id)
}

async fn put_part(
    RequireAdmin(caller): RequireAdmin,
    State(ports): State<AppPorts>,
    Extension(request_id): Extension<RequestId>,
    path: Result<Path<(String, String)>, PathRejection>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let result = async {
        let Path((id, index)) = path.map_err(|_| upload_not_found())?;
        check_id(&id)?;
        let index = index
            .parse::<usize>()
            .ok()
            .filter(|_| index.bytes().all(|b| b.is_ascii_digit()))
            .filter(|i| *i < UPLOAD_MAX_BYTES)
            .ok_or_else(|| {
                AppError::validation_failed("Path parameter `index` violates rule `part_index`.")
            })?;
        let media_type = headers
            .get(header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.split(';').next())
            .map(str::trim);
        if !media_type.is_some_and(|value| value.eq_ignore_ascii_case("application/octet-stream")) {
            return Err(AppError::validation_failed(
                "Upload parts require application/octet-stream.",
            ));
        }
        ports
            .uploads
            .put_part(
                &write_ctx(&ports, &caller, &request_id),
                &id,
                index,
                body.to_vec(),
            )
            .await
    }
    .await;
    respond(StatusCode::OK, result, &request_id)
}

async fn seal(
    RequireAdmin(caller): RequireAdmin,
    State(ports): State<AppPorts>,
    Extension(request_id): Extension<RequestId>,
    path: Result<Path<String>, PathRejection>,
) -> Response {
    let result = async {
        let id = job_path(path)?;
        ports
            .uploads
            .seal(&write_ctx(&ports, &caller, &request_id), &id)
            .await
    }
    .await;
    respond(StatusCode::OK, result, &request_id)
}

async fn advance(
    RequireAdmin(caller): RequireAdmin,
    State(ports): State<AppPorts>,
    Extension(request_id): Extension<RequestId>,
    path: Result<Path<String>, PathRejection>,
    MasterJson(input): MasterJson<AdvanceInput>,
) -> Response {
    let result = async {
        let id = job_path(path)?;
        ports
            .uploads
            .advance(
                &write_ctx(&ports, &caller, &request_id),
                &id,
                input.checkpoint,
            )
            .await
    }
    .await;
    respond(StatusCode::OK, result, &request_id)
}

async fn cancel(
    RequireAdmin(caller): RequireAdmin,
    State(ports): State<AppPorts>,
    Extension(request_id): Extension<RequestId>,
    path: Result<Path<String>, PathRejection>,
) -> Response {
    let result = async {
        let id = job_path(path)?;
        ports
            .uploads
            .cancel(&write_ctx(&ports, &caller, &request_id), &id)
            .await
    }
    .await;
    respond(StatusCode::OK, result, &request_id)
}
