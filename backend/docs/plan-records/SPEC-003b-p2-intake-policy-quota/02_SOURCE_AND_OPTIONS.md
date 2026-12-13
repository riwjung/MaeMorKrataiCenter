---
model: sonnet
effort: medium
reason: "Apply exact Rust, tests and adapter changes for source and options."
---

# Task 02. Source and options

Read [00_OVERVIEW.md](00_OVERVIEW.md) before changes. Execute this task in a single fresh executor session after plan audit. Apply the files below in order. Treat a deviation from the expected code or output as an audit correction.

Validate exclusive source input. Use the selected release for category, question type and status membership. Resolve predefined text by current server policy and omit suggestions whose pair is absent from the release.

## Harness

The synthetic snapshot includes one new relationship label and two supported pairs. It exercises the released schema through Engine A's parser. The fixture constructs the active projection directly. It does not publish a release.

Create the implementation file `client/src/readings/intake/options.rs` with only the following temporary contents to register the new tests before applying the implementation.

```rust
#[cfg(test)]
mod tests;
```

Append `mod options;` to `client/src/readings/intake.rs` in this red phase. Create that file if it is absent. Replace the whole file with the cumulative implementation below after the red check.

## Tests

### `client/src/readings/intake/options/tests.rs`

```rust
use super::*;
use crate::readings::intake::policy::tests::{draft, install};
use crate::readings::store::PublishedRelease;
use backend_engine_a::knowledge::parse_release_json;
use serde_json::json;
use std::sync::Arc;

pub(in crate::readings::intake) fn active() -> ActiveRelease {
    let bytes = serde_json::to_vec(&json!({
        "schema_version": 1,
        "release_id": "intake-options",
        "cards": [],
        "statuses": [{"status_key": "future_status", "label": "สถานะทดสอบ"}],
        "contexts": [
            {"category": "work", "intent": "direction", "mode": "advice"},
            {"category": "love", "intent": "direction", "mode": "advice"}
        ],
        "base_rows": [],
        "overrides": [],
        "templates": [],
        "verdicts": [],
    }))
    .unwrap();
    ActiveRelease {
        generation: 5,
        release: PublishedRelease {
            snapshot: Arc::new(parse_release_json(&bytes).unwrap()),
            digest: [0; 32],
        },
    }
}

#[test]
fn validates_exactly_one_source_and_counts_trimmed_unicode_code_points() {
    assert_eq!(
        source_input(Some("id"), Some("text")).err(),
        Some(InputIssue::ChooseSource)
    );
    assert_eq!(
        source_input(None, None).err(),
        Some(InputIssue::ChooseSource)
    );
    assert_eq!(
        source_input(None, Some(" \n\t")).err(),
        Some(InputIssue::CorrectText)
    );
    let maximum = "🂮".repeat(300);
    let wrapped = format!("  {maximum}\n");
    assert!(
        matches!(source_input(None, Some(&wrapped)), Ok(SourceInput::Typed(s)) if s == maximum)
    );
    assert_eq!(
        source_input(None, Some(&format!("{maximum}ก"))).err(),
        Some(InputIssue::CorrectText)
    );
}

#[test]
fn options_and_suggestion_eligibility_follow_the_release() {
    let mut value = draft();
    value["suggestions"].as_array_mut().unwrap().push(json!({
        "id": "removed-pair",
        "text": "SYNTHETIC QUESTION",
        "category": "money",
        "question_type": "outcome"
    }));
    let policy = ValidatedPolicy::from_record(install(&value, None, true).unwrap()).unwrap();
    let active = active();
    let options = reading_options(&active, Some(&policy));
    assert_eq!(options.release_generation, 5);
    assert_eq!(options.supported_pairs.len(), 2);
    assert_eq!(
        options.relationship_statuses[0].key.as_str(),
        "future_status"
    );
    assert_eq!(options.relationship_statuses[0].label, "สถานะทดสอบ");
    assert_eq!(options.suggestions[0].id, "work-direction");
    assert_eq!(options.suggestions.len(), 1);
    assert!(reading_options(&active, None).suggestions.is_empty());
    for id in ["unknown-suggestion", "removed-pair"] {
        assert_eq!(
            resolve(SourceInput::Predefined(id), &active, &policy).err(),
            Some(InputIssue::ReselectSuggestion)
        );
    }
    assert_eq!(
        resolve(SourceInput::Typed("synthetic"), &active, &policy).err(),
        Some(InputIssue::TypedDisabled)
    );
    assert_eq!(
        resolve(SourceInput::Predefined("work-direction"), &active, &policy)
            .unwrap()
            .text(),
        "SYNTHETIC QUESTION"
    );
}
```

