---
model: sonnet
effort: medium
reason: "Combines exact verdict arithmetic, role selection, rendering, and trace output."
---

# Calculate and render the four-card follow-up

Read [00_OVERVIEW.md](00_OVERVIEW.md) before applying this task. Run the listed commands from `backend/`.

## Harness

Create `engine-a/src/evaluation/numerical.rs` with these exact contents.

```rust
use crate::knowledge::Level;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppliedWeights {
    pub numerators: Vec<u32>,
    pub denominator: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExactTotal {
    pub numerator: i128,
    pub denominator: i128,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerdictTrace {
    pub weights: AppliedWeights,
    pub total: ExactTotal,
    pub rounded_hundredths: u16,
    pub level: Level,
    pub level_before_turn: Option<Level>,
}
```


Append this exact block to `engine-a/src/evaluation.rs`.

```rust
mod numerical;
use crate::knowledge::ExpansionRole;
pub use numerical::{AppliedWeights, ExactTotal, VerdictTrace};

#[derive(Debug, Clone)]
pub struct Trace {
    pub release_id: ReleaseId,
    pub scores: [Score; 4],
    pub row_keys: [RowKey; 4],
    pub role: ExpansionRole,
    pub verdict: Option<VerdictTrace>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Conclusion {
    Verdict {
        text: String,
        advice: Option<String>,
    },
    Advice {
        action: String,
        target: Position,
    },
}

#[derive(Debug, Clone)]
pub struct FollowUp {
    pub baseline: Baseline,
    pub expansion: PositionReading,
    pub role: ExpansionRole,
    pub conclusion: Conclusion,
    pub trace: Trace,
}

impl FollowUp {
    pub fn display_parts(&self) -> Vec<&str> {
        Vec::new()
    }
}

#[derive(Debug)]
pub enum FollowUpOutcome {
    Ready(Box<FollowUp>),
    NeedsOwner {
        baseline: Box<Baseline>,
        missing: NeedsOwner,
    },
}

pub fn expand(
    _release: &ReleaseSnapshot,
    _baseline: &Baseline,
    _card: CardKey,
) -> Result<FollowUpOutcome, InputError> {
    Err(InputError::ReleaseMismatch)
}
```


## Tests

Create `engine-a/tests/expansion.rs` with these exact contents.

