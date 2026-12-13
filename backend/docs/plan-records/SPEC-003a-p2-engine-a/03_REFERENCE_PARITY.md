---
model: sonnet
effort: medium
reason: "Verifies production row selection and exact rules against the complete independent oracle."
---

# Check every Python reference vector

Read [00_OVERVIEW.md](00_OVERVIEW.md) before applying this task. Run the listed commands from `backend/`.

## Harness

Use the checked-in `docs/reference/engine-a/vectors.json` at the repository root. The Rust test module reads it with `include_str!` and checks the declared count, unique IDs and every expected field.

Append this exact block to `engine-a/src/evaluation.rs`.

```rust
#[cfg(test)]
mod parity;
```


## Tests

Create `engine-a/src/evaluation/parity.rs` with these exact contents.

```rust
use serde_json::{json, Value};
use std::collections::BTreeSet;

fn projection(_v: &Value, _config: &Value) -> Value {
    json!({})
}

#[test]
fn every_reference_vector_matches() {
    let pack: Value = serde_json::from_str(include_str!(
        "../../../../docs/reference/engine-a/vectors.json"
    ))
    .unwrap();
    let all = pack["vectors"].as_array().unwrap();
    assert_eq!(pack["count"].as_u64().unwrap(), all.len() as u64);
    assert!(all.len() >= 1_211);
    let mut seen = BTreeSet::new();
    for v in all {
        let id = v["id"].as_str().unwrap();
        assert!(seen.insert(id), "duplicate vector {id}");
        let config = v["config"].as_str().unwrap();
        let got = projection(v, &pack["configs"][config]);
        assert_eq!(got, v["expect"], "reference vector {id}");
    }
    assert_eq!(seen.len(), all.len());
}
```


## Red

Run `cargo test --locked -p backend-engine-a --lib every_reference_vector_matches`. The stub projection differs from the first vector's expected object.

## Implementation

Replace `engine-a/src/evaluation/parity.rs` with these exact contents.

