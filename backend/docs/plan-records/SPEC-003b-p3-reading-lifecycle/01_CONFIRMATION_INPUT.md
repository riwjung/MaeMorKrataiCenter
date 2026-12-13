---
model: sonnet
effort: medium
reason: Add the typed confirmation checks before connecting the persistence and draw ports.
---

# Task 01. Confirmation input

Apply after p1 and p2. This task tests the release-local checks for one explicit confirmation command. Task 02 checks proof, screening and current policy before it calls these checks.

## Harness

Replace `client/src/readings.rs` with these module declarations.

```rust
pub mod intake;
pub mod lifecycle;
pub mod store;
```

Create `client/src/readings/lifecycle.rs` with this test-only declaration.

```rust
#[cfg(test)]
mod tests;
```

`client/src/readings/lifecycle/tests/fixture.rs`

```rust
use super::super::super::store::{ActiveRelease, PublishedRelease};
use backend_engine_a::knowledge::parse_release_json;
use serde_json::json;
use std::sync::Arc;

pub(super) fn active(id: &str, generation: u64, new_status: bool) -> ActiveRelease {
    let mut statuses = vec![json!({"status_key":"single","label":"คนโสด"})];
    if new_status {
        statuses.push(json!({"status_key":"published_new","label":"สถานะใหม่ที่เผยแพร่"}));
    }
    let bytes = serde_json::to_vec(&json!({
        "schema_version":1,
        "release_id":id,
        "contexts":[
            {"category":"love","intent":"direction","mode":"advice"},
            {"category":"work","intent":"direction","mode":"advice"},
            {"category":"money","intent":"direction","mode":"advice"}
        ],
        "cards":[],
        "statuses":statuses
    }))
    .unwrap();
    ActiveRelease {
        generation,
        release: PublishedRelease {
            snapshot: Arc::new(parse_release_json(&bytes).unwrap()),
            digest: [0; 32],
        },
    }
}
```

## Tests

Create this file.

`client/src/readings/lifecycle/tests.rs`

```rust
mod fixture;

use super::*;
use backend_engine_a::knowledge::{ContextKey, Intent};

fn command(category: Category, status: Option<&str>) -> ConfirmCommand {
    ConfirmCommand {
        intake_id: "AAAAAAAAAAAAAAAAAAAAAA".parse().unwrap(),
        release_generation: 3,
        selection: Selection {
            category,
            question_type: Intent::Direction,
            relationship_status: status.map(|key| key.parse().unwrap()),
        },
    }
}

#[test]
fn typed_selection_can_change_to_another_supported_pair() {
    let release = fixture::active("a", 3, false);
    for category in [Category::Work, Category::Money] {
        assert_eq!(
            command(category, None).check(&ScreenedSource::Typed, 3, &release),
            ConfirmationCheck::Eligible
        );
    }
    assert_eq!(
        command(Category::Life, None).check(&ScreenedSource::Typed, 3, &release),
        ConfirmationCheck::Reselect(SelectionProblem::Pair)
    );
}

#[test]
fn a_predefined_suggestion_keeps_the_configured_pair() {
    let release = fixture::active("a", 3, false);
    let source = ScreenedSource::Predefined {
        suggestion_id: "suggestion-one".to_owned(),
        text_revision: 1,
        text_digest: [2; 32],
        configured_pair: ContextKey {
            category: Category::Work,
            intent: Intent::Direction,
        },
    };
    assert_eq!(
        command(Category::Money, None).check(&source, 3, &release),
        ConfirmationCheck::Reselect(SelectionProblem::SuggestionPair)
    );
    assert_eq!(
        command(Category::Work, None).check(&source, 3, &release),
        ConfirmationCheck::Eligible
    );
    let ScreenedSource::Predefined {
        suggestion_id,
        text_revision,
        text_digest,
        ..
    } = source
    else {
        unreachable!()
    };
    let retired = ScreenedSource::Predefined {
        suggestion_id,
        text_revision,
        text_digest,
        configured_pair: ContextKey {
            category: Category::Life,
            intent: Intent::Direction,
        },
    };
    assert_eq!(
        command(Category::Life, None).check(&retired, 3, &release),
        ConfirmationCheck::Reselect(SelectionProblem::SuggestionPair)
    );
}

#[test]
fn love_accepts_only_the_presented_release_status_keys() {
    let a = fixture::active("a", 3, false);
    let b = fixture::active("b", 3, true);
    for status in [None, Some("published_new"), Some("unknown")] {
        assert_eq!(
            command(Category::Love, status).check(&ScreenedSource::Typed, 3, &a),
            ConfirmationCheck::Reselect(SelectionProblem::RelationshipStatus)
        );
    }
    assert_eq!(
        command(Category::Love, Some("published_new")).check(&ScreenedSource::Typed, 3, &b),
        ConfirmationCheck::Eligible
    );
    assert_eq!(
        command(Category::Work, Some("single")).check(&ScreenedSource::Typed, 3, &a),
        ConfirmationCheck::Reselect(SelectionProblem::RelationshipStatus)
    );
}

#[test]
fn old_or_guessed_generation_requires_reconfirmation() {
    let rolled_back_a = fixture::active("a", 5, false);
    let mut request = command(Category::Work, None);
    assert_eq!(
        request.check(&ScreenedSource::Typed, 3, &rolled_back_a),
        ConfirmationCheck::Reconfirm
    );
    request.release_generation = 5;
    assert_eq!(
        request.check(&ScreenedSource::Typed, 3, &rolled_back_a),
        ConfirmationCheck::Reconfirm
    );
    assert_eq!(
        request.check(&ScreenedSource::Typed, 5, &rolled_back_a),
        ConfirmationCheck::Eligible
    );
}
```

