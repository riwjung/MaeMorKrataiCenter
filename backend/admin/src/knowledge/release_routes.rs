//! `/v1/admin/knowledge/releases` (SPEC-003c, Shared Contract 3.2). Every handler takes the
//! role extractor first, so 401 and 403 come before path, query and body checks. Publish and
//! rollback require `owner`; the other eight operations accept `admin` and `owner`. Handlers
//! never set `Cache-Control`: the security middleware adds `no-store`. The upload body cap
//! (2 MiB) and the 64 KiB cap of the other routes run in that middleware before parsing.

use crate::error::AppError;
use crate::knowledge::dto::{
    parse_delete_query, parse_release_id, parse_upload_query, ActiveResponse, ConfirmInput,
    ConfirmOutput, PublishInput, ReleaseContentOutput, ReleaseListOutput, ReleaseReadOutput,
    ReleaseRefOutput, RevisionInput, RollbackInput,
};
use crate::master_data::extract::MasterJson;
use crate::master_data::routes::{respond, respond_no_content, write_ctx};
use crate::middleware::auth::{RequireAdmin, RequireOwner};
use crate::middleware::security::RequestId;
use crate::ports::AppPorts;
use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::{StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Extension, Json, Router};

const RELEASES: &str = "/v1/admin/knowledge/releases";

pub fn routes() -> Router<AppPorts> {
    Router::new()
        .route(RELEASES, get(list_releases))
        .route(
            "/v1/admin/knowledge/releases/{release_id}",
            get(read_release).put(upload_release).delete(delete_release),
        )
        .route(
            "/v1/admin/knowledge/releases/{release_id}/content",
            get(download_release),
        )
        .route(
            "/v1/admin/knowledge/releases/{release_id}/submit",
            post(submit_release),
        )
        .route(
            "/v1/admin/knowledge/releases/{release_id}/reopen",
            post(reopen_release),
        )
        .route(
            "/v1/admin/knowledge/releases/{release_id}/confirmations",
            post(confirm_release),
        )
        .route(
            "/v1/admin/knowledge/releases/{release_id}/publish",
            post(publish_release),
        )
        .route(
            "/v1/admin/knowledge/releases/{release_id}/rollback",
            post(rollback_release),
        )
}

async fn list_releases(
    RequireAdmin(_caller): RequireAdmin,
    State(ports): State<AppPorts>,
    Extension(request_id): Extension<RequestId>,
) -> Response {
    let result = ports
        .knowledge
        .list_releases()
        .await
        .map(ReleaseListOutput::from)
        .map_err(AppError::from);
    respond(StatusCode::OK, result, &request_id)
}

async fn read_release(
    RequireAdmin(_caller): RequireAdmin,
    State(ports): State<AppPorts>,
    Extension(request_id): Extension<RequestId>,
    Path(raw_id): Path<String>,
) -> Response {
    let result = async {
        let id = parse_release_id(&raw_id)?;
        let view = ports.knowledge.read_release(&id).await?;
        Ok::<_, AppError>(ReleaseReadOutput::from(view))
    }
    .await;
    respond(StatusCode::OK, result, &request_id)
}

async fn download_release(
    RequireAdmin(_caller): RequireAdmin,
    State(ports): State<AppPorts>,
    Extension(request_id): Extension<RequestId>,
    Path(raw_id): Path<String>,
) -> Response {
    let result = async {
        let id = parse_release_id(&raw_id)?;
        let content = ports.knowledge.read_content(&id).await?;
        ReleaseContentOutput::try_from(content)
    }
    .await;
    respond(StatusCode::OK, result, &request_id)
}

/// 201 for a new draft at revision 1, 200 for a replaced draft. The raw body goes to the
/// store unchanged; the store validates the whole release before any write.
async fn upload_release(
    RequireAdmin(caller): RequireAdmin,
    State(ports): State<AppPorts>,
    Extension(request_id): Extension<RequestId>,
    Path(raw_id): Path<String>,
    uri: Uri,
    body: Bytes,
) -> Response {
    let result = async {
        let id = parse_release_id(&raw_id)?;
        let params = parse_upload_query(&uri)?;
        let ctx = write_ctx(&ports, &caller, &request_id);
        let outcome = ports
            .knowledge
            .upload(
                &ctx,
                &id,
                body.to_vec(),
                params.expected_revision,
                params.source,
            )
            .await?;
        Ok::<_, AppError>(outcome)
    }
    .await;
    match result {
        Ok(outcome) => {
            let status = if outcome.created {
                StatusCode::CREATED
            } else {
                StatusCode::OK
            };
            (status, Json(ReleaseRefOutput::from(outcome.release))).into_response()
        }
        Err(err) => err.into_response_with_request_id(&request_id.0),
    }
}

