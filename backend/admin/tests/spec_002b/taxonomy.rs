//! Taxonomy scenarios (SPEC-002b p2): categories, situations, suggestions and positions through
//! `build_router` on the memory adapters. The wrappers below adapt p1's synchronous `TestApp`
//! (`common::app()`) to the async style of the tests, so a p1 signature change is fixed here only.

mod categories;
mod cross_cutting;
mod positions;
mod situations;
mod suggestions;

use crate::common::{self, TestApp};
use axum::http::{HeaderMap, Method, StatusCode};
use backend_admin::adapters::memory::MemoryStore;
use backend_admin::ports::AuditEventInput;
use serde_json::Value;
use std::sync::Arc;

pub struct Harness {
    pub app: TestApp,
    pub store: Arc<MemoryStore>,
    pub token: String,
}

pub async fn harness() -> Harness {
    let app = common::app();
    let store = app.store.clone();
    let token = app.admin_token();
    Harness { app, store, token }
}

/// Sends a request with an explicit token (`None` sends no `Authorization` header).
pub async fn call_as(
    h: &Harness,
    method: Method,
    path: &str,
    token: Option<&str>,
    body: Option<Value>,
) -> (StatusCode, HeaderMap, Value) {
    h.app
        .send(method, path, token, body.map(|value| value.to_string()))
}

/// Sends a request with the admin token of the harness.
pub async fn call(
    h: &Harness,
    method: Method,
    path: &str,
    body: Option<Value>,
) -> (StatusCode, HeaderMap, Value) {
    call_as(h, method, path, Some(h.token.as_str()), body).await
}

/// The audit rows written by master-data writes, in insertion order.
pub fn master_audits(h: &Harness) -> Vec<AuditEventInput> {
    h.store
        .audit_events
        .lock()
        .unwrap()
        .iter()
        .filter(|e| e.event_type.starts_with("master_data."))
        .cloned()
        .collect()
}

pub async fn reading_config(h: &Harness) -> Value {
    let (status, _, body) = call(h, Method::GET, "/v1/admin/reading-config", None).await;
    assert_eq!(status, StatusCode::OK);
    body
}

/// The first element of a JSON array whose `field` equals `value`.
pub fn find<'a>(list: &'a Value, field: &str, value: &str) -> Option<&'a Value> {
    list.as_array()?.iter().find(|item| item[field] == value)
}
