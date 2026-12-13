---
model: sonnet
effort: medium
reason: "This task validates coverage and current evidence over the release deck and whole-row selection."
---

# Task 05 · Publication readiness and launch coverage

Read [00_OVERVIEW.md](00_OVERVIEW.md) first. Apply the steps in order from the backend workspace root.

## Objective

Check 78-card release coverage, the 312 confirmed base scores, launch-specific requirements, reader evidence and all enabled answers before publishing.

## Harness

Use the existing Cargo harness. The synthetic launch generator reads the checked-in card IDs from `seed/cards.json` and replaces every content field with fixtures. The fixture confirmations are created only in tests.

## Tests

Write `engine-a/tests/readiness.rs`.

````rust
use backend_engine_a::knowledge::{
    parse_release_json, publication_issues, Diagnostic, DiagnosticCode, Evidence, FieldKey,
    ReleaseSnapshot,
};
use serde_json::{json, Value};

fn draft() -> Value {
    let catalog: Value = serde_json::from_str(include_str!("../../seed/cards.json")).unwrap();
    let cards: Vec<_> = catalog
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
            let mut texts = vec![json!({"keyword":"K", "meaning":"M", "advice":"A"})];
            if category == "love" {
                texts = statuses
                    .iter()
                    .map(|status| json!({"status_key":status, "keyword":"K", "meaning":"M", "advice":"A"}))
                    .collect();
            }
            base_rows.push(
                json!({"card_key":card["card_key"], "category":category, "score":7, "texts":texts}),
            );
        }
    }
    let templates: Vec<_> = [
        "past",
        "present",
        "future",
        "amplify",
        "cap",
        "confirm",
        "turn_after",
    ]
    .iter()
    .map(|key| json!({"key":key, "text":"{card} — {meaning}[[ ({person_trait})]]"}))
    .collect();
    json!({
        "schema_version":1, "release_id":"launch-fixture",
        "cards":cards,
        "statuses":statuses.map(|status| json!({"status_key":status, "label":"Synthetic status"})),
        "contexts":contexts, "base_rows":base_rows, "templates":templates, "verdicts":verdicts,
        "rules":{
            "four_weights":{"numerators":{"past":1,"present":2,"future":3,"expansion":4},"denominator":10},
            "turn_weights":{"numerators":{"past":2,"present":3,"future":5},"denominator":10},
            "bounds":{"low":{"numerator":4,"denominator":1},"middle":{"numerator":11,"denominator":2},"high":{"numerator":7,"denominator":1}}
        }
    })
}

fn load(doc: &Value) -> ReleaseSnapshot {
    parse_release_json(&serde_json::to_vec(doc).unwrap()).unwrap()
}

fn confirm(snapshot: &ReleaseSnapshot) -> Vec<Evidence> {
    publication_issues(snapshot, &[], false)
        .into_iter()
        .filter(|item| item.code == DiagnosticCode::Unconfirmed)
        .map(|item| {
            let field = FieldKey {
                record: item.record,
                field: item.field,
            };
            Evidence {
                value_digest: snapshot.field_digest(&field).unwrap(),
                field,
                actor_id: "staff-fixture".into(),
                confirmed_at_unix_ms: 1,
                review_ref: "synthetic-review".into(),
            }
        })
        .collect()
}

fn has(issues: &[Diagnostic], code: DiagnosticCode, record: &str, field: &str) -> bool {
    issues
        .iter()
        .any(|issue| issue.code == code && issue.record == record && issue.field == field)
}

#[test]
fn scenario_42_full_launch_has_312_confirmed_base_scores_and_the_16_exact_contexts() {
    let draft = draft();
    let snapshot = load(&draft);
    let evidence = confirm(&snapshot);
    assert_eq!(draft["contexts"].as_array().unwrap().len(), 16);
    assert_eq!(
        evidence
            .iter()
            .filter(|e| e.field.record.starts_with("base_rows/") && e.field.field == "score")
            .count(),
        312
    );
    assert_eq!(
        evidence
            .iter()
            .filter(|e| e.field.record.starts_with("verdicts/"))
            .count(),
        32
    );
    assert!(publication_issues(&snapshot, &evidence, true).is_empty());
    assert_eq!(
        publication_issues(&snapshot, &[], true).len(),
        evidence.len()
    );
}