## Red

Run `cargo test --locked -p backend-client --lib readings::lifecycle::tests`. Compilation fails at the references to `ConfirmCommand`, `ConfirmationCheck` and `SelectionProblem`.

## Implementation

Replace `client/src/readings/lifecycle.rs` with this file.

```rust
#[cfg(test)]
use super::store::{ActiveRelease, ScreenedSource};
use super::store::{IntakeId, Selection};
#[cfg(test)]
use backend_engine_a::knowledge::Category;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfirmCommand {
    pub intake_id: IntakeId,
    pub release_generation: u64,
    pub selection: Selection,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectionProblem {
    Pair,
    SuggestionPair,
    RelationshipStatus,
}

#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ConfirmationCheck {
    Eligible,
    Reconfirm,
    Reselect(SelectionProblem),
}

#[cfg(test)]
impl ConfirmCommand {
    fn check(
        &self,
        source: &ScreenedSource,
        presented_generation: u64,
        active: &ActiveRelease,
    ) -> ConfirmationCheck {
        use ConfirmationCheck::{Eligible, Reconfirm, Reselect};

        if self.release_generation != active.generation || presented_generation != active.generation
        {
            return Reconfirm;
        }
        let release = &active.release.snapshot;
        let pair = self.selection.context_key();
        if let ScreenedSource::Predefined {
            configured_pair, ..
        } = source
        {
            if pair != *configured_pair || release.mode_for(*configured_pair).is_none() {
                return Reselect(SelectionProblem::SuggestionPair);
            }
        }
        if release.mode_for(pair).is_none() {
            return Reselect(SelectionProblem::Pair);
        }
        match (pair.category, self.selection.relationship_status.as_ref()) {
            (Category::Love, Some(status)) if release.status_label(status).is_some() => Eligible,
            (Category::Love, _) | (_, Some(_)) => Reselect(SelectionProblem::RelationshipStatus),
            (_, None) => Eligible,
        }
    }
}

#[cfg(test)]
mod tests;
```

## Green

Task 01 compiles the private evaluator and its imports only in tests. Task 02 enables them in the Worker when `ReadingService::confirm_with` calls `check`.

Run `cargo test --locked -p backend-client --lib readings::lifecycle::tests`. Expect the four confirmation-input tests to pass. Run `cargo test --locked -p backend-client` and the standards checks in [00_OVERVIEW](00_OVERVIEW.md). Expect success.

## Resume after the formatter deviation

If the original Task 01 implementation is already in the checkout, apply the complete `client/src/readings.rs` and `client/src/readings/lifecycle.rs` blocks above. Reuse the existing fixture, tests and recorded red. Run the Green section before completing Task 01.