```rust
use backend_engine_a::evaluation::*;
use backend_engine_a::knowledge::*;
use serde_json::{json, Value};

fn fixture(cat: &str, intent: &str, mode: &str, scores: [u8; 4]) -> Value {
    let keys = ["p", "q", "r", "x"];
    let mut rows = Vec::new();
    for (key, score) in keys.iter().zip(scores) {
        let mut texts = Vec::new();
        for status in if cat == "love" {
            vec![Some("one"), Some("two")]
        } else {
            vec![None]
        } {
            let label = status.unwrap_or("default");
            texts.push(json!({"status_key":status,"keyword":"K","meaning":format!("{key}-{label}"),"condition":format!("if-{key}"),"advice":format!("act-{key}-{label}")}));
        }
        rows.push(json!({"category":cat,"card_key":key,"score":score,"texts":texts}));
    }
    let contexts = json!([{"category":cat,"intent":intent,"mode":mode}]);
    let verdicts: Vec<_> = if mode == "verdict" {
        (1..=4).map(|level| json!({"category":cat,"intent":intent,"level":level,"text":format!("{cat}-{intent}-{level}")})).collect()
    } else {
        Vec::new()
    };
    let templates: Vec<_> = [
        "past",
        "present",
        "future",
        "amplify",
        "cap",
        "confirm",
        "turn_after",
    ]
    .map(|key| json!({"key":key,"text":format!("{key} {{meaning}}[[ {{condition}}]]") }))
    .into();
    json!({"schema_version":1,"release_id":"r1","contexts":contexts,
        "cards":keys.map(|k|json!({"card_key":k,"display_name":k})),
        "statuses":[{"status_key":"one","label":"One"},{"status_key":"two","label":"Two"}],
        "rules":{"four_weights":{"numerators":{"past":1,"present":2,"future":3,"expansion":4},"denominator":10},
            "turn_weights":{"numerators":{"past":2,"present":3,"future":5},"denominator":10},
            "bounds":{"low":{"numerator":4,"denominator":1},"middle":{"numerator":11,"denominator":2},"high":{"numerator":7,"denominator":1}}},
        "verdicts":verdicts,"templates":templates,"base_rows":rows})
}

fn start(v: &Value, status: Option<&str>) -> (ReleaseSnapshot, Box<Baseline>) {
    let r = parse_release_json(&serde_json::to_vec(v).unwrap()).unwrap();
    let c = ReadingContext {
        key: ContextKey {
            category: v["contexts"][0]["category"]
                .as_str()
                .unwrap()
                .parse()
                .unwrap(),
            intent: v["contexts"][0]["intent"]
                .as_str()
                .unwrap()
                .parse()
                .unwrap(),
        },
        status: status.map(|s| s.parse().unwrap()),
    };
    let BaselineOutcome::Ready(b) =
        baseline(&r, &c, ["p", "q", "r"].map(|c| c.parse().unwrap())).unwrap()
    else {
        panic!("missing baseline")
    };
    (r, b)
}

fn follow(v: &Value, status: Option<&str>) -> Box<FollowUp> {
    let (r, b) = start(v, status);
    let FollowUpOutcome::Ready(f) = expand(&r, &b, "x".parse().unwrap()).unwrap() else {
        panic!("missing follow-up")
    };
    assert_eq!(
        f.baseline.readings.each_ref().map(|r| &r.text),
        b.readings.each_ref().map(|r| &r.text)
    );
    f
}

#[test]
fn configured_weights_and_roles_match_decisions() {
    for (scores, role, num, level) in [
        ([7, 7, 7, 7], ExpansionRole::Confirm, 70, 3),
        ([7, 7, 7, 9], ExpansionRole::Amplify, 78, 4),
        ([3, 3, 7, 5], ExpansionRole::Cap, 50, 2),
        ([2, 3, 2, 7], ExpansionRole::TurnAfter, 23, 1),
        ([4, 4, 4, 4], ExpansionRole::Confirm, 40, 2),
        ([4, 4, 5, 7], ExpansionRole::Amplify, 55, 4),
    ] {
        let f = follow(&fixture("work", "outcome", "verdict", scores), None);
        assert_eq!(f.role, role);
        let t = f.trace.verdict.as_ref().unwrap();
        assert_eq!(t.total.numerator * 10, num * t.total.denominator);
        assert_eq!(t.rounded_hundredths, u16::try_from(num * 10).unwrap());
        assert_eq!(t.level.get(), level);
        assert_eq!(
            t.level_before_turn.map(Level::get),
            (role == ExpansionRole::TurnAfter).then_some(level)
        );
        assert_eq!(
            t.weights.numerators,
            if role == ExpansionRole::TurnAfter {
                vec![2, 3, 5]
            } else {
                vec![1, 2, 3, 4]
            }
        );
        assert_eq!(f.trace.scores.map(|s| s.get()), scores);
        assert_eq!(
            f.trace.row_keys.each_ref().map(|k| k.record()),
            [
                "base_rows/p/work",
                "base_rows/q/work",
                "base_rows/r/work",
                "base_rows/x/work"
            ]
        );
        assert!(
            matches!(&f.conclusion,Conclusion::Verdict{advice:Some(a),..} if a=="act-x-default")
        );
    }
}

#[test]
fn exact_value_before_half_up_display() {
    let mut v = fixture("work", "outcome", "verdict", [4, 3, 4, 4]);
    v["rules"]["four_weights"] =
        json!({"numerators":{"past":199,"present":1,"future":0,"expansion":0},"denominator":200});
    let t = follow(&v, None).trace.verdict.unwrap();
    assert_eq!(t.total.numerator * 200, 799 * t.total.denominator);
    assert_eq!((t.rounded_hundredths, t.level.get()), (400, 1));
}

#[test]
fn release_and_expansion_own_their_texts() {
    let mut v = fixture("love", "breakup", "verdict", [3, 3, 4, 6]);
    for status in ["one", "two"] {
        let f = follow(&v, Some(status));
        assert_eq!(
            f.baseline.readings[2].text,
            format!("future r-{status} if-r")
        );
        assert_eq!(f.expansion.text, format!("turn_after x-{status} if-x"));
        assert_eq!(f.trace.verdict.as_ref().unwrap().level.get(), 1);
        assert!(matches!(f.conclusion,Conclusion::Verdict{text,..} if text=="love-breakup-1"));
    }
    v["base_rows"][3]["texts"][0]["condition"] = Value::Null;
    assert_eq!(follow(&v, Some("one")).expansion.text, "turn_after x-one");
    let (r, b) = start(&v, Some("one"));
    let mut c = b.context.clone();
    for status in [None, Some("unknown".parse().unwrap())] {
        c.status = status;
        assert_eq!(
            baseline(&r, &c, b.cards.clone()).unwrap_err(),
            InputError::InvalidStatus
        );
    }
    v["release_id"] = json!("r2");
    let (other, _) = start(&v, Some("one"));
    assert_eq!(
        expand(&other, &b, "x".parse().unwrap()).unwrap_err(),
        InputError::ReleaseMismatch
    );
}

#[test]
fn advice_targets_and_failure_preserve_baseline() {
    let mut v = fixture("work", "direction", "advice", [7; 4]);
    v["rules"] = json!({});
    for (target, expected) in [
        (None, Position::Future),
        (Some("past"), Position::Past),
        (Some("present"), Position::Present),
    ] {
        v["templates"][5]["advice_target"] = json!(target);
        let f = follow(&v, None);
        assert!(f.trace.verdict.is_none());
        assert_eq!(
            f.conclusion,
            Conclusion::Advice {
                action: "act-x-default".into(),
                target: expected
            }
        );
    }
    v["base_rows"][3]["texts"][0]["advice"] = Value::Null;
    let (r, b) = start(&v, None);
    let FollowUpOutcome::NeedsOwner { baseline, missing } =
        expand(&r, &b, "x".parse().unwrap()).unwrap()
    else {
        panic!("required action")
    };
    assert_eq!(baseline.readings[2].text, b.readings[2].text);
    assert_eq!(missing.diagnostics[0].field, "advice");
    assert_eq!(UNAVAILABLE_ANSWER, "ข้อมูลสำหรับคำอ่านนี้ยังไม่พร้อม");
}

#[test]
fn same_levels_select_distinct_context_wording() {
    for (cat, intent) in [
        ("work", "outcome"),
        ("money", "outcome"),
        ("life", "outcome"),
        ("love", "breakup"),
        ("love", "commitment"),
    ] {
        let f = follow(
            &fixture(cat, intent, "verdict", [7; 4]),
            (cat == "love").then_some("one"),
        );
        assert_eq!(f.trace.verdict.as_ref().unwrap().level.get(), 3);
        assert!(
            matches!(f.conclusion,Conclusion::Verdict{text,..} if text==format!("{cat}-{intent}-3"))
        );
    }
}

#[test]
fn turn_display_places_verdict_before_its_separate_explanation() {
    let mut v = fixture("work", "outcome", "verdict", [2, 3, 4, 7]);
    v["templates"][6]["text"] = json!("turn {meaning}[[ {verdict}]]");
    let f = follow(&v, None);
    assert_eq!(
        f.display_parts(),
        ["work-outcome-1", "turn x-default if-x", "act-x-default"]
    );
}

#[test]
fn missing_outcome_text_preserves_an_existing_baseline() {
    let mut v = fixture("work", "outcome", "verdict", [7; 4]);
    v["verdicts"][2]["text"] = Value::Null;
    let (r, b) = start(&v, None);
    let FollowUpOutcome::NeedsOwner { baseline, missing } =
        expand(&r, &b, "x".parse().unwrap()).unwrap()
    else {
        panic!("required verdict wording")
    };
    assert_eq!(baseline.readings[0].text, b.readings[0].text);
    assert_eq!(missing.diagnostics[0].record, "verdicts/work/outcome/3");
}

#[test]
fn embedded_conclusions_are_shown_once_and_optional_omission_has_a_fallback() {
    let mut v = fixture("work", "outcome", "verdict", [7; 4]);
    v["templates"][5]["text"] = json!("{meaning}[[ advice {advice}]] [[verdict {verdict}]]");
    assert_eq!(
        follow(&v, None).display_parts(),
        ["x-default advice act-x-default verdict work-outcome-3"]
    );
    v["templates"][5]["text"] = json!("{meaning}[[ hidden {verdict} {person_trait}]]");
    assert_eq!(
        follow(&v, None).display_parts(),
        ["x-default", "work-outcome-3", "act-x-default"]
    );

    let mut v = fixture("work", "direction", "advice", [7; 4]);
    v["templates"][5]["text"] = json!("{meaning}[[ {advice}]]");
    let follow_up = follow(&v, None);
    assert_eq!(follow_up.display_parts(), ["x-default", "act-x-default"]);
    assert_eq!(
        follow_up.conclusion,
        Conclusion::Advice {
            action: "act-x-default".into(),
            target: Position::Future
        }
    );
}
```


