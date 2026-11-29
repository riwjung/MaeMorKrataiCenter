use super::{call, find, harness, master_audits, reading_config, Harness};
use crate::common;
use axum::http::{Method, StatusCode};
use serde_json::{json, Value};

fn is_uuid_v4(id: &str) -> bool {
    let bytes = id.as_bytes();
    bytes.len() == 36 && [8, 13, 18, 23].iter().all(|&i| bytes[i] == b'-') && bytes[14] == b'4'
}

fn create_body(category: Value) -> Value {
    json!({"category": category, "text": "A question", "sort_order": 10})
}

async fn create(h: &Harness, category: Value) -> Value {
    let (status, _, saved) = call(
        h,
        Method::POST,
        "/v1/admin/suggestions",
        Some(create_body(category)),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    saved
}

#[test]
fn create_assigns_a_uuid_v4_returns_201_and_audits() {
    common::block_on(async {
        let h = harness().await;
        let (status, headers, saved) = call(
            &h,
            Method::POST,
            "/v1/admin/suggestions",
            Some(create_body(Value::Null)),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED);
        common::assert_no_store(&headers);
        let id = saved["id"].as_str().unwrap().to_string();
        assert!(is_uuid_v4(&id), "id: {id}");
        assert_eq!(saved["text"], "A question");
        assert_eq!(saved["category"], Value::Null);

        let audits = master_audits(&h);
        assert_eq!(audits.len(), 1);
        assert_eq!(audits[0].event_type, "master_data.suggestion.create");
        assert_eq!(audits[0].target_id.as_deref(), Some(id.as_str()));
        assert_eq!(
            audits[0].metadata_json,
            format!(
                r#"{{"entity":"suggestion","key":"{id}","action":"create","changed_fields":["category","sort_order","text"]}}"#
            )
        );
        let config = reading_config(&h).await;
        assert_eq!(find(&config["suggestions"], "id", &id), Some(&saved));
    });
}

#[test]
fn two_creates_get_different_ids() {
    common::block_on(async {
        let h = harness().await;
        let first = create(&h, Value::Null).await;
        let second = create(&h, Value::Null).await;
        assert_ne!(first["id"], second["id"]);
    });
}

#[test]
fn create_with_an_id_in_the_body_is_400() {
    common::block_on(async {
        let h = harness().await;
        let before = reading_config(&h).await;
        let mut body = create_body(Value::Null);
        body["id"] = json!("mine-1");
        let (status, _, error) = call(&h, Method::POST, "/v1/admin/suggestions", Some(body)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(error["code"], "VALIDATION_FAILED");
        assert_eq!(reading_config(&h).await, before);
        assert!(master_audits(&h).is_empty());
    });
}

#[test]
fn create_with_an_unknown_category_is_400_invalid_reference() {
    common::block_on(async {
        let h = harness().await;
        let before = reading_config(&h).await;
        let (status, _, error) = call(
            &h,
            Method::POST,
            "/v1/admin/suggestions",
            Some(create_body(json!("zz_nope"))),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(error["code"], "INVALID_REFERENCE");
        assert_eq!(reading_config(&h).await, before);
        assert!(master_audits(&h).is_empty());
    });
}

#[test]
fn create_with_invalid_text_is_400() {
    common::block_on(async {
        let h = harness().await;
        for text in ["", "   ", "a\u{0007}b"] {
            let body = json!({"category": null, "text": text, "sort_order": 1});
            let (status, _, error) =
                call(&h, Method::POST, "/v1/admin/suggestions", Some(body)).await;
            assert_eq!(status, StatusCode::BAD_REQUEST);
            assert_eq!(error["code"], "VALIDATION_FAILED");
        }
        let long = json!({"category": null, "text": "x".repeat(201), "sort_order": 1});
        let (status, _, _) = call(&h, Method::POST, "/v1/admin/suggestions", Some(long)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert!(master_audits(&h).is_empty());
    });
}

#[test]
fn put_changes_the_text_and_audits_only_that_field() {
    common::block_on(async {
        let h = harness().await;
        let saved = create(&h, Value::Null).await;
        let id = saved["id"].as_str().unwrap().to_string();
        let mut changed = saved.clone();
        changed["text"] = json!("Another question");
        let (status, _, body) = call(
            &h,
            Method::PUT,
            &format!("/v1/admin/suggestions/{id}"),
            Some(changed.clone()),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body, changed);
        assert_eq!(
            master_audits(&h).last().unwrap().metadata_json,
            format!(
                r#"{{"entity":"suggestion","key":"{id}","action":"update","changed_fields":["text"]}}"#
            )
        );
    });
}

#[test]
fn scenario_26_put_back_of_a_read_suggestion_is_unchanged_and_audited_with_no_fields() {
    common::block_on(async {
        let h = harness().await;
        let saved = create(&h, Value::Null).await;
        let id = saved["id"].as_str().unwrap().to_string();
        let config = reading_config(&h).await;
        let record = find(&config["suggestions"], "id", &id).unwrap().clone();
        let (status, _, body) = call(
            &h,
            Method::PUT,
            &format!("/v1/admin/suggestions/{id}"),
            Some(record.clone()),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body, record);
        assert_eq!(reading_config(&h).await, config);
        assert_eq!(
            master_audits(&h).last().unwrap().metadata_json,
            format!(
                r#"{{"entity":"suggestion","key":"{id}","action":"update","changed_fields":[]}}"#
            )
        );
    });
}

#[test]
fn put_with_a_body_id_that_differs_from_the_path_is_400() {
    common::block_on(async {
        let h = harness().await;
        let saved = create(&h, Value::Null).await;
        let id = saved["id"].as_str().unwrap().to_string();
        let before = reading_config(&h).await;
        let mut other = saved.clone();
        other["id"] = json!("someone-else");
        let (status, _, error) = call(
            &h,
            Method::PUT,
            &format!("/v1/admin/suggestions/{id}"),
            Some(other),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(error["code"], "VALIDATION_FAILED");
        assert_eq!(reading_config(&h).await, before);
    });
}

#[test]
fn put_to_an_unknown_id_is_404() {
    common::block_on(async {
        let h = harness().await;
        let body = json!({"id": "zz-nope", "category": null, "text": "Q", "sort_order": 1});
        let (status, _, error) =
            call(&h, Method::PUT, "/v1/admin/suggestions/zz-nope", Some(body)).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(error["code"], "NOT_FOUND");
        assert!(master_audits(&h).is_empty());
    });
}

#[test]
fn put_to_an_unknown_category_is_400_invalid_reference_and_unchanged() {
    common::block_on(async {
        let h = harness().await;
        let saved = create(&h, Value::Null).await;
        let id = saved["id"].as_str().unwrap().to_string();
        let before = reading_config(&h).await;
        let audits_before = master_audits(&h).len();
        let mut moved = saved.clone();
        moved["category"] = json!("zz_nope");
        let (status, _, error) = call(
            &h,
            Method::PUT,
            &format!("/v1/admin/suggestions/{id}"),
            Some(moved),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(error["code"], "INVALID_REFERENCE");
        assert_eq!(reading_config(&h).await, before);
        assert_eq!(master_audits(&h).len(), audits_before);
    });
}

#[test]
fn delete_returns_204_audits_and_removes_the_record() {
    common::block_on(async {
        let h = harness().await;
        let saved = create(&h, Value::Null).await;
        let id = saved["id"].as_str().unwrap().to_string();
        let (status, headers, _) = call(
            &h,
            Method::DELETE,
            &format!("/v1/admin/suggestions/{id}"),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        common::assert_no_store(&headers);
        let audits = master_audits(&h);
        let last = audits.last().unwrap();
        assert_eq!(last.event_type, "master_data.suggestion.delete");
        assert_eq!(last.target_id.as_deref(), Some(id.as_str()));
        let config = reading_config(&h).await;
        assert!(find(&config["suggestions"], "id", &id).is_none());
    });
}

#[test]
fn delete_of_an_unknown_id_is_404_and_writes_nothing() {
    common::block_on(async {
        let h = harness().await;
        let (status, _, error) =
            call(&h, Method::DELETE, "/v1/admin/suggestions/zz-nope", None).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(error["code"], "NOT_FOUND");
        assert!(master_audits(&h).is_empty());
    });
}
