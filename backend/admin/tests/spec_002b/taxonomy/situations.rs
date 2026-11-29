use super::{call, find, harness, master_audits, reading_config, Harness};
use crate::common;
use axum::http::{Method, StatusCode};
use serde_json::{json, Value};

fn situation(key: &str, category: Value) -> Value {
    json!({"key": key, "category": category, "label": "Job", "sort_order": 10})
}

async fn seed_category(h: &Harness, key: &str) {
    let body = json!({"key": key, "label": "Play", "icon": "P", "hint": "Hint", "sort_order": 50});
    let (status, _, _) = call(h, Method::POST, "/v1/admin/categories", Some(body)).await;
    assert_eq!(status, StatusCode::CREATED);
}

#[test]
fn create_returns_201_and_audits_every_field() {
    common::block_on(async {
        let h = harness().await;
        seed_category(&h, "zz_cat").await;
        let body = situation("zz_sit", json!("zz_cat"));
        let (status, headers, saved) =
            call(&h, Method::POST, "/v1/admin/situations", Some(body.clone())).await;
        assert_eq!(status, StatusCode::CREATED);
        common::assert_no_store(&headers);
        assert_eq!(saved, body);

        let audits = master_audits(&h);
        let last = audits.last().unwrap();
        assert_eq!(last.event_type, "master_data.situation.create");
        assert_eq!(last.target_id.as_deref(), Some("zz_sit"));
        assert_eq!(
            last.metadata_json,
            r#"{"entity":"situation","key":"zz_sit","action":"create","changed_fields":["category","key","label","sort_order"]}"#
        );
        let config = reading_config(&h).await;
        assert_eq!(find(&config["situations"], "key", "zz_sit"), Some(&body));
    });
}

#[test]
fn create_with_a_null_category_is_allowed() {
    common::block_on(async {
        let h = harness().await;
        let body = situation("zz_sit", Value::Null);
        let (status, _, saved) =
            call(&h, Method::POST, "/v1/admin/situations", Some(body.clone())).await;
        assert_eq!(status, StatusCode::CREATED);
        assert_eq!(saved, body);
    });
}

#[test]
fn scenario_15_situation_with_category_love_is_400_and_changes_nothing() {
    common::block_on(async {
        let h = harness().await;
        let before = reading_config(&h).await;
        let (status, _, body) = call(
            &h,
            Method::POST,
            "/v1/admin/situations",
            Some(situation("zz_sit", json!("love"))),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body["code"], "VALIDATION_FAILED");
        assert_eq!(reading_config(&h).await, before);
        assert!(master_audits(&h).is_empty());
    });
}

#[test]
fn scenario_14_situation_with_an_unknown_category_is_400_invalid_reference() {
    common::block_on(async {
        let h = harness().await;
        let before = reading_config(&h).await;
        let (status, _, body) = call(
            &h,
            Method::POST,
            "/v1/admin/situations",
            Some(situation("zz_sit", json!("zz_nope"))),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body["code"], "INVALID_REFERENCE");
        assert_eq!(reading_config(&h).await, before);
        assert!(master_audits(&h).is_empty());
    });
}

#[test]
fn create_with_an_existing_key_is_409() {
    common::block_on(async {
        let h = harness().await;
        call(
            &h,
            Method::POST,
            "/v1/admin/situations",
            Some(situation("zz_sit", Value::Null)),
        )
        .await;
        let before = reading_config(&h).await;
        let audits_before = master_audits(&h).len();
        let (status, _, body) = call(
            &h,
            Method::POST,
            "/v1/admin/situations",
            Some(situation("zz_sit", Value::Null)),
        )
        .await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(body["code"], "CONFLICT");
        assert_eq!(reading_config(&h).await, before);
        assert_eq!(master_audits(&h).len(), audits_before);
    });
}

