use backend_engine_a::knowledge::*;
use serde_json::{json, Value};
fn load(extra: Value) -> Result<ReleaseSnapshot, Vec<Diagnostic>> {
    let mut doc = json!({"schema_version":1,"release_id":"fixture"});
    doc.as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    parse_release_json(&serde_json::to_vec(&doc).unwrap())
}
#[test]
fn canonical_identity_ignores_order_and_absence_but_preserves_text_bytes() {
    let a=load(json!({"cards":[{"card_key":"z","display_name":" é "},{"card_key":"a","display_name":null}],"base_rows":[{"card_key":"a","category":"work","texts":[{"condition":"","person_trait":""}]}],"rules":{"turn_weights":{"denominator":6,"numerators":{"past":2,"present":2,"future":2}}}})).unwrap();
    let b=load(json!({"rules":{"turn_weights":{"numerators":{"present":1,"future":1,"past":1},"denominator":3}},"cards":[{"card_key":"a"},{"display_name":" é ","card_key":"z"}],"statuses":[],"base_rows":[{"texts":[{}],"category":"work","card_key":"a"}]})).unwrap();
    assert_eq!(a.canonical_json(), b.canonical_json());
    assert_eq!(b.card_name(&"z".parse().unwrap()), Some(" é "));
    assert_eq!(
        parse_release_json(&a.canonical_json())
            .unwrap()
            .canonical_json(),
        a.canonical_json()
    );
}
#[test]
fn scenario_39_score_error_has_location_and_no_data() {
    let e = load(json!({"base_rows":[{"card_key":"a","category":"work","score":11}]})).unwrap_err();
    assert_eq!(e[0].field, "score");
    assert!(e[0].record.contains("/0/"));
    let e = load(json!({"cards":[{"card_key":"PRIVATE ANSWER"}]})).unwrap_err();
    assert!(!format!("{e:?}").contains("PRIVATE"));
}
#[test]
fn scenario_54_rejects_duplicate_members_keys_references_and_rules() {
    for (fragment, code) in [
        (
            r#""cards":[{"card_key":"a","card_\u006bey":"b"}]"#,
            DiagnosticCode::DuplicateKey,
        ),
        (
            r#""cards":[{"card_key":"a"},{"card_key":"a"}]"#,
            DiagnosticCode::DuplicateKey,
        ),
        (
            r#""cards":[{"card_key":"a","source":"PRIVATE"}]"#,
            DiagnosticCode::InvalidValue,
        ),
        (
            r#""base_rows":[{"card_key":"a","category":"work"}]"#,
            DiagnosticCode::InvalidReference,
        ),
        (
            r#""rules":{"turn_weights":{"denominator":6,"numerators":{"past":1,"present":1,"future":1}}}"#,
            DiagnosticCode::InvalidValue,
        ),
        (
            r#""rules":{"turn_weights":{"denominator":3,"numerators":{"past":1,"present":1,"future":1,"expansion":null}}}"#,
            DiagnosticCode::InvalidValue,
        ),
        (
            r#""verdicts":[{"category":"work","intent":"direction","level":1}]"#,
            DiagnosticCode::InvalidReference,
        ),
        (r#""cards":[["a",null]]"#, DiagnosticCode::InvalidValue),
        (r#""rules":[]"#, DiagnosticCode::InvalidValue),
        (
            r#""templates":[{"key":{"past":null}}]"#,
            DiagnosticCode::InvalidValue,
        ),
    ] {
        let bytes = format!(r#"{{"schema_version":1,"release_id":"r",{fragment}}}"#);
        assert_eq!(
            parse_release_json(bytes.as_bytes()).unwrap_err()[0].code,
            code,
            "{fragment}"
        );
    }
    assert!(load(json!({"cards":[{"card_key":"a","display_name":"ก".repeat(1366)}]})).is_err());
    assert!(parse_release_json(&vec![b' '; 16 * 1024 * 1024 + 1]).is_err());
}
#[test]
fn override_is_one_row_and_metadata_is_release_local() {
    let doc=load(json!({"cards":[{"card_key":"a","display_name":"A"}],"statuses":[{"status_key":"single","label":"One"}],"contexts":[{"category":"love","intent":"direction","mode":"advice"}],"base_rows":[{"card_key":"a","category":"love","score":7,"texts":[{"status_key":"single","meaning":"BASE"}]}],"overrides":[{"card_key":"a","category":"love","intent":"direction"}]})).unwrap();
    let card = "a".parse().unwrap();
    let status = "single".parse().unwrap();
    let k = ContextKey {
        category: Category::Love,
        intent: Intent::Direction,
    };
    assert_eq!(doc.status_label(&status), Some("One"));
    let (key, row) = doc.effective_row(&card, k).unwrap();
    assert!(matches!(key, RowKey::Override(..)));
    assert_eq!(row.score(), None);
    assert!(row.text(Some(&status)).is_none());
    assert_eq!(
        doc.effective_row(
            &card,
            ContextKey {
                intent: Intent::Clarify,
                ..k
            }
        )
        .unwrap()
        .1
        .score()
        .unwrap()
        .get(),
        7
    );
}
