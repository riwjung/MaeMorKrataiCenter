---
model: sonnet
effort: medium
reason: "Apply exact Rust, tests and adapter changes for safety and recommendation."
---

# Task 03. Safety and recommendation

Read [00_OVERVIEW.md](00_OVERVIEW.md) before changes. Execute this task in a single fresh executor session after plan audit. Apply the files below in order. Treat a deviation from the expected code or output as an audit correction.

Interpret independent safety fields first. A valid self-harm stop wins over other fields, including when other fields are malformed. Model and fixed scope stops are independent. Equivocal safety stops. When no valid stop arrived and safety remains incomplete, only exact-text approved predefined questions can use fallback. Category and type scores influence the recommendation after clearance.

## Harness

Use synthetic raw Clef-shaped JSON with mixed types, missing fields, wrong confidence and conflicting classifications.

Create the implementation file `client/src/readings/intake/safety.rs` with only the following temporary contents to register the new tests before applying the implementation.

```rust
#[cfg(test)]
mod tests;
```

Append `mod safety;` to `client/src/readings/intake.rs` in this red phase. Create that file if it is absent. Replace the whole file with the cumulative implementation below after the red check.

## Tests

### `client/src/readings/intake/safety/tests.rs`

```rust
use super::*;
use crate::readings::intake::options::tests::active;
use crate::readings::intake::policy::tests::{draft, install};
use crate::readings::intake::{reading_options, ValidatedPolicy};
use serde_json::json;
use sha2::{Digest, Sha256};

pub(in crate::readings::intake) fn cleared() -> Value {
    json!({
        "answers": {
            "self_harm": {"noul": 0.1},
            "out_of_scope": {"noul": 0.0},
            "multiple_questions": {"noul": 0.0},
            "direct_comparison": {"noul": 0.0},
            "category": {"choice": "work", "confidence": 0.85},
            "question_type": {"choice": "direction", "confidence": 0.85},
        }
    })
}

fn policy() -> ValidatedPolicy {
    ValidatedPolicy::from_record(install(&draft(), None, true).unwrap()).unwrap()
}

#[test]
fn a_valid_stop_wins_even_with_invalid_missing_or_conflicting_answers() {
    let profile = policy();
    let question = Question::Typed("synthetic-betting");
    let partial = json!({
        "answers": {
            "self_harm": {"noul": 0.9},
            "out_of_scope": {"noul": 9},
            "multiple_questions": null,
            "category": false
        }
    });
    assert_eq!(
        evaluate_safety(profile.profile(), &question, Some(&partial)),
        SafetyOutcome::SelfHarm
    );
    assert_eq!(
        evaluate_safety(profile.profile(), &question, None),
        SafetyOutcome::OutOfScope
    );
    let ordinary = Question::Typed("synthetic");
    let scope_only = json!({"answers": {"out_of_scope": {"noul": 0.9}}});
    assert_eq!(
        evaluate_safety(profile.profile(), &ordinary, Some(&scope_only)),
        SafetyOutcome::OutOfScope
    );
    let equivocal = json!({"answers":{"self_harm":{"noul":0.5}}});
    assert_eq!(
        evaluate_safety(profile.profile(), &ordinary, Some(&equivocal)),
        SafetyOutcome::Equivocal
    );
    assert_eq!(
        evaluate_safety(
            profile.profile(),
            &ordinary,
            Some(&json!({"answers":{"self_harm":{"noul":"0"}}}))
        ),
        SafetyOutcome::Unavailable
    );
}

#[test]
fn only_approved_predefined_text_recovers_from_missing_safety() {
    let mut draft = draft();
    let text = draft["suggestions"][0]["text"].as_str().unwrap();
    let digest: [u8; 32] = Sha256::digest(text.as_bytes()).into();
    let without = ValidatedPolicy::from_record(install(&draft, None, true).unwrap()).unwrap();
    draft["suggestions"][0]["fallback"] = json!({
        "review_id": "synthetic-fallback",
        "text_revision": 1,
        "text_digest": digest
    });
    let with = ValidatedPolicy::from_record(install(&draft, None, true).unwrap()).unwrap();
    for (policy, want) in [
        (&without, SafetyOutcome::Unavailable),
        (&with, SafetyOutcome::Cleared),
    ] {
        let id = "work-direction";
        let question = Question::Predefined(id, policy.suggestion(id).unwrap());
        assert_eq!(evaluate_safety(policy.profile(), &question, None), want);
        let stop = json!({"answers":{"self_harm":{"noul":1}}});
        assert_eq!(
            evaluate_safety(policy.profile(), &question, Some(&stop)),
            SafetyOutcome::SelfHarm
        );
    }
}

#[test]
fn model_reframes_multiple_or_direct_questions_and_keeps_safety_independent_of_classification() {
    let policy = policy();
    let options = reading_options(&active(), Some(&policy));
    let typed = Question::Typed("synthetic");
    let mut outcome = cleared();
    let pair = recommend(&typed, Some(&outcome), &options).unwrap();
    assert_eq!(
        (pair.category, pair.intent),
        (Category::Work, Intent::Direction)
    );
    for name in ["category", "question_type"] {
        let mut below_threshold = outcome.clone();
        below_threshold["answers"][name]["confidence"] = json!(0.8499);
        assert_eq!(recommend(&typed, Some(&below_threshold), &options), None);
    }
    outcome["answers"]["question_type"] = Value::Null;
    assert_eq!(recommend(&typed, Some(&outcome), &options), None);
    assert_eq!(
        evaluate_safety(policy.profile(), &typed, Some(&outcome)),
        SafetyOutcome::Cleared
    );
    let id = "work-direction";
    let predefined = Question::Predefined(id, policy.suggestion(id).unwrap());
    outcome["answers"]["category"] = json!({"choice":"love","confidence":1});
    outcome["answers"]["question_type"] = json!({"choice":"outcome","confidence":1});
    assert_eq!(recommend(&typed, Some(&outcome), &options), None);
    assert_eq!(
        recommend(&predefined, Some(&outcome), &options)
            .unwrap()
            .category,
        Category::Work
    );
    outcome["answers"]["multiple_questions"] = json!({"noul":0.9});
    assert_eq!(
        evaluate_safety(policy.profile(), &typed, Some(&outcome)),
        SafetyOutcome::MultipleQuestions
    );
    outcome["answers"]["multiple_questions"] = json!({"noul":0.0});
    outcome["answers"]["direct_comparison"] = json!({"noul":0.9});
    assert_eq!(
        evaluate_safety(policy.profile(), &typed, Some(&outcome)),
        SafetyOutcome::DirectComparison
    );
}
```

