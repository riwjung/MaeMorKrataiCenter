//! Unit-test helpers of the knowledge module: a waker-free executor, a fixed write context
//! and a minimal valid release document.

use crate::master_data::write::WriteCtx;
use std::future::Future;
use std::pin::pin;
use std::task::{Context, Poll, Waker};

pub fn block_on<F: Future>(fut: F) -> F::Output {
    let mut cx = Context::from_waker(Waker::noop());
    let mut fut = pin!(fut);
    loop {
        if let Poll::Ready(value) = fut.as_mut().poll(&mut cx) {
            return value;
        }
    }
}

pub const NOW_SECS: u64 = 1_700_000_000;

pub fn ctx() -> WriteCtx {
    WriteCtx::new("staff-1", "req-1", NOW_SECS)
}

pub fn owner_ctx() -> WriteCtx {
    WriteCtx::new("owner-1", "req-2", NOW_SECS + 60)
}

const RULES: &str = r#"{"four_weights":{"numerators":{"past":1,"present":2,"future":3,"expansion":4},"denominator":10},"turn_weights":{"numerators":{"past":2,"present":3,"future":5},"denominator":10},"bounds":{"low":{"numerator":4,"denominator":1},"middle":{"numerator":11,"denominator":2},"high":{"numerator":7,"denominator":1}}}"#;

/// A valid release with only the shared rules. `bounds_low` changes one field.
pub fn rules_release(id: &str, bounds_low: u32) -> Vec<u8> {
    let rules = RULES.replace(
        r#""low":{"numerator":4,"#,
        &format!(r#""low":{{"numerator":{bounds_low},"#),
    );
    format!(r#"{{"schema_version":1,"release_id":"{id}","rules":{rules}}}"#).into_bytes()
}

/// A complete synthetic release (78 cards, every category, rules and templates), the shape
/// of the knowledge-local fixture. `first_score` is the score of the first base row.
pub fn launch(id: &str, first_score: u8) -> Vec<u8> {
    use serde_json::{json, Value};
    const STATUSES: [&str; 6] = [
        "single",
        "crush",
        "talking",
        "complicated",
        "partnered",
        "ex_partner",
    ];
    let catalog: Value =
        serde_json::from_str(include_str!("../../../seed/cards.json")).expect("seed cards");
    let cards: Vec<Value> = catalog
        .as_array()
        .expect("card list")
        .iter()
        .map(|card| json!({"card_key":card["id"], "display_name":"Synthetic card"}))
        .collect();
    let mut contexts = Vec::new();
    let mut verdicts = Vec::new();
    let mut base_rows = Vec::new();
    for (category, intents) in [
        (
            "love",
            ["commitment", "breakup", "reconcile", "contact", "feelings"].as_slice(),
        ),
        ("work", ["outcome"].as_slice()),
        ("money", ["outcome"].as_slice()),
        ("life", ["outcome"].as_slice()),
    ] {
        for intent in ["direction", "clarify"] {
            contexts.push(json!({"category":category, "intent":intent, "mode":"advice"}));
        }
        for intent in intents {
            contexts.push(json!({"category":category, "intent":intent, "mode":"verdict"}));
            for level in 1..=4 {
                verdicts.push(json!({"category":category, "intent":intent, "level":level, "text":"Synthetic verdict"}));
            }
        }
        for card in &cards {
            let texts: Vec<Value> = if category == "love" {
                STATUSES
                    .iter()
                    .map(|status| json!({"status_key":status, "keyword":"K", "meaning":"M", "advice":"A"}))
                    .collect()
            } else {
                vec![json!({"keyword":"K", "meaning":"M", "advice":"A"})]
            };
            let score = if base_rows.is_empty() { first_score } else { 7 };
            base_rows.push(json!({"card_key":card["card_key"], "category":category, "score":score, "texts":texts}));
        }
    }
    let templates: Vec<Value> = [
        "past",
        "present",
        "future",
        "amplify",
        "cap",
        "confirm",
        "turn_after",
    ]
    .iter()
    .map(|key| json!({"key":key, "text":"{card} - {meaning}[[ ({person_trait})]]"}))
    .collect();
    let rules: Value = serde_json::from_str(RULES).expect("rules");
    json!({
        "schema_version":1, "release_id":id, "cards":cards,
        "statuses":STATUSES.map(|status| json!({"status_key":status, "label":"Synthetic status"})),
        "contexts":contexts, "base_rows":base_rows, "templates":templates, "verdicts":verdicts,
        "rules":rules
    })
    .to_string()
    .into_bytes()
}
