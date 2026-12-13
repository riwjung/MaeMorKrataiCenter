use super::{fixtures::launch, minimal, State};
use backend_engine_a::evaluation::{baseline, expand, Baseline, BaselineOutcome, FollowUpOutcome};
use backend_engine_a::knowledge::{publication_issues, DiagnosticCode, FieldKey, ReleaseId};
use backend_engine_a::knowledge::{ContextKey, ReadingContext};
use knowledge_local::{Active, Confirmation, ReleaseState, Store, StoreError};
use serde_json::{json, Value};

fn id(text: &str) -> ReleaseId {
    text.parse().unwrap()
}

fn confirm_as(at: i64) -> Confirmation {
    Confirmation {
        actor_id: "staff".into(),
        confirmed_at_unix_ms: at,
        review_ref: "synthetic-review".into(),
    }
}

fn submit_and_confirm(store: &Store, release: &ReleaseId, revision: u64) -> u64 {
    let review = store.submit(release, revision).unwrap();
    let snapshot = store.load(release).unwrap().snapshot;
    let needed = publication_issues(&snapshot, &[], false);
    assert!(needed
        .iter()
        .all(|issue| issue.code == DiagnosticCode::Unconfirmed));
    let keys: Vec<FieldKey> = needed
        .into_iter()
        .map(|issue| FieldKey {
            record: issue.record,
            field: issue.field,
        })
        .collect();
    store
        .confirm(release, review, &keys, &confirm_as(1))
        .unwrap();
    review
}

fn save(store: &Store, document: &Value) {
    assert_eq!(
        store.import(document.to_string().as_bytes()).unwrap(),
        knowledge_local::ImportOutcome::Loaded
    );
}

#[test]
#[ignore = "needs pinned wrangler and local D1; run with make test-d1-knowledge"]
fn review_lock_rejects_stale_confirmation_and_preserves_matching_evidence() {
    let state = State::new();
    let mut v = minimal("a");
    v["rules"] = json!({"four_weights":{"numerators":{"past":1,"present":2,"future":3,"expansion":4},"denominator":10}});
    let store = state.load(&v);
    let a = id("a");
    let score = FieldKey {
        record: "base_rows/fixture/work".into(),
        field: "score".into(),
    };
    let rule = FieldKey {
        record: "rules".into(),
        field: "four_weights".into(),
    };
    let review = store.submit(&a, 1).unwrap();
    assert!(matches!(
        store.edit(&a, review, v.to_string().as_bytes()),
        Err(StoreError::WrongState(ReleaseState::InReview))
    ));
    store
        .confirm(&a, review, &[score.clone(), rule.clone()], &confirm_as(10))
        .unwrap();
    let draft = store.reopen(&a, review).unwrap();
    v["rules"]["four_weights"]["numerators"] =
        json!({"past":2,"present":2,"future":2,"expansion":4});
    let edited = store.edit(&a, draft, v.to_string().as_bytes()).unwrap();
    let latest = store.submit(&a, edited).unwrap();
    assert!(
        matches!(store.confirm(&a, review, &[score.clone(), rule], &confirm_as(99)), Err(StoreError::StaleRevision { current }) if current == latest)
    );
    let evidence = store.evidence(&a).unwrap();
    assert_eq!(evidence.len(), 1);
    assert_eq!(evidence[0].field, score);
    assert_eq!(evidence[0].actor_id, "staff");
    assert_eq!(evidence[0].confirmed_at_unix_ms, 10);
    assert_eq!(evidence[0].review_ref, "synthetic-review");

    v["release_id"] = json!("copy");
    store.copy_draft(&a, v.to_string().as_bytes()).unwrap();
    let copy = store.load(&id("copy")).unwrap();
    assert_eq!(copy.state, ReleaseState::Draft);
    assert_eq!(store.evidence(&id("copy")).unwrap().len(), 1);
}

fn reading_base(snapshot: &backend_engine_a::knowledge::ReleaseSnapshot) -> Box<Baseline> {
    let context = ReadingContext {
        key: ContextKey {
            category: "love".parse().unwrap(),
            intent: "commitment".parse().unwrap(),
        },
        status: Some("single".parse().unwrap()),
    };
    let cards =
        ["the-fool", "the-magician", "the-high-priestess"].map(|card| card.parse().unwrap());
    let BaselineOutcome::Ready(result) = baseline(snapshot, &context, cards).unwrap() else {
        panic!("synthetic release is ready");
    };
    result
}

