use super::{minimal, State};
use backend_engine_a::knowledge::{parse_release_json, DiagnosticCode};
use knowledge_local::{ImportOutcome, ReleaseState, StoreError, MAX_INPUT_BYTES};
use serde_json::json;
use std::sync::Barrier;

#[test]
#[ignore = "needs pinned wrangler and local D1; run with make test-d1-knowledge"]
fn invalid_import_has_no_write_and_replay_is_canonical() {
    let state = State::new();
    let store = state.open();
    for invalid in [
        br#"{"schema_version":1,"release_id":"duplicate","cards":[{"card_key":"k"},{"card_key":"k"}]}"#.as_slice(),
        br#"{"schema_version":1,"release_id":"weight","rules":{"four_weights":{"numerators":{"past":1,"present":1,"future":1,"expansion":1},"denominator":3}}}"#.as_slice(),
        br#"{"schema_version":1,"release_id":"template","templates":[{"key":"past","text":"{unknown}"}]}"#.as_slice(),
    ] {
        assert!(matches!(store.import(invalid), Err(StoreError::InvalidKnowledge(_))));
    }
    let mut bad = minimal("canonical");
    bad["base_rows"][0]["score"] = json!(11);
    assert!(matches!(
        store.import(bad.to_string().as_bytes()),
        Err(StoreError::InvalidKnowledge(issues))
            if issues.iter().any(|issue| issue.code == DiagnosticCode::InvalidValue
                && issue.field == "score")
    ));
    assert_eq!(std::fs::read_dir(&state.0).unwrap().count(), 0);

    let initial = minimal("canonical");
    assert_eq!(
        store.import(initial.to_string().as_bytes()).unwrap(),
        ImportOutcome::Loaded
    );
    let equivalent = b"{ \"release_id\": \"canonical\", \"schema_version\": 1, \"base_rows\":[{\"score\":5,\"category\":\"work\",\"card_key\":\"fixture\",\"texts\":[]}], \"cards\":[{\"display_name\":\"Synthetic card\",\"card_key\":\"fixture\"}] }";
    assert_eq!(
        store.import(equivalent).unwrap(),
        ImportOutcome::AlreadyLoaded
    );
    bad["base_rows"][0]["score"] = json!(6);
    assert_eq!(
        store.import(bad.to_string().as_bytes()).unwrap(),
        ImportOutcome::Conflict
    );
    bad["base_rows"][0]["score"] = json!(5);
    bad["cards"][0]["display_name"] = json!("Different");
    assert_eq!(
        store.import(bad.to_string().as_bytes()).unwrap(),
        ImportOutcome::Conflict
    );
    let stored = state.open().load(&"canonical".parse().unwrap()).unwrap();
    assert_eq!(stored.state, ReleaseState::Draft);
    assert_eq!(stored.revision, 1);
    assert_eq!(
        stored.snapshot.canonical_json(),
        parse_release_json(equivalent).unwrap().canonical_json()
    );
}

#[test]
#[ignore = "needs pinned wrangler and local D1; run with make test-d1-knowledge"]
fn same_id_concurrent_writes_are_whole_and_reopen_reads_the_winner() {
    let state = State::new();
    let seed = state.load(&minimal("seed"));
    drop(seed);
    let mut b = minimal("raced");
    b["base_rows"][0]["score"] = json!(9);
    let a = minimal("raced").to_string().into_bytes();
    let b = b.to_string().into_bytes();
    let gate = Barrier::new(2);
    let (a_result, b_result) = std::thread::scope(|threads| {
        let a_task = threads.spawn(|| {
            gate.wait();
            state.open().import(&a).unwrap()
        });
        let b_task = threads.spawn(|| {
            gate.wait();
            state.open().import(&b).unwrap()
        });
        (a_task.join().unwrap(), b_task.join().unwrap())
    });
    let winner = match (a_result, b_result) {
        (ImportOutcome::Loaded, ImportOutcome::Conflict) => a,
        (ImportOutcome::Conflict, ImportOutcome::Loaded) => b,
        other => panic!("unexpected outcomes: {other:?}"),
    };
    let store = state.open();
    let snapshot = store.load(&"raced".parse().unwrap()).unwrap().snapshot;
    assert_eq!(
        snapshot.canonical_json(),
        parse_release_json(&winner).unwrap().canonical_json()
    );
    assert_eq!(store.import(&winner).unwrap(), ImportOutcome::AlreadyLoaded);
}

#[test]
#[ignore = "needs pinned wrangler and local D1; run with make test-d1-knowledge"]
fn maximum_valid_input_round_trips_after_restart() {
    let state = State::new();
    let mut document = minimal("max");
    let cards = document["cards"].as_array_mut().unwrap();
    for ix in 0..4_000 {
        let name = format!("{ix:04}{}", "a".repeat(4092));
        cards.push(json!({"card_key": format!("synthetic-{ix}"), "display_name":name}));
    }
    let mut input = document.to_string().into_bytes();
    assert!(input.len() > 16_000_000 && input.len() < MAX_INPUT_BYTES);
    let canonical = parse_release_json(&input).unwrap().canonical_json();
    assert!(canonical.len() > 16_000_000);
    input.resize(MAX_INPUT_BYTES, b' ');
    {
        let store = state.open();
        assert_eq!(store.import(&input).unwrap(), ImportOutcome::Loaded);
    }
    let store = state.open();
    let snapshot = store.load(&"max".parse().unwrap()).unwrap().snapshot;
    assert_eq!(snapshot.canonical_json(), canonical);
    input.push(b' ');
    assert!(matches!(
        store.import(&input),
        Err(StoreError::InvalidKnowledge(_))
    ));
}
