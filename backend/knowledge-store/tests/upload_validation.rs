use backend_engine_a::knowledge::{
    parse_release_json,
    upload_json::{MAX_SCAN_BYTES, MAX_SCAN_EVENTS},
    upload_records::{Section, UploadCatalog},
    AnswerMode, CardKey, ContextKey, ReleaseId, StatusKey,
};
use backend_knowledge_store::upload_validation::{UploadValidation, ValidationError};
use sha2::{Digest, Sha256};

#[test]
fn retries_after_each_checkpoint_match_the_full_file_and_typed_records() {
    let raw = r#"{"schema_version":1,"release_id":"r","cards":[{"card_key":"a","display_name":"ไพ่ 🌙 \uD83C\uDF19"}]}"#.as_bytes();
    let expected: [u8; 32] = Sha256::digest(raw).into();
    let mut state = UploadValidation::new(raw.len()).unwrap();
    let mut records = Vec::new();
    let mut completed_without_consumption = false;
    while state.offset() < raw.len() {
        let position = state.offset();
        let previous = state.checkpoint().unwrap();
        let end = (position + 1).min(raw.len());
        let offered = &raw[position..end];
        let step = state.advance(position, offered, 1).unwrap();
        let mut replay = UploadValidation::resume(raw.len(), position, &previous).unwrap();
        let repeated = replay.advance(position, offered, 1).unwrap();
        assert_eq!(repeated, step);
        assert_eq!(replay.checkpoint().unwrap(), state.checkpoint().unwrap());
        completed_without_consumption |= step.consumed == 0;
        records.extend(step.records);
        let saved = state.checkpoint().unwrap();
        state = UploadValidation::resume(raw.len(), position + step.consumed, &saved).unwrap();
    }
    assert!(
        completed_without_consumption,
        "literal delimiter can remain unread until the next event"
    );
    state.finish(expected, &"r".parse().unwrap()).unwrap();
    assert_eq!(records.len(), 3);
    assert_eq!(records[2].section(), Section::Cards);
    assert_eq!(records[2].value()["display_name"], "ไพ่ 🌙 🌙");
}

#[test]
fn may_not_finish_with_different_bytes_or_an_incomplete_document() {
    for raw in [
        br#"{"schema_version":1,"release_id":"r"}"#.as_slice(),
        br#"{"schema_version":1,"release_id":"r""#.as_slice(),
    ] {
        let mut state = UploadValidation::new(raw.len()).unwrap();
        state.advance(0, raw, 64).unwrap();
        match state.finish([0; 32], &"r".parse().unwrap()) {
            Err(ValidationError::Hash(_)) if raw.ends_with(b"}") => {}
            Err(ValidationError::Json(_)) if !raw.ends_with(b"}") => {}
            other => panic!("returned unexpected decision: {other:?}"),
        }
    }
}

#[test]
fn refuses_to_restore_a_checkpoint_at_a_different_offset_or_with_invalid_framing() {
    let raw = br#"{"schema_version":1}"#;
    let mut state = UploadValidation::new(raw.len()).unwrap();
    state.advance(0, &raw[..3], 2).unwrap();
    let checkpoint = state.checkpoint().unwrap();
    assert!(UploadValidation::resume(raw.len(), 4, &checkpoint).is_err());
    assert!(UploadValidation::resume(raw.len(), 3, &checkpoint[..5]).is_err());
}

#[test]
fn equal_digest_cannot_authorize_a_different_release_id() {
    let raw = br#"{"schema_version":1,"release_id":"r"}"#;
    let mut state = UploadValidation::new(raw.len()).unwrap();
    state.advance(0, raw, 64).unwrap();
    let target: ReleaseId = "other".parse().unwrap();
    assert_eq!(
        state.finish(Sha256::digest(raw).into(), &target),
        Err(ValidationError::ReleaseIdMismatch)
    );
}

#[test]
fn failed_syntax_and_typed_steps_cannot_be_checkpointed() {
    for raw in [
        br#"{"schema_version":1,"release_id":"r","cards":[{"card_key":"Upper"}]}"#.as_slice(),
        br#"{"schema_version":1,"release_id":"r","cards":[@]}"#.as_slice(),
    ] {
        let mut state = UploadValidation::new(raw.len()).unwrap();
        assert!(matches!(
            state.advance(0, raw, 64),
            Err(ValidationError::Record(_) | ValidationError::Json(_))
        ));
        assert!(state.checkpoint().is_err());
    }
}

#[test]
fn dense_two_mib_release_keeps_bytes_and_records_across_bounded_restarts() {
    use std::fmt::Write;

    struct NoReferences;
    impl UploadCatalog for NoReferences {
        fn has_card(&self, _: &CardKey) -> bool {
            false
        }
        fn has_status(&self, _: &StatusKey) -> bool {
            false
        }
        fn mode_for(&self, _: ContextKey) -> Option<AnswerMode> {
            None
        }
    }

    let total = 2 * 1024 * 1024;
    let mut fixture = String::from(r#"{"schema_version":1,"release_id":"dense","cards":["#);
    let mut cards = 0;
    while fixture.len() + 64 < total {
        if cards != 0 {
            fixture.push(',');
        }
        write!(
            &mut fixture,
            r#"{{"card_key":"c{cards:05}","display_name":"ไพ่"}}"#
        )
        .unwrap();
        cards += 1;
    }
    fixture.push_str("]}");
    let mut fixture = fixture.into_bytes();
    fixture.resize(total, b' ');
    let legacy = parse_release_json(&fixture).unwrap();
    assert_eq!(legacy.card_keys().count(), cards);

    let mut state = UploadValidation::new(total).unwrap();
    let mut seen_cards = 0;
    while state.offset() < total {
        let previous = state.offset();
        let offered = &fixture[previous..(previous + MAX_SCAN_BYTES).min(total)];
        let step = state.advance(previous, offered, MAX_SCAN_EVENTS).unwrap();
        assert!(step.consumed <= MAX_SCAN_BYTES);
        assert!(step.records.len() <= MAX_SCAN_EVENTS);
        for record in step.records {
            if record.section() == Section::Cards {
                assert_eq!(record.index(), seen_cards);
                seen_cards += 1;
                let valid = record.validate(None, &NoReferences).unwrap();
                for (field, digest) in valid.fields() {
                    assert_eq!(legacy.field_digest(field), Some(*digest));
                }
            }
        }
        let saved = state.checkpoint().unwrap();
        state = UploadValidation::resume(total, previous + step.consumed, &saved).unwrap();
    }
    state
        .finish(Sha256::digest(&fixture).into(), legacy.id())
        .unwrap();
    assert_eq!(seen_cards as usize, cards);
}
