use super::{call, find, harness, master_audits, reading_config, Harness};
use crate::common;
use axum::http::{Method, StatusCode};
use serde_json::{json, Value};

fn category(key: &str) -> Value {
    json!({"key": key, "label": "Play", "icon": "P", "hint": "Hint", "sort_order": 50})
}

async fn post_ok(h: &Harness, path: &str, body: Value) -> Value {
    let (status, _, saved) = call(h, Method::POST, path, Some(body)).await;
    assert_eq!(status, StatusCode::CREATED, "POST {path}");
    saved
}

#[test]
fn create_returns_201_audits_and_is_no_store() {
    common::block_on(async {
        let h = harness().await;
        let (status, headers, body) = call(
            &h,
            Method::POST,
            "/v1/admin/categories",
            Some(category("zz_cat")),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED);
        common::assert_no_store(&headers);
        assert_eq!(body, category("zz_cat"));

        let audits = master_audits(&h);
        assert_eq!(audits.len(), 1);
        assert_eq!(audits[0].event_type, "master_data.category.create");
        assert_eq!(audits[0].target_id.as_deref(), Some("zz_cat"));
        assert!(audits[0].actor_user_id.is_some());
        assert_eq!(
            audits[0].metadata_json,
            r#"{"entity":"category","key":"zz_cat","action":"create","changed_fields":["hint","icon","key","label","sort_order"]}"#
        );
        let config = reading_config(&h).await;
        assert!(find(&config["categories"], "key", "zz_cat").is_some());
    });
}

#[test]
fn create_with_an_existing_key_is_409_and_changes_nothing() {
    common::block_on(async {
        let h = harness().await;
        call(
            &h,
            Method::POST,
            "/v1/admin/categories",
            Some(category("zz_cat")),
        )
        .await;
        let before = reading_config(&h).await;
        let audits_before = master_audits(&h).len();

        let mut other = category("zz_cat");
        other["label"] = json!("Changed");
        let (status, _, body) = call(&h, Method::POST, "/v1/admin/categories", Some(other)).await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(body["code"], "CONFLICT");
        assert_eq!(reading_config(&h).await, before);
        assert_eq!(master_audits(&h).len(), audits_before);
    });
}

#[test]
fn invalid_payloads_are_400_and_change_nothing() {
    common::block_on(async {
        let h = harness().await;
        let before = reading_config(&h).await;
        let cases = vec![
            json!({"key": "zz_bad", "label": "", "icon": "i", "hint": "h", "sort_order": 1}),
            json!({"key": "zz_bad", "label": "   ", "icon": "i", "hint": "h", "sort_order": 1}),
            json!({"key": "zz_bad", "label": "x".repeat(201), "icon": "i", "hint": "h", "sort_order": 1}),
            json!({"key": "zz_bad", "label": "a\u{0007}b", "icon": "i", "hint": "h", "sort_order": 1}),
            json!({"key": "zz_bad", "label": "ok", "icon": "i", "hint": "h", "sort_order": 10001}),
            json!({"key": "zz_bad", "label": "ok", "icon": "i", "hint": "h", "sort_order": "1"}),
            json!({"key": "zz_bad", "label": "ok", "icon": "i", "hint": "h"}),
            json!({"key": "zz_bad", "label": "ok", "icon": "i", "hint": "h", "sort_order": 1, "extra": 1}),
            json!({"key": "Bad-Key", "label": "ok", "icon": "i", "hint": "h", "sort_order": 1}),
        ];
        for case in cases {
            let (status, _, body) =
                call(&h, Method::POST, "/v1/admin/categories", Some(case.clone())).await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "payload: {case}");
            assert_eq!(body["code"], "VALIDATION_FAILED", "payload: {case}");
        }
        assert_eq!(reading_config(&h).await, before);
        assert!(master_audits(&h).is_empty());
    });
}