fn assert_reading(
    snapshot: &backend_engine_a::knowledge::ReleaseSnapshot,
    base: &Baseline,
    expected_score: u8,
    first_text: &str,
    expansion_text: &str,
) {
    assert_eq!(&base.release_id, snapshot.id());
    assert_eq!(base.scores.map(|score| score.get()), [expected_score; 3]);
    assert_eq!(base.readings[0].text, first_text);
    let FollowUpOutcome::Ready(result) =
        expand(snapshot, base, "the-emperor".parse().unwrap()).unwrap()
    else {
        panic!("synthetic release is ready");
    };
    assert_eq!(
        result.baseline.readings.each_ref().map(|row| &row.text),
        base.readings.each_ref().map(|row| &row.text)
    );
    assert_eq!(&result.trace.release_id, snapshot.id());
    assert_eq!(
        result.trace.scores.map(|score| score.get()),
        [expected_score; 4]
    );
    let total = result.trace.verdict.as_ref().unwrap().total;
    assert_eq!(
        (total.numerator, total.denominator),
        (i128::from(expected_score) * 10, 10)
    );
    assert_eq!(
        result.display_parts(),
        [expansion_text, "Synthetic verdict", "A"]
    );
}

#[test]
#[ignore = "needs pinned wrangler and local D1; run with make test-d1-knowledge"]
fn activation_guards_reviewed_content_and_generation_through_rollback() {
    let state = State::new();
    let a = id("a");
    let b = id("b");
    let store = state.load(&launch("a"));
    let empty = Active {
        release_id: None,
        generation: 0,
    };
    assert_eq!(store.load_active().unwrap().0, empty);
    let review = store.submit(&a, 1).unwrap();
    assert!(matches!(
        store.prepare_publication(&a, review, &empty),
        Err(StoreError::NotReady(_))
    ));
    assert_eq!(store.active().unwrap(), empty);
    let draft = store.reopen(&a, review).unwrap();
    let rev_a = submit_and_confirm(&store, &a, draft);
    let a_active = store
        .prepare_publication(&a, rev_a, &empty)
        .unwrap()
        .commit()
        .unwrap();
    assert_eq!(a_active.generation, 1);
    let card = "the-fool".parse().unwrap();
    assert_eq!(
        store.load_published(&a).unwrap().snapshot.card_name(&card),
        Some("Synthetic card")
    );
    assert!(matches!(
        store.edit(&a, rev_a, launch("a").to_string().as_bytes()),
        Err(StoreError::WrongState(ReleaseState::Published))
    ));

    let published = store.load_published(&a).unwrap();
    assert_eq!(published.revision, rev_a);
    let evidence = store.evidence(&a).unwrap();
    let key = FieldKey {
        record: "rules".into(),
        field: "four_weights".into(),
    };
    assert!(evidence.iter().any(|entry| entry.field == key));
    assert!(matches!(
        store.confirm(&a, published.revision, &[key], &confirm_as(99)),
        Err(StoreError::WrongState(ReleaseState::Published))
    ));
    assert_eq!(store.evidence(&a).unwrap(), evidence);
    assert_eq!(
        store.load(&a).unwrap().evidence_generation,
        published.evidence_generation
    );
    let original = published.snapshot;
    let original_base = reading_base(&original);
    assert_reading(
        &original,
        &original_base,
        7,
        "Synthetic card — M",
        "Synthetic card — M",
    );

    let mut second = launch("b");
    for row in second["cards"].as_array_mut().unwrap() {
        row["display_name"] = json!("Renamed card");
    }
    for row in second["statuses"].as_array_mut().unwrap() {
        row["label"] = json!("Renamed status");
    }
    second["statuses"]
        .as_array_mut()
        .unwrap()
        .push(json!({"status_key":"new","label":"New status"}));
    for row in second["base_rows"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .filter(|row| row["category"] == "love")
    {
        row["score"] = json!(9);
        row["texts"]
            .as_array_mut()
            .unwrap()
            .push(json!({"status_key":"new","keyword":"K","meaning":"M","advice":"A"}));
    }
    assert_eq!(
        store
            .load_active()
            .unwrap()
            .1
            .unwrap()
            .snapshot
            .status_label(&"new".parse().unwrap()),
        None
    );
    save(&store, &second);
    let review = submit_and_confirm(&store, &b, 1);
    let ready = store.prepare_publication(&b, review, &a_active).unwrap();
    let draft_b = store.reopen(&b, review).unwrap();
    second["cards"][0]["display_name"] = json!("Changed again");
    let edited = store
        .edit(&b, draft_b, second.to_string().as_bytes())
        .unwrap();
    assert!(
        matches!(ready.commit(), Err(StoreError::StaleRevision { current }) if current == edited)
    );
    assert_eq!(store.active().unwrap(), a_active);
    let rev_b = submit_and_confirm(&store, &b, edited);
    let ready = store.prepare_publication(&b, rev_b, &a_active).unwrap();
    let field = FieldKey {
        record: "rules".into(),
        field: "four_weights".into(),
    };
    store.confirm(&b, rev_b, &[field], &confirm_as(11)).unwrap();
    assert!(matches!(ready.commit(), Err(StoreError::StaleEvidence)));
    assert_eq!(store.active().unwrap(), a_active);
    let b_active = store
        .prepare_publication(&b, rev_b, &a_active)
        .unwrap()
        .commit()
        .unwrap();
    let current = store.load_active().unwrap().1.unwrap();
    assert_eq!(
        current.snapshot.status_label(&"single".parse().unwrap()),
        Some("Renamed status")
    );
    assert_eq!(
        current.snapshot.status_label(&"new".parse().unwrap()),
        Some("New status")
    );
    assert!(
        matches!(store.rollback(&a, &a_active), Err(StoreError::StaleActive(value)) if value == b_active)
    );
    let current_base = reading_base(&current.snapshot);
    assert_reading(
        &current.snapshot,
        &current_base,
        9,
        "Changed again — M",
        "Renamed card — M",
    );
    let old = store.load_published(&a).unwrap().snapshot;
    assert_reading(
        &old,
        &original_base,
        7,
        "Synthetic card — M",
        "Synthetic card — M",
    );
    assert_eq!(old.status_label(&"new".parse().unwrap()), None);
    assert_eq!(
        old.status_label(&"single".parse().unwrap()),
        Some("Synthetic status")
    );
    assert_eq!(old.card_name(&card), Some("Synthetic card"));

    let again = store.rollback(&a, &b_active).unwrap();
    assert_eq!(again.release_id, a_active.release_id);
    assert_eq!(again.generation, 3);
    assert!(
        matches!(store.rollback(&b, &a_active), Err(StoreError::StaleActive(value)) if value == again)
    );
    let (selected, restored) = store.load_active().unwrap();
    assert_eq!(selected, again);
    let restored = restored.unwrap().snapshot;
    assert_reading(
        &restored,
        &reading_base(&restored),
        7,
        "Synthetic card — M",
        "Synthetic card — M",
    );
    let still_pinned = store.load_published(&b).unwrap().snapshot;
    assert_reading(
        &still_pinned,
        &current_base,
        9,
        "Changed again — M",
        "Renamed card — M",
    );
}

#[test]
#[ignore = "needs pinned wrangler and local D1; run with make test-d1-knowledge"]
fn one_missing_score_confirmation_cannot_replace_the_active_release() {
    let state = State::new();
    let store = state.load(&launch("a"));
    let a = id("a");
    let revision = submit_and_confirm(&store, &a, 1);
    let previous = store.active().unwrap();
    let active_a = store
        .prepare_publication(&a, revision, &previous)
        .unwrap()
        .commit()
        .unwrap();
    let b = id("b");
    save(&store, &launch("b"));
    let review = store.submit(&b, 1).unwrap();
    let snapshot = store.load(&b).unwrap().snapshot;
    let mut unconfirmed = publication_issues(&snapshot, &[], true);
    let omit = unconfirmed
        .iter()
        .position(|item| item.record.starts_with("base_rows/") && item.field == "score")
        .unwrap();
    let missing = unconfirmed.remove(omit);
    let fields: Vec<_> = unconfirmed
        .into_iter()
        .map(|item| FieldKey {
            record: item.record,
            field: item.field,
        })
        .collect();
    store.confirm(&b, review, &fields, &confirm_as(1)).unwrap();
    assert!(
        matches!(store.prepare_publication(&b, review, &active_a), Err(StoreError::NotReady(issues)) if issues == vec![missing])
    );
    assert_eq!(store.active().unwrap(), active_a);
}

#[test]
#[ignore = "needs pinned wrangler and local D1; run with make test-d1-knowledge"]
fn initialized_storage_with_no_import_has_no_active_release() {
    let state = State::new();
    let store = state.open();
    store.initialize().unwrap();
    assert_eq!(
        store.active().unwrap(),
        Active {
            release_id: None,
            generation: 0
        }
    );
    assert!(store.load_active().unwrap().1.is_none());
}