#[test]
fn put_moves_the_category_and_audits_only_that_field() {
    common::block_on(async {
        let h = harness().await;
        seed_category(&h, "zz_cat").await;
        call(
            &h,
            Method::POST,
            "/v1/admin/situations",
            Some(situation("zz_sit", Value::Null)),
        )
        .await;
        let moved = situation("zz_sit", json!("zz_cat"));
        let (status, _, saved) = call(
            &h,
            Method::PUT,
            "/v1/admin/situations/zz_sit",
            Some(moved.clone()),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(saved, moved);
        let audits = master_audits(&h);
        assert_eq!(
            audits.last().unwrap().metadata_json,
            r#"{"entity":"situation","key":"zz_sit","action":"update","changed_fields":["category"]}"#
        );
    });
}

#[test]
fn scenario_26_put_back_of_a_read_situation_is_unchanged_and_audited_with_no_fields() {
    common::block_on(async {
        let h = harness().await;
        call(
            &h,
            Method::POST,
            "/v1/admin/situations",
            Some(situation("zz_sit", Value::Null)),
        )
        .await;
        let config = reading_config(&h).await;
        let record = find(&config["situations"], "key", "zz_sit")
            .unwrap()
            .clone();
        let (status, _, body) = call(
            &h,
            Method::PUT,
            "/v1/admin/situations/zz_sit",
            Some(record.clone()),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body, record);
        assert_eq!(reading_config(&h).await, config);
        assert_eq!(
            master_audits(&h).last().unwrap().metadata_json,
            r#"{"entity":"situation","key":"zz_sit","action":"update","changed_fields":[]}"#
        );
    });
}

#[test]
fn put_with_a_body_key_that_differs_from_the_path_is_400() {
    common::block_on(async {
        let h = harness().await;
        call(
            &h,
            Method::POST,
            "/v1/admin/situations",
            Some(situation("zz_sit", Value::Null)),
        )
        .await;
        let before = reading_config(&h).await;
        let (status, _, body) = call(
            &h,
            Method::PUT,
            "/v1/admin/situations/zz_sit",
            Some(situation("zz_other", Value::Null)),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body["code"], "VALIDATION_FAILED");
        assert_eq!(reading_config(&h).await, before);
    });
}

#[test]
fn put_to_an_unknown_key_is_404() {
    common::block_on(async {
        let h = harness().await;
        let (status, _, body) = call(
            &h,
            Method::PUT,
            "/v1/admin/situations/zz_nope",
            Some(situation("zz_nope", Value::Null)),
        )
        .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(body["code"], "NOT_FOUND");
        assert!(master_audits(&h).is_empty());
    });
}

#[test]
fn put_to_an_unknown_category_is_400_invalid_reference_and_unchanged() {
    common::block_on(async {
        let h = harness().await;
        call(
            &h,
            Method::POST,
            "/v1/admin/situations",
            Some(situation("zz_sit", Value::Null)),
        )
        .await;
        let before = reading_config(&h).await;
        let audits_before = master_audits(&h).len();
        let (status, _, body) = call(
            &h,
            Method::PUT,
            "/v1/admin/situations/zz_sit",
            Some(situation("zz_sit", json!("zz_nope"))),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body["code"], "INVALID_REFERENCE");
        assert_eq!(reading_config(&h).await, before);
        assert_eq!(master_audits(&h).len(), audits_before);
    });
}

#[test]
fn put_with_category_love_is_400() {
    common::block_on(async {
        let h = harness().await;
        call(
            &h,
            Method::POST,
            "/v1/admin/situations",
            Some(situation("zz_sit", Value::Null)),
        )
        .await;
        let before = reading_config(&h).await;
        let (status, _, body) = call(
            &h,
            Method::PUT,
            "/v1/admin/situations/zz_sit",
            Some(situation("zz_sit", json!("love"))),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body["code"], "VALIDATION_FAILED");
        assert_eq!(reading_config(&h).await, before);
    });
}

#[test]
fn delete_returns_204_audits_and_removes_the_record() {
    common::block_on(async {
        let h = harness().await;
        call(
            &h,
            Method::POST,
            "/v1/admin/situations",
            Some(situation("zz_sit", Value::Null)),
        )
        .await;
        let (status, headers, _) =
            call(&h, Method::DELETE, "/v1/admin/situations/zz_sit", None).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        common::assert_no_store(&headers);
        let audits = master_audits(&h);
        let last = audits.last().unwrap();
        assert_eq!(last.event_type, "master_data.situation.delete");
        assert_eq!(last.target_id.as_deref(), Some("zz_sit"));
        assert_eq!(
            last.metadata_json,
            r#"{"entity":"situation","key":"zz_sit","action":"delete","changed_fields":[]}"#
        );
        let config = reading_config(&h).await;
        assert!(find(&config["situations"], "key", "zz_sit").is_none());
    });
}

#[test]
fn delete_of_an_unknown_key_is_404_and_writes_nothing() {
    common::block_on(async {
        let h = harness().await;
        let (status, _, body) =
            call(&h, Method::DELETE, "/v1/admin/situations/zz_nope", None).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(body["code"], "NOT_FOUND");
        assert!(master_audits(&h).is_empty());
    });
}
