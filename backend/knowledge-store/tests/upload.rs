mod support;

use backend_engine_a::knowledge::{parse_release_json, DiagnosticCode, Evidence};
use backend_knowledge_store::audit::{AUDIT_SQL, EVENT_UPLOAD};
use backend_knowledge_store::guard::{
    GUARD_ABSENT_SQL, GUARD_CLEAR_SQL, GUARD_RELEASE_SQL, GUARD_SOURCE_SQL,
};
use backend_knowledge_store::write::{
    evidence_inserts, CHUNKS_DELETE_SQL, CHUNK_INSERT_SQL, EVIDENCE_DELETE_SQL,
    EVIDENCE_INSERT_SQL, EVIDENCE_ROWS_PER_STMT, MAX_STATEMENT_BYTES, RELEASE_INSERT_SQL,
    RELEASE_REPLACE_SQL,
};
use backend_knowledge_store::{
    plan_upload, validate_upload, AuditActor, Param, ReleaseState, Stmt, StoreError,
    MAX_RELEASE_BYTES,
};
use serde_json::Value;
use support::*;

fn actor() -> AuditActor {
    AuditActor {
        id: "audit-1".into(),
        actor_user_id: "staff-1".into(),
        created_at: 1_700_000_000,
    }
}

fn text(param: &Param) -> &str {
    match param {
        Param::Text(value) => value,
        other => panic!("expected text, got {other:?}"),
    }
}

/// The JSON items of every evidence insert in the batch.
fn evidence_items(stmts: &[Stmt]) -> Vec<Value> {
    stmts
        .iter()
        .filter(|stmt| stmt.sql == EVIDENCE_INSERT_SQL)
        .flat_map(|stmt| {
            let Param::Blob(digests) = &stmt.params[1] else {
                panic!("digest blob")
            };
            let items: Vec<Value> = serde_json::from_str(text(&stmt.params[2])).unwrap();
            assert_eq!(digests.len(), 32 * items.len());
            items
        })
        .collect()
}

fn audit_metadata(stmts: &[Stmt]) -> Value {
    let audit = stmts.last().unwrap();
    assert_eq!(audit.sql, AUDIT_SQL);
    assert_eq!(text(&audit.params[2]), EVENT_UPLOAD);
    serde_json::from_str(text(&audit.params[4])).unwrap()
}

#[test]
fn a_new_release_is_one_guarded_batch_at_revision_one() {
    let body = release("r1", "C01", 7);
    let stmts = plan_upload(&id("r1"), &body, None, None, None, Some(&actor())).unwrap();
    assert_bound(&stmts);
    assert_eq!(
        sqls(&stmts),
        [
            GUARD_ABSENT_SQL,
            RELEASE_INSERT_SQL,
            CHUNK_INSERT_SQL,
            GUARD_CLEAR_SQL,
            AUDIT_SQL
        ]
    );
    assert_eq!(stmts[0].params, [Param::Text("r1".into())]);
    assert_eq!(
        stmts[1].params,
        [
            Param::Text("r1".into()),
            Param::Int(0),
            Param::Int(i64::try_from(body.len()).unwrap()),
            Param::Blob(digest(&body).to_vec()),
        ]
    );
    let metadata = audit_metadata(&stmts);
    assert_eq!(
        metadata,
        serde_json::json!({"release_id":"r1","revision":1})
    );
    let audit = stmts.last().unwrap();
    assert_eq!(text(&audit.params[0]), "audit-1");
    assert_eq!(text(&audit.params[1]), "staff-1");
    assert_eq!(text(&audit.params[3]), "r1");
    assert_eq!(audit.params[5], Param::Int(1_700_000_000));
}

#[test]
fn a_one_and_a_half_megabyte_release_is_stored_in_ordered_parts() {
    let body = padded_release("big", 1_500_000);
    let stmts = plan_upload(&id("big"), &body, None, None, None, Some(&actor())).unwrap();
    assert_bound(&stmts);
    let chunks: Vec<&Stmt> = stmts
        .iter()
        .filter(|stmt| stmt.sql == CHUNK_INSERT_SQL)
        .collect();
    assert_eq!(chunks.len(), 46);
    let mut joined = Vec::new();
    for (part, stmt) in chunks.iter().enumerate() {
        assert_eq!(stmt.params[1], Param::Int(i64::try_from(part).unwrap()));
        let Param::Blob(payload) = &stmt.params[2] else {
            panic!("payload blob")
        };
        joined.extend_from_slice(payload);
    }
    assert_eq!(joined, body);
}

#[test]
fn an_invalid_release_names_the_record_and_field_and_plans_nothing() {
    let body = release("r1", "C01", 11);
    let Err(StoreError::InvalidKnowledge(diagnostics)) =
        plan_upload(&id("r1"), &body, None, None, None, Some(&actor()))
    else {
        panic!("expected invalid knowledge")
    };
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0].code, DiagnosticCode::InvalidValue);
    assert_eq!(diagnostics[0].record, "input/base_rows/0/score");
    assert_eq!(diagnostics[0].field, "score");
}