#[test]
fn scenario_17_311_confirmed_scores_fail_and_312_cannot_cover_a_missing_rule() {
    let mut draft = draft();
    let snapshot = load(&draft);
    let mut evidence = confirm(&snapshot);
    evidence.retain(|e| e.field.record != "base_rows/the-fool/work" || e.field.field != "score");
    assert_eq!(
        publication_issues(&snapshot, &evidence, true),
        [Diagnostic::new(
            DiagnosticCode::Unconfirmed,
            "base_rows/the-fool/work",
            "score"
        )]
    );
    let evidence = confirm(&snapshot);
    draft["rules"].as_object_mut().unwrap().remove("bounds");
    assert_eq!(
        publication_issues(&load(&draft), &evidence, true),
        [Diagnostic::new(DiagnosticCode::Missing, "rules", "bounds")]
    );

    draft["base_rows"]
        .as_array_mut()
        .unwrap()
        .retain(|row| row["card_key"] != "the-fool" || row["category"] != "work");
    assert!(has(
        &publication_issues(&load(&draft), &evidence, true),
        DiagnosticCode::Missing,
        "base_rows/the-fool/work",
        "score",
    ));
}

#[test]
fn scenario_43_missing_required_text_is_keyed_to_the_selected_context() {
    let mut draft = draft();
    let evidence = confirm(&load(&draft));
    let row = draft["base_rows"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|row| row["card_key"] == "the-fool" && row["category"] == "work")
        .unwrap();
    for field in ["keyword", "meaning", "advice"] {
        row["texts"][0].as_object_mut().unwrap().remove(field);
    }
    draft["verdicts"]
        .as_array_mut()
        .unwrap()
        .retain(|v| v["category"] != "work" || v["level"] != 2);
    let issues = publication_issues(&load(&draft), &evidence, true);
    assert_eq!(issues.len(), 4);
    for field in ["keyword", "meaning", "advice"] {
        assert!(has(
            &issues,
            DiagnosticCode::Missing,
            "base_rows/the-fool/work/texts/default",
            field
        ));
    }
    assert!(has(
        &issues,
        DiagnosticCode::Missing,
        "verdicts/work/outcome/2",
        "text"
    ));
}

#[test]
fn scenario_24_partial_override_and_missing_love_variant_fail_without_inheritance() {
    let mut draft = draft();
    draft["overrides"] = json!([{"card_key":"the-fool", "category":"love", "intent":"direction", "score":7,
        "texts":[{"status_key":"single", "keyword":"K", "meaning":"M", "advice":"A"}]}]);
    let snapshot = load(&draft);
    let issues = publication_issues(&snapshot, &confirm(&snapshot), true);
    assert!(has(
        &issues,
        DiagnosticCode::Missing,
        "overrides/the-fool/love/direction/texts/complicated",
        "meaning"
    ));
    assert!(issues.iter().all(|issue| issue
        .record
        .starts_with("overrides/the-fool/love/direction/")));
}

#[test]
fn scenario_33_first_launch_requires_every_approved_status_and_the_context_matrix() {
    let mut draft = draft();
    draft["statuses"]
        .as_array_mut()
        .unwrap()
        .retain(|item| item["status_key"] != "ex_partner");
    for row in draft["base_rows"].as_array_mut().unwrap() {
        row["texts"]
            .as_array_mut()
            .unwrap()
            .retain(|text| text["status_key"] != "ex_partner");
    }
    for c in draft["contexts"].as_array_mut().unwrap() {
        if c["category"] == "work" && c["intent"] == "outcome" {
            c["intent"] = json!("contact");
        }
    }
    for v in draft["verdicts"].as_array_mut().unwrap() {
        if v["category"] == "work" {
            v["intent"] = json!("contact");
        }
    }
    let snapshot = load(&draft);
    let evidence = confirm(&snapshot);
    let issues = publication_issues(&snapshot, &evidence, true);
    assert_eq!(issues.len(), 3);
    assert!(has(
        &issues,
        DiagnosticCode::Missing,
        "statuses/ex_partner",
        "status_key"
    ));
    assert!(has(
        &issues,
        DiagnosticCode::Missing,
        "contexts/work/outcome",
        "mode"
    ));
    assert!(has(
        &issues,
        DiagnosticCode::InvalidValue,
        "contexts/work/contact",
        "mode"
    ));
    assert!(publication_issues(&snapshot, &evidence, false).is_empty());
}

