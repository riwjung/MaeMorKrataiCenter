//! Love-status writes (plan SPEC-002b-p3). Love statuses have no admin GET of their own; they
//! are read through `GET /v1/admin/reading-config`. Every write bumps the daily version in the
//! store.

use crate::error::AppError;
use crate::master_data::extract::MasterJson;
use crate::master_data::model::LoveStatusWrite;
use crate::master_data::routes::{respond, respond_no_content, write_ctx};
use crate::middleware::auth::RequireAdmin;
use crate::middleware::security::RequestId;
use crate::ports::AppPorts;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::{post, put};
use axum::{Extension, Router};

pub fn routes() -> Router<AppPorts> {
    Router::new()
        .route("/v1/admin/love-statuses", post(create_love_status))
        .route(
            "/v1/admin/love-statuses/{key}",
            put(update_love_status).delete(delete_love_status),
        )
}

async fn create_love_status(
    State(ports): State<AppPorts>,
    Extension(request_id): Extension<RequestId>,
    RequireAdmin(caller): RequireAdmin,
    MasterJson(status): MasterJson<LoveStatusWrite>,
) -> Response {
    let ctx = write_ctx(&ports, &caller, &request_id);
    let result = ports.master_data.create_love_status(&ctx, status).await;
    respond(StatusCode::CREATED, result, &request_id)
}

async fn update_love_status(
    State(ports): State<AppPorts>,
    Extension(request_id): Extension<RequestId>,
    RequireAdmin(caller): RequireAdmin,
    Path(key): Path<String>,
    MasterJson(status): MasterJson<LoveStatusWrite>,
) -> Response {
    if status.key != key {
        return AppError::validation_failed("Body key must equal the path key.")
            .into_response_with_request_id(&request_id.0);
    }
    let ctx = write_ctx(&ports, &caller, &request_id);
    let result = ports
        .master_data
        .update_love_status(&ctx, &key, status)
        .await;
    respond(StatusCode::OK, result, &request_id)
}

async fn delete_love_status(
    State(ports): State<AppPorts>,
    Extension(request_id): Extension<RequestId>,
    RequireAdmin(caller): RequireAdmin,
    Path(key): Path<String>,
) -> Response {
    let ctx = write_ctx(&ports, &caller, &request_id);
    let result = ports.master_data.delete_love_status(&ctx, &key).await;
    respond_no_content(result, &request_id)
}
