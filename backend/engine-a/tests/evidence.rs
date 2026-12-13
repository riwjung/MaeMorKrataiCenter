use backend_engine_a::knowledge::{parse_release_json, FieldKey};

const RELEASE: &str = r#"{
    "schema_version": 1,
    "release_id": "before",
    "cards": [{"card_key":"c01","display_name":"C01"}],
    "base_rows": [{
        "card_key":"c01","category":"work","score":7,
        "texts":[{"keyword":"Same","meaning":"Same","condition":""}]
    }],
    "templates":[{"key":"past","text":"{card} — {meaning}"}],
    "rules":{
        "four_weights":{"numerators":{"past":10,"present":20,"future":30,"expansion":40},"denominator":100},
        "turn_weights":{"numerators":{"past":1,"present":1,"future":1},"denominator":3},
        "bounds":{"low":{"numerator":8,"denominator":2},"middle":{"numerator":11,"denominator":2},"high":{"numerator":7,"denominator":1}}
    }
}"#;

fn field(record: &str, field: &str) -> FieldKey {
    FieldKey {
        record: record.into(),
        field: field.into(),
    }
}

#[test]
fn scenario_29_evidence_binds_to_the_exact_field_and_survives_a_release_copy() {
    let before = parse_release_json(RELEASE.as_bytes()).unwrap();
    let changed = RELEASE
        .replace("before", "new-release")
        .replace("C01", "C01 revised");
    let after = parse_release_json(changed.as_bytes()).unwrap();
    let name = field("cards/c01", "display_name");
    let score = field("base_rows/c01/work", "score");
    let keyword = field("base_rows/c01/work/texts/default", "keyword");
    let meaning = field("base_rows/c01/work/texts/default", "meaning");
    assert_ne!(before.field_digest(&name), after.field_digest(&name));
    assert!(before.field_digest(&score).is_some());
    assert_eq!(before.field_digest(&score), after.field_digest(&score));
    assert_ne!(before.field_digest(&keyword), before.field_digest(&meaning));
    assert_eq!(
        before.field_digest(&field(&keyword.record, "condition")),
        None
    );
    assert_eq!(before.field_digest(&field("release", "id")), None);
    assert_eq!(
        before.field_digest(&score).unwrap(),
        [
            86, 32, 88, 192, 35, 111, 8, 55, 25, 30, 84, 52, 123, 117, 0, 224, 193, 48, 139, 104,
            167, 25, 10, 114, 161, 140, 5, 115, 104, 151, 170, 16
        ],
    );
}

#[test]
fn scenario_55_reduced_equivalent_rules_preserve_evidence_and_edits_only_change_the_rule() {
    let before = parse_release_json(RELEASE.as_bytes()).unwrap();
    let after = parse_release_json(
        RELEASE
            .replace(
                r#""numerator":8,"denominator":2"#,
                r#""numerator":4,"denominator":1"#,
            )
            .replace(
                r#""past":1,"present":1,"future":1"#,
                r#""past":0,"present":1,"future":2"#,
            )
            .as_bytes(),
    )
    .unwrap();
    for key in [
        field("rules", "four_weights"),
        field("rules", "bounds"),
        field("base_rows/c01/work", "score"),
        field("base_rows/c01/work/texts/default", "meaning"),
        field("templates/past", "text"),
    ] {
        assert!(before.field_digest(&key).is_some());
        assert_eq!(before.field_digest(&key), after.field_digest(&key));
    }
    let changed = field("rules", "turn_weights");
    assert_ne!(before.field_digest(&changed), after.field_digest(&changed));
}

#[test]
fn json_upgrade_preserves_v1_bytes_and_evidence() {
    let input = br#"{"schema_version":1,"release_id":"v1","cards":[{"card_key":"c","display_name":"ABC"}],"base_rows":[{"category":"work","card_key":"c","score":7}],"rules":{"turn_weights":{"denominator":6,"numerators":{"past":2,"present":2,"future":2}}}}"#;
    let expected = br#"{"schema_version":1,"release_id":"v1","cards":[{"card_key":"c","display_name":"ABC"}],"rules":{"turn_weights":{"numerators":{"past":1,"present":1,"future":1},"denominator":3}},"base_rows":[{"card_key":"c","category":"work","score":7}]}"#;
    let before = parse_release_json(input).unwrap();
    let replay = parse_release_json(expected).unwrap();
    assert_eq!(before.canonical_json(), expected);
    assert_eq!(replay.canonical_json(), expected);
    for (key, digest) in [
        (
            field("cards/c", "display_name"),
            [
                89, 34, 169, 111, 180, 21, 99, 128, 182, 89, 208, 253, 224, 9, 190, 56, 99, 207,
                191, 238, 36, 204, 134, 147, 195, 41, 54, 208, 72, 12, 24, 101,
            ],
        ),
        (
            field("base_rows/c/work", "score"),
            [
                135, 21, 14, 247, 206, 225, 127, 44, 212, 5, 107, 23, 57, 18, 76, 148, 254, 45,
                129, 155, 49, 205, 158, 13, 28, 169, 119, 251, 174, 10, 204, 119,
            ],
        ),
        (
            field("rules", "turn_weights"),
            [
                60, 178, 135, 109, 237, 137, 43, 160, 213, 153, 126, 220, 240, 19, 201, 30, 125,
                238, 218, 160, 162, 161, 222, 51, 62, 159, 108, 178, 171, 21, 198, 217,
            ],
        ),
    ] {
        assert_eq!(before.field_digest(&key), Some(digest));
        assert_eq!(replay.field_digest(&key), Some(digest));
    }
}
