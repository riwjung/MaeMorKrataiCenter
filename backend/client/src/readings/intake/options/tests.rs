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
