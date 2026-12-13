//! The synthetic launch release of `engine-a/tests/readiness.rs` (78 seed cards, 6 love
//! statuses, the 16 launch contexts, every text, verdict, template and rule), which passes
//! the first-publication readiness check once every field is confirmed. No real reader data.

use crate::common::{TestApp, RELEASES};
use axum::http::{Method, StatusCode};
use serde_json::{json, Value};

const STATUSES: [&str; 6] = [
    "single",
    "crush",
    "talking",
    "complicated",
    "partnered",
    "ex_partner",
];
const TEMPLATES: [&str; 7] = [
    "past",
    "present",
    "future",
    "amplify",
    "cap",
    "confirm",
    "turn_after",
];
pub const ALL_GROUPS: [&str; 5] = ["love", "work", "money", "life", "rules"];

pub fn launch_release(id: &str) -> Value {
    let catalog: Value = serde_json::from_str(include_str!("../../../seed/cards.json")).unwrap();
    let cards: Vec<Value> = catalog
        .as_array()
        .unwrap()
        .iter()
        .map(|card| json!({"card_key": card["id"], "display_name": "Synthetic card"}))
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
            contexts.push(json!({"category": category, "intent": intent, "mode": "advice"}));
        }
        for intent in verdict_intents {
            contexts.push(json!({"category": category, "intent": intent, "mode": "verdict"}));
            for level in 1..=4 {
                verdicts.push(json!({"category": category, "intent": intent, "level": level, "text": "Synthetic verdict"}));
            }
        }
        for card in &cards {
            let texts: Vec<Value> = if category == "love" {
                STATUSES
                    .iter()
                    .map(|status| json!({"status_key": status, "keyword": "K", "meaning": "M", "advice": "A"}))
                    .collect()
            } else {
                vec![json!({"keyword": "K", "meaning": "M", "advice": "A"})]
            };
            base_rows.push(json!({"card_key": card["card_key"], "category": category, "score": 7, "texts": texts}));
        }
    }
    let templates: Vec<Value> = TEMPLATES
        .iter()
        .map(|key| json!({"key": key, "text": "{card} - {meaning}[[ ({person_trait})]]"}))
        .collect();
    json!({
        "schema_version": 1,
        "release_id": id,
        "cards": cards,
        "statuses": STATUSES.map(|status| json!({"status_key": status, "label": "Synthetic status"})),
        "contexts": contexts,
        "base_rows": base_rows,
        "templates": templates,
        "verdicts": verdicts,
        "rules": {
            "four_weights": {"numerators": {"past": 1, "present": 2, "future": 3, "expansion": 4}, "denominator": 10},
            "turn_weights": {"numerators": {"past": 2, "present": 3, "future": 5}, "denominator": 10},
            "bounds": {"low": {"numerator": 4, "denominator": 1}, "middle": {"numerator": 11, "denominator": 2}, "high": {"numerator": 7, "denominator": 1}}
        }
    })
}

pub fn bytes(doc: &Value) -> Vec<u8> {
    serde_json::to_vec(doc).unwrap()
}

fn card_keys(doc: &Value) -> Vec<String> {
    doc["cards"]
        .as_array()
        .unwrap()
        .iter()
        .map(|card| card["card_key"].as_str().unwrap().to_string())
        .collect()
}

/// Records that belong to no group (D58): card display names, status labels, templates.
pub fn single_records(doc: &Value) -> Vec<String> {
    let mut records: Vec<String> = card_keys(doc)
        .into_iter()
        .map(|key| format!("cards/{key}"))
        .collect();
    records.extend(STATUSES.iter().map(|key| format!("statuses/{key}")));
    records.extend(TEMPLATES.iter().map(|key| format!("templates/{key}")));
    records
}

/// Every `work` record except the score record `base_rows/the-fool/work` (its texts record
/// is kept), so confirming these plus the other groups leaves exactly 1 of 312 base scores
/// unconfirmed (scenario 22).
pub fn work_records_without_the_fool_score(doc: &Value) -> Vec<String> {
    let mut records = Vec::new();
    for key in card_keys(doc) {
        if key != "the-fool" {
            records.push(format!("base_rows/{key}/work"));
        }
        records.push(format!("base_rows/{key}/work/texts/default"));
    }
    for intent in ["direction", "clarify", "outcome"] {
        records.push(format!("contexts/work/{intent}"));
    }
    for level in 1..=4 {
        records.push(format!("verdicts/work/outcome/{level}"));
    }
    records
}

/// Uploads the launch release `id` (revision 1), submits it (revision 2) and confirms every
/// group and single record at revision 2. Returns the confirmed count.
pub fn publishable(app: &TestApp, id: &str) -> u64 {
    let admin = app.admin();
    let doc = launch_release(id);
    let created = app.upload(&admin, id, "", bytes(&doc));
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.json);
    let submitted = app.call(
        Method::POST,
        &format!("{RELEASES}/{id}/submit"),
        &admin,
        Some(json!({"revision": 1})),
    );
    assert_eq!(submitted.json["revision"], 2, "{}", submitted.json);
    let confirmed = app.call(
        Method::POST,
        &format!("{RELEASES}/{id}/confirmations"),
        &admin,
        Some(json!({"revision": 2, "review_ref": "synthetic-review", "records": single_records(&doc), "groups": ALL_GROUPS})),
    );
    assert_eq!(confirmed.status, StatusCode::OK, "{}", confirmed.json);
    confirmed.json["confirmed"].as_u64().unwrap()
}