```rust
use super::{numerical, selected};
use crate::knowledge::{parse_release_json, AnswerMode, CardKey, ReadingContext, Score};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

fn fraction(s: &str) -> (u32, u32) {
    let (n, d) = s.split_once('/').unwrap_or((s, "1"));
    (n.parse().unwrap(), d.parse().unwrap())
}

fn weights(values: &Value, positions: &[&str]) -> Value {
    let values = values.as_array().unwrap();
    assert_eq!(positions.len(), values.len());
    let fractions: Vec<_> = values
        .iter()
        .map(|v| fraction(v.as_str().unwrap()))
        .collect();
    let denominator: u32 = fractions.iter().map(|&(_, d)| d).product();
    let numerators: BTreeMap<_, _> = positions
        .iter()
        .copied()
        .zip(fractions.iter().map(|&(n, d)| n * (denominator / d)))
        .collect();
    json!({"numerators": numerators, "denominator": denominator})
}

fn bound(value: &Value) -> Value {
    let (n, d) = fraction(value.as_str().unwrap());
    json!({"numerator": n, "denominator": d})
}

fn release(v: &Value, config: &Value) -> Value {
    let reading = &v["reading"];
    let mut names = BTreeSet::new();
    let mut contexts = BTreeMap::new();
    let ctx = (
        reading["category"].as_str().unwrap(),
        reading["intent"].as_str().unwrap(),
    );
    contexts.insert(ctx, reading["mode"].as_str().unwrap());
    for card in reading["cards"].as_array().unwrap() {
        names.insert(card.as_str().unwrap());
    }
    let mut input_rows = |field: &str, is_override: bool| {
        v.get(field)
            .map(|rows| rows.as_array().unwrap().as_slice())
            .unwrap_or_default()
            .iter()
            .map(|row| {
                let key = row["card"].as_str().unwrap();
                names.insert(key);
                let category = row["category"].as_str().unwrap();
                let status = (category == "love").then_some("vector");
                let text = |key| row[key].as_str().filter(|s| !s.is_empty());
                let mut dest = json!({
                    "card_key":key, "category":category, "score":row["score"],
                    "texts":[{"status_key":status,"keyword":"K","meaning":"M",
                        "condition":text("condition"),"advice":text("advice")}],
                });
                if is_override {
                    let intent = row["intent"].as_str().unwrap();
                    contexts.entry((category, intent)).or_insert("verdict");
                    dest["intent"] = json!(intent);
                }
                dest
            })
            .collect::<Vec<_>>()
    };
    let base = input_rows("cards", false);
    let overrides = input_rows("overrides", true);
    let bounds = config["ladder"].as_array().unwrap();
    assert_eq!(bounds.len(), 3);
    assert_eq!(config["amplify_delta"], 2);
    assert_eq!(config["cap_delta"], 2);
    json!({
        "schema_version":1,"release_id":"parity",
        "cards":names.iter().map(|k| json!({"card_key":k,"display_name":k})).collect::<Vec<_>>(),
        "contexts":contexts.iter().map(|(&(c,i),m)|json!({"category":c,"intent":i,"mode":m})).collect::<Vec<_>>(),
        "statuses":[{"status_key":"vector","label":"Vector"}],
        "base_rows":base,"overrides":overrides,
        "rules":{
            "four_weights":weights(&config["weights"], &["past","present","future","expansion"]),
            "turn_weights":weights(&config["turn_weights"], &["past","present","future"]),
            "bounds":{"low":bound(&bounds[0]),"middle":bound(&bounds[1]),"high":bound(&bounds[2])}
        }
    })
}

fn projection(v: &Value, config: &Value) -> Value {
    let ctx = &v["reading"];
    let category = ctx["category"].as_str().unwrap();
    let context = ReadingContext {
        key: crate::knowledge::ContextKey {
            category: category.parse().unwrap(),
            intent: ctx["intent"].as_str().unwrap().parse().unwrap(),
        },
        status: (category == "love").then(|| "vector".parse().unwrap()),
    };
    let chars: Vec<CardKey> = ctx["cards"]
        .as_array()
        .unwrap()
        .iter()
        .map(|key| key.as_str().unwrap().parse().unwrap())
        .collect();
    let cards: [CardKey; 4] = chars.try_into().unwrap();
    let release = parse_release_json(&serde_json::to_vec(&release(v, config)).unwrap())
        .unwrap_or_else(|err| panic!("invalid oracle adapter for {}: {err:?}", v["id"]));
    let mode: AnswerMode = ctx["mode"].as_str().unwrap().parse().unwrap();
    assert_eq!(super::mode(&release, &context), Ok(mode));
    let selection = cards.each_ref().map(|card| {
        // The numerical reference has no presentation readiness. Some advice vectors
        // carry an empty action. Separate rendering tests cover the D22 action requirement.
        selected(&release, &context, card, false)
    });
    let missing: Vec<_> = selection
        .iter()
        .zip(&cards)
        .filter(|(row, _)| row.is_err())
        .map(|(_, key)| key.as_str())
        .collect();
    if !missing.is_empty() {
        return json!({"status":"needs_owner","missing":missing});
    }
    let [p, q, r, x] = selection.map(|row| row.unwrap_or_else(|_| unreachable!()));
    let scores = [p.score, q.score, r.score, x.score];
    let role = numerical::role(r.score, x.score);
    let verdict = numerical::verdict(release.rules(), mode, scores, role).unwrap();
    let action = x.text.advice.as_deref().unwrap_or_default();
    let condition = r
        .text
        .condition
        .as_deref()
        .or(x.text.condition.as_deref())
        .unwrap_or_default();
    json!({
        "status":"ok","scores":scores.map(Score::get),"role":role.as_str(),
        "advise":!action.is_empty(),"action":action,"condition":condition,
        "total":verdict.as_ref().map(|result| f64::from(result.rounded_hundredths) / 100.0),
        "level":verdict.as_ref().map(|result| result.level.get()),
        "level_before_turn":verdict.as_ref().and_then(|result| result.level_before_turn.map(|v| v.get())),
    })
}

#[test]
fn every_reference_vector_matches() {
    let pack: Value = serde_json::from_str(include_str!(
        "../../../../docs/reference/engine-a/vectors.json"
    ))
    .unwrap();
    let all = pack["vectors"].as_array().unwrap();
    assert_eq!(pack["count"].as_u64().unwrap(), all.len() as u64);
    assert!(all.len() >= 1_211);
    let mut seen = BTreeSet::new();
    for v in all {
        let id = v["id"].as_str().unwrap();
        assert!(seen.insert(id), "duplicate vector {id}");
        let config = v["config"].as_str().unwrap();
        let got = projection(v, &pack["configs"][config]);
        assert_eq!(got, v["expect"], "reference vector {id}");
    }
    assert_eq!(seen.len(), all.len());
}
```


## Green

Run `cargo test --locked -p backend-engine-a`. The parity test compares all 1,211 records in the current reference. The baseline, follow-up and p1 tests also pass.

Run `cargo fmt --all -- --check`, `cargo clippy --locked -p backend-engine-a --all-targets -- -D warnings`, and `cargo check --locked -p backend-engine-a --target wasm32-unknown-unknown`. All exit successfully.

From `backend/`, use this independent check after an approved change to the oracle. It compares the generated values in memory.

```sh
PYTHONPATH=../docs/reference/engine-a python3 -B - <<'PYTHON'
import json
from pathlib import Path
from make_vectors import build

reference = json.loads(Path("../docs/reference/engine-a/vectors.json").read_text())
generated = json.loads(json.dumps(build()))
assert reference["count"] == len(reference["vectors"]) == len(generated)
assert reference["vectors"] == generated
PYTHON
```
