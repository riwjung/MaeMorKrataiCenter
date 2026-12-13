use backend_engine_a::knowledge::{
    parse_release_json, publication_issues, publication_report, DiagnosticCode, Evidence, FieldKey,
    ReleaseSnapshot,
};

const RULES_ONLY: &str = r#"{
    "schema_version": 1,
    "release_id": "rules-only",
    "rules": {
        "four_weights":{"numerators":{"past":10,"present":20,"future":30,"expansion":40},"denominator":100},
        "turn_weights":{"numerators":{"past":1,"present":1,"future":1},"denominator":3},
        "bounds":{"low":{"numerator":8,"denominator":2},"middle":{"numerator":11,"denominator":2},"high":{"numerator":7,"denominator":1}}
    }
}"#;

fn rules_field(field: &str) -> FieldKey {
    FieldKey {
        record: "rules".into(),
        field: field.into(),
    }
}

fn evidence(snapshot: &ReleaseSnapshot, field: FieldKey) -> Evidence {
    Evidence {
        value_digest: snapshot.field_digest(&field).unwrap(),
        field,
        actor_id: "staff-1".into(),
        confirmed_at_unix_ms: 1,
        review_ref: "session-1".into(),
    }
}

fn count(report: &backend_engine_a::knowledge::PublicationReport, code: DiagnosticCode) -> u32 {
    u32::try_from(
        report
            .issues
            .iter()
            .filter(|issue| issue.code == code)
            .count(),
    )
    .unwrap()
}

#[test]
fn report_issues_equal_publication_issues_and_counts_match_codes() {
    let snapshot = parse_release_json(br#"{"schema_version":1,"release_id":"empty"}"#).unwrap();
    for first in [false, true] {
        let report = publication_report(&snapshot, &[], first);
        assert_eq!(report.issues, publication_issues(&snapshot, &[], first));
        assert!(!report.is_ready());
        assert_eq!(report.complete, 0);
        assert_eq!(report.missing, count(&report, DiagnosticCode::Missing));
        assert_eq!(
            report.unconfirmed,
            count(&report, DiagnosticCode::Unconfirmed)
        );
        assert!(report.missing > 0);
    }
}

#[test]
fn confirmed_rules_count_as_complete_and_unconfirmed_rules_are_listed() {
    let snapshot = parse_release_json(RULES_ONLY.as_bytes()).unwrap();
    let unconfirmed = publication_report(&snapshot, &[], false);
    assert_eq!(unconfirmed.complete, 0);
    assert_eq!(unconfirmed.unconfirmed, 3);
    for field in ["four_weights", "turn_weights", "bounds"] {
        assert!(unconfirmed
            .issues
            .iter()
            .any(|issue| issue.code == DiagnosticCode::Unconfirmed
                && issue.record == "rules"
                && issue.field == field));
    }

    let proof: Vec<_> = ["four_weights", "turn_weights", "bounds"]
        .into_iter()
        .map(|field| evidence(&snapshot, rules_field(field)))
        .collect();
    let confirmed = publication_report(&snapshot, &proof, false);
    assert_eq!(confirmed.complete, 3);
    assert_eq!(confirmed.unconfirmed, 0);
    assert_eq!(
        confirmed.missing,
        count(&confirmed, DiagnosticCode::Missing)
    );
    assert_eq!(
        confirmed.issues,
        publication_issues(&snapshot, &proof, false)
    );
}

#[test]
fn evidence_for_another_value_is_not_complete() {
    let snapshot = parse_release_json(RULES_ONLY.as_bytes()).unwrap();
    let mut stale = evidence(&snapshot, rules_field("bounds"));
    stale.value_digest = [7; 32];
    let blank_ref = Evidence {
        review_ref: " ".into(),
        ..evidence(&snapshot, rules_field("four_weights"))
    };
    let report = publication_report(&snapshot, &[stale, blank_ref], false);
    assert_eq!(report.complete, 0);
    assert_eq!(report.unconfirmed, 3);
}