## Red

Run `cargo test --locked -p backend-engine-a --test expansion`. All eight tests fail because the expansion stub returns `ReleaseMismatch` for a matching release.

## Implementation

Replace `engine-a/src/evaluation/numerical.rs` with these exact contents.

```rust
use super::{missing, Diagnostic};
use crate::knowledge::{AnswerMode, ExpansionRole, Fraction, Level, Rules, Score, WeightSet};
use std::cmp::Ordering;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppliedWeights {
    pub numerators: Vec<u32>,
    pub denominator: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExactTotal {
    pub numerator: i128,
    pub denominator: i128,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerdictTrace {
    pub weights: AppliedWeights,
    pub total: ExactTotal,
    pub rounded_hundredths: u16,
    pub level: Level,
    pub level_before_turn: Option<Level>,
}

pub(super) fn role(future: Score, expansion: Score) -> ExpansionRole {
    let future = i16::from(future.get());
    let expansion = i16::from(expansion.get());
    if (future - 5) * (expansion - 5) < 0 {
        return ExpansionRole::TurnAfter;
    }
    match expansion - future {
        2.. => ExpansionRole::Amplify,
        ..=-2 => ExpansionRole::Cap,
        _ => ExpansionRole::Confirm,
    }
}

fn total<const N: usize>(
    scores: [Score; N],
    weights: &WeightSet<N>,
) -> (ExactTotal, AppliedWeights) {
    let numerator = scores
        .iter()
        .zip(weights.numerators)
        .map(|(s, n)| i128::from(s.get()) * i128::from(n))
        .sum();
    (
        ExactTotal {
            numerator,
            denominator: weights.denominator.into(),
        },
        AppliedWeights {
            numerators: weights.numerators.to_vec(),
            denominator: weights.denominator,
        },
    )
}

pub(super) fn verdict(
    rules: &Rules,
    mode: AnswerMode,
    scores: [Score; 4],
    role: ExpansionRole,
) -> Result<Option<VerdictTrace>, Diagnostic> {
    if mode == AnswerMode::Advice {
        return Ok(None);
    }
    let need = |field| missing("rules".into(), field);
    let bounds = rules.bounds.as_ref().ok_or_else(|| need("bounds"))?;
    let turn = role == ExpansionRole::TurnAfter;
    let (total, weights) = if turn {
        let [p, q, r, _] = scores;
        total(
            [p, q, r],
            rules
                .turn_weights
                .as_ref()
                .ok_or_else(|| need("turn_weights"))?,
        )
    } else {
        total(
            scores,
            rules
                .four_weights
                .as_ref()
                .ok_or_else(|| need("four_weights"))?,
        )
    };
    let compare = |bound: &Fraction| {
        let left = total
            .numerator
            .checked_mul(i128::from(bound.denominator))
            .expect("validated fraction");
        let right = total
            .denominator
            .checked_mul(i128::from(bound.numerator))
            .expect("validated fraction");
        left.cmp(&right)
    };
    let base: u8 = if compare(&bounds[0]) == Ordering::Less {
        1
    } else if compare(&bounds[1]) == Ordering::Less {
        2
    } else if compare(&bounds[2]) != Ordering::Greater {
        3
    } else {
        4
    };
    let adjusted = if role == ExpansionRole::Amplify {
        (base + 1).min(4)
    } else {
        base
    };
    let level = Level::new(adjusted).expect("four-level ladder");
    let rounded = (200 * total.numerator + total.denominator) / (2 * total.denominator);
    Ok(Some(VerdictTrace {
        total,
        weights,
        rounded_hundredths: rounded.try_into().expect("score at most ten"),
        level,
        level_before_turn: turn.then_some(level),
    }))
}
```


