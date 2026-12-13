use super::{
    policy::parse_digest, AuthorizedReading, ExpansionRecord, IntakeId, ReadingId, Selection,
    SessionProof, SqlStatement, StoreError, TraceRecord, READING_TTL_SECS,
};
use backend_engine_a::knowledge::{ReleaseId, RowKey};
use backend_engine_a::reading_records::{reassemble_stage, split_stage, StageManifest};
pub(super) use backend_engine_a::reading_records::{valid_baseline, valid_expansion};
use serde::{Deserialize, Serialize};

macro_rules! saved_query {
    ($key:literal) => {
        concat!(
            "WITH candidate AS (SELECT * FROM reading_sessions WHERE ", $key,
            " = ?1 AND expires_at > COALESCE(CAST(?2 AS INTEGER), unixepoch()) AND verifier = ?3)
             SELECT json_object('id', reading_id, 'intake_id', intake_id, 'verifier', verifier,
                    'release_id', release_id, 'selection', selection_json, 'baseline', baseline_json,
                    'expansion', expansion_json, 'started_at', started_at, 'expires_at', expires_at) AS row_json,
                    0 AS stage, 0 AS part
             FROM candidate
             UNION ALL
             SELECT json_object('stage', p.stage, 'part', p.part, 'text', p.text), p.stage, p.part
             FROM candidate c JOIN reading_stage_parts p ON p.reading_id = c.reading_id
             ORDER BY stage, part"
        )
    };
}

pub(super) const BY_INTAKE: &str = saved_query!("intake_id");
pub(super) const BY_READING: &str = saved_query!("reading_id");

#[derive(Deserialize)]
pub(super) struct SavedRow {
    id: String,
    intake_id: String,
    verifier: String,
    release_id: ReleaseId,
    selection: String,
    baseline: String,
    expansion: Option<String>,
    started_at: u64,
    expires_at: u64,
}

pub(super) struct AuthorizedRow {
    pub reading: AuthorizedReading,
    pub verifier: String,
    pub baseline_manifest: String,
}

pub(super) fn saved(
    set: Vec<String>,
    proof: &SessionProof,
) -> Result<Option<AuthorizedRow>, StoreError> {
    let mut rows = set.into_iter();
    let Some(header) = rows.next() else {
        return Ok(None);
    };
    let row: SavedRow = parse_saved(&header)?;
    let intake_id = row
        .intake_id
        .parse::<IntakeId>()
        .map_err(|_| StoreError::Corrupt)?;
    let verifier = parse_digest(&row.verifier)?;
    if !proof.matches(&intake_id, &verifier) {
        return Ok(None);
    }
    let selection: Selection = parse_saved(&row.selection)?;
    let baseline = decode_stage(&row.baseline, 1, &mut rows)?;
    let expansion: Option<ExpansionRecord> = row
        .expansion
        .as_deref()
        .map(|manifest| decode_stage(manifest, 2, &mut rows))
        .transpose()?;
    if rows.next().is_some()
        || row.started_at.checked_add(READING_TTL_SECS) != Some(row.expires_at)
        || !selection.is_normalized()
        || !valid_baseline(&baseline)
        || expansion
            .as_ref()
            .is_some_and(|value| !valid_expansion(value, &baseline))
    {
        return Err(StoreError::Corrupt);
    }
    Ok(Some(AuthorizedRow {
        verifier: row.verifier,
        baseline_manifest: row.baseline,
        reading: AuthorizedReading {
            id: row
                .id
                .parse::<ReadingId>()
                .map_err(|_| StoreError::Corrupt)?,
            release_id: row.release_id,
            selection,
            started_at: row.started_at,
            expires_at: row.expires_at,
            baseline,
            expansion,
        },
    }))
}

pub(super) fn parse_saved<T: serde::de::DeserializeOwned>(input: &str) -> Result<T, StoreError> {
    serde_json::from_str(input).map_err(|_| StoreError::Corrupt)
}

pub(super) fn encode<T: Serialize>(value: &T) -> Result<String, StoreError> {
    serde_json::to_string(value).map_err(|_| StoreError::InvalidInput)
}

const INSERT_PART: &str = "
    INSERT INTO reading_stage_parts (reading_id, stage, part, text)
    SELECT ?1, CAST(?2 AS INTEGER), CAST(?3 AS INTEGER), ?4 WHERE changes() = 1";

#[derive(Deserialize)]
struct SavedPart {
    stage: u64,
    part: usize,
    text: String,
}

pub(super) fn encode_stage<T: Serialize>(
    record: &T,
    id: &ReadingId,
    stage: u64,
) -> Result<(String, Vec<SqlStatement>), StoreError> {
    let text = encode(record)?;
    let (manifest, texts) = split_stage(&text);
    let parts = texts
        .into_iter()
        .enumerate()
        .map(|(part, slice)| {
            SqlStatement::new(
                INSERT_PART,
                [
                    id.as_str().into(),
                    stage.into(),
                    (part as u64).into(),
                    slice.into(),
                ],
            )
        })
        .collect();
    Ok((encode(&manifest)?, parts))
}

fn decode_stage<T: serde::de::DeserializeOwned>(
    manifest: &str,
    stage: u64,
    rows: &mut impl Iterator<Item = String>,
) -> Result<T, StoreError> {
    let expected: StageManifest = parse_saved(manifest)?;
    let mut texts = Vec::with_capacity(expected.parts);
    for part in 0..expected.parts {
        let part_json = rows.next().ok_or(StoreError::Corrupt)?;
        let row: SavedPart = parse_saved(&part_json)?;
        if row.stage != stage || row.part != part {
            return Err(StoreError::Corrupt);
        }
        texts.push(row.text);
    }
    let text = reassemble_stage(manifest, &texts).map_err(|_| StoreError::Corrupt)?;
    parse_saved(&text)
}

pub(super) fn trace_json(
    trace: &TraceRecord,
    cards: &[super::ReadingCard],
    selection: &Selection,
) -> Result<String, StoreError> {
    if trace.row_keys.len() != trace.scores.len()
        || trace.row_keys.len() > cards.len()
        || trace.row_keys.iter().zip(cards).any(|(key, card)| {
            key != &RowKey::Base(card.card_key.clone(), selection.category).record()
                && key != &RowKey::Override(card.card_key.clone(), selection.context_key()).record()
        })
        || trace.diagnostics.len() > 32
        || trace.diagnostics.iter().any(|diagnostic| {
            diagnostic.record.len() > 180
                || !diagnostic.record.bytes().all(|byte| {
                    byte.is_ascii_lowercase() || byte.is_ascii_digit() || b"_-/".contains(&byte)
                })
                || !matches!(
                    diagnostic.record.split('/').next(),
                    Some("cards" | "base_rows" | "overrides" | "templates" | "verdicts" | "rules")
                )
                || !matches!(
                    diagnostic.field.as_str(),
                    "score"
                        | "display_name"
                        | "keyword"
                        | "meaning"
                        | "advice"
                        | "text"
                        | "bounds"
                        | "turn_weights"
                        | "four_weights"
                )
        })
        || trace.verdict.as_ref().is_some_and(|verdict| {
            verdict.total_denominator == 0
                || verdict.total_numerator < 0
                || verdict.rounded_hundredths > 1000
                || trace.weights.is_none()
        })
        || trace.weights.as_ref().is_some_and(|weights| {
            !matches!(weights.numerators.len(), 3 | 4) || weights.denominator == 0
        })
    {
        return Err(StoreError::InvalidInput);
    }
    encode(trace)
}
