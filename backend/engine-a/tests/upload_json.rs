use backend_engine_a::knowledge::upload_json::{
    JsonEvent, JsonScan, JsonScanError, MAX_SCAN_BYTES, MAX_SCAN_EVENTS,
};
use backend_engine_a::knowledge::validate_release_json;
use serde_json::json;

fn scan(
    input: &[u8],
    slice_size: usize,
    events_per_step: usize,
) -> Result<Vec<JsonEvent>, JsonScanError> {
    let mut cursor = JsonScan::new(input.len())?;
    let mut events = Vec::new();
    while cursor.offset() < input.len() {
        let offset = cursor.offset();
        let end = (offset + slice_size).min(input.len());
        let step = cursor.advance(offset, &input[offset..end], events_per_step)?;
        assert!(step.consumed > 0 || !step.events.is_empty());
        assert!(step.events.len() <= events_per_step);
        events.extend(step.events);
        cursor = JsonScan::resume(input.len(), offset + step.consumed, &cursor.checkpoint()?)?;
    }
    cursor.finish()?;
    Ok(events)
}

#[test]
fn every_split_preserves_event_order_and_decoded_keys() {
    let input = r#"{"schema_version":1,"release_id":"thai","cards":[{"card_key":"a","display_\u006eame":"ไพ่ 🌙 \" \uD83C\uDF19"}],"rules":{"bounds":null}}"#.as_bytes();
    assert!(validate_release_json(input).is_ok());
    let expected = scan(input, input.len(), MAX_SCAN_EVENTS).unwrap();
    assert!(expected.contains(&JsonEvent::Key("display_name".into())));
    assert!(expected.contains(&JsonEvent::Scalar(json!("ไพ่ 🌙 \" 🌙"))));
    for bytes in 1..input.len() {
        assert_eq!(scan(input, bytes, 1).unwrap(), expected, "split at {bytes}");
    }
}

#[test]
fn quoted_punctuation_and_whitespace_are_handled_across_steps() {
    let spaces = " ".repeat(MAX_SCAN_BYTES * 3);
    let input = format!(
        r#"{{{spaces}"schema_version":1,"release_id":"p","cards":[{spaces}{{"card_key":"a","display_name":"{}[],: / \\"}}]}}"#,
        "}"
    );
    assert!(validate_release_json(input.as_bytes()).is_ok());
    let events = scan(input.as_bytes(), 19, 2).unwrap();
    assert!(events.contains(&JsonEvent::Scalar(json!("}[],: / \\"))));
}

#[test]
fn handles_maximum_escaped_text_with_small_checkpoint_steps() {
    let text = r"\u0061".repeat(4096);
    let input = format!(
        r#"{{"schema_version":1,"release_id":"p","cards":[{{"card_key":"a","display_name":"{text}"}}]}}"#
    );
    assert!(validate_release_json(input.as_bytes()).is_ok());
    assert!(scan(input.as_bytes(), 509, 1)
        .unwrap()
        .contains(&JsonEvent::Scalar(json!("a".repeat(4096)))));
}

#[test]
fn rejects_invalid_syntax_across_every_slice_boundary() {
    for input in [
        &b"{}{}"[..],
        b"{\"x\":1,}",
        b"{\"x\":[1,]}",
        b"{\"x\":01}",
        b"{\"x\":1e}",
        b"{\"x\":1 true}",
        b"{\"x\" 1}",
        b"{\"x\":tru}",
        b"{\"x\":\"\\uD83C\"}",
        b"{\"x\":\"invalid \xff\"}",
        b"{\"x\":\"unfinished",
        b"{\"x\":[1,2}",
        b"{\"x\":1",
        b"[]",
    ] {
        assert!(validate_release_json(input).is_err());
        for bytes in 1..=input.len() {
            assert!(scan(input, bytes, 1).is_err(), "{input:?} at {bytes}");
        }
    }
}

#[test]
fn enforces_resume_metadata_and_bounded_work() {
    let mut cursor = JsonScan::new(MAX_SCAN_BYTES * 2).unwrap();
    assert_eq!(
        cursor.advance(1, b"{", 1).unwrap_err(),
        JsonScanError::UnexpectedOffset
    );
    assert_eq!(
        cursor.advance(0, b"{", 0).unwrap_err(),
        JsonScanError::InvalidWork
    );
    assert_eq!(
        cursor.advance(0, b"{", MAX_SCAN_EVENTS + 1).unwrap_err(),
        JsonScanError::InvalidWork
    );
    assert_eq!(
        cursor
            .advance(0, &vec![b' '; MAX_SCAN_BYTES + 1], 1)
            .unwrap_err(),
        JsonScanError::InvalidWork
    );
    assert_eq!(cursor.offset(), 0);
    cursor.advance(0, b"{\"x", 3).unwrap();
    let mut saved = cursor.checkpoint().unwrap();
    assert!(JsonScan::resume(MAX_SCAN_BYTES * 2, 2, &saved).is_err());
    assert!(JsonScan::resume(MAX_SCAN_BYTES * 2, 3, &saved[..2]).is_err());
    saved[0] = 99;
    assert!(JsonScan::resume(MAX_SCAN_BYTES * 2, 3, &saved).is_err());
    assert_eq!(cursor.finish().unwrap_err(), JsonScanError::Incomplete);
}

#[test]
fn scans_a_two_mib_document_without_collecting_whitespace() {
    let mut input = br#"{"schema_version":1,"release_id":"p"}"#.to_vec();
    input.resize(2_097_152, b' ');
    assert_eq!(scan(&input, MAX_SCAN_BYTES, 32).unwrap().len(), 6);
}

#[test]
fn scans_a_dense_two_mib_release_in_bounded_steps() {
    let cards: Vec<_> = (0..78)
        .map(|index| json!({"card_key": format!("card-{index}"), "display_name": "ไพ่จำลอง"}))
        .collect();
    let mut rows = Vec::new();
    for index in 0..78 {
        for category in ["work", "money", "life"] {
            // Three valid text fields per row require scanning many distinct tokens.
            rows.push(json!({
                "card_key": format!("card-{index}"),
                "category": category,
                "score": 7,
                "texts": [{"keyword": "ก".repeat(1024), "meaning": "ข".repeat(1024), "advice": "ค".repeat(894)}],
            }));
        }
    }
    let mut input = serde_json::to_vec(&json!({
        "schema_version": 1, "release_id": "dense", "cards": cards, "base_rows": rows
    }))
    .unwrap();
    assert!(input.len() > 2_097_152 - MAX_SCAN_BYTES && input.len() <= 2_097_152);
    input.resize(2_097_152, b' ');
    assert!(validate_release_json(&input).is_ok());
    let events = scan(&input, 8191, MAX_SCAN_EVENTS).unwrap();
    let record_scores = events
        .iter()
        .filter(|event| **event == JsonEvent::Key("score".into()))
        .count();
    assert_eq!(record_scores, 234);
    assert!(events.contains(&JsonEvent::Scalar(json!("ข".repeat(1024)))));
}
