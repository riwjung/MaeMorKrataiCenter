---
model: sonnet
effort: medium
reason: "Adds the typed baseline and display rendering against the validated release snapshot."
---

# Evaluate and render the three-card baseline

Read [00_OVERVIEW.md](00_OVERVIEW.md) before applying this task. Run the listed commands from `backend/`.

## Harness

The crate and validated knowledge API already exist from p1. Add the line `pub mod evaluation;` before `pub mod knowledge;` in `engine-a/src/lib.rs`.

Create `engine-a/src/evaluation.rs` with these exact contents.

```rust
use crate::knowledge::{CardKey, Diagnostic, Position, ReadingContext, ReleaseId, ReleaseSnapshot, RowKey, Score};

pub const UNAVAILABLE_ANSWER: &str = "ข้อมูลสำหรับคำอ่านนี้ยังไม่พร้อม";

#[derive(Debug, PartialEq, Eq)]
pub enum InputError {
    DisabledContext,
    InvalidStatus,
    ReleaseMismatch,
}

#[derive(Debug, Clone)]
pub struct PositionReading {
    pub position: Position,
    pub card_key: CardKey,
    pub text: String,
}

#[derive(Debug, Clone)]
pub struct Baseline {
    pub release_id: ReleaseId,
    pub context: ReadingContext,
    pub cards: [CardKey; 3],
    pub readings: [PositionReading; 3],
    pub scores: [Score; 3],
    pub row_keys: [RowKey; 3],
}

#[derive(Debug)]
pub struct NeedsOwner {
    pub release_id: ReleaseId,
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Debug)]
pub enum BaselineOutcome {
    Ready(Box<Baseline>),
    NeedsOwner(NeedsOwner),
}

pub fn baseline(
    _release: &ReleaseSnapshot,
    _context: &ReadingContext,
    _cards: [CardKey; 3],
) -> Result<BaselineOutcome, InputError> {
    Err(InputError::DisabledContext)
}
```


## Tests

Create `engine-a/tests/baseline.rs` with these exact contents.

```rust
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
```


## Red

Run `cargo test --locked -p backend-engine-a --test baseline`. The baseline stub returns `DisabledContext` for every input. Valid baseline, optional groups, missing-field diagnostics, and invalid-status cases fail.

## Implementation

Replace `engine-a/src/evaluation.rs` with these exact contents.