async fn delete_release(
    RequireAdmin(caller): RequireAdmin,
    State(ports): State<AppPorts>,
    Extension(request_id): Extension<RequestId>,
    Path(raw_id): Path<String>,
    uri: Uri,
) -> Response {
    let result = async {
        let id = parse_release_id(&raw_id)?;
        let revision = parse_delete_query(&uri)?;
        let ctx = write_ctx(&ports, &caller, &request_id);
        ports.knowledge.delete_draft(&ctx, &id, revision).await?;
        Ok::<_, AppError>(())
    }
    .await;
    respond_no_content(result, &request_id)
}

async fn submit_release(
    RequireAdmin(caller): RequireAdmin,
    State(ports): State<AppPorts>,
    Extension(request_id): Extension<RequestId>,
    Path(raw_id): Path<String>,
    MasterJson(input): MasterJson<RevisionInput>,
) -> Response {
    let result = async {
        let id = parse_release_id(&raw_id)?;
        let ctx = write_ctx(&ports, &caller, &request_id);
        let release = ports.knowledge.submit(&ctx, &id, input.revision).await?;
        Ok::<_, AppError>(ReleaseRefOutput::from(release))
    }
    .await;
    respond(StatusCode::OK, result, &request_id)
}

async fn reopen_release(
    RequireAdmin(caller): RequireAdmin,
    State(ports): State<AppPorts>,
    Extension(request_id): Extension<RequestId>,
    Path(raw_id): Path<String>,
    MasterJson(input): MasterJson<RevisionInput>,
) -> Response {
    let result = async {
        let id = parse_release_id(&raw_id)?;
        let ctx = write_ctx(&ports, &caller, &request_id);
        let release = ports.knowledge.reopen(&ctx, &id, input.revision).await?;
        Ok::<_, AppError>(ReleaseRefOutput::from(release))
    }
    .await;
    respond(StatusCode::OK, result, &request_id)
}

/// Actor and time come from the verified token and the `Clock` port through `WriteCtx`,
/// never from the body (`ConfirmInput` denies unknown members).
async fn confirm_release(
    RequireAdmin(caller): RequireAdmin,
    State(ports): State<AppPorts>,
    Extension(request_id): Extension<RequestId>,
    Path(raw_id): Path<String>,
    MasterJson(input): MasterJson<ConfirmInput>,
) -> Response {
    let result = async {
        let id = parse_release_id(&raw_id)?;
        let ctx = write_ctx(&ports, &caller, &request_id);
        let selections = input.selections();
        let outcome = ports
            .knowledge
            .confirm(&ctx, &id, input.revision, selections, input.review_ref)
            .await?;
        Ok::<_, AppError>(ConfirmOutput::from(outcome))
    }
    .await;
    respond(StatusCode::OK, result, &request_id)
}

async fn publish_release(
    RequireOwner(caller): RequireOwner,
    State(ports): State<AppPorts>,
    Extension(request_id): Extension<RequestId>,
    Path(raw_id): Path<String>,
    MasterJson(input): MasterJson<PublishInput>,
) -> Response {
    let result = async {
        let id = parse_release_id(&raw_id)?;
        let expected = input.active.to_active()?;
        let ctx = write_ctx(&ports, &caller, &request_id);
        let active = ports
            .knowledge
            .publish(&ctx, &id, input.revision, expected)
            .await?;
        Ok::<_, AppError>(ActiveResponse::from(active))
    }
    .await;
    respond(StatusCode::OK, result, &request_id)
}

async fn rollback_release(
    RequireOwner(caller): RequireOwner,
    State(ports): State<AppPorts>,
    Extension(request_id): Extension<RequestId>,
    Path(raw_id): Path<String>,
    MasterJson(input): MasterJson<RollbackInput>,
) -> Response {
    let result = async {
        let id = parse_release_id(&raw_id)?;
        let expected = input.active.to_active()?;
        let ctx = write_ctx(&ports, &caller, &request_id);
        let active = ports.knowledge.rollback(&ctx, &id, expected).await?;
        Ok::<_, AppError>(ActiveResponse::from(active))
    }
    .await;
    respond(StatusCode::OK, result, &request_id)
}