#[test]
fn scenario_52_later_readiness_uses_its_release_deck_and_labels() {
    let mut doc = draft();
    let a = load(&doc);
    let evidence_a = confirm(&a);
    let card = doc["cards"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|card| card["card_key"] == "the-fool")
        .unwrap();
    card["card_key"] = json!("new-identity");
    card["display_name"] = json!("Renamed synthetic card");
    doc["statuses"][0]["label"] = json!("Renamed synthetic status");
    for row in doc["base_rows"].as_array_mut().unwrap() {
        if row["card_key"] == "the-fool" {
            row["card_key"] = json!("new-identity");
        }
    }
    let b = load(&doc);
    let evidence_b = confirm(&b);
    assert!(publication_issues(&b, &evidence_b, false).is_empty());
    let issues = publication_issues(&b, &evidence_b, true);
    assert_eq!(issues.len(), 2);
    assert!(has(
        &issues,
        DiagnosticCode::Missing,
        "cards/the-fool",
        "card_key"
    ));
    assert!(has(
        &issues,
        DiagnosticCode::InvalidValue,
        "cards/new-identity",
        "card_key"
    ));
    assert!(publication_issues(&a, &evidence_a, true).is_empty());
    assert_eq!(
        a.card_name(&"the-fool".parse().unwrap()),
        Some("Synthetic card")
    );
    assert_eq!(
        a.status_label(&"single".parse().unwrap()),
        Some("Synthetic status")
    );
}

#[test]
fn scenario_55_only_current_confirmations_count_for_edited_content_and_rules() {
    let mut doc = draft();
    let baseline = load(&doc);
    let evidence = confirm(&baseline);
    doc["release_id"] = json!("cloned");
    assert!(publication_issues(&load(&doc), &evidence, true).is_empty());
    doc["rules"]["turn_weights"]["numerators"] = json!({"past":3,"present":3,"future":4});
    doc["base_rows"][0]["score"] = json!(8);
    let card = doc["base_rows"][0]["card_key"].as_str().unwrap();
    let record = format!("base_rows/{card}/love");
    let updated = load(&doc);
    let issues = publication_issues(&updated, &evidence, true);
    assert_eq!(issues.len(), 2);
    assert!(has(
        &issues,
        DiagnosticCode::Unconfirmed,
        "rules",
        "turn_weights"
    ));
    assert!(has(&issues, DiagnosticCode::Unconfirmed, &record, "score"));

    let mut refreshed = confirm(&updated);
    refreshed
        .iter_mut()
        .find(|e| e.field.record == record && e.field.field == "score")
        .unwrap()
        .review_ref = "ก".repeat(43);
    assert_eq!(
        publication_issues(&updated, &refreshed, true),
        [Diagnostic::new(
            DiagnosticCode::Unconfirmed,
            record,
            "score"
        )]
    );
}

#[test]
fn supplied_optional_details_and_targets_need_evidence_before_rendering() {
    let mut doc = draft();
    let evidence = confirm(&load(&doc));
    let card = doc["base_rows"][0]["card_key"].as_str().unwrap().to_owned();
    let record = format!("base_rows/{card}/love/texts/single");
    doc["base_rows"][0]["texts"][0]["person_trait"] = json!("Trait");
    doc["base_rows"][0]["texts"][0]["condition"] = json!("Condition");
    doc["templates"][6]["advice_target"] = json!("past");
    let issues = publication_issues(&load(&doc), &evidence, true);
    assert_eq!(issues.len(), 3);
    assert!(has(
        &issues,
        DiagnosticCode::Unconfirmed,
        &record,
        "person_trait"
    ));
    assert!(has(
        &issues,
        DiagnosticCode::Unconfirmed,
        &record,
        "condition"
    ));
    assert!(has(
        &issues,
        DiagnosticCode::Unconfirmed,
        "templates/turn_after",
        "advice_target"
    ));
}

