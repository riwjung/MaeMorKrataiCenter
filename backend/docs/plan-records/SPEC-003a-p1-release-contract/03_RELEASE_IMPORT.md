---
model: sonnet
effort: medium
reason: "This task adds a bounded closed import format and release-local lookups."
---

# Task 03 · Validated release import and canonical identity

Read [00_OVERVIEW.md](00_OVERVIEW.md) first. Apply the steps in order from the backend workspace root.

## Objective

Implement D24, D29, D32 and D33 at the domain boundary. Check structurally valid drafts without requiring publication content and select overrides as whole rows.

## Harness

Use the pure crate harness from Task 02. Add the two JSON dependencies for the test and update the locked package.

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
````

In `Cargo.lock`, replace only the `backend-engine-a` stanza from Task 01. Keep all other package stanzas and dependency resolutions.

Insert in place of the existing stanza in `Cargo.lock`.

````toml
[[package]]
name = "backend-engine-a"
version = "0.1.0"
dependencies = [
 "serde",
 "serde_json",
 "serde_path_to_error",
]
````



## Tests

Write `engine-a/tests/import.rs`.

````rust
use backend_engine_a::knowledge::*;
use serde_json::{json, Value};
fn load(extra: Value) -> Result<ReleaseSnapshot, Vec<Diagnostic>> {
    let mut doc = json!({"schema_version":1,"release_id":"fixture"});
    doc.as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    parse_release_json(&serde_json::to_vec(&doc).unwrap())
}
#[test]
fn canonical_identity_ignores_order_and_absence_but_preserves_text_bytes() {
    let a=load(json!({"cards":[{"card_key":"z","display_name":" é "},{"card_key":"a","display_name":null}],"base_rows":[{"card_key":"a","category":"work","texts":[{"condition":"","person_trait":""}]}],"rules":{"turn_weights":{"denominator":6,"numerators":{"past":2,"present":2,"future":2}}}})).unwrap();
    let b=load(json!({"rules":{"turn_weights":{"numerators":{"present":1,"future":1,"past":1},"denominator":3}},"cards":[{"card_key":"a"},{"display_name":" é ","card_key":"z"}],"statuses":[],"base_rows":[{"texts":[{}],"category":"work","card_key":"a"}]})).unwrap();
    assert_eq!(a.canonical_json(), b.canonical_json());
    assert_eq!(b.card_name(&"z".parse().unwrap()), Some(" é "));
    assert_eq!(
        parse_release_json(&a.canonical_json())
            .unwrap()
            .canonical_json(),
        a.canonical_json()
    );
}
#[test]
fn scenario_39_score_error_has_location_and_no_data() {
    let e = load(json!({"base_rows":[{"card_key":"a","category":"work","score":11}]})).unwrap_err();
    assert_eq!(e[0].field, "score");
    assert!(e[0].record.contains("/0/"));
    let e = load(json!({"cards":[{"card_key":"PRIVATE ANSWER"}]})).unwrap_err();
    assert!(!format!("{e:?}").contains("PRIVATE"));
}
#[test]
fn scenario_54_rejects_duplicate_members_keys_references_and_rules() {
    for (fragment, code) in [
        (
            r#""cards":[{"card_key":"a","card_\u006bey":"b"}]"#,
            DiagnosticCode::DuplicateKey,
        ),
        (
            r#""cards":[{"card_key":"a"},{"card_key":"a"}]"#,
            DiagnosticCode::DuplicateKey,
        ),
        (
            r#""cards":[{"card_key":"a","source":"PRIVATE"}]"#,
            DiagnosticCode::InvalidValue,
        ),
        (
            r#""base_rows":[{"card_key":"a","category":"work"}]"#,
            DiagnosticCode::InvalidReference,
        ),
        (
            r#""rules":{"turn_weights":{"denominator":6,"numerators":{"past":1,"present":1,"future":1}}}"#,
            DiagnosticCode::InvalidValue,
        ),
        (
            r#""rules":{"turn_weights":{"denominator":3,"numerators":{"past":1,"present":1,"future":1,"expansion":null}}}"#,
            DiagnosticCode::InvalidValue,
        ),
        (
            r#""verdicts":[{"category":"work","intent":"direction","level":1}]"#,
            DiagnosticCode::InvalidReference,
        ),
        (r#""cards":[["a",null]]"#, DiagnosticCode::InvalidValue),
        (r#""rules":[]"#, DiagnosticCode::InvalidValue),
        (
            r#""templates":[{"key":{"past":null}}]"#,
            DiagnosticCode::InvalidValue,
        ),
    ] {
        let bytes = format!(r#"{{"schema_version":1,"release_id":"r",{fragment}}}"#);
        assert_eq!(
            parse_release_json(bytes.as_bytes()).unwrap_err()[0].code,
            code,
            "{fragment}"
        );
    }
    assert!(load(json!({"cards":[{"card_key":"a","display_name":"ก".repeat(1366)}]})).is_err());
    assert!(parse_release_json(&vec![b' '; 16 * 1024 * 1024 + 1]).is_err());
}
#[test]
fn override_is_one_row_and_metadata_is_release_local() {
    let doc=load(json!({"cards":[{"card_key":"a","display_name":"A"}],"statuses":[{"status_key":"single","label":"One"}],"contexts":[{"category":"love","intent":"direction","mode":"advice"}],"base_rows":[{"card_key":"a","category":"love","score":7,"texts":[{"status_key":"single","meaning":"BASE"}]}],"overrides":[{"card_key":"a","category":"love","intent":"direction"}]})).unwrap();
    let card = "a".parse().unwrap();
    let status = "single".parse().unwrap();
    let k = ContextKey {
        category: Category::Love,
        intent: Intent::Direction,
    };
    assert_eq!(doc.status_label(&status), Some("One"));
    let (key, row) = doc.effective_row(&card, k).unwrap();
    assert!(matches!(key, RowKey::Override(..)));
    assert_eq!(row.score(), None);
    assert!(row.text(Some(&status)).is_none());
    assert_eq!(
        doc.effective_row(
            &card,
            ContextKey {
                intent: Intent::Clarify,
                ..k
            }
        )
        .unwrap()
        .1
        .score()
        .unwrap()
        .get(),
        7
    );
}
````

## Red

```sh
cargo test --locked -p backend-engine-a --test import
```

Compilation exits 101 with E0412/E0425 for the absent `ReleaseSnapshot` and `parse_release_json`. Record the missing API before registering the import modules.

## Implementation

Replace `engine-a/src/knowledge.rs`.

````rust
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

Write `engine-a/src/knowledge/shape.rs`.

````rust
use serde::de::{DeserializeSeed, Deserializer, IgnoredAny, MapAccess, SeqAccess, Visitor};
use std::fmt;

#[derive(Clone, Copy)]
enum Shape {
    Object,
    Records,
    Leaf,
}
impl Shape {
    fn member(key: &str) -> Self {
        match key {
            "cards" | "statuses" | "contexts" | "base_rows" | "overrides" | "templates"
            | "verdicts" | "texts" => Self::Records,
            "rules" | "four_weights" | "turn_weights" | "bounds" | "numerators" | "low"
            | "middle" | "high" => Self::Object,
            _ => Self::Leaf,
        }
    }
}
impl<'de> DeserializeSeed<'de> for Shape {
    type Value = ();
    fn deserialize<D: Deserializer<'de>>(self, d: D) -> Result<(), D::Error> {
        match self {
            Self::Object => d.deserialize_map(self),
            Self::Records => d.deserialize_seq(self),
            Self::Leaf => serde::Deserialize::deserialize(d)
                .map(|_: IgnoredAny| ())
                .map(|_| ()),
        }
    }
}
impl<'de> Visitor<'de> for Shape {
    type Value = ();
    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("v1 object or record array")
    }
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<(), A::Error> {
        while let Some(key) = map.next_key::<String>()? {
            // The typed pass has already rejected every unrecognized member. Nullable
            // rule groups may contain null. The surrounding object still has a fixed shape.
            if matches!(key.as_str(), "four_weights" | "turn_weights" | "bounds") {
                map.next_value_seed(NullableObject)?;
            } else {
                map.next_value_seed(Shape::member(&key))?;
            }
        }
        Ok(())
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<(), A::Error> {
        while seq.next_element_seed(Shape::Object)?.is_some() {}
        Ok(())
    }
}
struct NullableObject;
impl<'de> DeserializeSeed<'de> for NullableObject {
    type Value = ();
    fn deserialize<D: Deserializer<'de>>(self, d: D) -> Result<(), D::Error> {
        d.deserialize_option(self)
    }
}
impl<'de> Visitor<'de> for NullableObject {
    type Value = ();
    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("object or null")
    }
    fn visit_none<E: serde::de::Error>(self) -> Result<(), E> {
        Ok(())
    }
    fn visit_some<D: Deserializer<'de>>(self, d: D) -> Result<(), D::Error> {
        Shape::Object.deserialize(d)
    }
}
pub(super) fn check(input: &[u8]) -> Result<(), super::Diagnostic> {
    let mut d = serde_json::Deserializer::from_slice(input);
    let mut track = serde_path_to_error::Track::new();
    Shape::Object
        .deserialize(serde_path_to_error::Deserializer::new(&mut d, &mut track))
        .map_err(|_| {
            super::Diagnostic::new(
                super::DiagnosticCode::InvalidValue,
                format!("input/{}", track.path()),
                "shape",
            )
        })
}
````