```rust
use crate::knowledge::{
    AnswerMode, CardKey, CardText, Category, Diagnostic, DiagnosticCode, Position, ReadingContext,
    ReleaseId, ReleaseSnapshot, RowKey, Score, TemplateField, TemplateKey, TemplatePart,
};

pub const UNAVAILABLE_ANSWER: &str = "ข้อมูลสำหรับคำอ่านนี้ยังไม่พร้อม";

#[derive(Debug, PartialEq, Eq)]
pub enum InputError {
    DisabledContext,
    InvalidStatus,
    ReleaseMismatch,
}

#[derive(Debug, Clone)]
pub struct PositionReading {
    pub position: Position,
    pub card_key: CardKey,
    pub text: String,
}

#[derive(Debug, Clone)]
pub struct Baseline {
    pub release_id: ReleaseId,
    pub context: ReadingContext,
    pub cards: [CardKey; 3],
    pub readings: [PositionReading; 3],
    pub scores: [Score; 3],
    pub row_keys: [RowKey; 3],
}

#[derive(Debug)]
pub struct NeedsOwner {
    pub release_id: ReleaseId,
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Debug)]
pub enum BaselineOutcome {
    Ready(Box<Baseline>),
    NeedsOwner(NeedsOwner),
}

fn missing(record: String, field: &str) -> Diagnostic {
    Diagnostic {
        code: DiagnosticCode::Missing,
        record,
        field: field.into(),
    }
}

fn mode(release: &ReleaseSnapshot, context: &ReadingContext) -> Result<AnswerMode, InputError> {
    let mode = release
        .mode_for(context.key)
        .ok_or(InputError::DisabledContext)?;
    match (&context.status, context.key.category) {
        (Some(key), Category::Love) if release.supports_status(key) => Ok(mode),
        (None, category) if category != Category::Love => Ok(mode),
        _ => Err(InputError::InvalidStatus),
    }
}

struct Selected<'a> {
    key: &'a RowKey,
    score: Score,
    text: &'a CardText,
    name: &'a str,
}

fn selected<'a>(
    release: &'a ReleaseSnapshot,
    context: &ReadingContext,
    card: &CardKey,
    require_action: bool,
) -> Result<Selected<'a>, Vec<Diagnostic>> {
    let Some((key, row)) = release.effective_row(card, context.key) else {
        return Err(vec![missing(
            format!("base_rows/{card}/{}", context.key.category),
            "score",
        )]);
    };
    let record = key.record();
    let variant = format!(
        "{record}/texts/{}",
        context.status.as_ref().map_or("default", |s| s.as_str())
    );
    let mut issues = Vec::new();
    let name = release.card_name(card);
    if name.is_none() {
        issues.push(missing(format!("cards/{card}"), "display_name"));
    }
    let score = row.score();
    if score.is_none() {
        issues.push(missing(record, "score"));
    }
    let text = row.text(context.status.as_ref());
    for (field, value) in [
        ("keyword", text.and_then(|t| t.keyword.as_deref())),
        ("meaning", text.and_then(|t| t.meaning.as_deref())),
    ] {
        if value.is_none() {
            issues.push(missing(variant.clone(), field));
        }
    }
    if require_action && text.and_then(|t| t.advice.as_deref()).is_none() {
        issues.push(missing(variant, "advice"));
    }
    match (name, score, text) {
        (Some(name), Some(score), Some(text)) if issues.is_empty() => Ok(Selected {
            key,
            score,
            text,
            name,
        }),
        _ => Err(issues),
    }
}

#[derive(Default)]
struct Rendered {
    text: String,
    has_action: bool,
    has_verdict: bool,
    has_condition: bool,
}

impl Rendered {
    fn append(&mut self, phrase: Self) {
        self.text.push_str(&phrase.text);
        self.has_action |= phrase.has_action;
        self.has_verdict |= phrase.has_verdict;
        self.has_condition |= phrase.has_condition;
    }
}

impl Selected<'_> {
    fn render(
        &self,
        release: &ReleaseSnapshot,
        key: TemplateKey,
        verdict: Option<&str>,
        inline_action: bool,
    ) -> Result<Rendered, Diagnostic> {
        let parts = release
            .template(key)
            .and_then(|t| t.parts.as_deref())
            .ok_or_else(|| missing(format!("templates/{key}"), "text"))?;
        let mut text = Rendered::default();
        for part in parts {
            match part {
                TemplatePart::Optional(group) => {
                    let mut phrase = Rendered {
                        has_action: text.has_action,
                        has_verdict: text.has_verdict,
                        has_condition: text.has_condition,
                        ..Rendered::default()
                    };
                    if group
                        .iter()
                        .all(|part| self.append(&mut phrase, part, verdict, inline_action))
                    {
                        text.append(phrase);
                    }
                }
                part => {
                    self.append(&mut text, part, verdict, inline_action);
                }
            }
        }
        if key == TemplateKey::TurnAfter && !text.has_condition {
            if let Some(condition) = self.text.condition.as_deref() {
                if !text.text.is_empty() {
                    text.text.push(' ');
                }
                text.text.push_str(condition);
            }
        }
        if text.text.trim().is_empty() {
            return Err(missing(format!("templates/{key}"), "text"));
        }
        Ok(text)
    }

    fn append(
        &self,
        output: &mut Rendered,
        part: &TemplatePart,
        verdict: Option<&str>,
        inline_action: bool,
    ) -> bool {
        let value = match part {
            TemplatePart::Literal(s) => Some(s.as_str()),
            TemplatePart::Field(field) => match field {
                TemplateField::Card => Some(self.name),
                TemplateField::Keyword => self.text.keyword.as_deref(),
                TemplateField::Meaning => self.text.meaning.as_deref(),
                TemplateField::Condition => self.text.condition.as_deref(),
                TemplateField::PersonTrait => self.text.person_trait.as_deref(),
                TemplateField::Advice if inline_action => self.text.advice.as_deref(),
                TemplateField::Advice => None,
                TemplateField::Verdict => verdict,
            },
            TemplatePart::Optional(_) => None,
        };
        if let Some(value) = value {
            // Each chosen field is rendered once. An omitted phrase discards its flags.
            let flag = match part {
                TemplatePart::Field(TemplateField::Advice) => &mut output.has_action,
                TemplatePart::Field(TemplateField::Verdict) => &mut output.has_verdict,
                TemplatePart::Field(TemplateField::Condition) => &mut output.has_condition,
                _ => {
                    output.text.push_str(value);
                    return true;
                }
            };
            if !*flag {
                output.text.push_str(value);
                *flag = true;
            }
            true
        } else {
            false
        }
    }
}

pub fn baseline(
    release: &ReleaseSnapshot,
    context: &ReadingContext,
    cards: [CardKey; 3],
) -> Result<BaselineOutcome, InputError> {
    let answer = mode(release, context)?;
    let positions = [
        (Position::Past, TemplateKey::Past),
        (Position::Present, TemplateKey::Present),
        (Position::Future, TemplateKey::Future),
    ];
    let mut rows = Vec::new();
    let mut diagnostics = Vec::new();
    for (card, (position, key)) in cards.iter().zip(positions) {
        match selected(release, context, card, answer == AnswerMode::Advice) {
            Ok(row) => match row.render(release, key, None, false) {
                Ok(text) => rows.push((
                    PositionReading {
                        position,
                        card_key: card.clone(),
                        text: text.text,
                    },
                    row.score,
                    row.key.clone(),
                )),
                Err(issue) => diagnostics.push(issue),
            },
            Err(issues) => diagnostics.extend(issues),
        }
    }
    if !diagnostics.is_empty() {
        return Ok(BaselineOutcome::NeedsOwner(NeedsOwner {
            release_id: release.id().clone(),
            diagnostics,
        }));
    }
    let rows: [(_, _, _); 3] = rows.try_into().expect("three complete baseline positions");
    let [(past, p, pk), (present, q, qk), (future, r, rk)] = rows;
    Ok(BaselineOutcome::Ready(Box::new(Baseline {
        release_id: release.id().clone(),
        context: context.clone(),
        cards,
        readings: [past, present, future],
        scores: [p, q, r],
        row_keys: [pk, qk, rk],
    })))
}
```


## Green

Run `cargo test --locked -p backend-engine-a --test baseline`. Four tests pass.

Run `cargo fmt --all -- --check`, `cargo clippy --locked -p backend-engine-a --all-targets -- -D warnings`, and `cargo check --locked -p backend-engine-a --target wasm32-unknown-unknown`. All exit successfully.
