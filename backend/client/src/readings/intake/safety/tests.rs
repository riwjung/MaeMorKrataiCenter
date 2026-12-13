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
