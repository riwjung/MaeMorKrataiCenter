//! Synthetic releases. `launch` is a complete 78-card release (the shape of the
//! knowledge-local fixture) whose `meaning` texts are `meaning_len` bytes long, so tests
//! pick the payload size. `rules_release` has only the shared rules.

use serde_json::{json, Value};

const STATUSES: [&str; 6] = [
    "single",
    "crush",
    "talking",
    "complicated",
    "partnered",
    "ex_partner",
];

fn rules(bounds_low: u32) -> Value {
    json!({
        "four_weights":{"numerators":{"past":1,"present":2,"future":3,"expansion":4},"denominator":10},
        "turn_weights":{"numerators":{"past":2,"present":3,"future":5},"denominator":10},
        "bounds":{"low":{"numerator":bounds_low,"denominator":1},"middle":{"numerator":11,"denominator":2},"high":{"numerator":7,"denominator":1}}
    })
}

pub fn rules_release(id: &str, bounds_low: u32) -> Vec<u8> {
    json!({"schema_version":1, "release_id":id, "rules":rules(bounds_low)})
        .to_string()
        .into_bytes()
}

/// A complete release. `first_score` replaces the score of the first base row, so two
/// releases can differ in exactly one field.
pub fn launch(id: &str, meaning_len: usize, first_score: u8) -> Vec<u8> {
    assert!((1..=4096).contains(&meaning_len));
    let meaning = "M".repeat(meaning_len);
    let catalog: Value =
        serde_json::from_str(include_str!("../../../seed/cards.json")).expect("seed cards");
    let cards: Vec<Value> = catalog
        .as_array()
        .expect("card list")
        .iter()
        .map(|card| json!({"card_key":card["id"], "display_name":"Synthetic card"}))
        .collect();
    assert_eq!(cards.len(), 78);
    let mut contexts = Vec::new();
    let mut verdicts = Vec::new();
    let mut base_rows = Vec::new();
    for (category, verdict_intents) in [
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
        for intent in verdict_intents {
            contexts.push(json!({"category":category, "intent":intent, "mode":"verdict"}));
            for level in 1..=4 {
                verdicts.push(json!({"category":category, "intent":intent, "level":level, "text":"Synthetic verdict"}));
            }
        }
        for card in &cards {
            let texts: Vec<Value> = if category == "love" {
                STATUSES
                    .iter()
                    .map(|status| json!({"status_key":status, "keyword":"K", "meaning":meaning, "advice":"A"}))
                    .collect()
            } else {
                vec![json!({"keyword":"K", "meaning":meaning, "advice":"A"})]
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
    json!({
        "schema_version":1, "release_id":id,
        "cards":cards,
        "statuses":STATUSES.map(|status| json!({"status_key":status, "label":"Synthetic status"})),
        "contexts":contexts, "base_rows":base_rows, "templates":templates, "verdicts":verdicts,
        "rules":rules(4)
    })
    .to_string()
    .into_bytes()
}

/// The evidence record of the base row of seed card `index` in `category`, for example
/// `base_rows/<card>/love`.
pub fn base_record(index: usize, category: &str) -> String {
    let catalog: Value =
        serde_json::from_str(include_str!("../../../seed/cards.json")).expect("seed cards");
    let card = catalog[index]["id"].as_str().expect("card id");
    format!("base_rows/{card}/{category}")
}