Replace the entire block added to `engine-a/src/evaluation.rs` in Harness, beginning with `mod numerical;`, with this exact block. Preserve the baseline code above it.


```rust
mod numerical;
use crate::knowledge::ExpansionRole;
pub use numerical::{AppliedWeights, ExactTotal, VerdictTrace};

#[derive(Debug, Clone)]
pub struct Trace {
    pub release_id: ReleaseId,
    pub scores: [Score; 4],
    pub row_keys: [RowKey; 4],
    pub role: ExpansionRole,
    pub verdict: Option<VerdictTrace>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Conclusion {
    Verdict {
        text: String,
        advice: Option<String>,
    },
    Advice {
        action: String,
        target: Position,
    },
}

#[derive(Debug, Clone)]
pub struct FollowUp {
    pub baseline: Baseline,
    pub expansion: PositionReading,
    pub role: ExpansionRole,
    pub conclusion: Conclusion,
    pub trace: Trace,
    rendered_action: bool,
    rendered_verdict: bool,
}

impl FollowUp {
    pub fn display_parts(&self) -> Vec<&str> {
        let mut parts = Vec::with_capacity(3);
        match &self.conclusion {
            Conclusion::Verdict { text, advice } => {
                if self.role == ExpansionRole::TurnAfter {
                    parts.extend([text.as_str(), self.expansion.text.as_str()]);
                } else {
                    parts.push(self.expansion.text.as_str());
                    if !self.rendered_verdict {
                        parts.push(text);
                    }
                }
                if !self.rendered_action {
                    parts.extend(advice.as_deref());
                }
            }
            Conclusion::Advice { action, .. } => {
                parts.push(self.expansion.text.as_str());
                parts.push(action);
            }
        }
        parts
    }
}

#[derive(Debug)]
pub enum FollowUpOutcome {
    Ready(Box<FollowUp>),
    NeedsOwner {
        baseline: Box<Baseline>,
        missing: NeedsOwner,
    },
}

pub fn expand(
    release: &ReleaseSnapshot,
    baseline: &Baseline,
    card: CardKey,
) -> Result<FollowUpOutcome, InputError> {
    if release.id() != &baseline.release_id {
        return Err(InputError::ReleaseMismatch);
    }
    let answer = mode(release, &baseline.context)?;
    let unavailable = |diagnostics| FollowUpOutcome::NeedsOwner {
        baseline: Box::new(baseline.clone()),
        missing: NeedsOwner {
            release_id: release.id().clone(),
            diagnostics,
        },
    };
    let row = match selected(
        release,
        &baseline.context,
        &card,
        answer == AnswerMode::Advice,
    ) {
        Ok(row) => row,
        Err(issues) => return Ok(unavailable(issues)),
    };
    let [p, q, r] = baseline.scores;
    let scores = [p, q, r, row.score];
    let role = numerical::role(r, row.score);
    let key = match role {
        ExpansionRole::Amplify => TemplateKey::Amplify,
        ExpansionRole::Confirm => TemplateKey::Confirm,
        ExpansionRole::Cap => TemplateKey::Cap,
        ExpansionRole::TurnAfter => TemplateKey::TurnAfter,
    };
    let verdict = match numerical::verdict(release.rules(), answer, scores, role) {
        Ok(trace) => trace,
        Err(issue) => return Ok(unavailable(vec![issue])),
    };
    let context = baseline.context.key;
    let conclusion = match &verdict {
        Some(trace) => {
            let Some(text) = release.verdict(context, trace.level) else {
                return Ok(unavailable(vec![missing(
                    format!(
                        "verdicts/{}/{}/{}",
                        context.category,
                        context.intent,
                        trace.level.get()
                    ),
                    "text",
                )]));
            };
            Conclusion::Verdict {
                text: text.into(),
                advice: row.text.advice.clone(),
            }
        }
        None => Conclusion::Advice {
            action: row.text.advice.clone().expect("selected action"),
            target: release
                .template(key)
                .and_then(|t| t.advice_target)
                .unwrap_or(Position::Future),
        },
    };
    let wording = match &conclusion {
        Conclusion::Verdict { text, .. } if role != ExpansionRole::TurnAfter => Some(text.as_str()),
        Conclusion::Verdict { .. } => None,
        Conclusion::Advice { .. } => None,
    };
    let text = match row.render(release, key, wording, answer == AnswerMode::Verdict) {
        Ok(text) => text,
        Err(issue) => return Ok(unavailable(vec![issue])),
    };
    let [pk, qk, rk] = baseline.row_keys.clone();
    Ok(FollowUpOutcome::Ready(Box::new(FollowUp {
        baseline: baseline.clone(),
        expansion: PositionReading {
            position: Position::Expansion,
            card_key: card,
            text: text.text,
        },
        role,
        conclusion,
        rendered_action: text.has_action,
        rendered_verdict: text.has_verdict,
        trace: Trace {
            release_id: release.id().clone(),
            scores,
            row_keys: [pk, qk, rk, row.key.clone()],
            role,
            verdict,
        },
    })))
}
```


## Green

Run `cargo test --locked -p backend-engine-a --test baseline --test expansion`. Four baseline tests and eight expansion tests pass.

Run `cargo fmt --all -- --check`, `cargo clippy --locked -p backend-engine-a --all-targets -- -D warnings`, and `cargo check --locked -p backend-engine-a --target wasm32-unknown-unknown`. All exit successfully.
