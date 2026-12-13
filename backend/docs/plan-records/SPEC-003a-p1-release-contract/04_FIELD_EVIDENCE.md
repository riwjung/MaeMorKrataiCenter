---
model: sonnet
effort: medium
reason: "This task hashes normalized field values and defines the portable evidence record."
---

# Task 04 · Canonical field confirmation evidence

Read [00_OVERVIEW.md](00_OVERVIEW.md) first. Apply the steps in order from the backend workspace root.

## Objective

Make reviewer confirmation follow an individual typed field across normalized imports and release copies. Implement the pure content side of D25 and D34.

## Harness

Use the crate and fixtures from the preceding tasks. The evidence test declares a synthetic release in the test file.

## Tests

Write `engine-a/tests/evidence.rs`.

````rust
use backend_engine_a::knowledge::{parse_release_json, FieldKey};

const RELEASE: &str = r#"{
    "schema_version": 1,
    "release_id": "before",
    "cards": [{"card_key":"c01","display_name":"C01"}],
    "base_rows": [{
        "card_key":"c01","category":"work","score":7,
        "texts":[{"keyword":"Same","meaning":"Same","condition":""}]
    }],
    "templates":[{"key":"past","text":"{card} — {meaning}"}],
    "rules":{
        "four_weights":{"numerators":{"past":10,"present":20,"future":30,"expansion":40},"denominator":100},
        "turn_weights":{"numerators":{"past":1,"present":1,"future":1},"denominator":3},
        "bounds":{"low":{"numerator":8,"denominator":2},"middle":{"numerator":11,"denominator":2},"high":{"numerator":7,"denominator":1}}
    }
}"#;

fn field(record: &str, field: &str) -> FieldKey {
    FieldKey {
        record: record.into(),
        field: field.into(),
    }
}

#[test]
fn scenario_29_evidence_binds_to_the_exact_field_and_survives_a_release_copy() {
    let before = parse_release_json(RELEASE.as_bytes()).unwrap();
    let changed = RELEASE
        .replace("before", "new-release")
        .replace("C01", "C01 revised");
    let after = parse_release_json(changed.as_bytes()).unwrap();
    let name = field("cards/c01", "display_name");
    let score = field("base_rows/c01/work", "score");
    let keyword = field("base_rows/c01/work/texts/default", "keyword");
    let meaning = field("base_rows/c01/work/texts/default", "meaning");
    assert_ne!(before.field_digest(&name), after.field_digest(&name));
    assert!(before.field_digest(&score).is_some());
    assert_eq!(before.field_digest(&score), after.field_digest(&score));
    assert_ne!(before.field_digest(&keyword), before.field_digest(&meaning));
    assert_eq!(
        before.field_digest(&field(&keyword.record, "condition")),
        None
    );
    assert_eq!(before.field_digest(&field("release", "id")), None);
    assert_eq!(
        before.field_digest(&score).unwrap(),
        [
            86, 32, 88, 192, 35, 111, 8, 55, 25, 30, 84, 52, 123, 117, 0, 224, 193, 48, 139, 104,
            167, 25, 10, 114, 161, 140, 5, 115, 104, 151, 170, 16
        ],
    );
}

#[test]
fn scenario_55_reduced_equivalent_rules_preserve_evidence_and_edits_only_change_the_rule() {
    let before = parse_release_json(RELEASE.as_bytes()).unwrap();
    let after = parse_release_json(
        RELEASE
            .replace(
                r#""numerator":8,"denominator":2"#,
                r#""numerator":4,"denominator":1"#,
            )
            .replace(
                r#""past":1,"present":1,"future":1"#,
                r#""past":0,"present":1,"future":2"#,
            )
            .as_bytes(),
    )
    .unwrap();
    for key in [
        field("rules", "four_weights"),
        field("rules", "bounds"),
        field("base_rows/c01/work", "score"),
        field("base_rows/c01/work/texts/default", "meaning"),
        field("templates/past", "text"),
    ] {
        assert!(before.field_digest(&key).is_some());
        assert_eq!(before.field_digest(&key), after.field_digest(&key));
    }
    let changed = field("rules", "turn_weights");
    assert_ne!(before.field_digest(&changed), after.field_digest(&changed));
}
````

