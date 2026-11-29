//! `/v1/admin/positions` (SPEC-002b-p2 adds the routes here).

use crate::ports::AppPorts;
use axum::Router;

pub fn routes() -> Router<AppPorts> {
    Router::new()
}
