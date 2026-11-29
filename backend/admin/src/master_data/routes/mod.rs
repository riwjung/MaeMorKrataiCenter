//! Master-data routes. Each entity file returns one `Router<AppPorts>` that `routes()` merges;
//! the entity plans add their write routes in their own file only. Every handler takes
//! `RequireAdmin` first, so 401/403 come before body parsing (400) and the store. Handlers
//! never set `Cache-Control`: the security middleware adds `no-store` to every response.
//! Status codes: GET 200, POST 201, PUT 200, DELETE 204 with an empty body.

pub mod card_art;
pub mod cards;
pub mod categories;
pub mod daily;
pub mod love_statuses;
pub mod positions;
pub mod situations;
pub mod suggestions;

use crate::error::AppError;
use crate::master_data::write::WriteCtx;
use crate::middleware::auth::{AuthenticatedCaller, RequireAdmin};
use crate::middleware::security::RequestId;
use crate::ports::AppPorts;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Extension, Json, Router};
use serde::Serialize;

pub fn routes() -> Router<AppPorts> {
    Router::new()
        .route("/v1/admin/reading-config", get(get_admin_reading_config))
        .merge(cards::routes())
        .merge(card_art::routes())
        .merge(daily::routes())
        .merge(categories::routes())
        .merge(situations::routes())
        .merge(suggestions::routes())
        .merge(positions::routes())
        .merge(love_statuses::routes())
}

/// The write context of one request: actor from the verified token, Bangkok date from the
/// `Clock` port.
pub fn write_ctx(ports: &AppPorts, caller: &AuthenticatedCaller, req_id: &RequestId) -> WriteCtx {
    WriteCtx::new(
        caller.user.id.clone(),
        req_id.0.clone(),
        ports.clock.now_secs(),
    )
}

/// `status` with the JSON body on success, the error envelope otherwise.
pub fn respond<T: Serialize>(
    status: StatusCode,
    result: Result<T, AppError>,
    req_id: &RequestId,
) -> Response {
    match result {
        Ok(body) => (status, Json(body)).into_response(),
        Err(err) => err.into_response_with_request_id(&req_id.0),
    }
}

/// 204 with an empty body on success (DELETE), the error envelope otherwise.
pub fn respond_no_content(result: Result<(), AppError>, req_id: &RequestId) -> Response {
    match result {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(err) => err.into_response_with_request_id(&req_id.0),
    }
}

pub async fn get_admin_reading_config(
    RequireAdmin(_caller): RequireAdmin,
    State(ports): State<AppPorts>,
    Extension(req_id): Extension<RequestId>,
) -> Response {
    respond(
        StatusCode::OK,
        ports.master_data.admin_reading_config().await,
        &req_id,
    )
}