#[test]
fn scenario_50_structurally_valid_empty_draft_stays_incomplete() {
    let snapshot = load(&json!({"schema_version":1, "release_id":"incomplete"}));
    let issues = publication_issues(&snapshot, &[], true);
    assert!(has(&issues, DiagnosticCode::Missing, "cards", "deck_size"));
    assert!(has(
        &issues,
        DiagnosticCode::Missing,
        "rules",
        "four_weights"
    ));
    assert!(has(
        &issues,
        DiagnosticCode::Missing,
        "templates/past",
        "text"
    ));
}
````

## Red

```sh
cargo test --locked -p backend-engine-a --test readiness
```

Compilation exits 101 with E0432 for the absent `publication_issues`. Record this before registering the readiness module.

## Implementation

Replace `engine-a/src/knowledge.rs`.

````rust
mod evidence;
pub use evidence::{Evidence, FieldKey};
mod types;
pub use types::*;
mod grammar;
pub use grammar::*;
mod readiness;
pub use readiness::publication_issues;
mod shape;
mod snapshot;
mod wire;
pub use snapshot::*;
pub use wire::CardText;
````

Write `engine-a/src/knowledge/readiness.rs`.

````rust
use super::{evidence::text_record, *};
use std::collections::{BTreeMap, BTreeSet};

mod launch_deck;

const LAUNCH_STATUSES: &[&str] = &[
    "single",
    "crush",
    "talking",
    "complicated",
    "partnered",
    "ex_partner",
];

fn launch_contexts() -> BTreeMap<ContextKey, AnswerMode> {
    use Category::{Life, Love, Money, Work};
    use Intent::{Breakup, Clarify, Commitment, Contact, Direction, Feelings, Outcome, Reconcile};

    let mut contexts = BTreeMap::new();
    for &category in Category::ALL {
        for intent in [Direction, Clarify] {
            contexts.insert(ContextKey { category, intent }, AnswerMode::Advice);
        }
    }
    for intent in [Commitment, Breakup, Reconcile, Contact, Feelings] {
        contexts.insert(
            ContextKey {
                category: Love,
                intent,
            },
            AnswerMode::Verdict,
        );
    }
    for category in [Work, Money, Life] {
        contexts.insert(
            ContextKey {
                category,
                intent: Outcome,
            },
            AnswerMode::Verdict,
        );
    }
    contexts
}

fn launch_issues(snapshot: &ReleaseSnapshot, issues: &mut Vec<Diagnostic>) {
    for &card in launch_deck::KEYS {
        if !snapshot
            .cards
            .contains_key(&card.parse().expect("valid launch card key"))
        {
            issues.push(Diagnostic::new(
                DiagnosticCode::Missing,
                format!("cards/{card}"),
                "card_key",
            ));
        }
    }
    for card in snapshot.cards.keys() {
        if launch_deck::KEYS.binary_search(&card.as_str()).is_err() {
            issues.push(Diagnostic::new(
                DiagnosticCode::InvalidValue,
                format!("cards/{card}"),
                "card_key",
            ));
        }
    }
    for &status in LAUNCH_STATUSES {
        if !snapshot.supports_status(&status.parse().expect("valid launch status key")) {
            issues.push(Diagnostic::new(
                DiagnosticCode::Missing,
                format!("statuses/{status}"),
                "status_key",
            ));
        }
    }
    let expected = launch_contexts();
    for (context, mode) in &expected {
        let code = match snapshot.mode_for(*context) {
            Some(actual) if actual == *mode => continue,
            Some(_) => DiagnosticCode::InvalidValue,
            None => DiagnosticCode::Missing,
        };
        issues.push(Diagnostic::new(code, context_record(*context), "mode"));
    }
    for &context in snapshot.contexts.keys() {
        if !expected.contains_key(&context) {
            issues.push(Diagnostic::new(
                DiagnosticCode::InvalidValue,
                context_record(context),
                "mode",
            ));
        }
    }
}

