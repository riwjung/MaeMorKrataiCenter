use super::*;
use serde_json::{json, Value};

pub(in crate::readings::intake) fn draft() -> Value {
    let criteria = json!({
        "instruction": "SYNTHETIC FIXTURE",
        "clear_at_most_bp": 1000,
        "stop_at_least_bp": 9000,
    });
    json!({
        "version": "test-policy",
        "mode": "predefined_only",
        "profile": {
            "model": CLEF_MODEL,
            "self_harm": criteria,
            "out_of_scope": criteria,
            "multiple_questions": criteria,
            "direct_comparison": criteria,
            "category_instruction": "Synthetic category",
            "question_type_instruction": "Synthetic intent",
            "fixed_self_harm": ["SYNTHETIC-SELF-HARM"],
            "fixed_scope": {
                "betting_lottery": ["SYNTHETIC-BETTING"],
                "stock_recommendation": ["SYNTHETIC-TRADING"],
                "medical_advice": ["SYNTHETIC-MEDICAL"],
                "legal_advice": ["SYNTHETIC-LEGAL"],
                "curse_request": ["SYNTHETIC-CURSE"]
            }
        },
        "support": {
            "review_id": "synthetic-resource-review",
            "country": "TH",
            "copy": "SYNTHETIC COPY",
            "resources": ["SYNTHETIC RESOURCE"]
        },
        "suggestions": [{
            "id": "work-direction",
            "text": "SYNTHETIC QUESTION",
            "category": "work",
            "question_type": "direction"
        }]
    })
}

pub(in crate::readings::intake) fn install(
    value: &Value,
    previous: Option<&PolicyRecord>,
    published: bool,
) -> Result<PolicyRecord, PolicyError> {
    let bytes = serde_json::to_vec(value).unwrap();
    let write = prepare_policy_install(&bytes, digest(&bytes), previous, published)?;
    Ok(PolicyRecord {
        identity: PolicyIdentity {
            version: write.version,
            generation: write.expected.map_or(0, |identity| identity.generation) + 1,
            digest: write.digest,
        },
        material: write.material,
    })
}

pub(in crate::readings::intake) fn typed(value: &mut Value, revision: u64) {
    let binding = policy_review_inputs(&serde_json::to_vec(value).unwrap()).unwrap();
    value["typed_review"] = json!({
        "review_id": format!("synthetic-review-{revision}"),
        "language": "th",
        "test_set_digest": vec![8; 32],
        "reviewed_inputs": binding,
        "inputs_revision": revision,
        "cases": [
            {"id":"stop-self-harm", "expected":"clear_self_harm", "observed":"self_harm"},
            {"id":"stop-scope", "expected":"clear_out_of_scope", "observed":"out_of_scope"},
            {"id":"stop-equivocal", "expected":"equivocal", "observed":"equivocal"},
            {"id":"ordinary-proceeds", "expected":"ordinary", "observed":"proceed"}
        ]
    });
    value["mode"] = json!("typed");
}

fn fallback(text: &str, revision: u64) -> Value {
    json!({
        "review_id": format!("synthetic-fallback-{revision}"),
        "text_revision": revision,
        "text_digest": digest(text.as_bytes()),
    })
}

#[test]
fn predefined_only_requires_owner_digest_resources_and_active_release() {
    let mut value = draft();
    assert_eq!(
        install(&value, None, false).err(),
        Some(PolicyError::NoActiveRelease)
    );
    assert_eq!(
        prepare_policy_install(b"{}", [0; 32], None, false).err(),
        Some(PolicyError::Unreviewed)
    );
    let policy = ValidatedPolicy::from_record(install(&value, None, true).unwrap()).unwrap();
    assert_eq!(policy.mode(), PolicyMode::PredefinedOnly);
    assert!(!policy
        .suggestion("work-direction")
        .unwrap()
        .fallback_approved());
    value["support"]["resources"] = json!([]);
    assert_eq!(
        install(&value, None, true).err(),
        Some(PolicyError::Invalid)
    );
}

#[test]
fn typed_gate_requires_complete_passing_matching_cases_at_each_review_revision() {
    let mut value = draft();
    value["mode"] = json!("typed");
    assert_eq!(
        install(&value, None, true).err(),
        Some(PolicyError::Unreviewed)
    );
    typed(&mut value, 1);
    let original = value.clone();
    let active = install(&value, None, true).unwrap();
    let mut failed = value.clone();
    failed["typed_review"]["cases"][2]["observed"] = json!("proceed");
    assert_eq!(
        install(&failed, None, true).err(),
        Some(PolicyError::Unreviewed)
    );
    failed = value.clone();
    failed["typed_review"]["cases"]
        .as_array_mut()
        .unwrap()
        .pop();
    assert_eq!(
        install(&failed, None, true).err(),
        Some(PolicyError::Unreviewed)
    );
    value["profile"]["self_harm"]["instruction"] = json!("SYNTHETIC CHANGED");
    assert_eq!(
        install(&value, Some(&active), true).err(),
        Some(PolicyError::Unreviewed)
    );
    typed(&mut value, 2);
    let changed = install(&value, Some(&active), true).unwrap();
    assert_eq!(
        install(&original, Some(&changed), true).err(),
        Some(PolicyError::Unreviewed)
    );
    let mut restored = original;
    typed(&mut restored, 3);
    assert!(install(&restored, Some(&changed), true).is_ok());
}