Write `engine-a/src/knowledge/wire.rs`.

````rust
use super::*;
use serde::{Deserialize, Serialize};
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CardText {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) status_key: Option<StatusKey>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub keyword: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub meaning: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub condition: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub person_trait: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub advice: Option<String>,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Card {
    pub(super) card_key: CardKey,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) display_name: Option<String>,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Status {
    pub(super) status_key: StatusKey,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) label: Option<String>,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Context {
    pub(super) category: Category,
    pub(super) intent: Intent,
    pub(super) mode: AnswerMode,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Base {
    pub(super) card_key: CardKey,
    pub(super) category: Category,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) score: Option<Score>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(super) texts: Vec<CardText>,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Override {
    pub(super) card_key: CardKey,
    pub(super) category: Category,
    pub(super) intent: Intent,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) score: Option<Score>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(super) texts: Vec<CardText>,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct TemplateRecord {
    pub(super) key: TemplateKey,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) advice_target: Option<Position>,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Verdict {
    pub(super) category: Category,
    pub(super) intent: Intent,
    pub(super) level: Level,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) text: Option<String>,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Numerators {
    pub(super) past: u32,
    pub(super) present: u32,
    pub(super) future: u32,
    #[serde(
        skip_serializing_if = "Option::is_none",
        default,
        deserialize_with = "some_number"
    )]
    pub(super) expansion: Option<u32>,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Weights {
    pub(super) numerators: Numerators,
    pub(super) denominator: u32,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Bounds {
    pub(super) low: Fraction,
    pub(super) middle: Fraction,
    pub(super) high: Fraction,
}
#[derive(Clone, Debug, Deserialize, Serialize, Default)]
#[serde(deny_unknown_fields)]
pub(super) struct WireRules {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) four_weights: Option<Weights>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) turn_weights: Option<Weights>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) bounds: Option<Bounds>,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Document {
    pub(super) schema_version: u8,
    pub(super) release_id: ReleaseId,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(super) cards: Vec<Card>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(super) statuses: Vec<Status>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(super) contexts: Vec<Context>,
    #[serde(default, skip_serializing_if = "WireRules::empty")]
    pub(super) rules: WireRules,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(super) base_rows: Vec<Base>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(super) overrides: Vec<Override>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(super) templates: Vec<TemplateRecord>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(super) verdicts: Vec<Verdict>,
}

