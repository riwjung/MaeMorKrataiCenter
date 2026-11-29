//! `/v1/admin/cards` (SPEC-002b-p3 adds POST, PUT and DELETE here).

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
        .route("/v1/admin/cards", get(get_admin_cards))
        .merge(writes::routes())
}

pub async fn get_admin_cards(
    RequireAdmin(_caller): RequireAdmin,
    State(ports): State<AppPorts>,
    Extension(req_id): Extension<RequestId>,
) -> Response {
    respond(
        StatusCode::OK,
        ports.master_data.admin_cards().await,
        &req_id,
    )
}

/// Card writes (plan SPEC-002b-p3). Also holds the helpers the card-art and love-status route
/// files reuse.
mod writes {
    use crate::error::AppError;
    use crate::master_data::extract::MasterJson;
    use crate::master_data::model::CardWrite;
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
            .route("/v1/admin/cards", post(create_card))
            .route(
                "/v1/admin/cards/{card_id}",
                put(update_card).delete(delete_card),
            )
    }

    async fn create_card(
        State(ports): State<AppPorts>,
        Extension(request_id): Extension<RequestId>,
        RequireAdmin(caller): RequireAdmin,
        MasterJson(card): MasterJson<CardWrite>,
    ) -> Response {
        let ctx = write_ctx(&ports, &caller, &request_id);
        let result = ports.master_data.create_card(&ctx, card).await;
        respond(StatusCode::CREATED, result, &request_id)
    }

    async fn update_card(
        State(ports): State<AppPorts>,
        Extension(request_id): Extension<RequestId>,
        RequireAdmin(caller): RequireAdmin,
        Path(card_id): Path<String>,
        MasterJson(card): MasterJson<CardWrite>,
    ) -> Response {
        if card.id != card_id {
            return AppError::validation_failed("Body id must equal the path card_id.")
                .into_response_with_request_id(&request_id.0);
        }
        let ctx = write_ctx(&ports, &caller, &request_id);
        let result = ports.master_data.update_card(&ctx, &card_id, card).await;
        respond(StatusCode::OK, result, &request_id)
    }

    async fn delete_card(
        State(ports): State<AppPorts>,
        Extension(request_id): Extension<RequestId>,
        RequireAdmin(caller): RequireAdmin,
        Path(card_id): Path<String>,
    ) -> Response {
        let ctx = write_ctx(&ports, &caller, &request_id);
        let result = ports.master_data.delete_card(&ctx, &card_id).await;
        respond_no_content(result, &request_id)
    }
}
