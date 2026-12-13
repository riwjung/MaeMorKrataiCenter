use backend_engine_a::knowledge::{
    parse_release_json, publication_report, Category, ConfirmGroup, ConfirmSelection, Evidence,
    FieldKey, ReleaseSnapshot, UnknownSelection,
};
use std::collections::BTreeSet;

const TEMPLATE_KEYS: [&str; 7] = [
    "past",
    "present",
    "future",
    "amplify",
    "cap",
    "confirm",
    "turn_after",
];

fn release() -> String {
    let templates: Vec<String> = TEMPLATE_KEYS
        .iter()
        .map(|key| format!(r#"{{"key":"{key}","text":"{{card}} — {{meaning}}"}}"#))
        .collect();
    let verdicts: Vec<String> = (1..=4)
        .map(|level| {
            format!(
                r#"{{"category":"love","intent":"feelings","level":{level},"text":"V{level}"}}"#
            )
        })
        .collect();
    format!(
        r#"{{
        "schema_version": 1,
        "release_id": "groups",
        "cards": [{{"card_key":"c01","display_name":"C01"}},{{"card_key":"c02","display_name":"C02"}}],
        "statuses": [{{"status_key":"single","label":"Single"}}],
        "contexts": [
            {{"category":"love","intent":"feelings","mode":"verdict"}},
            {{"category":"love","intent":"direction","mode":"advice"}},
            {{"category":"work","intent":"direction","mode":"advice"}}
        ],
        "base_rows": [
            {{"card_key":"c01","category":"love","score":7,"texts":[{{"status_key":"single","keyword":"K","meaning":"M","advice":"A"}}]}},
            {{"card_key":"c02","category":"love","score":6,"texts":[{{"status_key":"single","keyword":"K","meaning":"M","advice":"A"}}]}},
            {{"card_key":"c01","category":"work","score":5,"texts":[{{"keyword":"K","meaning":"M","advice":"A"}}]}},
            {{"card_key":"c02","category":"work","score":4,"texts":[{{"keyword":"K","meaning":"M","advice":"A"}}]}}
        ],
        "overrides": [
            {{"card_key":"c01","category":"love","intent":"feelings","score":9,"texts":[{{"status_key":"single","keyword":"K2","meaning":"M2"}}]}}
        ],
        "templates": [{templates}],
        "verdicts": [{verdicts}],
        "rules": {{
            "four_weights":{{"numerators":{{"past":10,"present":20,"future":30,"expansion":40}},"denominator":100}},
            "turn_weights":{{"numerators":{{"past":1,"present":1,"future":1}},"denominator":3}},
            "bounds":{{"low":{{"numerator":8,"denominator":2}},"middle":{{"numerator":11,"denominator":2}},"high":{{"numerator":7,"denominator":1}}}}
        }}
    }}"#,
        templates = templates.join(","),
        verdicts = verdicts.join(","),
    )
}

fn snapshot() -> ReleaseSnapshot {
    parse_release_json(release().as_bytes()).unwrap()
}

fn group(name: &str) -> ConfirmSelection {
    ConfirmSelection::Group(name.parse().unwrap())
}

fn records(fields: &[FieldKey]) -> BTreeSet<&str> {
    fields.iter().map(|field| field.record.as_str()).collect()
}

fn confirm_all(snapshot: &ReleaseSnapshot, fields: &BTreeSet<FieldKey>) -> Vec<Evidence> {
    fields
        .iter()
        .map(|field| Evidence {
            field: field.clone(),
            value_digest: snapshot.field_digest(field).unwrap(),
            actor_id: "staff-1".into(),
            confirmed_at_unix_ms: 1,
            review_ref: "session-1".into(),
        })
        .collect()
}

