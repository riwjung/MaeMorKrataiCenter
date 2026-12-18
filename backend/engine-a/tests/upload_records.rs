use backend_engine_a::knowledge::{
    parse_release_json,
    upload_json::JsonScan,
    upload_records::{
        CatalogEntry, Section, UploadCatalog, UploadRecord, UploadRecords, ValidatedRecord,
    },
    validate_release_json, AnswerMode, CardKey, ContextKey, Diagnostic, DiagnosticCode, StatusKey,
};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};

fn read(data: &[u8], slice: usize) -> Result<Vec<UploadRecord>, Diagnostic> {
    let mut scanner = JsonScan::new(data.len()).unwrap();
    let mut records = UploadRecords::new();
    let mut out = Vec::new();
    while scanner.offset() < data.len() {
        let offset = scanner.offset();
        let step = scanner
            .advance(offset, &data[offset..data.len().min(offset + slice)], 4)
            .unwrap();
        for event in step.events {
            if let Some(record) = records.accept(event)? {
                out.push(record);
            }
        }
        scanner =
            JsonScan::resume(data.len(), scanner.offset(), &scanner.checkpoint().unwrap()).unwrap();
        records = UploadRecords::resume(&records.checkpoint().unwrap()).unwrap();
    }
    scanner.finish().unwrap();
    records.finish()?;
    Ok(out)
}

#[test]
fn emits_texts_individually_even_before_the_row_identity_and_keeps_ordinals() {
    let data = br#"{"base_rows":[{"texts":[{"status_key":"a","meaning":"A"},{"status_key":"b","advice":"B"}],"score":9,"card_key":"r","category":"love"}],"cards":[{"card_key":"r"}],"statuses":[{"status_key":"a"},{"status_key":"b"}],"release_id":"v1","schema_version":1}"#;
    assert!(validate_release_json(data).is_ok());
    let expected = read(data, data.len()).unwrap();
    assert_eq!(expected[0].section(), Section::BaseRows);
    assert_eq!(expected[1].section(), Section::BaseRows);
    assert_eq!(expected[0].index(), 0);
    assert_eq!(expected[0].text_index(), Some(0));
    assert_eq!(expected[1].text_index(), Some(1));
    assert_eq!(expected[2].text_index(), None);
    assert_eq!(
        expected[2].value(),
        &json!({"card_key":"r","category":"love","score":9})
    );
    for size in [1, 2, 7, 17, 63] {
        assert_eq!(read(data, size).unwrap(), expected);
    }
}

#[test]
fn typed_score_error_and_escaped_duplicate_key_match_whole_file_diagnostics() {
    for data in [
        br#"{"release_id":"r","schema_version":1,"base_rows":[{"card_key":"r","category":"work","score":11}]}"#.as_slice(),
        br#"{"release_id":"r","schema_version":1,"cards":[{"card_key":"a","card_\u006bey":"b"}]}"#.as_slice(),
    ] {
        let legacy = validate_release_json(data).unwrap_err();
        assert_eq!(read(data, 3).unwrap_err(), legacy[0]);
    }
}

#[test]
fn rejects_missing_metadata_non_object_rows_and_private_unknown_members() {
    for data in [
        br#"{"release_id":"r"}"#.as_slice(),
        br#"{"release_id":"r","schema_version":1,"cards":[["x",null]]}"#.as_slice(),
        br#"{"release_id":"r","schema_version":1,"cards":[{"card_key":"x","PRIVATE_READER_ANSWER":"hi"}]}"#.as_slice(),
        br#"{"release_id":"r","schema_version":1,"base_rows":[{"card_key":"r","category":"work","texts":{} }]}"#.as_slice(),
    ] {
        assert!(validate_release_json(data).is_err());
        let error = read(data, 9).unwrap_err();
        assert_eq!(error.code, DiagnosticCode::InvalidValue);
        assert!(!format!("{error:?}").contains("PRIVATE_READER_ANSWER"));
    }
}

#[test]
fn normalizes_rule_fractions_using_the_legacy_wire_normalizer() {
    let data = br#"{"release_id":"r","schema_version":1,"rules":{"turn_weights":{"denominator":6,"numerators":{"past":2,"present":2,"future":2}}}}"#;
    let expected = read(data, 2).unwrap();
    assert_eq!(expected[2].section(), Section::Rules);
    assert_eq!(expected[2].value()["turn_weights"]["denominator"], 3);
    assert!(validate_release_json(data).is_ok());
}

#[test]
fn failed_record_stream_cannot_be_finished_as_a_valid_document() {
    use backend_engine_a::knowledge::upload_json::JsonEvent;
    let mut reader = UploadRecords::new();
    for event in [
        JsonEvent::ObjectStart,
        JsonEvent::Key("release_id".into()),
        JsonEvent::Scalar(json!("r")),
        JsonEvent::Key("schema_version".into()),
        JsonEvent::Scalar(json!(1)),
    ] {
        reader.accept(event).unwrap();
    }
    assert!(reader.accept(JsonEvent::Key("unknown".into())).is_err());
    assert!(reader.finish().is_err());
}

#[derive(Default)]
struct Catalog {
    cards: BTreeSet<CardKey>,
    statuses: BTreeSet<StatusKey>,
    contexts: BTreeMap<ContextKey, AnswerMode>,
}

impl UploadCatalog for Catalog {
    fn has_card(&self, card: &CardKey) -> bool {
        self.cards.contains(card)
    }

