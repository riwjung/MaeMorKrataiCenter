//! `/v1/admin/card-art` (SPEC-002b-p3 adds POST, PUT and DELETE here).

use crate::master_data::model::AdminCardArtManifest;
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
    Router::new()
        .route("/v1/admin/card-art", get(get_admin_card_art))
        .merge(writes::routes())
}

pub async fn get_admin_card_art(
    RequireAdmin(_caller): RequireAdmin,
    State(ports): State<AppPorts>,
    Extension(req_id): Extension<RequestId>,
) -> Response {
    let result = ports.master_data.admin_card_art().await;
    respond(
        StatusCode::OK,
        result.map(|cards| AdminCardArtManifest { cards }),
        &req_id,
    )
}

/// Art entry writes (plan SPEC-002b-p3).
mod writes {
    use crate::error::AppError;
    use crate::master_data::extract::MasterJson;
    use crate::master_data::model::CardArtWrite;
    use crate::master_data::routes::{respond, respond_no_content, write_ctx};
    use crate::middleware::auth::RequireAdmin;
    use crate::middleware::security::RequestId;
    use crate::ports::AppPorts;
    use axum::extract::{Path, State};
    use axum::http::StatusCode;
    use axum::response::Response;
    use axum::routing::{post, put};
    use axum::{Extension, Router};

    pub(super) fn routes() -> Router<AppPorts> {
        Router::new()
            .route("/v1/admin/card-art", post(create_card_art))
            .route(
                "/v1/admin/card-art/{card_id}",
                put(update_card_art).delete(delete_card_art),
            )
    }

    async fn create_card_art(
        State(ports): State<AppPorts>,
        Extension(request_id): Extension<RequestId>,
        RequireAdmin(caller): RequireAdmin,
        MasterJson(entry): MasterJson<CardArtWrite>,
    ) -> Response {
        let ctx = write_ctx(&ports, &caller, &request_id);
        let result = ports.master_data.create_card_art(&ctx, entry).await;
        respond(StatusCode::CREATED, result, &request_id)
    }

    async fn update_card_art(
        State(ports): State<AppPorts>,
        Extension(request_id): Extension<RequestId>,
        RequireAdmin(caller): RequireAdmin,
        Path(card_id): Path<String>,
        MasterJson(entry): MasterJson<CardArtWrite>,
    ) -> Response {
        if entry.id != card_id {
            return AppError::validation_failed("Body id must equal the path card_id.")
                .into_response_with_request_id(&request_id.0);
        }
        let ctx = write_ctx(&ports, &caller, &request_id);
        let result = ports
            .master_data
            .update_card_art(&ctx, &card_id, entry)
            .await;
        respond(StatusCode::OK, result, &request_id)
    }

    async fn delete_card_art(
        State(ports): State<AppPorts>,
        Extension(request_id): Extension<RequestId>,
        RequireAdmin(caller): RequireAdmin,
        Path(card_id): Path<String>,
    ) -> Response {
        let ctx = write_ctx(&ports, &caller, &request_id);
        let result = ports.master_data.delete_card_art(&ctx, &card_id).await;
        respond_no_content(result, &request_id)
    }
}