#[test]
fn group_names_parse_and_print() {
    for name in ["love", "work", "money", "life", "rules"] {
        let parsed: ConfirmGroup = name.parse().unwrap();
        assert_eq!(parsed.as_str(), name);
    }
    assert_eq!("rules".parse::<ConfirmGroup>(), Ok(ConfirmGroup::Rules));
    assert_eq!(
        "love".parse::<ConfirmGroup>(),
        Ok(ConfirmGroup::Category(Category::Love))
    );
    for bad in ["", "Love", "cards", "templates", "statuses", "love/"] {
        assert_eq!(bad.parse::<ConfirmGroup>(), Err(UnknownSelection));
    }
}

#[test]
fn love_group_covers_rows_texts_overrides_contexts_and_verdicts_only() {
    let fields = snapshot().fields_of(&group("love")).unwrap();
    let names = records(&fields);
    assert_eq!(
        names,
        BTreeSet::from([
            "base_rows/c01/love",
            "base_rows/c01/love/texts/single",
            "base_rows/c02/love",
            "base_rows/c02/love/texts/single",
            "contexts/love/direction",
            "contexts/love/feelings",
            "overrides/c01/love/feelings",
            "overrides/c01/love/feelings/texts/single",
            "verdicts/love/feelings/1",
            "verdicts/love/feelings/2",
            "verdicts/love/feelings/3",
            "verdicts/love/feelings/4",
        ])
    );
    assert!(fields.contains(&FieldKey {
        record: "base_rows/c01/love/texts/single".into(),
        field: "advice".into(),
    }));
}

#[test]
fn rules_group_covers_exactly_the_three_rules_fields() {
    let fields = snapshot().fields_of(&group("rules")).unwrap();
    let names: Vec<_> = fields
        .iter()
        .map(|f| (f.record.as_str(), f.field.as_str()))
        .collect();
    assert_eq!(
        names,
        [
            ("rules", "bounds"),
            ("rules", "four_weights"),
            ("rules", "turn_weights")
        ]
    );
}

#[test]
fn a_group_without_fields_and_an_unknown_record_are_unknown() {
    let snapshot = snapshot();
    assert_eq!(snapshot.fields_of(&group("money")), Err(UnknownSelection));
    for record in ["cards/c99", "base_rows/c01", "", "rules/bounds"] {
        assert_eq!(
            snapshot.fields_of(&ConfirmSelection::Record(record.into())),
            Err(UnknownSelection)
        );
    }
}

#[test]
fn single_records_select_cards_statuses_and_templates() {
    let snapshot = snapshot();
    let card = snapshot
        .fields_of(&ConfirmSelection::Record("cards/c01".into()))
        .unwrap();
    assert_eq!(
        card,
        [FieldKey {
            record: "cards/c01".into(),
            field: "display_name".into()
        }]
    );
    let row = snapshot
        .fields_of(&ConfirmSelection::Record("base_rows/c01/work".into()))
        .unwrap();
    assert_eq!(records(&row), BTreeSet::from(["base_rows/c01/work"]));
}

#[test]
fn groups_plus_card_status_and_template_records_confirm_every_required_field() {
    let snapshot = snapshot();
    let mut selected = BTreeSet::new();
    for name in ["love", "work", "rules"] {
        let fields = snapshot.fields_of(&group(name)).unwrap();
        for field in &fields {
            for prefix in ["cards/", "statuses/", "templates/"] {
                assert!(!field.record.starts_with(prefix), "{}", field.record);
            }
        }
        selected.extend(fields);
    }
    let mut singles = vec![
        "cards/c01".to_owned(),
        "cards/c02".to_owned(),
        "statuses/single".to_owned(),
    ];
    singles.extend(TEMPLATE_KEYS.iter().map(|key| format!("templates/{key}")));
    for record in singles {
        selected.extend(
            snapshot
                .fields_of(&ConfirmSelection::Record(record))
                .unwrap(),
        );
    }
    let report = publication_report(&snapshot, &confirm_all(&snapshot, &selected), false);
    assert_eq!(report.unconfirmed, 0, "{:?}", report.issues);
    assert!(report.complete > 0);
}
