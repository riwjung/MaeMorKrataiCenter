//! `/v1/admin/daily-cards` and `/v1/admin/daily-metadata` (SPEC-002b-p4 adds the writes here).

use crate::master_data::routes::respond;
use crate::middleware::auth::RequireAdmin;
use crate::middleware::security::RequestId;
use crate::ports::AppPorts;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};

pub fn routes() -> Router<AppPorts> {
    Router::new().route("/v1/admin/daily-cards", get(get_admin_daily_cards))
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
