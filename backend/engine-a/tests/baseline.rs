use backend_engine_a::evaluation::{baseline, BaselineOutcome, InputError};
use backend_engine_a::knowledge::{
    parse_release_json, CardKey, Category, ContextKey, DiagnosticCode, Intent, ReadingContext,
    ReleaseSnapshot,
};
use serde_json::{json, Value};

fn fixture() -> Value {
    json!({"schema_version":1,"release_id":"test","cards":[{"card_key":"p","display_name":"C1"}],
      "contexts":[{"category":"work","intent":"outcome","mode":"verdict"}],
      "base_rows":[{"card_key":"p","category":"work","score":7,"texts":[{"keyword":"K","meaning":"M1"}]}],
      "templates":[{"key":"past","text":"{card} — {meaning}"},{"key":"present","text":"{keyword}[[ trait {person_trait}]]"},{"key":"future","text":"{meaning}[[ if {condition} / {person_trait}]]"}]})
}
fn parse(v: &Value) -> ReleaseSnapshot {
    parse_release_json(&serde_json::to_vec(v).unwrap()).unwrap()
}
fn context() -> ReadingContext {
    ReadingContext {
        key: ContextKey {
            category: Category::Work,
            intent: Intent::Outcome,
        },
        status: None,
    }
}
fn cards() -> [CardKey; 3] {
    std::array::from_fn(|_| "p".parse().unwrap())
}

#[test]
fn baseline_only_uses_three_positions_and_templates() {
    let release = parse(&fixture());
    let BaselineOutcome::Ready(b) = baseline(&release, &context(), cards()).unwrap() else {
        panic!("expected baseline")
    };
    assert_eq!(b.readings.map(|r| r.text), ["C1 — M1", "K", "M1"]);
    assert_eq!(b.scores.map(|s| s.get()), [7; 3]);
}

#[test]
fn optional_groups_are_atomic_and_values_are_literal_data() {
    let mut v = fixture();
    v["base_rows"][0]["texts"][0]["meaning"] = json!("{card}[[data]]");
    v["base_rows"][0]["texts"][0]["condition"] = json!("present");
    let BaselineOutcome::Ready(b) = baseline(&parse(&v), &context(), cards()).unwrap() else {
        panic!("expected baseline")
    };
    assert_eq!(b.readings[2].text, "{card}[[data]]");
}

#[test]
fn missing_fields_use_effective_keys_and_do_not_echo_values() {
    let mut v = fixture();
    v["overrides"] = json!([{"card_key":"p","category":"work","intent":"outcome","texts":[{"keyword":"secret"}]}]);
    let BaselineOutcome::NeedsOwner(m) = baseline(&parse(&v), &context(), cards()).unwrap() else {
        panic!("expected missing inputs")
    };
    assert!(m
        .diagnostics
        .iter()
        .any(|d| d.code == DiagnosticCode::Missing
            && d.record == "overrides/p/work/outcome"
            && d.field == "score"));
    assert!(m
        .diagnostics
        .iter()
        .any(|d| d.record == "overrides/p/work/outcome/texts/default" && d.field == "meaning"));
    assert!(!format!("{:?}", m.diagnostics).contains("secret"));
}

#[test]
fn refuses_disabled_context_and_invalid_status() {
    let r = parse(&fixture());
    let mut c = context();
    c.status = Some("single".parse().unwrap());
    assert_eq!(
        baseline(&r, &c, cards()).unwrap_err(),
        InputError::InvalidStatus
    );
    c.key.intent = Intent::Direction;
    assert_eq!(
        baseline(&r, &c, cards()).unwrap_err(),
        InputError::DisabledContext
    );
}
