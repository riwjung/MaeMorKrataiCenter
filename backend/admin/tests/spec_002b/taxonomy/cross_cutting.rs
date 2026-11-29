use super::{call, call_as, find, harness, master_audits, reading_config, Harness};
use crate::common;
use axum::http::{Method, StatusCode};
use serde_json::{json, Value};
use std::sync::atomic::Ordering;

async fn post_ok(h: &Harness, path: &str, body: Value) -> Value {
    let (status, _, saved) = call(h, Method::POST, path, Some(body)).await;
    assert_eq!(status, StatusCode::CREATED, "POST {path}");
    saved
}

/// Creates one record of every taxonomy entity and returns the suggestion id.
async fn seed(h: &Harness) -> String {
    let category =
        json!({"key": "zz_cat", "label": "Play", "icon": "P", "hint": "Hint", "sort_order": 50});
    post_ok(h, "/v1/admin/categories", category).await;
    let situation = json!({"key": "zz_sit", "category": null, "label": "Job", "sort_order": 10});
    post_ok(h, "/v1/admin/situations", situation).await;
    let suggestion = json!({"category": null, "text": "Question", "sort_order": 10});
    let saved = post_ok(h, "/v1/admin/suggestions", suggestion).await;
    let position = json!({"key": "zz_pos", "label": "Before", "sort_order": 5});
    post_ok(h, "/v1/admin/positions", position).await;
    saved["id"].as_str().unwrap().to_string()
}

/// One valid write per operation (12 in total); the item paths name the records made by `seed`.
fn write_requests(sug_id: &str) -> Vec<(Method, String, Option<Value>)> {
    vec![
        (
            Method::POST,
            "/v1/admin/categories".to_string(),
            Some(
                json!({"key": "zz_new", "label": "New", "icon": "N", "hint": "Hint", "sort_order": 1}),
            ),
        ),
        (
            Method::PUT,
            "/v1/admin/categories/zz_cat".to_string(),
            Some(
                json!({"key": "zz_cat", "label": "Changed", "icon": "P", "hint": "Hint", "sort_order": 50}),
            ),
        ),
        (
            Method::DELETE,
            "/v1/admin/categories/zz_cat".to_string(),
            None,
        ),
        (
            Method::POST,
            "/v1/admin/situations".to_string(),
            Some(json!({"key": "zz_new", "category": null, "label": "New", "sort_order": 1})),
        ),
        (
            Method::PUT,
            "/v1/admin/situations/zz_sit".to_string(),
            Some(json!({"key": "zz_sit", "category": null, "label": "Changed", "sort_order": 10})),
        ),
        (
            Method::DELETE,
            "/v1/admin/situations/zz_sit".to_string(),
            None,
        ),
        (
            Method::POST,
            "/v1/admin/suggestions".to_string(),
            Some(json!({"category": null, "text": "New", "sort_order": 1})),
        ),
        (
            Method::PUT,
            format!("/v1/admin/suggestions/{sug_id}"),
            Some(json!({"id": sug_id, "category": null, "text": "Changed", "sort_order": 10})),
        ),
        (
            Method::DELETE,
            format!("/v1/admin/suggestions/{sug_id}"),
            None,
        ),
        (
            Method::POST,
            "/v1/admin/positions".to_string(),
            Some(json!({"key": "zz_new", "label": "New", "sort_order": 1})),
        ),
        (
            Method::PUT,
            "/v1/admin/positions/zz_pos".to_string(),
            Some(json!({"key": "zz_pos", "label": "Changed", "sort_order": 5})),
        ),
        (
            Method::DELETE,
            "/v1/admin/positions/zz_pos".to_string(),
            None,
        ),
    ]
}

#[test]
fn every_write_route_rejects_missing_user_and_inactive_tokens_without_changes() {
    common::block_on(async {
        let h = harness().await;
        let id = seed(&h).await;
        let user = h.app.user_token();
        let inactive = h.app.inactive_admin_token();
        let before = reading_config(&h).await;
        let audits_before = master_audits(&h).len();

        for (method, path, body) in write_requests(&id) {
            let (status, _, error) = call_as(&h, method.clone(), &path, None, body.clone()).await;
            assert_eq!(status, StatusCode::UNAUTHORIZED, "{method} {path}");
            assert_eq!(error["code"], "UNAUTHORIZED");

            let (status, _, error) =
                call_as(&h, method.clone(), &path, Some(user.as_str()), body.clone()).await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{method} {path}");
            assert_eq!(error["code"], "FORBIDDEN");

            let (status, _, error) = call_as(
                &h,
                method.clone(),
                &path,
                Some(inactive.as_str()),
                body.clone(),
            )
            .await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{method} {path}");
            assert_eq!(error["code"], "FORBIDDEN");
        }
        assert_eq!(reading_config(&h).await, before);
        assert_eq!(master_audits(&h).len(), audits_before);
    });
}

