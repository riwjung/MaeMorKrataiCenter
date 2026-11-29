//! `/v1/admin/love-statuses` (SPEC-002b-p3 adds the routes here).

use crate::ports::AppPorts;
use axum::Router;

pub fn routes() -> Router<AppPorts> {
    Router::new()
}
