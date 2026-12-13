//! Saved customer reading records (SPEC-003b) shared by the client Worker, which writes them,
//! and the admin Worker, which reads them for the owner trace view (SPEC-003c, D58).
//!
//! The serde attributes fix the stored JSON. Changing a field name, order or attribute changes
//! rows already in D1; `tests/reading_records.rs` pins the encodings.

use crate::evaluation::UNAVAILABLE_ANSWER;
use crate::knowledge::{
    CardKey, Category, ContextKey, ExpansionRole, Intent, Level, Position, ReadingContext, Score,
    StatusKey,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// Largest UTF-8 byte length of one `reading_stage_parts.text` row.
pub const STAGE_PART_BYTES: usize = 32 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Selection {
    pub category: Category,
    pub question_type: Intent,
    pub relationship_status: Option<StatusKey>,
}

impl Selection {
    pub fn context_key(&self) -> ContextKey {
        ContextKey {
            category: self.category,
            intent: self.question_type,
        }
    }

    pub fn context(&self) -> ReadingContext {
        ReadingContext {
            key: self.context_key(),
            status: self.relationship_status.clone(),
        }
    }

    pub fn is_normalized(&self) -> bool {
        (self.category == Category::Love) == self.relationship_status.is_some()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReadingCard {
    pub card_key: CardKey,
    pub position: Position,
    pub display_name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "state",
    content = "blocks",
    rename_all = "snake_case",
    deny_unknown_fields
)]
pub enum StageText {
    Ready(Vec<String>),
    NeedsOwner,
}

impl StageText {
    pub fn unavailable_message(&self) -> Option<&'static str> {
        matches!(self, Self::NeedsOwner).then_some(UNAVAILABLE_ANSWER)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BaselineRecord {
    pub cards: [ReadingCard; 3],
    pub result: StageText,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExpansionRecord {
    pub card: ReadingCard,
    pub result: StageText,
    pub advice_target: Option<Position>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TraceWeights {
    pub numerators: Vec<u32>,
    pub denominator: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TraceVerdict {
    pub total_numerator: i64,
    pub total_denominator: u64,
    pub rounded_hundredths: u16,
    pub level: Level,
    pub level_before_turn: Option<Level>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TraceDiagnostic {
    pub record: String,
    pub field: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TraceRecord {
    pub scores: Vec<Score>,
    pub row_keys: Vec<String>,
    pub role: Option<ExpansionRole>,
    pub weights: Option<TraceWeights>,
    pub verdict: Option<TraceVerdict>,
    pub diagnostics: Vec<TraceDiagnostic>,
}

/// `reading_sessions.baseline_json` and `expansion_json`: the byte length, part count and
/// uppercase hex SHA-256 of one stage record's JSON text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StageManifest {
    pub bytes: usize,
    pub parts: usize,
    pub digest: String,
}

/// A stage manifest and its parts do not describe one well-formed record text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecordError;

/// Uppercase hex SHA-256 of `text`, the `digest` of a [`StageManifest`].
pub fn stage_digest(text: &str) -> String {
    use std::fmt::Write;
    let mut encoded = String::with_capacity(64);
    for value in Sha256::digest(text.as_bytes()) {
        write!(encoded, "{value:02X}").expect("String write");
    }
    encoded
}

/// Splits a record's JSON text into parts of at most [`STAGE_PART_BYTES`] bytes, each ending
/// on a UTF-8 character boundary, and returns the manifest that describes them.
pub fn split_stage(text: &str) -> (StageManifest, Vec<&str>) {
    let mut parts = Vec::new();
    let mut start = 0;
    while start < text.len() {
        let mut end = text.len().min(start + STAGE_PART_BYTES);
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        parts.push(&text[start..end]);
        start = end;
    }
    let manifest = StageManifest {
        bytes: text.len(),
        parts: parts.len(),
        digest: stage_digest(text),
    };
    (manifest, parts)
}

/// Joins `parts` (in part order) and checks them against the manifest JSON: part count, no
/// empty or oversized part, total length and digest.
pub fn reassemble_stage(manifest: &str, parts: &[String]) -> Result<String, RecordError> {
    let expected: StageManifest = serde_json::from_str(manifest).map_err(|_| RecordError)?;
    if parts.len() != expected.parts {
        return Err(RecordError);
    }
    let mut text = String::new();
    for part in parts {
        if part.is_empty()
            || part.len() > STAGE_PART_BYTES
            || part.len() > expected.bytes.saturating_sub(text.len())
        {
            return Err(RecordError);
        }
        text.push_str(part);
    }
    if text.len() != expected.bytes || stage_digest(&text) != expected.digest {
        return Err(RecordError);
    }
    Ok(text)
}

pub fn valid_stage(stage: &StageText, min: usize, max: usize) -> bool {
    match stage {
        StageText::Ready(blocks) => {
            (min..=max).contains(&blocks.len())
                && blocks.iter().all(|block| !block.trim().is_empty())
        }
        StageText::NeedsOwner => true,
    }
}

pub fn valid_baseline(record: &BaselineRecord) -> bool {
    let [a, b, c] = &record.cards;
    a.card_key != b.card_key
        && a.card_key != c.card_key
        && b.card_key != c.card_key
        && record
            .cards
            .iter()
            .zip([Position::Past, Position::Present, Position::Future])
            .all(|(card, position)| {
                card.position == position && !card.display_name.trim().is_empty()
            })
        && valid_stage(&record.result, 3, 3)
}

pub fn valid_expansion(record: &ExpansionRecord, baseline: &BaselineRecord) -> bool {
    record.card.position == Position::Expansion
        && !record.card.display_name.trim().is_empty()
        && baseline
            .cards
            .iter()
            .all(|card| card.card_key != record.card.card_key)
        && matches!(baseline.result, StageText::Ready(_))
        && record.advice_target != Some(Position::Expansion)
        && (record.advice_target.is_none() || matches!(record.result, StageText::Ready(_)))
        && valid_stage(&record.result, 1, 3)
}
