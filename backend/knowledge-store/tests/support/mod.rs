// Shared by several test binaries of this crate; each binary uses a different subset.
#![allow(dead_code)]

use backend_engine_a::knowledge::{Evidence, FieldKey, ReleaseId, ReleaseSnapshot};
use backend_knowledge_store::{Header, ReleaseState, Stmt, CHUNK_BYTES};
use sha2::{Digest, Sha256};
use std::fmt::Write as _;

pub const RULES: &str = r#"{
    "four_weights":{"numerators":{"past":10,"present":20,"future":30,"expansion":40},"denominator":100},
    "turn_weights":{"numerators":{"past":1,"present":1,"future":1},"denominator":3},
    "bounds":{"low":{"numerator":8,"denominator":2},"middle":{"numerator":11,"denominator":2},"high":{"numerator":7,"denominator":1}}
}"#;

pub fn id(value: &str) -> ReleaseId {
    value.parse().unwrap()
}

/// A small valid release. `name` is the display name of card `c01`; `score` is the score of
/// base row `c01/work`.
pub fn release(release_id: &str, name: &str, score: u8) -> Vec<u8> {
    format!(
        r#"{{"schema_version":1,"release_id":"{release_id}","cards":[{{"card_key":"c01","display_name":"{name}"}}],"base_rows":[{{"card_key":"c01","category":"work","score":{score},"texts":[{{"keyword":"K","meaning":"M"}}]}}],"rules":{RULES}}}"#
    )
    .into_bytes()
}

/// `release` padded with trailing whitespace to exactly `size` bytes.
pub fn padded_release(release_id: &str, size: usize) -> Vec<u8> {
    let mut bytes = release(release_id, "C01", 7);
    assert!(bytes.len() <= size);
    bytes.resize(size, b' ');
    bytes
}

pub fn digest(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

pub fn header(
    bytes: &[u8],
    state: ReleaseState,
    revision: u64,
    evidence_generation: u64,
) -> Header {
    Header {
        state,
        revision,
        evidence_generation,
        payload_bytes: bytes.len(),
        digest: digest(bytes),
    }
}

pub fn upper_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        write!(out, "{byte:02X}").unwrap();
    }
    out
}

pub fn parts(bytes: &[u8]) -> Vec<Vec<u8>> {
    bytes.chunks(CHUNK_BYTES).map(<[u8]>::to_vec).collect()
}

/// `row_json` rows as `chunks_stmt` returns them, starting at `from`, at most 64.
pub fn chunk_rows(bytes: &[u8], from: usize) -> Vec<String> {
    bytes
        .chunks(CHUNK_BYTES)
        .enumerate()
        .skip(from)
        .take(64)
        .map(|(part, payload)| format!(r#"{{"part":{part},"payload":"{}"}}"#, upper_hex(payload)))
        .collect()
}

pub fn field(record: &str, name: &str) -> FieldKey {
    FieldKey {
        record: record.into(),
        field: name.into(),
    }
}

pub fn evidence_for(snapshot: &ReleaseSnapshot, record: &str, name: &str, actor: &str) -> Evidence {
    let key = field(record, name);
    Evidence {
        value_digest: snapshot.field_digest(&key).unwrap(),
        field: key,
        actor_id: actor.into(),
        confirmed_at_unix_ms: 1_700_000_000_000,
        review_ref: format!("ref-{actor}"),
    }
}

/// Every statement binds exactly the parameters its SQL names.
pub fn assert_bound(stmts: &[Stmt]) {
    for stmt in stmts {
        assert_eq!(stmt.max_placeholder(), stmt.params.len(), "{}", stmt.sql);
    }
}

pub fn sqls(stmts: &[Stmt]) -> Vec<&'static str> {
    stmts.iter().map(|stmt| stmt.sql).collect()
}

/// A complete launch release (78 cards, 16 contexts) that passes the readiness check once
/// `confirm_all` evidence is supplied. Mirrors `engine-a/tests/readiness.rs`.
pub fn launch_release(release_id: &str) -> Vec<u8> {
    use serde_json::{json, Value};
    let catalog: Value = serde_json::from_str(include_str!("../../../seed/cards.json")).unwrap();
    let cards: Vec<Value> = catalog
        .as_array()
        .unwrap()
        .iter()
        .map(|card| json!({"card_key":card["id"], "display_name":"Synthetic card"}))
        .collect();
    assert_eq!(cards.len(), 78);
    let statuses = [
        "single",
        "crush",
        "talking",
        "complicated",
        "partnered",
        "ex_partner",
    ];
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
                statuses
                    .iter()
                    .map(|status| json!({"status_key":status, "keyword":"K", "meaning":"M", "advice":"A"}))
                    .collect()
            } else {
                vec![json!({"keyword":"K", "meaning":"M", "advice":"A"})]
            };
            base_rows.push(
                json!({"card_key":card["card_key"], "category":category, "score":7, "texts":texts}),
            );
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
    .map(|key| json!({"key":key, "text":"{card} — {meaning}"}))
    .collect();
    let rules: Value = serde_json::from_str(RULES).unwrap();
    serde_json::to_vec(&json!({
        "schema_version":1, "release_id":release_id,
        "cards":cards,
        "statuses":statuses.map(|status| json!({"status_key":status, "label":"Synthetic status"})),
        "contexts":contexts, "base_rows":base_rows, "templates":templates, "verdicts":verdicts,
        "rules":rules
    }))
    .unwrap()
}

/// Evidence for every field the readiness check reports as unconfirmed.
pub fn confirm_all(snapshot: &ReleaseSnapshot) -> Vec<Evidence> {
    use backend_engine_a::knowledge::{publication_report, DiagnosticCode};
    publication_report(snapshot, &[], true)
        .issues
        .into_iter()
        .filter(|issue| issue.code == DiagnosticCode::Unconfirmed)
        .map(|issue| evidence_for(snapshot, &issue.record, &issue.field, "staff-fixture"))
        .collect()
}
