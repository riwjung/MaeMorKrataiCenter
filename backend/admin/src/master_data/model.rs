//! Write shapes of admin contract v0.3.0 (`docs/api/admin/openapi.yaml`). The admin GETs
//! return the same types, so a GET body can be PUT back unchanged (SPEC-002b section 6).
//! Every struct rejects unknown fields. A required field that may be `null` uses
//! `nullable`, because serde would otherwise accept an omitted `Option` field as `None`.

use serde::{Deserialize, Deserializer, Serialize};
use std::collections::BTreeMap;

/// Love-status key to text. An omitted key and `null` both mean "no text" (SPEC-002 4.4).
/// Reads return every current love-status key.
pub type LoveTextMap = BTreeMap<String, Option<String>>;

fn nullable<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(deserializer)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CardWrite {
    pub id: String,
    pub name: String,
    pub keyword: String,
    #[serde(deserialize_with = "nullable")]
    pub art: Option<String>,
    pub meanings: LoveTextMap,
    pub details: LoveTextMap,
    pub sort_order: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DailyVariants {
    #[serde(deserialize_with = "nullable")]
    pub summary_theme: Option<String>,
    #[serde(deserialize_with = "nullable")]
    pub overview_theme: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DailyContent {
    pub theme: String,
    pub overview: String,
    pub work: String,
    pub money: String,
    pub love_by_status: LoveTextMap,
    pub rabbit_message: String,
    pub colors: String,
    pub affirmation: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DailyCardWrite {
    pub card_id: String,
    pub name: String,
    pub arcana: String,
    pub reading_mode: String,
    pub time_horizon: String,
    pub orientation: String,
    pub content_status: String,
    pub approved_for_web: bool,
    /// Computed by the server on reads; accepted and ignored on writes (SPEC-002 4.4).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub missing_fields: Option<Vec<String>>,
    pub variants: DailyVariants,
    pub content: DailyContent,
    pub sort_order: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DailyMetadataWrite {
    pub schema_version: i64,
    pub status: String,
    pub scope: String,
    pub auto_fallback_to_general_or_spread: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DailyMetadata {
    pub schema_version: i64,
    pub version: String,
    pub updated: String,
    pub status: String,
    pub scope: String,
    pub auto_fallback_to_general_or_spread: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdminDailyDocument {
    pub schema_version: i64,
    pub version: String,
    pub updated: String,
    pub status: String,
    pub scope: String,
    pub auto_fallback_to_general_or_spread: bool,
    pub cards: Vec<DailyCardWrite>,
}

/// The client `CardArt` schema closed to unknown fields; wire names follow the client
/// contract (`renderedWidth`, `renderedHeight`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CardArtWrite {
    pub id: String,
    pub art: String,
    pub width: i64,
    pub height: i64,
    #[serde(rename = "renderedWidth")]
    pub rendered_width: i64,
    #[serde(rename = "renderedHeight")]
    pub rendered_height: i64,
    pub sha256: String,
    pub bytes: i64,
}

/// Body of `GET /v1/admin/card-art`: the client `CardArtManifest` (`{"cards": [..]}`, contract
/// v0.3.0) with every item in `CardArtWrite` shape. The store returns the bare list; the
/// route wraps it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdminCardArtManifest {
    pub cards: Vec<CardArtWrite>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CategoryWrite {
    pub key: String,
    pub label: String,
    pub icon: String,
    pub hint: String,
    pub sort_order: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SituationWrite {
    pub key: String,
    /// `null` means uncategorized (D10); `love` is rejected by validation.
    #[serde(deserialize_with = "nullable")]
    pub category: Option<String>,
    pub label: String,
    pub sort_order: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SuggestionCreate {
    #[serde(deserialize_with = "nullable")]
    pub category: Option<String>,
    pub text: String,
    pub sort_order: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SuggestionRecord {
    pub id: String,
    #[serde(deserialize_with = "nullable")]
    pub category: Option<String>,
    pub text: String,
    pub sort_order: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PositionWrite {
    pub key: String,
    pub label: String,
    pub sort_order: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LoveStatusWrite {
    pub key: String,
    pub daily_label: String,
    pub reading_label: String,
    pub daily_sort_order: i64,
    pub reading_sort_order: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdminReadingConfig {
    pub categories: Vec<CategoryWrite>,
    /// Non-love situations only, including uncategorized ones.
    pub situations: Vec<SituationWrite>,
    pub suggestions: Vec<SuggestionRecord>,
    pub positions: Vec<PositionWrite>,
    pub love_statuses: Vec<LoveStatusWrite>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn card_json() -> serde_json::Value {
        json!({
            "id": "the-fool",
            "name": "The Fool",
            "keyword": "k",
            "art": null,
            "meanings": {"single": "m", "crush": null},
            "details": {},
            "sort_order": 0
        })
    }

    #[test]
    fn card_write_requires_art_even_when_null() {
        let card: CardWrite = serde_json::from_value(card_json()).unwrap();
        assert_eq!(card.art, None);
        assert_eq!(card.meanings.get("crush"), Some(&None));
        let mut missing = card_json();
        missing.as_object_mut().unwrap().remove("art");
        let err = serde_json::from_value::<CardWrite>(missing).unwrap_err();
        assert!(err.to_string().contains("missing field `art`"), "{err}");
        let mut situation = json!({"key": "a", "label": "l", "sort_order": 0});
        assert!(serde_json::from_value::<SituationWrite>(situation.clone()).is_err());
        situation["category"] = json!(null);
        assert!(serde_json::from_value::<SituationWrite>(situation).is_ok());
    }

    #[test]
    fn unknown_fields_are_rejected_everywhere() {
        let mut card = card_json();
        card["source_url"] = json!("x");
        assert!(serde_json::from_value::<CardWrite>(card).is_err());
        let suggestion = json!({"id": "x", "category": null, "text": "t", "sort_order": 0});
        assert!(serde_json::from_value::<SuggestionCreate>(suggestion.clone()).is_err());
        assert!(serde_json::from_value::<SuggestionRecord>(suggestion).is_ok());
        let art = json!({"id": "the-fool", "art": "/cards/v3/a.webp", "width": 1, "height": 1,
            "renderedWidth": 1, "renderedHeight": 1, "sha256": "a", "bytes": 1, "extra": 1});
        assert!(serde_json::from_value::<CardArtWrite>(art).is_err());
    }

    fn daily_json() -> serde_json::Value {
        json!({
            "card_id": "the-fool", "name": "The Fool", "arcana": "major",
            "reading_mode": "r", "time_horizon": "t", "orientation": "o",
            "content_status": "c", "approved_for_web": false,
            "variants": {"summary_theme": null, "overview_theme": "x"},
            "content": {"theme": "t", "overview": "o", "work": "w", "money": "m",
                "love_by_status": {"single": "s"}, "rabbit_message": "r", "colors": "c",
                "affirmation": "a"},
            "sort_order": 3
        })
    }

    #[test]
    fn daily_missing_fields_is_optional_and_skipped_when_absent() {
        let entry: DailyCardWrite = serde_json::from_value(daily_json()).unwrap();
        assert_eq!(entry.missing_fields, None);
        assert!(serde_json::to_value(&entry)
            .unwrap()
            .get("missing_fields")
            .is_none());
        let mut with = daily_json();
        with["missing_fields"] = json!(["content.love_by_status.crush"]);
        let entry: DailyCardWrite = serde_json::from_value(with).unwrap();
        assert_eq!(
            serde_json::to_value(&entry).unwrap()["missing_fields"],
            json!(["content.love_by_status.crush"])
        );
    }

    #[test]
    fn card_art_uses_the_client_wire_names() {
        let art = CardArtWrite {
            id: "the-fool".to_string(),
            art: "/cards/v3/the-fool-e11e1ee168a4.webp".to_string(),
            width: 637,
            height: 1024,
            rendered_width: 600,
            rendered_height: 965,
            sha256: "a".repeat(64),
            bytes: 10,
        };
        let value = serde_json::to_value(&art).unwrap();
        assert_eq!(value["renderedWidth"], 600);
        assert_eq!(value["renderedHeight"], 965);
        assert!(value.get("rendered_width").is_none());
        assert_eq!(serde_json::from_value::<CardArtWrite>(value).unwrap(), art);
    }

    #[test]
    fn integers_reject_fractions_and_text() {
        for bad in [json!(1.5), json!("1"), json!(null)] {
            let mut card = card_json();
            card["sort_order"] = bad.clone();
            assert!(serde_json::from_value::<CardWrite>(card).is_err(), "{bad}");
        }
    }
}
