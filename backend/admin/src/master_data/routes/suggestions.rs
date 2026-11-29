//! Suggestion writes (SPEC-002b p2). POST takes `SuggestionCreate` (no id), PUT takes the full
//! `SuggestionRecord` whose id must equal the path id.

use super::write_ctx;
use crate::error::AppError;
use crate::master_data::extract::MasterJson;
use crate::master_data::model::{SuggestionCreate, SuggestionRecord};
use crate::middleware::auth::RequireAdmin;
use crate::middleware::security::RequestId;
use crate::ports::AppPorts;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{post, put};
use axum::{Extension, Json, Router};

async fn create_suggestion(
    RequireAdmin(caller): RequireAdmin,
    State(ports): State<AppPorts>,
    Extension(req_id): Extension<RequestId>,
    MasterJson(body): MasterJson<SuggestionCreate>,
) -> Response {
    let ctx = write_ctx(&ports, &caller, &req_id);
    match ports.master_data.create_suggestion(&ctx, body).await {
        Ok(saved) => (StatusCode::CREATED, Json(saved)).into_response(),
        Err(err) => err.into_response_with_request_id(&req_id.0),
    }
}

async fn update_suggestion(
    RequireAdmin(caller): RequireAdmin,
    State(ports): State<AppPorts>,
    Extension(req_id): Extension<RequestId>,
    Path(id): Path<String>,
    MasterJson(body): MasterJson<SuggestionRecord>,
) -> Response {
    if body.id != id {
        return AppError::validation_failed("Path id and body id differ.")
            .into_response_with_request_id(&req_id.0);
    }
    let ctx = write_ctx(&ports, &caller, &req_id);
    match ports.master_data.update_suggestion(&ctx, &id, body).await {
        Ok(saved) => (StatusCode::OK, Json(saved)).into_response(),
        Err(err) => err.into_response_with_request_id(&req_id.0),
    }
}

async fn delete_suggestion(
    RequireAdmin(caller): RequireAdmin,
    State(ports): State<AppPorts>,
    Extension(req_id): Extension<RequestId>,
    Path(id): Path<String>,
) -> Response {
    let ctx = write_ctx(&ports, &caller, &req_id);
    match ports.master_data.delete_suggestion(&ctx, &id).await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(err) => err.into_response_with_request_id(&req_id.0),
    }
}

pub fn routes() -> Router<AppPorts> {
    Router::new()
        .route("/v1/admin/suggestions", post(create_suggestion))
        .route(
            "/v1/admin/suggestions/{id}",
            put(update_suggestion).delete(delete_suggestion),
        )
}