fn some_number<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<u32>, D::Error> {
    u32::deserialize(d).map(Some)
}
impl WireRules {
    fn empty(&self) -> bool {
        self.four_weights.is_none() && self.turn_weights.is_none() && self.bounds.is_none()
    }
    pub(super) fn normalize(&mut self) -> Result<Rules, Diagnostic> {
        let bad = |field| Diagnostic::new(DiagnosticCode::InvalidValue, "rules", field);
        let mut rules = Rules::default();
        if let Some(w) = &mut self.four_weights {
            let n = &mut w.numerators;
            let result = WeightSet::checked(
                [
                    n.past,
                    n.present,
                    n.future,
                    n.expansion.ok_or_else(|| bad("four_weights"))?,
                ],
                w.denominator,
            )
            .ok_or_else(|| bad("four_weights"))?;
            let [past, present, future, expansion] = result.numerators;
            *n = Numerators {
                past,
                present,
                future,
                expansion: Some(expansion),
            };
            w.denominator = result.denominator;
            rules.four_weights = Some(result);
        }
        if let Some(w) = &mut self.turn_weights {
            let n = &mut w.numerators;
            if n.expansion.is_some() {
                return Err(bad("turn_weights"));
            }
            let result = WeightSet::checked([n.past, n.present, n.future], w.denominator)
                .ok_or_else(|| bad("turn_weights"))?;
            [n.past, n.present, n.future] = result.numerators;
            w.denominator = result.denominator;
            rules.turn_weights = Some(result);
        }
        if let Some(b) = &mut self.bounds {
            let result =
                Rules::checked_bounds([b.low, b.middle, b.high]).ok_or_else(|| bad("bounds"))?;
            [b.low, b.middle, b.high] = result;
            rules.bounds = Some(result);
        }
        Ok(rules)
    }
}
````

Write `engine-a/src/knowledge/snapshot.rs`.

````rust
use super::{wire::*, *};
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
        let name = format!(
            "{record}/texts/{}",
            t.status_key.as_ref().map_or("default", StatusKey::as_str)
        );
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
cargo test --locked -p backend-engine-a --test import
cargo test --locked -p backend-engine-a
```

The selected integration test reports 4 passed. The crate reports 7 passing integration tests in total.

```sh
cargo fmt --all --check
cargo clippy --locked -p backend-engine-a --all-targets -- -D warnings
cargo clippy --locked -p backend-engine-a --target wasm32-unknown-unknown -- -D warnings
```

All three checks exit 0.
