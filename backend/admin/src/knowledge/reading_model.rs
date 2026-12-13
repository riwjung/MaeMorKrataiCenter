//! Values of the owner reading port (SPEC-003c p5). The trace types are the Engine A records
//! the client Worker stores (D58), so stored rows are decoded with the client's own types.
//! The cursor here is the decoded keyset position; `knowledge::cursor` signs and encodes it.

use backend_engine_a::knowledge::{Category, Intent, Position, ReleaseId};
use backend_engine_a::reading_records::{ReadingCard, Selection, StageText, TraceRecord};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use serde::{Deserialize, Serialize};

/// A customer reading ID as the client Worker issues it: 22 URL-safe base64 characters that
/// decode to 16 bytes. Check one from outside with [`valid_reading_id`].
pub type ReadingId = String;

/// Owner reading list page size (D55).
pub const READING_PAGE_SIZE: usize = 50;

pub fn valid_reading_id(value: &str) -> bool {
    value.len() == 22
        && URL_SAFE_NO_PAD
            .decode(value)
            .is_ok_and(|bytes| bytes.len() == 16)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ReadingFilter {
    pub needs_owner_only: bool,
}

/// Keyset position after the last entry of a page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cursor {
    pub started_at: u64,
    pub reading_id: ReadingId,
}

/// One list entry: exactly the seven fields of D54.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReadingSummary {
    pub reading_id: ReadingId,
    pub started_at: u64,
    pub release_id: ReleaseId,
    pub category: Category,
    pub question_type: Intent,
    pub fourth_card_drawn: bool,
    pub needs_owner: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ReadingPage {
    pub readings: Vec<ReadingSummary>,
    pub next: Option<Cursor>,
}

/// One stage of the trace view: stage `1` (three cards) or `2` (the fourth card).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StageTrace {
    pub stage: u8,
    pub result: StageText,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub advice_target: Option<Position>,
    pub trace: TraceRecord,
}

/// The owner trace view of one reading (D39). Holds no intake ID, verifier or question.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ReadingTrace {
    pub reading_id: ReadingId,
    pub release_id: ReleaseId,
    pub selection: Selection,
    pub cards: Vec<ReadingCard>,
    pub stages: Vec<StageTrace>,
}