## Red

```bash
cargo test -p backend-client --locked --lib readings::intake::options::tests
```

Expected failure before implementation. The compiler reports E0422, E0425 and E0433 for the missing source and options types and functions.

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
```
### `client/src/readings/intake/options.rs`

```rust
use super::{PolicyMode, SuggestionPolicy, ValidatedPolicy};
use crate::readings::store::ActiveRelease;
use backend_engine_a::knowledge::{ContextKey, StatusKey};

pub const UNAVAILABLE_MESSAGE: &str = "ระบบอ่านไพ่ยังไม่พร้อมให้บริการ";

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReadingOptions {
    pub release_generation: u64,
    pub supported_pairs: Vec<ContextKey>,
    pub relationship_statuses: Vec<RelationshipOption>,
    pub suggestions: Vec<SuggestionOption>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RelationshipOption {
    pub key: StatusKey,
    pub label: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SuggestionOption {
    pub id: String,
    pub text: String,
    pub pair: ContextKey,
}

pub fn build_options(active: &ActiveRelease, policy: &ValidatedPolicy) -> ReadingOptions {
    reading_options(active, Some(policy))
}

pub fn reading_options(active: &ActiveRelease, policy: Option<&ValidatedPolicy>) -> ReadingOptions {
    let snapshot = &active.release.snapshot;
    let suggestions = policy
        .filter(|policy| policy.mode() != PolicyMode::Closed)
        .into_iter()
        .flat_map(ValidatedPolicy::suggestions)
        .filter(|(_, row)| snapshot.mode_for(row.pair()).is_some())
        .map(|(id, row)| SuggestionOption {
            id: id.to_owned(),
            text: row.text().to_owned(),
            pair: row.pair(),
        })
        .collect();
    ReadingOptions {
        release_generation: active.generation,
        supported_pairs: snapshot.contexts().map(|(key, _)| key).collect(),
        relationship_statuses: snapshot
            .status_options()
            .map(|(key, label)| RelationshipOption {
                key: key.clone(),
                label: label.to_owned(),
            })
            .collect(),
        suggestions,
    }
}

#[derive(Clone, Copy)]
pub enum SourceInput<'a> {
    Typed(&'a str),
    Predefined(&'a str),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InputIssue {
    ChooseSource,
    CorrectText,
    ReselectSuggestion,
    TypedDisabled,
}

pub enum Question<'a> {
    Typed(&'a str),
    Predefined(&'a str, &'a SuggestionPolicy),
}

impl Question<'_> {
    pub fn text(&self) -> &str {
        match self {
            Self::Typed(text) => text,
            Self::Predefined(_, suggestion) => suggestion.text(),
        }
    }
}

pub fn source_input<'a>(
    suggestion: Option<&'a str>,
    typed: Option<&'a str>,
) -> Result<SourceInput<'a>, InputIssue> {
    match (suggestion, typed) {
        (Some(id), None) if !id.is_empty() => Ok(SourceInput::Predefined(id)),
        (None, Some(text)) => {
            let text = text.trim();
            if text.is_empty() || text.chars().take(301).count() > 300 {
                return Err(InputIssue::CorrectText);
            }
            Ok(SourceInput::Typed(text))
        }
        _ => Err(InputIssue::ChooseSource),
    }
}

pub fn resolve<'a>(
    input: SourceInput<'a>,
    active: &ActiveRelease,
    policy: &'a ValidatedPolicy,
) -> Result<Question<'a>, InputIssue> {
    match input {
        SourceInput::Typed(text) if policy.mode() == PolicyMode::Typed => Ok(Question::Typed(text)),
        SourceInput::Typed(_) => Err(InputIssue::TypedDisabled),
        SourceInput::Predefined(id) => policy
            .suggestion(id)
            .filter(|suggestion| {
                active
                    .release
                    .snapshot
                    .mode_for(suggestion.pair())
                    .is_some()
            })
            .map(|suggestion| Question::Predefined(id, suggestion))
            .ok_or(InputIssue::ReselectSuggestion),
    }
}

#[cfg(test)]
pub(super) mod tests;
```

## Green

```bash
cargo test -p backend-client --locked --lib readings::intake::options::tests
```

Expected 2 passing library tests and zero failures.

## Standards

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo clippy --workspace --exclude create-user --exclude seed-build --exclude d1-local --exclude knowledge-local --target wasm32-unknown-unknown --locked -- -D warnings
make check
```

Expect exit status zero for each command.