#[test]
fn put_updates_the_record_and_audits_only_changed_fields() {
    common::block_on(async {
        let h = harness().await;
        call(
            &h,
            Method::POST,
            "/v1/admin/categories",
            Some(category("zz_cat")),
        )
        .await;
        let mut changed = category("zz_cat");
        changed["label"] = json!("Renamed");
        changed["sort_order"] = json!(60);
        let (status, headers, body) = call(
            &h,
            Method::PUT,
            "/v1/admin/categories/zz_cat",
            Some(changed.clone()),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        common::assert_no_store(&headers);
        assert_eq!(body, changed);

        let config = reading_config(&h).await;
        assert_eq!(find(&config["categories"], "key", "zz_cat"), Some(&changed));
        let audits = master_audits(&h);
        let last = audits.last().unwrap();
        assert_eq!(last.event_type, "master_data.category.update");
        assert_eq!(last.target_id.as_deref(), Some("zz_cat"));
        assert_eq!(
            last.metadata_json,
            r#"{"entity":"category","key":"zz_cat","action":"update","changed_fields":["label","sort_order"]}"#
        );
    });
}

#[test]
fn scenario_26_put_back_of_a_read_category_is_unchanged_and_audited_with_no_fields() {
    common::block_on(async {
        let h = harness().await;
        call(
            &h,
            Method::POST,
            "/v1/admin/categories",
            Some(category("zz_cat")),
        )
        .await;
        let config = reading_config(&h).await;
        let record = find(&config["categories"], "key", "zz_cat")
            .unwrap()
            .clone();

        let (status, _, body) = call(
            &h,
            Method::PUT,
            "/v1/admin/categories/zz_cat",
            Some(record.clone()),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body, record);
        assert_eq!(reading_config(&h).await, config);
        let audits = master_audits(&h);
        assert_eq!(
            audits.last().unwrap().metadata_json,
            r#"{"entity":"category","key":"zz_cat","action":"update","changed_fields":[]}"#
        );
    });
}

#[test]
fn scenario_16_put_with_another_category_key_is_400_and_the_old_key_stays() {
    common::block_on(async {
        let h = harness().await;
        call(
            &h,
            Method::POST,
            "/v1/admin/categories",
            Some(category("zz_work")),
        )
        .await;
        let before = reading_config(&h).await;

        let (status, _, body) = call(
            &h,
            Method::PUT,
            "/v1/admin/categories/zz_work",
            Some(category("zz_career")),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body["code"], "VALIDATION_FAILED");
        let config = reading_config(&h).await;
        assert_eq!(config, before);
        assert!(find(&config["categories"], "key", "zz_work").is_some());
        assert!(find(&config["categories"], "key", "zz_career").is_none());
    });
}

#[test]
fn scenario_18_put_to_an_unknown_category_is_404_and_writes_nothing() {
    common::block_on(async {
        let h = harness().await;
        let before = reading_config(&h).await;
        let (status, _, body) = call(
            &h,
            Method::PUT,
            "/v1/admin/categories/zz_nope",
            Some(category("zz_nope")),
        )
        .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(body["code"], "NOT_FOUND");
        assert_eq!(reading_config(&h).await, before);
        assert!(master_audits(&h).is_empty());
    });
}

#[test]
fn scenario_21_delete_work_moves_items_to_uncategorized_and_audits_each_moved_item() {
    common::block_on(async {
        let h = harness().await;
        post_ok(&h, "/v1/admin/categories", category("zz_work")).await;
        post_ok(&h, "/v1/admin/categories", category("zz_keep")).await;
        for (key, order) in [("zz_s1", 30), ("zz_s2", 10), ("zz_s3", 20)] {
            let body =
                json!({"key": key, "category": "zz_work", "label": "Job", "sort_order": order});
            post_ok(&h, "/v1/admin/situations", body).await;
        }
        let kept =
            json!({"key": "zz_kept", "category": "zz_keep", "label": "Job", "sort_order": 10});
        post_ok(&h, "/v1/admin/situations", kept).await;
        let mut suggestion_ids = Vec::new();
        for order in [30, 10, 20] {
            let body = json!({"category": "zz_work", "text": "Q", "sort_order": order});
            let saved = post_ok(&h, "/v1/admin/suggestions", body).await;
            suggestion_ids.push((order, saved["id"].as_str().unwrap().to_string()));
        }
        suggestion_ids.sort();
        let audits_before = master_audits(&h).len();

        let (status, headers, _) =
            call(&h, Method::DELETE, "/v1/admin/categories/zz_work", None).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        common::assert_no_store(&headers);

        let config = reading_config(&h).await;
        assert!(find(&config["categories"], "key", "zz_work").is_none());
        for key in ["zz_s1", "zz_s2", "zz_s3"] {
            let moved = find(&config["situations"], "key", key).unwrap();
            assert_eq!(moved["category"], Value::Null);
        }
        let untouched = find(&config["situations"], "key", "zz_kept").unwrap();
        assert_eq!(untouched["category"], "zz_keep");
        for (_, id) in &suggestion_ids {
            let moved = find(&config["suggestions"], "id", id).unwrap();
            assert_eq!(moved["category"], Value::Null);
        }

        let audits = master_audits(&h);
        let written: Vec<(String, String)> = audits[audits_before..]
            .iter()
            .map(|e| (e.event_type.clone(), e.target_id.clone().unwrap()))
            .collect();
        let mut expected: Vec<(String, String)> = ["zz_s2", "zz_s3", "zz_s1"]
            .iter()
            .map(|key| ("master_data.situation.update".to_string(), key.to_string()))
            .collect();
        expected.extend(
            suggestion_ids
                .iter()
                .map(|(_, id)| ("master_data.suggestion.update".to_string(), id.clone())),
        );
        expected.push((
            "master_data.category.delete".to_string(),
            "zz_work".to_string(),
        ));
        assert_eq!(written, expected);
        assert_eq!(
            audits[audits_before].metadata_json,
            r#"{"entity":"situation","key":"zz_s2","action":"update","changed_fields":["category"]}"#
        );
        assert_eq!(
            audits.last().unwrap().metadata_json,
            r#"{"entity":"category","key":"zz_work","action":"delete","changed_fields":[]}"#
        );
    });
}

#[test]
fn delete_of_a_category_without_items_writes_one_audit_row() {
    common::block_on(async {
        let h = harness().await;
        post_ok(&h, "/v1/admin/categories", category("zz_cat")).await;
        let audits_before = master_audits(&h).len();
        let (status, _, _) = call(&h, Method::DELETE, "/v1/admin/categories/zz_cat", None).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        let audits = master_audits(&h);
        assert_eq!(audits.len(), audits_before + 1);
        assert_eq!(
            audits[audits_before].event_type,
            "master_data.category.delete"
        );
    });
}

#[test]
fn scenario_18_delete_of_an_unknown_category_is_404_and_writes_nothing() {
    common::block_on(async {
        let h = harness().await;
        let before = reading_config(&h).await;
        let (status, _, body) =
            call(&h, Method::DELETE, "/v1/admin/categories/zz_nope", None).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(body["code"], "NOT_FOUND");
        assert_eq!(reading_config(&h).await, before);
        assert!(master_audits(&h).is_empty());
    });
}