    fn has_status(&self, status: &StatusKey) -> bool {
        self.statuses.contains(status)
    }

    fn mode_for(&self, context: ContextKey) -> Option<AnswerMode> {
        self.contexts.get(&context).copied()
    }
}

fn validate_records(data: &[u8]) -> Result<Vec<ValidatedRecord>, Diagnostic> {
    let records = read(data, 17)?;
    let mut catalog = Catalog::default();
    let mut identities = BTreeSet::new();
    let mut validated = Vec::new();
    let mut parents = BTreeMap::new();
    for record in &records {
        if record.text_index().is_none()
            && matches!(record.section(), Section::BaseRows | Section::Overrides)
        {
            parents.insert((record.section(), record.index()), record);
        }
        if matches!(
            record.section(),
            Section::Cards | Section::Statuses | Section::Contexts
        ) {
            let result = record.validate(None, &catalog)?;
            match result.catalog_entry.as_ref().unwrap() {
                CatalogEntry::Card(key) => {
                    catalog.cards.insert(key.clone());
                }
                CatalogEntry::Status(key) => {
                    catalog.statuses.insert(key.clone());
                }
                CatalogEntry::Context(key, mode) => {
                    catalog.contexts.insert(*key, *mode);
                }
            }
            if !identities.insert(result.record.clone()) {
                return Err(result.duplicate_diagnostic());
            }
            validated.push(result);
        }
    }
    for record in &records {
        if matches!(
            record.section(),
            Section::Cards | Section::Statuses | Section::Contexts
        ) {
            continue;
        }
        let parent = parents.get(&(record.section(), record.index())).copied();
        let result = record.validate(parent, &catalog)?;
        if !identities.insert(result.record.clone()) {
            return Err(result.duplicate_diagnostic());
        }
        validated.push(result);
    }
    Ok(validated)
}

#[test]
fn forward_references_and_normalized_evidence_match_the_whole_file() {
    let data = serde_json::to_vec(&json!({
        "schema_version": 1, "release_id": "r",
        "base_rows": [{"card_key":"a", "category":"love", "score":5, "texts":[{"status_key":"single", "keyword":"จันทร์", "condition":""}]}],
        "overrides": [{"card_key":"a", "category":"love", "intent":"outcome", "score":7, "texts":[{"status_key":"single", "meaning":"ไพ่ 🌙", "person_trait":""}]}],
        "templates": [{"key":"cap", "text":"{card}", "advice_target":"future"}],
        "verdicts": [{"category":"love", "intent":"outcome", "level":2, "text":"พิจารณา"}],
        "cards": [{"card_key":"a", "display_name":"ไพ่"}],
        "statuses": [{"status_key":"single", "label":"โสด"}],
        "contexts": [{"category":"love", "intent":"outcome", "mode":"verdict"}],
        "rules": {"turn_weights":{"denominator":6,"numerators":{"past":2,"present":2,"future":2}}}
    })).unwrap();
    let expected = parse_release_json(&data).unwrap();
    let records = validate_records(&data).unwrap();
    let fields: Vec<_> = records.iter().flat_map(ValidatedRecord::fields).collect();
    assert_eq!(fields.len(), 11);
    for (field, digest) in fields {
        assert_eq!(Some(*digest), expected.field_digest(field), "{field:?}");
    }
}

#[test]
fn invalid_references_and_duplicate_identities_use_engine_a_diagnostics() {
    for data in [
        br#"{"schema_version":1,"release_id":"r","base_rows":[{"card_key":"missing","category":"work"}]}"#.as_slice(),
        br#"{"schema_version":1,"release_id":"r","overrides":[{"card_key":"a","category":"work","intent":"outcome"}],"cards":[{"card_key":"a"}]}"#.as_slice(),
        br#"{"schema_version":1,"release_id":"r","base_rows":[{"texts":[{"status_key":"missing","meaning":"text"}],"card_key":"a","category":"love"}],"cards":[{"card_key":"a"}]}"#.as_slice(),
        br#"{"schema_version":1,"release_id":"r","verdicts":[{"category":"work","intent":"outcome","level":1}],"contexts":[{"category":"work","intent":"outcome","mode":"advice"}]}"#.as_slice(),
        br#"{"schema_version":1,"release_id":"r","templates":[{"key":"past","advice_target":"future"}]}"#.as_slice(),
        br#"{"schema_version":1,"release_id":"r","cards":[{"card_key":"a"},{"card_key":"a"}]}"#.as_slice(),
        br#"{"schema_version":1,"release_id":"r","base_rows":[{"texts":[{},{}],"card_key":"a","category":"work"}],"cards":[{"card_key":"a"}]}"#.as_slice(),
    ] {
        let legacy = validate_release_json(data).unwrap_err();
        assert_eq!(validate_records(data).unwrap_err(), legacy[0]);
    }
}

#[test]
fn text_cannot_be_attached_to_a_different_row_ordinal() {
    let data = br#"{"schema_version":1,"release_id":"r","base_rows":[{"texts":[{}],"card_key":"a","category":"work"},{"card_key":"b","category":"work"}]}"#;
    let records = read(data, 12).unwrap();
    let text = &records[2];
    let wrong_parent = &records[4];
    assert_eq!(text.text_index(), Some(0));
    assert_eq!(wrong_parent.index(), 1);
    assert_eq!(
        text.validate(Some(wrong_parent), &Catalog::default())
            .unwrap_err()
            .field,
        "texts"
    );
}
