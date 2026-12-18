//! Owner routes over saved customer readings (SPEC-003c p5): the recent-readings list and the
//! single-reading trace view. Both take `RequireOwner` first, so 401 and 403 come before query
//! parsing and the store. The security middleware adds `Cache-Control: no-store`.

use crate::error::AppError;
use crate::knowledge::cursor::{decode_cursor, encode_cursor};
use crate::knowledge::reading_model::{valid_reading_id, ReadingFilter, ReadingSummary};
use crate::knowledge::reading_sql::READING_NOT_FOUND;
use crate::master_data::routes::{respond, write_ctx};
use crate::middleware::auth::RequireOwner;
use crate::middleware::security::RequestId;
use crate::ports::AppPorts;
use axum::extract::{Path, RawQuery, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};
use serde::Serialize;

pub fn routes() -> Router<AppPorts> {
    Router::new()
        .route("/v1/admin/ai-quota", get(ai_quota))
        .route("/v1/admin/readings", get(list_readings))
        .route("/v1/admin/readings/{id}", get(open_reading))
}

async fn ai_quota(
    RequireOwner(_caller): RequireOwner,
    State(ports): State<AppPorts>,
    Extension(req_id): Extension<RequestId>,
) -> Response {
    respond(StatusCode::OK, ports.readings.quota().await, &req_id)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListQuery {
    pub filter: ReadingFilter,
    pub cursor: Option<String>,
}

/// Parses `needs_owner=true|false` and `cursor=<token>`, each at most once. Any other name,
/// a repeated name, an empty cursor or another `needs_owner` value is `400 VALIDATION_FAILED`.
pub fn parse_list_query(raw: Option<&str>) -> Result<ListQuery, AppError> {
    let mut needs_owner = None;
    let mut cursor = None;
    for pair in raw.unwrap_or("").split('&').filter(|pair| !pair.is_empty()) {
        let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
        match name {
            "needs_owner" if needs_owner.is_none() => {
                needs_owner = Some(match value {
                    "true" => true,
                    "false" => false,
                    _ => {
                        return Err(AppError::validation_failed(
                            "Query parameter needs_owner must be true or false.",
                        ))
                    }
                });
            }
            "cursor" if cursor.is_none() && !value.is_empty() => {
                cursor = Some(value.to_string());
            }
            _ => {
                return Err(AppError::validation_failed(
                    "Query parameters allowed: needs_owner and cursor, each once.",
                ))
            }
        }
    }
    Ok(ListQuery {
        filter: ReadingFilter {
            needs_owner_only: needs_owner.unwrap_or(false),
        },
        cursor,
    })
}

#[derive(Debug, Serialize)]
pub struct ReadingListBody {
    pub readings: Vec<ReadingSummary>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
}

async fn list_body(ports: &AppPorts, raw: Option<&str>) -> Result<ReadingListBody, AppError> {
    let query = parse_list_query(raw)?;
    let secret = ports.secrets.key_encryption_key()?;
    let cursor = query
        .cursor
        .as_deref()
        .map(|token| decode_cursor(&secret, query.filter, token))
        .transpose()?;
    let page = ports.readings.list_readings(query.filter, cursor).await?;
    let next_cursor = page
        .next
        .as_ref()
        .map(|next| encode_cursor(&secret, query.filter, next))
        .transpose()?;
    Ok(ReadingListBody {
        readings: page.readings,
        next_cursor,
    })
}

async fn list_readings(
    RequireOwner(_caller): RequireOwner,
    State(ports): State<AppPorts>,
    Extension(req_id): Extension<RequestId>,
    RawQuery(raw): RawQuery,
) -> Response {
    respond(
        StatusCode::OK,
        list_body(&ports, raw.as_deref()).await,
        &req_id,
    )
}

async fn open_reading(
    RequireOwner(caller): RequireOwner,
    State(ports): State<AppPorts>,
    Extension(req_id): Extension<RequestId>,
    Path(id): Path<String>,
) -> Response {
    if !valid_reading_id(&id) {
        return AppError::not_found(READING_NOT_FOUND).into_response_with_request_id(&req_id.0);
    }
    let ctx = write_ctx(&ports, &caller, &req_id);
    respond(
        StatusCode::OK,
        ports.readings.open_reading_trace(&ctx, &id).await,
        &req_id,
    )
}
