//! `/v1/admin/suggestions` (SPEC-002b-p2 adds the routes here).

use crate::ports::AppPorts;
use axum::Router;

pub fn routes() -> Router<AppPorts> {
    Router::new()
}
