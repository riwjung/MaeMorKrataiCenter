//! `/v1/admin/card-art` (SPEC-002b-p3 adds POST, PUT and DELETE here).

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
    Router::new().route("/v1/admin/card-art", get(get_admin_card_art))
}

pub async fn get_admin_card_art(
    RequireAdmin(_caller): RequireAdmin,
    State(ports): State<AppPorts>,
    Extension(req_id): Extension<RequestId>,
) -> Response {
    respond(
        StatusCode::OK,
        ports.master_data.admin_card_art().await,
        &req_id,
    )
}
