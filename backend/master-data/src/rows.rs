//! Master-data rows (what a read port returns), the `sql_bool` boolean decoder and the
//! ordered JSON map. Moved from `client/src/master_data.rs` by SPEC-002b-p1 (D16).

use serde::de::{Error as _, Unexpected};
use serde::ser::SerializeMap;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::HashMap;

/// Category key whose situations are derived from love statuses instead of stored rows.
pub const LOVE_CATEGORY: &str = "love";
/// Prefix of the computed `missing_fields` entries of a daily card.
pub const MISSING_LOVE_TEXT_PREFIX: &str = "content.love_by_status.";

/// Love-status key to stored text. A key whose child row exists with `NULL` text maps to `None`.
pub type TextMap = HashMap<String, Option<String>>;

// ---- Rows ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct LoveStatusRow {
    pub key: String,
    pub daily_label: String,
    pub reading_label: String,
    pub daily_sort_order: i64,
    pub reading_sort_order: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct CardRow {
    pub id: String,
    pub name: String,
    pub keyword: String,
    pub art: Option<String>,
    pub sort_order: i64,
    pub meanings: TextMap,
    pub details: TextMap,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct CardArtRow {
    pub id: String,
    pub art: String,
    pub width: i64,
    pub height: i64,
    pub rendered_width: i64,
    pub rendered_height: i64,
    pub sha256: String,
    pub bytes: i64,
    /// `cards.sort_order` of the card this entry belongs to.
    pub sort_order: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct DailyMetaRow {
    pub schema_version: i64,
    pub version: String,
    pub updated: String,
    pub status: String,
    pub scope: String,
    #[serde(deserialize_with = "sql_bool")]
    pub auto_fallback_to_general_or_spread: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct DailyCardRow {
    pub card_id: String,
    pub name: String,
    pub arcana: String,
    pub reading_mode: String,
    pub time_horizon: String,
    pub orientation: String,
    pub content_status: String,
    #[serde(deserialize_with = "sql_bool")]
    pub approved_for_web: bool,
    pub theme: String,
    pub overview: String,
    pub work: String,
    pub money: String,
    pub rabbit_message: String,
    pub colors: String,
    pub affirmation: String,
    pub summary_theme: Option<String>,
    pub overview_theme: Option<String>,
    pub sort_order: i64,
    pub love_by_status: TextMap,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct CategoryRow {
    pub key: String,
    pub label: String,
    pub icon: String,
    pub hint: String,
    pub sort_order: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct SituationRow {
    pub key: String,
    pub category: Option<String>,
    pub label: String,
    pub sort_order: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct SuggestionRow {
    pub id: String,
    pub category: Option<String>,
    pub text: String,
    pub sort_order: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct PositionRow {
    pub key: String,
    pub label: String,
    pub sort_order: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadingCardRows {
    pub love_statuses: Vec<LoveStatusRow>,
    pub cards: Vec<CardRow>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DailyRows {
    pub meta: DailyMetaRow,
    pub love_statuses: Vec<LoveStatusRow>,
    pub cards: Vec<DailyCardRow>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadingConfigRows {
    pub categories: Vec<CategoryRow>,
    pub situations: Vec<SituationRow>,
    pub suggestions: Vec<SuggestionRow>,
    pub positions: Vec<PositionRow>,
    pub love_statuses: Vec<LoveStatusRow>,
}

/// D1 (SQLite) stores booleans as INTEGER 0/1, and `json_object` keeps them as numbers.
pub fn sql_bool<'de, D: Deserializer<'de>>(deserializer: D) -> Result<bool, D::Error> {
    match i64::deserialize(deserializer)? {
        0 => Ok(false),
        1 => Ok(true),
        other => Err(D::Error::invalid_value(
            Unexpected::Signed(other),
            &"0 or 1",
        )),
    }
}

/// JSON object that keeps insertion order (category order, love-status order).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrderedMap<V>(pub Vec<(String, V)>);

impl<V: Serialize> Serialize for OrderedMap<V> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(self.0.len()))?;
        for (key, value) in &self.0 {
            map.serialize_entry(key, value)?;
        }
        map.end()
    }
}