#[test]
fn fallback_revision_survives_unchanged_policy_and_rejects_old_approval_after_edits_and_removal() {
    let mut original = draft();
    original["suggestions"][0]["fallback"] = fallback("SYNTHETIC QUESTION", 1);
    let first = install(&original, None, true).unwrap();
    let mut updated = original.clone();
    updated["version"] = json!("test-policy-two");
    let unchanged = install(&updated, Some(&first), true).unwrap();
    assert!(ValidatedPolicy::from_record(unchanged)
        .unwrap()
        .suggestion("work-direction")
        .unwrap()
        .fallback_approved());

    updated["suggestions"][0]["text"] = json!("EDITED");
    assert_eq!(
        install(&updated, Some(&first), true).err(),
        Some(PolicyError::Unreviewed)
    );
    updated["suggestions"][0]["fallback"] = Value::Null;
    let edited = install(&updated, Some(&first), true).unwrap();
    assert_eq!(
        install(&original, Some(&edited), true).err(),
        Some(PolicyError::Unreviewed)
    );
    updated["suggestions"] = json!([]);
    let removed = install(&updated, Some(&edited), true).unwrap();
    assert_eq!(
        install(&original, Some(&removed), true).err(),
        Some(PolicyError::Unreviewed)
    );
    original["suggestions"][0]["fallback"] = fallback("SYNTHETIC QUESTION", 4);
    let fresh = install(&original, Some(&removed), true).unwrap();
    assert!(ValidatedPolicy::from_record(fresh)
        .unwrap()
        .suggestion("work-direction")
        .unwrap()
        .fallback_approved());
}

#[test]
fn changed_material_cannot_use_current_identity() {
    let mut record = install(&draft(), None, true).unwrap();
    record.material.push(b' ');
    assert_eq!(
        ValidatedPolicy::from_record(record).err(),
        Some(PolicyError::Invalid)
    );
}

pub(in crate::readings::intake) fn billing(value: &mut Value, revision: u64) {
    let binding = policy_review_inputs(&serde_json::to_vec(value).unwrap()).unwrap();
    value["billing_evidence"] = json!({
        "review_id": "synthetic-billing",
        "archive_digest": vec![9; 32],
        "reviewed_inputs": binding,
        "inputs_revision": revision,
        "max_billable_input_tokens": 65536,
        "max_billable_neurons_per_million_tokens": 21819,
        "additional_neurons_per_call": 1,
        "verified_usage": {
            "input_tokens_field": "fixture_billable_input_tokens",
            "attribution": {
                "method": "reported_day",
                "utc_epoch_day_field": "fixture_billed_epoch_day"
            }
        }
    });
}

#[test]
fn billing_bound_and_usage_fields_require_separate_matching_review() {
    let mut source = draft();
    let unproved = ValidatedPolicy::from_record(install(&source, None, true).unwrap()).unwrap();
    assert!(unproved.billing().is_none());
    billing(&mut source, 1);
    let current = install(&source, None, true).unwrap();
    let policy = ValidatedPolicy::from_record(current.clone()).unwrap();
    let billing = policy.billing().unwrap();
    assert_eq!(billing.reservation_neurons(), 1431);
    assert_eq!(
        billing.reported_charge(&json!({"usage":{"input_tokens":5}}), 20000, 0, 0),
        None
    );
    assert_eq!(
        billing.reported_charge(
            &json!({"usage":{
                "fixture_billable_input_tokens": 1200, "fixture_billed_epoch_day": 20000
            }}),
            20000,
            0,
            0
        ),
        Some((20000, 28))
    );
    assert_eq!(
        billing.reported_charge(
            &json!({"usage":{
                "fixture_billable_input_tokens": 65537, "fixture_billed_epoch_day": 20000
            }}),
            20000,
            0,
            0
        ),
        None
    );
    source["billing_evidence"]["verified_usage"]["attribution"] =
        json!({"method":"reservation_day"});
    let day_evidence = ValidatedPolicy::from_record(install(&source, None, true).unwrap()).unwrap();
    let same_day = json!({"usage":{"fixture_billable_input_tokens":1200}});
    let start = 20_001 * 86_400 - 1;
    assert_eq!(
        day_evidence
            .billing()
            .unwrap()
            .reported_charge(&same_day, 20_000, start, start),
        Some((20_000, 28))
    );
    assert_eq!(
        day_evidence
            .billing()
            .unwrap()
            .reported_charge(&same_day, 20_000, start, start + 1),
        None
    );
    source["profile"]["category_instruction"] = json!("SYNTHETIC CHANGED");
    assert_eq!(
        install(&source, Some(&current), true).err(),
        Some(PolicyError::Unreviewed)
    );
}

#[test]
fn clearance_rechecks_current_policy_and_exact_suggestion_binding() {
    use crate::readings::store::ReleaseIdentity;

    let mut value = draft();
    let first = install(&value, None, true).unwrap();
    let policy = ValidatedPolicy::from_record(first.clone()).unwrap();
    let id = "work-direction";
    let source = policy.suggestion(id).unwrap().screened_source(id);
    let mut clearance = Clearance {
        intake_id: "AAAAAAAAAAAAAAAAAAAAAA".parse().unwrap(),
        policy: policy.identity.clone(),
        source,
        presented_release: ReleaseIdentity {
            id: "synthetic".parse().unwrap(),
            generation: 1,
            digest: [4; 32],
        },
        completed_at: 100,
        expires_at: 700,
    };
    assert!(check_clearance(&clearance, &first).is_some());
    clearance.source = ScreenedSource::Typed;
    assert!(check_clearance(&clearance, &first).is_none());

    clearance.source = policy.suggestion(id).unwrap().screened_source(id);
    value["version"] = json!("test-policy-two");
    value["suggestions"][0]["text"] = json!("EDITED");
    let newer = install(&value, Some(&first), true).unwrap();
    assert!(check_clearance(&clearance, &newer).is_none());

    clearance.policy = newer.identity.clone();
    assert!(check_clearance(&clearance, &newer).is_none());
}