## Red

```sh
cargo test --locked -p backend-engine-a --test evidence
```

Compilation exits 101 with E0432/E0599 for the absent `FieldKey` and `ReleaseSnapshot::field_digest`. Record that red result.

## Implementation

Replace `engine-a/Cargo.toml`.

````toml
[package]
name = "backend-engine-a"
version = "0.1.0"
edition = "2021"
rust-version = "1.85"
publish = false

[dependencies]
serde = { version = "1", features = ["derive"] }
serde_json = "1"
serde_path_to_error = "0.1"
sha2 = "0.10"
````

In `Cargo.lock`, replace only the `backend-engine-a` stanza from Task 03. Keep all other package stanzas and dependency resolutions.

Insert in place of the existing stanza in `Cargo.lock`.

````toml
[[package]]
name = "backend-engine-a"
version = "0.1.0"
dependencies = [
 "serde",
 "serde_json",
 "serde_path_to_error",
 "sha2",
]
````

Replace `engine-a/src/knowledge.rs`.

````rust
mod evidence;
pub use evidence::{Evidence, FieldKey};
mod types;
pub use types::*;
mod grammar;
pub use grammar::*;
mod shape;
mod snapshot;
mod wire;
pub use snapshot::*;
pub use wire::CardText;
````

Write `engine-a/src/knowledge/evidence.rs`.