#[test]
fn a_release_id_that_differs_from_the_target_is_rejected() {
    let body = release("other", "C01", 7);
    assert_eq!(
        plan_upload(&id("r1"), &body, None, None, None, Some(&actor())),
        Err(StoreError::ReleaseIdMismatch)
    );
}

#[test]
fn a_body_over_the_storage_limit_is_invalid_before_parsing() {
    let body = vec![b' '; MAX_RELEASE_BYTES + 1];
    let Err(StoreError::InvalidKnowledge(diagnostics)) = validate_upload(&id("r1"), &body) else {
        panic!("expected invalid knowledge")
    };
    assert_eq!(diagnostics[0].field, "input_size");
}

#[test]
fn replacing_a_draft_keeps_evidence_of_unchanged_fields_and_drops_changed_ones() {
    let old_body = release("r1", "C01", 7);
    let old = parse_release_json(&old_body).unwrap();
    let kept = evidence_for(&old, "rules", "bounds", "staff-a");
    let dropped = evidence_for(&old, "cards/c01", "display_name", "staff-b");
    let header = header(&old_body, ReleaseState::Draft, 3, 2);
    let evidence = [kept.clone(), dropped];
    let new_body = release("r1", "C01 revised", 7);

    let stmts = plan_upload(
        &id("r1"),
        &new_body,
        Some((&header, &evidence)),
        None,
        Some(3),
        Some(&actor()),
    )
    .unwrap();
    assert_bound(&stmts);
    assert_eq!(
        sqls(&stmts),
        [
            GUARD_RELEASE_SQL,
            CHUNKS_DELETE_SQL,
            CHUNK_INSERT_SQL,
            EVIDENCE_DELETE_SQL,
            EVIDENCE_INSERT_SQL,
            RELEASE_REPLACE_SQL,
            GUARD_CLEAR_SQL,
            AUDIT_SQL
        ]
    );
    assert_eq!(
        stmts[0].params,
        [
            Param::Text("r1".into()),
            Param::Text("draft".into()),
            Param::Int(3),
            Param::Text(upper_hex(&digest(&old_body))),
        ]
    );
    let items = evidence_items(&stmts);
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["record"], "rules");
    assert_eq!(items[0]["field"], "bounds");
    assert_eq!(items[0]["actor_id"], "staff-a");
    assert_eq!(items[0]["review_ref"], "ref-staff-a");
    assert_eq!(items[0]["confirmed_at_unix_ms"], 1_700_000_000_000_i64);
    let Param::Blob(digests) = &stmts[4].params[1] else {
        panic!("digest blob")
    };
    assert_eq!(digests.as_slice(), kept.value_digest.as_slice());
    assert_eq!(
        stmts[5].params,
        [
            Param::Text("r1".into()),
            Param::Int(i64::try_from(new_body.len()).unwrap()),
            Param::Blob(digest(&new_body).to_vec()),
        ]
    );
    assert_eq!(
        audit_metadata(&stmts),
        serde_json::json!({"release_id":"r1","revision":4})
    );
}

#[test]
fn replacing_with_a_stale_or_missing_revision_reports_the_current_one() {
    let body = release("r1", "C01", 7);
    let header = header(&body, ReleaseState::Draft, 4, 0);
    for expected in [Some(3), Some(5), None] {
        assert_eq!(
            plan_upload(&id("r1"), &body, Some((&header, &[])), None, expected, None),
            Err(StoreError::StaleRevision { current: 4 })
        );
    }
}

#[test]
fn an_upload_to_a_release_in_review_or_published_is_rejected() {
    let body = release("r1", "C01", 7);
    for state in [ReleaseState::InReview, ReleaseState::Published] {
        let header = header(&body, state, 2, 0);
        assert_eq!(
            plan_upload(&id("r1"), &body, Some((&header, &[])), None, Some(2), None),
            Err(StoreError::WrongState(state))
        );
    }
}

#[test]
fn a_revision_for_a_release_that_does_not_exist_is_not_found() {
    let body = release("r1", "C01", 7);
    assert_eq!(
        plan_upload(&id("r1"), &body, None, None, Some(1), None),
        Err(StoreError::MissingRelease)
    );
}

#[test]
fn a_source_with_an_existing_target_is_a_conflict() {
    let body = release("r1", "C01", 7);
    let source_body = release("s1", "C01", 7);
    let source = parse_release_json(&source_body).unwrap();
    let source_header = header(&source_body, ReleaseState::Published, 2, 1);
    let target_header = header(&body, ReleaseState::Draft, 2, 0);
    assert_eq!(
        plan_upload(
            &id("r1"),
            &body,
            Some((&target_header, &[])),
            Some((&source_header, &source, &[])),
            Some(2),
            None
        ),
        Err(StoreError::StaleRevision { current: 2 })
    );
}

