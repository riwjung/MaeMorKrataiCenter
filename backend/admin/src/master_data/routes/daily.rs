//! `/v1/admin/daily-cards` and `/v1/admin/daily-metadata` (SPEC-002b-p4 adds the writes here).

use crate::error::AppError;
use crate::master_data::extract::MasterJson;
use crate::master_data::model::{DailyCardWrite, DailyMetadataWrite};
use crate::master_data::routes::{respond, write_ctx};
use crate::middleware::auth::RequireAdmin;
use crate::middleware::security::RequestId;
use crate::ports::AppPorts;
use axum::extract::rejection::PathRejection;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Extension, Json, Router};

pub fn routes() -> Router<AppPorts> {
    Router::new()
        .route("/v1/admin/daily-cards", get(get_admin_daily_cards))
        .merge(write_routes())
}

pub async fn get_admin_daily_cards(
    RequireAdmin(_caller): RequireAdmin,
    State(ports): State<AppPorts>,
    Extension(req_id): Extension<RequestId>,
) -> Response {
    respond(
        StatusCode::OK,
        ports.master_data.admin_daily().await,
        &req_id,
    )
}

// ---- Daily writes (SPEC-002b p4) ---------------------------------------------------------

fn write_routes() -> Router<AppPorts> {
    Router::new()
        .route("/v1/admin/daily-cards", post(create_daily_card))
        .route(
            "/v1/admin/daily-cards/{card_id}",
            put(update_daily_card).delete(delete_daily_card),
        )
        .route("/v1/admin/daily-metadata", put(update_daily_metadata))
}

/// A path that cannot be decoded names no entry, so it is a 404 in the error envelope.
fn path_key(path: Result<Path<String>, PathRejection>) -> Result<String, AppError> {
    path.map(|Path(key)| key)
        .map_err(|_| AppError::not_found("Daily card entry not found."))
}

async fn create_daily_card(
    State(ports): State<AppPorts>,
    Extension(req_id): Extension<RequestId>,
    RequireAdmin(caller): RequireAdmin,
    MasterJson(body): MasterJson<DailyCardWrite>,
) -> Response {
    let ctx = write_ctx(&ports, &caller, &req_id);
    match ports.master_data.create_daily_card(&ctx, body).await {
        Ok(record) => (StatusCode::CREATED, Json(record)).into_response(),
        Err(err) => err.into_response_with_request_id(&req_id.0),
    }
}

async fn update_daily_card(
    State(ports): State<AppPorts>,
    Extension(req_id): Extension<RequestId>,
    RequireAdmin(caller): RequireAdmin,
    path: Result<Path<String>, PathRejection>,
    MasterJson(body): MasterJson<DailyCardWrite>,
) -> Response {
    let key = match path_key(path) {
        Ok(key) => key,
        Err(err) => return err.into_response_with_request_id(&req_id.0),
    };
    if body.card_id != key {
        return AppError::validation_failed("card_id must equal the path key.")
            .into_response_with_request_id(&req_id.0);
    }
    let ctx = write_ctx(&ports, &caller, &req_id);
    match ports.master_data.update_daily_card(&ctx, &key, body).await {
        Ok(record) => (StatusCode::OK, Json(record)).into_response(),
        Err(err) => err.into_response_with_request_id(&req_id.0),
    }
}

async fn delete_daily_card(
    State(ports): State<AppPorts>,
    Extension(req_id): Extension<RequestId>,
    RequireAdmin(caller): RequireAdmin,
    path: Result<Path<String>, PathRejection>,
) -> Response {
    let key = match path_key(path) {
        Ok(key) => key,
        Err(err) => return err.into_response_with_request_id(&req_id.0),
    };
    let ctx = write_ctx(&ports, &caller, &req_id);
    match ports.master_data.delete_daily_card(&ctx, &key).await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(err) => err.into_response_with_request_id(&req_id.0),
    }
}

async fn update_daily_metadata(
    State(ports): State<AppPorts>,
    Extension(req_id): Extension<RequestId>,
    RequireAdmin(caller): RequireAdmin,
    MasterJson(body): MasterJson<DailyMetadataWrite>,
) -> Response {
    let ctx = write_ctx(&ports, &caller, &req_id);
    match ports.master_data.update_daily_metadata(&ctx, body).await {
        Ok(record) => (StatusCode::OK, Json(record)).into_response(),
        Err(err) => err.into_response_with_request_id(&req_id.0),
    }
}