fn context_record(key: ContextKey) -> String {
    format!("contexts/{}/{}", key.category, key.intent)
}

fn require(required: &mut BTreeSet<FieldKey>, record: &str, field: &str) {
    required.insert(FieldKey {
        record: record.into(),
        field: field.into(),
    });
}

fn require_text(required: &mut BTreeSet<FieldKey>, record: &str, mode: AnswerMode) {
    require(required, record, "keyword");
    require(required, record, "meaning");
    if mode == AnswerMode::Advice {
        require(required, record, "advice");
    }
}

fn mentions_person_trait(parts: &[TemplatePart]) -> bool {
    parts.iter().any(|part| match part {
        TemplatePart::Field(field) => *field == TemplateField::PersonTrait,
        TemplatePart::Optional(children) => mentions_person_trait(children),
        TemplatePart::Literal(_) => false,
    })
}

pub fn publication_issues(
    snapshot: &ReleaseSnapshot,
    evidence: &[Evidence],
    first_publication: bool,
) -> Vec<Diagnostic> {
    let mut issues = Vec::new();
    let mut required = BTreeSet::new();
    if snapshot.cards.len() != 78 {
        let code = if snapshot.cards.len() < 78 {
            DiagnosticCode::Missing
        } else {
            DiagnosticCode::InvalidValue
        };
        issues.push(Diagnostic::new(code, "cards", "deck_size"));
    }
    if first_publication {
        launch_issues(snapshot, &mut issues);
    }
    let uses_love = snapshot
        .contexts
        .keys()
        .any(|key| key.category == Category::Love);
    if uses_love && snapshot.statuses.is_empty() {
        issues.push(Diagnostic::new(
            DiagnosticCode::Missing,
            "statuses",
            "status_key",
        ));
    }
    for field in ["four_weights", "turn_weights", "bounds"] {
        require(&mut required, "rules", field);
    }
    let mut renders_person_trait = false;
    for key in TemplateKey::ALL {
        let record = format!("templates/{key}");
        require(&mut required, &record, "text");
        if let Some(template) = snapshot.template(*key) {
            if template.advice_target.is_some() {
                require(&mut required, &record, "advice_target");
            }
            renders_person_trait |= template.parts.as_deref().is_some_and(mentions_person_trait);
        }
    }
    for card in snapshot.cards.keys() {
        require(&mut required, &format!("cards/{card}"), "display_name");
        for &category in Category::ALL {
            require(
                &mut required,
                &RowKey::Base(card.clone(), category).record(),
                "score",
            );
        }
    }
    for status in snapshot.statuses.keys() {
        require(&mut required, &format!("statuses/{status}"), "label");
    }
    for (&context, mode) in &snapshot.contexts {
        let record = context_record(context);
        require(&mut required, &record, "mode");
        if *mode == AnswerMode::Verdict {
            for level in 1..=4 {
                require(
                    &mut required,
                    &format!("verdicts/{}/{}/{level}", context.category, context.intent),
                    "text",
                );
            }
        }
        for card in snapshot.cards.keys() {
            let selected = snapshot.effective_row(card, context);
            let base_key = RowKey::Base(card.clone(), context.category);
            let key = selected.map_or(&base_key, |(key, _)| key);
            require(&mut required, &key.record(), "score");

            let texts = selected.map(|(_, row)| &row.texts);
            // Report the first entirely missing variant for this row. Rechecking after
            // each correction finds the rest without expanding arbitrary draft statuses
            // into a deck-sized cross product of missing diagnostics.
            if context.category == Category::Love {
                if texts.map_or(0, BTreeMap::len) < snapshot.statuses.len() {
                    if let Some(status) = snapshot.statuses.keys().find(|&status| {
                        texts.is_none_or(|texts| !texts.contains_key(&Some(status.clone())))
                    }) {
                        require_text(&mut required, &text_record(key, Some(status)), *mode);
                    }
                }
            } else if texts.is_none_or(BTreeMap::is_empty) {
                require_text(&mut required, &text_record(key, None), *mode);
            }
            for (status, text) in texts.into_iter().flatten() {
                let record = text_record(key, status.as_ref());
                require_text(&mut required, &record, *mode);
                // Every selected card can be the expansion, whose advice and turn
                // condition can be included independently of the template.
                for (field, rendered) in [
                    ("advice", text.advice.is_some()),
                    ("condition", text.condition.is_some()),
                    (
                        "person_trait",
                        renders_person_trait && text.person_trait.is_some(),
                    ),
                ] {
                    if rendered {
                        require(&mut required, &record, field);
                    }
                }
            }
        }
    }
    let confirmed: BTreeSet<_> = evidence
        .iter()
        .filter(|e| {
            !e.actor_id.trim().is_empty()
                && !e.review_ref.trim().is_empty()
                && e.review_ref.len() <= 128
                && snapshot.field_digest(&e.field) == Some(e.value_digest)
        })
        .map(|e| &e.field)
        .collect();
    for field in required {
        let code = if snapshot.field_digest(&field).is_none() {
            DiagnosticCode::Missing
        } else if confirmed.contains(&field) {
            continue;
        } else {
            DiagnosticCode::Unconfirmed
        };
        issues.push(Diagnostic::new(code, field.record, field.field));
    }
    issues.sort_unstable();
    issues.dedup();
    issues
}
````

