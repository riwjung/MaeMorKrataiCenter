//! Stored JSON of the saved reading records (SPEC-003b) and the stage part format, pinned
//! after their move from the client crate into Engine A (SPEC-003c, D58).

use backend_engine_a::evaluation::UNAVAILABLE_ANSWER;
use backend_engine_a::reading_records::{
    reassemble_stage, split_stage, stage_digest, valid_baseline, valid_expansion, BaselineRecord,
    ExpansionRecord, RecordError, Selection, StageManifest, StageText, TraceRecord,
    STAGE_PART_BYTES,
};

const SELECTION: &str =
    r#"{"category":"love","question_type":"feelings","relationship_status":"single"}"#;
const BASELINE_NEEDS_OWNER: &str = r#"{"cards":[{"card_key":"fool","position":"past","display_name":"The Fool"},{"card_key":"magician","position":"present","display_name":"The Magician"},{"card_key":"star","position":"future","display_name":"The Star"}],"result":{"state":"needs_owner"}}"#;
const BASELINE_READY: &str = r#"{"cards":[{"card_key":"fool","position":"past","display_name":"The Fool"},{"card_key":"magician","position":"present","display_name":"The Magician"},{"card_key":"star","position":"future","display_name":"The Star"}],"result":{"state":"ready","blocks":["one","two","three"]}}"#;
const EXPANSION: &str = r#"{"card":{"card_key":"moon","position":"expansion","display_name":"The Moon"},"result":{"state":"ready","blocks":["four"]},"advice_target":"future"}"#;
const TRACE: &str = r#"{"scores":[3,2],"row_keys":["base_rows/fool/love","overrides/magician/love/feelings"],"role":null,"weights":{"numerators":[1,1,1],"denominator":3},"verdict":{"total_numerator":7,"total_denominator":3,"rounded_hundredths":233,"level":2,"level_before_turn":null},"diagnostics":[{"record":"cards/fool","field":"display_name"}]}"#;

fn round_trip<T: serde::Serialize + serde::de::DeserializeOwned>(json: &str) -> T {
    let value: T = serde_json::from_str(json).expect("stored JSON parses");
    assert_eq!(
        serde_json::to_string(&value).unwrap(),
        json,
        "re-encoding changed"
    );
    value
}

#[test]
fn stored_record_json_is_byte_identical_after_the_move() {
    let selection: Selection = round_trip(SELECTION);
    assert!(selection.is_normalized());
    let needs_owner: BaselineRecord = round_trip(BASELINE_NEEDS_OWNER);
    assert_eq!(needs_owner.result, StageText::NeedsOwner);
    assert_eq!(
        needs_owner.result.unavailable_message(),
        Some(UNAVAILABLE_ANSWER)
    );
    let ready: BaselineRecord = round_trip(BASELINE_READY);
    assert_eq!(ready.result.unavailable_message(), None);
    let _: ExpansionRecord = round_trip(EXPANSION);
    let _: TraceRecord = round_trip(TRACE);
}

#[test]
fn records_reject_unknown_fields() {
    let extra = BASELINE_NEEDS_OWNER.replacen("{\"cards\"", "{\"intake_id\":\"x\",\"cards\"", 1);
    assert!(serde_json::from_str::<BaselineRecord>(&extra).is_err());
    let extra = TRACE.replacen("{\"scores\"", "{\"question\":\"x\",\"scores\"", 1);
    assert!(serde_json::from_str::<TraceRecord>(&extra).is_err());
}

#[test]
fn manifest_json_keeps_field_order_and_uppercase_digest() {
    let (manifest, parts) = split_stage("abc");
    assert_eq!(parts, vec!["abc"]);
    assert_eq!(
        serde_json::to_string(&manifest).unwrap(),
        r#"{"bytes":3,"parts":1,"digest":"BA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD"}"#
    );
    assert_eq!(stage_digest("abc"), manifest.digest);
}

#[test]
fn split_respects_utf8_boundaries_and_reassembles() {
    let text = format!("{}{}", "a".repeat(STAGE_PART_BYTES - 1), "ก".repeat(20_000));
    let (manifest, parts) = split_stage(&text);
    assert_eq!(manifest.bytes, text.len());
    assert_eq!(manifest.parts, parts.len());
    assert!(parts.len() >= 3);
    assert!(parts
        .iter()
        .all(|part| !part.is_empty() && part.len() <= STAGE_PART_BYTES));
    assert_eq!(
        parts[0].len(),
        STAGE_PART_BYTES - 1,
        "a 3-byte character never splits"
    );
    let owned: Vec<String> = parts.iter().map(|part| part.to_string()).collect();
    let manifest_json = serde_json::to_string(&manifest).unwrap();
    assert_eq!(reassemble_stage(&manifest_json, &owned), Ok(text));
}

#[test]
fn reassemble_rejects_any_mismatch() {
    let (manifest, parts) = split_stage(BASELINE_READY);
    let json = serde_json::to_string(&manifest).unwrap();
    let good: Vec<String> = parts.iter().map(|part| part.to_string()).collect();
    assert!(reassemble_stage(&json, &good).is_ok());

    let tampered = vec![good[0].replace("one", "ONE")];
    assert_eq!(reassemble_stage(&json, &tampered), Err(RecordError));
    assert_eq!(reassemble_stage(&json, &[]), Err(RecordError));
    let extra = vec![good[0].clone(), "x".to_string()];
    assert_eq!(reassemble_stage(&json, &extra), Err(RecordError));
    assert_eq!(reassemble_stage(&json, &[String::new()]), Err(RecordError));
    assert_eq!(reassemble_stage("not json", &good), Err(RecordError));
    let short = StageManifest {
        bytes: manifest.bytes - 1,
        ..manifest.clone()
    };
    assert_eq!(
        reassemble_stage(&serde_json::to_string(&short).unwrap(), &good),
        Err(RecordError)
    );
}

#[test]
fn needs_owner_record_always_fits_in_part_zero() {
    let long_name = "ก".repeat(64);
    let record = BASELINE_NEEDS_OWNER
        .replace("The Fool", &long_name)
        .replace("The Magician", &long_name)
        .replace("The Star", &long_name);
    let (manifest, _) = split_stage(&record);
    assert_eq!(manifest.parts, 1);
}

#[test]
fn validators_match_the_client_rules() {
    let ready: BaselineRecord = serde_json::from_str(BASELINE_READY).unwrap();
    let needs_owner: BaselineRecord = serde_json::from_str(BASELINE_NEEDS_OWNER).unwrap();
    let expansion: ExpansionRecord = serde_json::from_str(EXPANSION).unwrap();
    assert!(valid_baseline(&ready));
    assert!(valid_baseline(&needs_owner));
    assert!(valid_expansion(&expansion, &ready));
    assert!(!valid_expansion(&expansion, &needs_owner));
    let mut duplicate = ready.clone();
    duplicate.cards[1].card_key = duplicate.cards[0].card_key.clone();
    assert!(!valid_baseline(&duplicate));
}