#[test]
fn unsupported_methods_on_write_paths_are_405_and_unknown_paths_are_404() {
    common::block_on(async {
        let h = harness().await;
        for collection in [
            "/v1/admin/categories",
            "/v1/admin/situations",
            "/v1/admin/suggestions",
            "/v1/admin/positions",
        ] {
            for method in [Method::GET, Method::PUT, Method::DELETE] {
                let (status, headers, error) = call(&h, method.clone(), collection, None).await;
                assert_eq!(
                    status,
                    StatusCode::METHOD_NOT_ALLOWED,
                    "{method} {collection}"
                );
                assert_eq!(error["code"], "METHOD_NOT_ALLOWED");
                common::assert_no_store(&headers);
                let allow = headers
                    .get("allow")
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("");
                assert!(allow.contains("POST"), "Allow for {collection}: {allow}");
            }
            let item = format!("{collection}/zz_item");
            for method in [Method::GET, Method::POST] {
                let (status, headers, error) = call(&h, method.clone(), &item, None).await;
                assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED, "{method} {item}");
                assert_eq!(error["code"], "METHOD_NOT_ALLOWED");
                let allow = headers
                    .get("allow")
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("");
                assert!(
                    allow.contains("PUT") && allow.contains("DELETE"),
                    "Allow for {item}: {allow}"
                );
            }
            let (status, _, error) = call(&h, Method::POST, &format!("{item}/extra"), None).await;
            assert_eq!(status, StatusCode::NOT_FOUND);
            assert_eq!(error["code"], "NOT_FOUND");
        }
    });
}

#[test]
fn an_oversized_body_is_413_and_changes_nothing() {
    common::block_on(async {
        let h = harness().await;
        let before = reading_config(&h).await;
        let body = json!({
            "key": "zz_big",
            "label": "x".repeat(65_537),
            "icon": "i",
            "hint": "h",
            "sort_order": 1
        });
        let (status, _, error) = call(&h, Method::POST, "/v1/admin/categories", Some(body)).await;
        assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
        assert_eq!(error["code"], "PAYLOAD_TOO_LARGE");
        assert_eq!(reading_config(&h).await, before);
        assert!(master_audits(&h).is_empty());
    });
}

#[test]
fn scenario_25_a_failed_audit_insert_or_an_outage_is_503_and_changes_nothing_for_every_write() {
    common::block_on(async {
        let h = harness().await;
        let id = seed(&h).await;
        let before = reading_config(&h).await;
        let audits_before = master_audits(&h).len();

        h.store.master_data.fail_audit.store(true, Ordering::SeqCst);
        for (method, path, body) in write_requests(&id) {
            let (status, headers, error) = call(&h, method.clone(), &path, body).await;
            assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{method} {path}");
            assert_eq!(error["code"], "SERVICE_UNAVAILABLE");
            common::assert_no_store(&headers);
        }
        h.store
            .master_data
            .fail_audit
            .store(false, Ordering::SeqCst);
        assert_eq!(reading_config(&h).await, before);
        assert_eq!(master_audits(&h).len(), audits_before);

        h.store.master_data.db_down.store(true, Ordering::SeqCst);
        for (method, path, body) in write_requests(&id) {
            let (status, _, error) = call(&h, method.clone(), &path, body).await;
            assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{method} {path}");
            assert_eq!(error["code"], "SERVICE_UNAVAILABLE");
        }
        h.store.master_data.db_down.store(false, Ordering::SeqCst);
        assert_eq!(reading_config(&h).await, before);
        assert_eq!(master_audits(&h).len(), audits_before);
    });
}

#[test]
fn records_read_from_the_admin_get_can_be_put_back_unchanged_for_every_taxonomy_entity() {
    common::block_on(async {
        let h = harness().await;
        let id = seed(&h).await;
        let config = reading_config(&h).await;
        let targets = [
            (
                "categories",
                "key",
                "zz_cat".to_string(),
                "/v1/admin/categories/zz_cat".to_string(),
            ),
            (
                "situations",
                "key",
                "zz_sit".to_string(),
                "/v1/admin/situations/zz_sit".to_string(),
            ),
            (
                "suggestions",
                "id",
                id.clone(),
                format!("/v1/admin/suggestions/{id}"),
            ),
            (
                "positions",
                "key",
                "zz_pos".to_string(),
                "/v1/admin/positions/zz_pos".to_string(),
            ),
        ];
        let audits_before = master_audits(&h).len();
        for (list, field, value, path) in &targets {
            let record = find(&config[*list], field, value).unwrap().clone();
            let (status, _, body) = call(&h, Method::PUT, path, Some(record.clone())).await;
            assert_eq!(status, StatusCode::OK, "PUT {path}");
            assert_eq!(body, record);
        }
        assert_eq!(reading_config(&h).await, config);
        let audits = master_audits(&h);
        assert_eq!(audits.len(), audits_before + 4);
        for audit in &audits[audits_before..] {
            assert!(
                audit.metadata_json.ends_with(r#""changed_fields":[]}"#),
                "metadata: {}",
                audit.metadata_json
            );
        }
    });
}