Write `engine-a/src/knowledge/readiness/launch_deck.rs`.

````rust
// Stable card keys recorded for the first publication.
pub(super) const KEYS: &[&str] = &[
    "ace-of-cups",
    "ace-of-pentacles",
    "ace-of-swords",
    "ace-of-wands",
    "death",
    "eight-of-cups",
    "eight-of-pentacles",
    "eight-of-swords",
    "eight-of-wands",
    "five-of-cups",
    "five-of-pentacles",
    "five-of-swords",
    "five-of-wands",
    "four-of-cups",
    "four-of-pentacles",
    "four-of-swords",
    "four-of-wands",
    "judgement",
    "justice",
    "king-of-cups",
    "king-of-pentacles",
    "king-of-swords",
    "king-of-wands",
    "knight-of-cups",
    "knight-of-pentacles",
    "knight-of-swords",
    "knight-of-wands",
    "nine-of-cups",
    "nine-of-pentacles",
    "nine-of-swords",
    "nine-of-wands",
    "page-of-cups",
    "page-of-pentacles",
    "page-of-swords",
    "page-of-wands",
    "queen-of-cups",
    "queen-of-pentacles",
    "queen-of-swords",
    "queen-of-wands",
    "seven-of-cups",
    "seven-of-pentacles",
    "seven-of-swords",
    "seven-of-wands",
    "six-of-cups",
    "six-of-pentacles",
    "six-of-swords",
    "six-of-wands",
    "strength",
    "temperance",
    "ten-of-cups",
    "ten-of-pentacles",
    "ten-of-swords",
    "ten-of-wands",
    "the-chariot",
    "the-devil",
    "the-emperor",
    "the-empress",
    "the-fool",
    "the-hanged-man",
    "the-hermit",
    "the-hierophant",
    "the-high-priestess",
    "the-lovers",
    "the-magician",
    "the-moon",
    "the-star",
    "the-sun",
    "the-tower",
    "the-world",
    "three-of-cups",
    "three-of-pentacles",
    "three-of-swords",
    "three-of-wands",
    "two-of-cups",
    "two-of-pentacles",
    "two-of-swords",
    "two-of-wands",
    "wheel-of-fortune",
];
````

In `engine-a/src/knowledge/snapshot.rs`, expose the text map to sibling modules. Change exactly this field declaration.

````diff
-    texts: BTreeMap<Option<StatusKey>, CardText>,
+    pub(super) texts: BTreeMap<Option<StatusKey>, CardText>,
````

## Green

```sh
cargo test --locked -p backend-engine-a --test readiness
cargo test --locked -p backend-engine-a
```

The selected integration test reports 9 passed. The crate reports 18 passing integration tests in total.

```sh
cargo fmt --all --check
cargo clippy --locked -p backend-engine-a --all-targets -- -D warnings
cargo clippy --locked -p backend-engine-a --target wasm32-unknown-unknown -- -D warnings
```

All three checks exit 0.