````rust
use super::{wire::Document, ReleaseSnapshot, RowKey};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct FieldKey {
    pub record: String,
    pub field: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Evidence {
    pub field: FieldKey,
    pub value_digest: [u8; 32],
    pub actor_id: String,
    pub confirmed_at_unix_ms: i64,
    pub review_ref: String,
}

pub(super) type FieldDigests = BTreeMap<FieldKey, [u8; 32]>;

impl ReleaseSnapshot {
    pub fn field_digest(&self, field: &FieldKey) -> Option<[u8; 32]> {
        self.digests.get(field).copied()
    }
}

fn add<T: Serialize>(
    digests: &mut FieldDigests,
    record: &str,
    field: &str,
    value: Option<T>,
) -> Result<(), serde_json::Error> {
    if let Some(value) = value {
        let mut hasher = Sha256::new();
        hasher.update(b"engine-a/field/v1");
        for part in [
            record.as_bytes(),
            field.as_bytes(),
            serde_json::to_vec(&value)?.as_slice(),
        ] {
            hasher.update((part.len() as u64).to_be_bytes());
            hasher.update(part);
        }
        digests.insert(
            FieldKey {
                record: record.into(),
                field: field.into(),
            },
            hasher.finalize().into(),
        );
    }
    Ok(())
}

pub(super) fn text_record(row: &RowKey, status: Option<&super::StatusKey>) -> String {
    format!(
        "{row}/texts/{}",
        status.map_or("default", super::StatusKey::as_str)
    )
}

pub(super) fn build_digests(doc: &Document) -> Result<FieldDigests, serde_json::Error> {
    use super::{CardText, ContextKey, Score};

    let mut digests = FieldDigests::new();
    for item in &doc.cards {
        add(
            &mut digests,
            &format!("cards/{}", item.card_key),
            "display_name",
            item.display_name.as_deref(),
        )?;
    }
    for item in &doc.statuses {
        add(
            &mut digests,
            &format!("statuses/{}", item.status_key),
            "label",
            item.label.as_deref(),
        )?;
    }
    for item in &doc.contexts {
        add(
            &mut digests,
            &format!("contexts/{}/{}", item.category, item.intent),
            "mode",
            Some(item.mode),
        )?;
    }
    add(
        &mut digests,
        "rules",
        "four_weights",
        doc.rules.four_weights.as_ref(),
    )?;
    add(
        &mut digests,
        "rules",
        "turn_weights",
        doc.rules.turn_weights.as_ref(),
    )?;
    add(&mut digests, "rules", "bounds", doc.rules.bounds.as_ref())?;
    let mut row = |key: RowKey, score: Option<Score>, texts: &[CardText]| {
        add(&mut digests, &key.record(), "score", score)?;
        for text in texts {
            let record = text_record(&key, text.status_key.as_ref());
            for (field, value) in [
                ("keyword", &text.keyword),
                ("meaning", &text.meaning),
                ("condition", &text.condition),
                ("person_trait", &text.person_trait),
                ("advice", &text.advice),
            ] {
                add(&mut digests, &record, field, value.as_deref())?;
            }
        }
        Ok::<(), serde_json::Error>(())
    };
    for item in &doc.base_rows {
        row(
            RowKey::Base(item.card_key.clone(), item.category),
            item.score,
            &item.texts,
        )?;
    }
    for item in &doc.overrides {
        row(
            RowKey::Override(
                item.card_key.clone(),
                ContextKey {
                    category: item.category,
                    intent: item.intent,
                },
            ),
            item.score,
            &item.texts,
        )?;
    }
    for item in &doc.templates {
        let record = format!("templates/{}", item.key);
        add(&mut digests, &record, "text", item.text.as_deref())?;
        add(&mut digests, &record, "advice_target", item.advice_target)?;
    }
    for item in &doc.verdicts {
        add(
            &mut digests,
            &format!(
                "verdicts/{}/{}/{}",
                item.category,
                item.intent,
                item.level.get()
            ),
            "text",
            item.text.as_deref(),
        )?;
    }
    Ok(digests)
}
````

Replace `engine-a/src/knowledge/snapshot.rs`.

````rust
use super::{
    evidence::{build_digests, text_record, FieldDigests},
    wire::*,
    *,
};
use serde_path_to_error::Segment;
use std::collections::BTreeMap;

#[derive(Clone, Debug)]
pub struct CardRow {
    score: Option<Score>,
    texts: BTreeMap<Option<StatusKey>, CardText>,
}
impl CardRow {
    pub fn score(&self) -> Option<Score> {
        self.score
    }
    pub fn text(&self, status: Option<&StatusKey>) -> Option<&CardText> {
        self.texts.get(&status.cloned())
    }
}

#[derive(Debug)]
pub struct ReleaseSnapshot {
    pub(super) id: ReleaseId,
    canonical: Vec<u8>,
    pub(super) digests: FieldDigests,
    pub(super) cards: BTreeMap<CardKey, Option<String>>,
    pub(super) statuses: BTreeMap<StatusKey, Option<String>>,
    pub(super) contexts: BTreeMap<ContextKey, AnswerMode>,
    pub(super) rows: BTreeMap<RowKey, CardRow>,
    pub(super) templates: BTreeMap<TemplateKey, Template>,
    pub(super) verdicts: BTreeMap<(ContextKey, Level), Option<String>>,
    rules: Rules,
}
impl ReleaseSnapshot {
    pub fn id(&self) -> &ReleaseId {
        &self.id
    }
    pub fn canonical_json(&self) -> Vec<u8> {
        self.canonical.clone()
    }
    pub fn card_name(&self, key: &CardKey) -> Option<&str> {
        self.cards.get(key)?.as_deref()
    }
    pub fn supports_status(&self, key: &StatusKey) -> bool {
        self.statuses.contains_key(key)
    }
    pub fn status_label(&self, key: &StatusKey) -> Option<&str> {
        self.statuses.get(key)?.as_deref()
    }
    pub fn mode_for(&self, key: ContextKey) -> Option<AnswerMode> {
        self.contexts.get(&key).copied()
    }
    pub fn effective_row(&self, card: &CardKey, key: ContextKey) -> Option<(&RowKey, &CardRow)> {
        self.rows
            .get_key_value(&RowKey::Override(card.clone(), key))
            .or_else(|| {
                self.rows
                    .get_key_value(&RowKey::Base(card.clone(), key.category))
            })
    }
    pub fn template(&self, key: TemplateKey) -> Option<&Template> {
        self.templates.get(&key)
    }
    pub fn verdict(&self, key: ContextKey, level: Level) -> Option<&str> {
        self.verdicts.get(&(key, level))?.as_deref()
    }
    pub fn rules(&self) -> &Rules {
        &self.rules
    }
}

fn invalid(record: &str, field: &str) -> Diagnostic {
    Diagnostic::new(DiagnosticCode::InvalidValue, record, field)
}
fn text_ok(v: Option<&str>, record: &str, field: &str) -> Result<(), Diagnostic> {
    if v.is_some_and(|s| s.len() > 4096 || s.trim().is_empty()) {
        Err(invalid(record, field))
    } else {
        Ok(())
    }
}
fn insert<K: Ord, V>(
    map: &mut BTreeMap<K, V>,
    k: K,
    v: V,
    record: &str,
    field: &str,
) -> Result<(), Diagnostic> {
    if map.insert(k, v).is_some() {
        Err(Diagnostic::new(DiagnosticCode::DuplicateKey, record, field))
    } else {
        Ok(())
    }
}
fn reference(valid: bool, record: &str, field: &str) -> Result<(), Diagnostic> {
    if valid {
        Ok(())
    } else {
        Err(Diagnostic::new(
            DiagnosticCode::InvalidReference,
            record,
            field,
        ))
    }
}
fn checked_row(
    doc: &ReleaseSnapshot,
    key: &RowKey,
    card: &CardKey,
    category: Category,
    score: Option<Score>,
    texts: &mut [CardText],
) -> Result<CardRow, Diagnostic> {
    let record = key.record();
    reference(doc.cards.contains_key(card), &record, "card_key")?;
    texts.sort_by(|a, b| a.status_key.cmp(&b.status_key));
    let mut entries = BTreeMap::new();
    for t in texts {
        reference(
            match &t.status_key {
                Some(s) => category == Category::Love && doc.supports_status(s),
                None => category != Category::Love,
            },
            &record,
            "status_key",
        )?;
        let name = text_record(key, t.status_key.as_ref());
        for x in [&mut t.condition, &mut t.person_trait] {
            if x.as_deref() == Some("") {
                *x = None;
            }
        }
        for (field, value) in [
            ("keyword", &t.keyword),
            ("meaning", &t.meaning),
            ("condition", &t.condition),
            ("person_trait", &t.person_trait),
            ("advice", &t.advice),
        ] {
            text_ok(value.as_deref(), &name, field)?;
        }
        insert(
            &mut entries,
            t.status_key.clone(),
            t.clone(),
            &name,
            "status_key",
        )?;
    }
    Ok(CardRow {
        score,
        texts: entries,
    })
}

pub fn parse_release_json(input: &[u8]) -> Result<ReleaseSnapshot, Vec<Diagnostic>> {
    parse(input).map_err(|d| vec![d])
}
fn parse(input: &[u8]) -> Result<ReleaseSnapshot, Diagnostic> {
    if input.len() > 16 * 1024 * 1024 {
        return Err(invalid("input", "bytes"));
    }
    let mut de = serde_json::Deserializer::from_slice(input);
    let mut d: Document = serde_path_to_error::deserialize(&mut de).map_err(|e| {
        // Serde paths may contain hostile member names. Emit schema names and array offsets only.
        let mut record = String::from("input");
        let mut field = String::from("json");
        for segment in e.path().iter() {
            match segment {
                Segment::Seq { index } => {
                    record.push_str(&format!("/{index}"));
                    field = "json".into();
                }
                Segment::Map { key } if MEMBER_NAMES.contains(&key.as_str()) => {
                    record.push('/');
                    record.push_str(key);
                    field = key.clone();
                }
                _ => {}
            }
        }
        let code = if e.inner().to_string().starts_with("duplicate field `") {
            DiagnosticCode::DuplicateKey
        } else {
            DiagnosticCode::InvalidValue
        };
        Diagnostic::new(code, record, field)
    })?;
    de.end().map_err(|_| invalid("input", "json"))?;
    super::shape::check(input)?;
    if d.schema_version != 1 {
        return Err(invalid("input", "schema_version"));
    }
    d.cards.sort_by(|a, b| a.card_key.cmp(&b.card_key));
    d.statuses.sort_by(|a, b| a.status_key.cmp(&b.status_key));
    d.contexts.sort_by_key(|c| (c.category, c.intent));
    d.base_rows
        .sort_by(|a, b| (&a.card_key, a.category).cmp(&(&b.card_key, b.category)));
    d.overrides.sort_by(|a, b| {
        (&a.card_key, a.category, a.intent).cmp(&(&b.card_key, b.category, b.intent))
    });
    d.templates.sort_by_key(|t| t.key);
    d.verdicts.sort_by_key(|v| (v.category, v.intent, v.level));
    let mut s = ReleaseSnapshot {
        id: d.release_id.clone(),
        canonical: Vec::new(),
        digests: FieldDigests::new(),
        rules: d.rules.normalize()?,
        cards: BTreeMap::new(),
        statuses: BTreeMap::new(),
        contexts: BTreeMap::new(),
        rows: BTreeMap::new(),
        templates: BTreeMap::new(),
        verdicts: BTreeMap::new(),
    };
    for c in &d.cards {
        let r = format!("cards/{}", c.card_key);
        text_ok(c.display_name.as_deref(), &r, "display_name")?;
        insert(
            &mut s.cards,
            c.card_key.clone(),
            c.display_name.clone(),
            &r,
            "card_key",
        )?;
    }
    for t in &d.statuses {
        let r = format!("statuses/{}", t.status_key);
        text_ok(t.label.as_deref(), &r, "label")?;
        insert(
            &mut s.statuses,
            t.status_key.clone(),
            t.label.clone(),
            &r,
            "status_key",
        )?;
    }
    for c in &d.contexts {
        let k = ContextKey {
            category: c.category,
            intent: c.intent,
        };
        insert(
            &mut s.contexts,
            k,
            c.mode,
            &format!("contexts/{}/{}", k.category, k.intent),
            "intent",
        )?;
    }
    for b in &mut d.base_rows {
        let k = RowKey::Base(b.card_key.clone(), b.category);
        let row = checked_row(&s, &k, &b.card_key, b.category, b.score, &mut b.texts)?;
        let record = k.record();
        insert(&mut s.rows, k, row, &record, "card_key")?;
    }
    for b in &mut d.overrides {
        let ctx = ContextKey {
            category: b.category,
            intent: b.intent,
        };
        let k = RowKey::Override(b.card_key.clone(), ctx);
        let r = k.record();
        reference(s.mode_for(ctx).is_some(), &r, "intent")?;
        let row = checked_row(&s, &k, &b.card_key, b.category, b.score, &mut b.texts)?;
        insert(&mut s.rows, k, row, &r, "card_key")?;
    }
    for t in &d.templates {
        let r = format!("templates/{}", t.key);
        let template = Template::parse(t.key, t.text.as_deref(), t.advice_target)
            .map_err(|f| invalid(&r, f))?;
        insert(&mut s.templates, t.key, template, &r, "key")?;
    }
    for v in &d.verdicts {
        let ctx = ContextKey {
            category: v.category,
            intent: v.intent,
        };
        let r = format!("verdicts/{}/{}/{}", v.category, v.intent, v.level.get());
        reference(s.mode_for(ctx) == Some(AnswerMode::Verdict), &r, "intent")?;
        text_ok(v.text.as_deref(), &r, "text")?;
        insert(&mut s.verdicts, (ctx, v.level), v.text.clone(), &r, "level")?;
    }
    s.digests = build_digests(&d).map_err(|_| invalid("input", "json"))?;
    s.canonical = serde_json::to_vec(&d).map_err(|_| invalid("input", "json"))?;
    Ok(s)
}

const MEMBER_NAMES: &[&str] = &[
    "schema_version",
    "release_id",
    "cards",
    "statuses",
    "contexts",
    "rules",
    "base_rows",
    "overrides",
    "templates",
    "verdicts",
    "card_key",
    "display_name",
    "status_key",
    "label",
    "category",
    "intent",
    "mode",
    "score",
    "texts",
    "keyword",
    "meaning",
    "condition",
    "person_trait",
    "advice",
    "key",
    "text",
    "advice_target",
    "level",
    "four_weights",
    "turn_weights",
    "bounds",
    "numerators",
    "denominator",
    "numerator",
    "past",
    "present",
    "future",
    "expansion",
    "low",
    "middle",
    "high",
];
````

## Green

```sh
cargo test --locked -p backend-engine-a --test evidence
cargo test --locked -p backend-engine-a
```

The selected integration test reports 2 passed. The crate reports 9 passing integration tests in total.

```sh
cargo fmt --all --check
cargo clippy --locked -p backend-engine-a --all-targets -- -D warnings
cargo clippy --locked -p backend-engine-a --target wasm32-unknown-unknown -- -D warnings
```

All three checks exit 0.