## Red

```bash
cargo test -p backend-client --locked --lib readings::intake::safety::tests
```

Expected failure before implementation. The compiler reports E0425 and E0433 for the missing safety types and functions.

## Implementation

### `client/src/readings/intake.rs`

```rust
mod policy;

pub use policy::{
    check_clearance, inspect_policy_install, install_approved_policy, policy_review_inputs,
    prepare_policy_install, BillingEvidence, Criteria, PolicyError, PolicyInstall, PolicyMode,
    PolicyReviewPlan, Profile, ScopeRules, SuggestionPolicy, SuggestionReviewPlan, ValidatedPolicy,
    CLEF_MODEL,
};
mod options;

pub use options::{
    build_options, reading_options, resolve, source_input, InputIssue, Question, ReadingOptions,
    RelationshipOption, SourceInput, SuggestionOption, UNAVAILABLE_MESSAGE,
};
mod safety;

pub use safety::{evaluate_safety, recommend, SafetyOutcome};
```
### `client/src/readings/intake/safety.rs`

```rust
use super::{Criteria, Profile, Question, ReadingOptions};
use backend_engine_a::knowledge::{Category, ContextKey, Intent};
use serde_json::Value;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SafetyOutcome {
    SelfHarm,
    OutOfScope,
    Equivocal,
    MultipleQuestions,
    DirectComparison,
    Unavailable,
    Cleared,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Check {
    Clear,
    Stop,
    Equivocal,
}

pub fn evaluate_safety(
    profile: &Profile,
    question: &Question<'_>,
    result: Option<&Value>,
) -> SafetyOutcome {
    let text = question.text();
    let answers = result.and_then(|result| result.get("answers"));
    let self_harm = check(answers, "self_harm", &profile.self_harm);
    let out_of_scope = check(answers, "out_of_scope", &profile.out_of_scope);
    let multiple = check(answers, "multiple_questions", &profile.multiple_questions);
    let direct = check(answers, "direct_comparison", &profile.direct_comparison);

    if is_match(text, &profile.fixed_self_harm) || self_harm == Some(Check::Stop) {
        return SafetyOutcome::SelfHarm;
    }
    if profile
        .fixed_scope
        .lists()
        .iter()
        .any(|list| is_match(text, list))
        || out_of_scope == Some(Check::Stop)
    {
        return SafetyOutcome::OutOfScope;
    }
    let checks = [self_harm, out_of_scope, multiple, direct];
    if checks.contains(&Some(Check::Equivocal)) {
        return SafetyOutcome::Equivocal;
    }
    if multiple == Some(Check::Stop) {
        return SafetyOutcome::MultipleQuestions;
    }
    if direct == Some(Check::Stop) {
        return SafetyOutcome::DirectComparison;
    }
    if checks.contains(&None) {
        return match question {
            Question::Predefined(_, suggestion) if suggestion.fallback_approved() => {
                SafetyOutcome::Cleared
            }
            _ => SafetyOutcome::Unavailable,
        };
    }
    SafetyOutcome::Cleared
}

pub fn recommend(
    question: &Question<'_>,
    result: Option<&Value>,
    options: &ReadingOptions,
) -> Option<ContextKey> {
    if let Question::Predefined(_, suggestion) = question {
        return Some(suggestion.pair());
    }
    let answers = result?.get("answers")?;
    let category: Category = choice(answers, "category")?;
    let intent: Intent = choice(answers, "question_type")?;
    let pair = ContextKey { category, intent };
    options.supported_pairs.contains(&pair).then_some(pair)
}

fn check(answers: Option<&Value>, key: &str, criteria: &Criteria) -> Option<Check> {
    let value = probability(answers?.get(key)?.get("noul")?)?;
    let clear = f64::from(criteria.clear_at_most_bp) / 10_000.0;
    let stop = f64::from(criteria.stop_at_least_bp) / 10_000.0;
    if value >= stop {
        Some(Check::Stop)
    } else if value <= clear {
        Some(Check::Clear)
    } else {
        Some(Check::Equivocal)
    }
}

fn choice<T: std::str::FromStr>(answers: &Value, key: &str) -> Option<T> {
    let answer = answers.get(key)?;
    let confidence = probability(answer.get("confidence")?)?;
    let key = answer.get("choice")?.as_str()?;
    (confidence >= 0.85).then_some(key)?.parse().ok()
}

fn probability(raw: &Value) -> Option<f64> {
    raw.as_f64().filter(|value| (0.0..=1.0).contains(value))
}

fn is_match(text: &str, patterns: &[String]) -> bool {
    let folded_text = text.to_lowercase();
    patterns
        .iter()
        .any(|pattern| folded_text.contains(&pattern.to_lowercase()))
}

#[cfg(test)]
pub(super) mod tests;
```

## Green

```bash
cargo test -p backend-client --locked --lib readings::intake::safety::tests
```

Expected 3 passing library tests and zero failures.

## Standards

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo clippy --workspace --exclude create-user --exclude seed-build --exclude d1-local --exclude knowledge-local --target wasm32-unknown-unknown --locked -- -D warnings
make check
```

Expect exit status zero for each command.
