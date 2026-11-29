use super::{call, find, harness, master_audits, reading_config};
use crate::common;
use axum::http::{Method, StatusCode};
use serde_json::{json, Value};

fn position(key: &str) -> Value {
    json!({"key": key, "label": "Before", "sort_order": 5})
}

#[test]
fn create_returns_201_and_audits_every_field() {
    common::block_on(async {
        let h = harness().await;
        let (status, headers, saved) = call(
            &h,
            Method::POST,
            "/v1/admin/positions",
            Some(position("zz_pos")),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED);
        common::assert_no_store(&headers);
        assert_eq!(saved, position("zz_pos"));
        let audits = master_audits(&h);
        assert_eq!(audits.len(), 1);
        assert_eq!(audits[0].event_type, "master_data.position.create");
        assert_eq!(audits[0].target_id.as_deref(), Some("zz_pos"));
        assert_eq!(
            audits[0].metadata_json,
            r#"{"entity":"position","key":"zz_pos","action":"create","changed_fields":["key","label","sort_order"]}"#
        );
        let config = reading_config(&h).await;
        assert!(find(&config["positions"], "key", "zz_pos").is_some());
    });
}

#[test]
fn create_with_an_existing_key_is_409() {
    common::block_on(async {
        let h = harness().await;
        call(
            &h,
            Method::POST,
            "/v1/admin/positions",
            Some(position("zz_pos")),
        )
        .await;
        let before = reading_config(&h).await;
        let audits_before = master_audits(&h).len();
        let (status, _, body) = call(
            &h,
            Method::POST,
            "/v1/admin/positions",
            Some(position("zz_pos")),
        )
        .await;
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
            json!({"key": "zz_pos", "label": "", "sort_order": 1}),
            json!({"key": "zz_pos", "label": "a\u{0007}b", "sort_order": 1}),
            json!({"key": "zz_pos", "label": "ok", "sort_order": 10001}),
            json!({"key": "zz_pos", "label": "ok", "sort_order": 1, "extra": true}),
            json!({"key": "Zz Pos", "label": "ok", "sort_order": 1}),
            json!({"label": "ok", "sort_order": 1}),
        ];
        for case in cases {
            let (status, _, body) =
                call(&h, Method::POST, "/v1/admin/positions", Some(case.clone())).await;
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
            "/v1/admin/positions",
            Some(position("zz_pos")),
        )
        .await;
        let mut changed = position("zz_pos");
        changed["label"] = json!("After");
        let (status, _, saved) = call(
            &h,
            Method::PUT,
            "/v1/admin/positions/zz_pos",
            Some(changed.clone()),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(saved, changed);
        assert_eq!(
            master_audits(&h).last().unwrap().metadata_json,
            r#"{"entity":"position","key":"zz_pos","action":"update","changed_fields":["label"]}"#
        );
    });
}

#[test]
fn scenario_26_put_back_of_a_read_position_is_unchanged_and_audited_with_no_fields() {
    common::block_on(async {
        let h = harness().await;
        call(
            &h,
            Method::POST,
            "/v1/admin/positions",
            Some(position("zz_pos")),
        )
        .await;
        let config = reading_config(&h).await;
        let record = find(&config["positions"], "key", "zz_pos").unwrap().clone();
        let (status, _, body) = call(
            &h,
            Method::PUT,
            "/v1/admin/positions/zz_pos",
            Some(record.clone()),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body, record);
        assert_eq!(reading_config(&h).await, config);
        assert_eq!(
            master_audits(&h).last().unwrap().metadata_json,
            r#"{"entity":"position","key":"zz_pos","action":"update","changed_fields":[]}"#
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
            "/v1/admin/positions",
            Some(position("zz_pos")),
        )
        .await;
        let before = reading_config(&h).await;
        let (status, _, body) = call(
            &h,
            Method::PUT,
            "/v1/admin/positions/zz_pos",
            Some(position("zz_other")),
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
            "/v1/admin/positions/zz_nope",
            Some(position("zz_nope")),
        )
        .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(body["code"], "NOT_FOUND");
        assert!(master_audits(&h).is_empty());
    });
}

#[test]
fn delete_returns_204_audits_and_removes_the_record() {
    common::block_on(async {
        let h = harness().await;
        call(
            &h,
            Method::POST,
            "/v1/admin/positions",
            Some(position("zz_pos")),
        )
        .await;
        let (status, headers, _) =
            call(&h, Method::DELETE, "/v1/admin/positions/zz_pos", None).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        common::assert_no_store(&headers);
        let audits = master_audits(&h);
        let last = audits.last().unwrap();
        assert_eq!(last.event_type, "master_data.position.delete");
        assert_eq!(
            last.metadata_json,
            r#"{"entity":"position","key":"zz_pos","action":"delete","changed_fields":[]}"#
        );
        let config = reading_config(&h).await;
        assert!(find(&config["positions"], "key", "zz_pos").is_none());
    });
}

#[test]
fn delete_of_an_unknown_key_is_404_and_writes_nothing() {
    common::block_on(async {
        let h = harness().await;
        let (status, _, body) = call(&h, Method::DELETE, "/v1/admin/positions/zz_nope", None).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(body["code"], "NOT_FOUND");
        assert!(master_audits(&h).is_empty());
    });
}