#[test]
fn a_new_draft_from_a_source_carries_evidence_of_identical_fields_only() {
    let source_body = release("s1", "C01", 7);
    let source = parse_release_json(&source_body).unwrap();
    let source_header = header(&source_body, ReleaseState::Published, 5, 3);
    let same = evidence_for(&source, "base_rows/c01/work", "score", "staff-a");
    let changed = evidence_for(&source, "cards/c01", "display_name", "staff-b");
    let mut stale = evidence_for(&source, "rules", "bounds", "staff-c");
    stale.value_digest = [9; 32];
    let evidence: Vec<Evidence> = vec![same.clone(), changed, stale];
    let body = release("t1", "Renamed", 7);

    let stmts = plan_upload(
        &id("t1"),
        &body,
        None,
        Some((&source_header, &source, &evidence)),
        None,
        Some(&actor()),
    )
    .unwrap();
    assert_bound(&stmts);
    assert_eq!(
        sqls(&stmts),
        [
            GUARD_SOURCE_SQL,
            RELEASE_INSERT_SQL,
            CHUNK_INSERT_SQL,
            EVIDENCE_INSERT_SQL,
            GUARD_CLEAR_SQL,
            AUDIT_SQL
        ]
    );
    assert_eq!(
        stmts[0].params,
        [
            Param::Text("s1".into()),
            Param::Text("published".into()),
            Param::Int(5),
            Param::Text(upper_hex(&digest(&source_body))),
            Param::Text("t1".into()),
        ]
    );
    assert_eq!(stmts[1].params[1], Param::Int(1));
    let items = evidence_items(&stmts);
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["record"], "base_rows/c01/work");
    assert_eq!(items[0]["field"], "score");
    assert_eq!(items[0]["actor_id"], "staff-a");
    assert_eq!(items[0]["review_ref"], "ref-staff-a");
    assert_eq!(items[0]["confirmed_at_unix_ms"], same.confirmed_at_unix_ms);
}

#[test]
fn a_source_without_matching_evidence_creates_a_draft_without_evidence() {
    let source_body = release("s1", "Other", 3);
    let source = parse_release_json(&source_body).unwrap();
    let source_header = header(&source_body, ReleaseState::Draft, 1, 0);
    let evidence = [evidence_for(
        &source,
        "cards/c01",
        "display_name",
        "staff-a",
    )];
    let stmts = plan_upload(
        &id("t1"),
        &release("t1", "C01", 7),
        None,
        Some((&source_header, &source, &evidence)),
        None,
        None,
    )
    .unwrap();
    assert!(evidence_items(&stmts).is_empty());
    assert_eq!(stmts[1].params[1], Param::Int(0));
    assert_eq!(stmts.last().unwrap().sql, GUARD_CLEAR_SQL);
}

#[test]
fn evidence_is_split_into_bounded_statements() {
    let snapshot = parse_release_json(&release("r1", "C01", 7)).unwrap();
    let one = evidence_for(&snapshot, "rules", "bounds", "staff-a");
    let items = vec![one; EVIDENCE_ROWS_PER_STMT * 2 + 500];
    let stmts = evidence_inserts(&id("r1"), &items);
    assert!(stmts.len() >= 3);
    assert_bound(&stmts);
    for stmt in &stmts {
        let rows = evidence_items(std::slice::from_ref(stmt)).len();
        assert!((1..=EVIDENCE_ROWS_PER_STMT).contains(&rows), "{rows}");
    }
    assert_eq!(evidence_items(&stmts).len(), items.len());
    assert!(evidence_inserts(&id("r1"), &[]).is_empty());
}

#[test]
fn evidence_statements_fit_the_d1_statement_limit_when_rendered() {
    let snapshot = parse_release_json(&release("r1", "C01", 7)).unwrap();
    let plain = evidence_for(&snapshot, "rules", "bounds", "staff-a");
    let mut widest = evidence_for(&snapshot, "rules", "bounds", "staff-b");
    // JSON escapes each quote and backslash to two bytes: the widest 128-byte labels.
    widest.actor_id = "\"".repeat(128);
    widest.review_ref = "\\".repeat(128);
    for items in [
        vec![plain.clone(); 3000],
        vec![widest.clone(); 3000],
        (0..1500)
            .flat_map(|_| [plain.clone(), widest.clone()])
            .collect(),
    ] {
        let stmts = evidence_inserts(&id("r1"), &items);
        assert_bound(&stmts);
        assert!(
            stmts.len() > 1 && stmts.len() < items.len() / 50,
            "{}",
            stmts.len()
        );
        for stmt in &stmts {
            let length = stmt.to_literal_sql().len();
            assert!(length <= MAX_STATEMENT_BYTES, "{length}");
        }
        let rows = evidence_items(&stmts);
        assert_eq!(rows.len(), items.len());
        for (row, item) in rows.iter().zip(&items) {
            assert_eq!(row["actor_id"], item.actor_id.as_str());
            assert_eq!(row["review_ref"], item.review_ref.as_str());
        }
    }
}

#[test]
fn text_values_render_as_data_in_literal_sql() {
    let snapshot = parse_release_json(&release("r1", "C01", 7)).unwrap();
    let mut item = evidence_for(&snapshot, "rules", "bounds", "staff-a");
    item.review_ref = "x'); DROP TABLE knowledge_releases; --".into();
    let stmt = &evidence_inserts(&id("r1"), &[item])[0];
    let literal = stmt.to_literal_sql();
    assert!(!literal.contains("DROP TABLE"));
}
