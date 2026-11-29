//! Pure rules for daily writes, shared by the D1 and the memory adapter: changed-field names for
//! the audit row (thin wrappers over p1's `write::{all_fields, changed_fields}`), the record a write returns, and the stored form of an entry. Names only,
//! never values (SPEC-002b section 6). `version` and `updated` are server-set and never listed.

use crate::master_data::model::{DailyCardWrite, DailyMetadata, DailyMetadataWrite};
use crate::master_data::write::{all_fields, changed_fields};
use std::collections::BTreeMap;

const LOVE_PREFIX: &str = "content.love_by_status.";

/// The texts that are stored: a `null` text and an absent key are the same thing.
fn stored_texts(card: &DailyCardWrite) -> BTreeMap<&str, &str> {
    card.content
        .love_by_status
        .iter()
        .filter_map(|(key, text)| text.as_deref().map(|text| (key.as_str(), text)))
        .collect()
}

/// Create: every writable field (p1's `all_fields`, alphabetical dotted names; the server-side
/// `missing_fields` is ignored). Love-status entries appear per stored key.
pub fn changed_fields_on_create(body: &DailyCardWrite) -> Vec<String> {
    all_fields(&storage_form(body), &["missing_fields"])
}

/// Update: the fields whose value differs from the stored entry (p1's `changed_fields`). A `null`
/// text and an absent key are equal, so an unchanged PUT gives `[]`.
pub fn changed_fields_on_update(stored: &DailyCardWrite, body: &DailyCardWrite) -> Vec<String> {
    changed_fields(
        &storage_form(stored),
        &storage_form(body),
        &["missing_fields"],
    )
}

/// Daily metadata update: only the writable fields that differ (`version` and `updated` are
/// server-set and not part of `DailyMetadataWrite`).
pub fn changed_fields_on_metadata_update(
    stored: &DailyMetadata,
    body: &DailyMetadataWrite,
) -> Vec<String> {
    let current = DailyMetadataWrite {
        schema_version: stored.schema_version,
        status: stored.status.clone(),
        scope: stored.scope.clone(),
        auto_fallback_to_general_or_spread: stored.auto_fallback_to_general_or_spread,
    };
    changed_fields(&current, body, &[])
}

/// The first love-status key in `body` that is not in `love_keys` (a `null` text does not excuse
/// an unknown key). The caller answers `INVALID_REFERENCE`.
pub fn unknown_love_key<'a>(body: &'a DailyCardWrite, love_keys: &[String]) -> Option<&'a str> {
    body.content
        .love_by_status
        .keys()
        .map(String::as_str)
        .find(|key| !love_keys.iter().any(|known| known == key))
}

/// The record a create or update returns: every current love-status key present (`null` where no
/// text), `missing_fields` computed in daily order. `daily_love_keys` is in daily order.
pub fn daily_card_record(body: &DailyCardWrite, daily_love_keys: &[String]) -> DailyCardWrite {
    let texts = stored_texts(body);
    let mut love_by_status = BTreeMap::new();
    let mut missing = Vec::new();
    for key in daily_love_keys {
        let text = texts.get(key.as_str()).map(|text| (*text).to_string());
        if text.is_none() {
            missing.push(format!("{LOVE_PREFIX}{key}"));
        }
        love_by_status.insert(key.clone(), text);
    }
    let mut record = body.clone();
    record.content.love_by_status = love_by_status;
    record.missing_fields = Some(missing);
    record
}

/// What the memory adapter keeps: no `missing_fields`, no `null` text entries (the same as the
/// rows D1 stores after an admin write).
pub fn storage_form(body: &DailyCardWrite) -> DailyCardWrite {
    let mut stored = body.clone();
    stored.missing_fields = None;
    stored
        .content
        .love_by_status
        .retain(|_, text| text.is_some());
    stored
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    fn sample_json() -> Value {
        json!({
            "card_id": "the-fool",
            "name": "The Fool",
            "arcana": "major",
            "reading_mode": "daily_single",
            "time_horizon": "today",
            "orientation": "upright_only",
            "content_status": "draft",
            "approved_for_web": false,
            "variants": {"summary_theme": "s", "overview_theme": null},
            "content": {
                "theme": "t",
                "overview": "o",
                "work": "w",
                "money": "m",
                "love_by_status": {"single": "a", "crush": null},
                "rabbit_message": "r",
                "colors": "c",
                "affirmation": "f"
            },
            "sort_order": 3
        })
    }

    fn with(pointer: &str, value: Value) -> DailyCardWrite {
        let mut json = sample_json();
        let (parent, key) = pointer.rsplit_once('/').unwrap();
        json.pointer_mut(parent)
            .unwrap()
            .as_object_mut()
            .unwrap()
            .insert(key.to_string(), value);
        serde_json::from_value(json).unwrap()
    }

    fn sample() -> DailyCardWrite {
        serde_json::from_value(sample_json()).unwrap()
    }

    fn keys(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| name.to_string()).collect()
    }

    #[test]
    fn create_lists_every_writable_field_in_alphabetical_order() {
        assert_eq!(
            changed_fields_on_create(&sample()),
            keys(&[
                "approved_for_web",
                "arcana",
                "card_id",
                "content.affirmation",
                "content.colors",
                "content.love_by_status.single",
                "content.money",
                "content.overview",
                "content.rabbit_message",
                "content.theme",
                "content.work",
                "content_status",
                "name",
                "orientation",
                "reading_mode",
                "sort_order",
                "time_horizon",
                "variants.overview_theme",
                "variants.summary_theme",
            ])
        );
    }

    #[test]
    fn unchanged_update_lists_nothing_even_when_null_and_absent_differ() {
        let stored = sample();
        let mut body = with("/missing_fields", json!(["content.love_by_status.crush"]));
        body.content.love_by_status.remove("crush");
        assert_eq!(
            changed_fields_on_update(&stored, &body),
            Vec::<String>::new()
        );
    }

    #[test]
    fn update_lists_changed_fields_in_order_with_per_key_love_names() {
        let stored = sample();
        let mut body = with("/name", json!("The Fool v2"));
        body.sort_order = 4;
        body.content.rabbit_message = "r2".to_string();
        body.content
            .love_by_status
            .insert("single".to_string(), Some("a2".to_string()));
        body.content
            .love_by_status
            .insert("crush".to_string(), Some("new".to_string()));
        assert_eq!(
            changed_fields_on_update(&stored, &body),
            keys(&[
                "content.love_by_status.crush",
                "content.love_by_status.single",
                "content.rabbit_message",
                "name",
                "sort_order",
            ])
        );
    }

    #[test]
    fn removing_a_stored_text_is_a_change() {
        let stored = sample();
        let mut body = sample();
        body.content
            .love_by_status
            .insert("single".to_string(), None);
        assert_eq!(
            changed_fields_on_update(&stored, &body),
            keys(&["content.love_by_status.single"])
        );
    }

    #[test]
    fn variants_and_flag_changes_use_dotted_names() {
        let stored = sample();
        let mut body = sample();
        body.variants.summary_theme = None;
        body.variants.overview_theme = Some("x".to_string());
        body.approved_for_web = true;
        assert_eq!(
            changed_fields_on_update(&stored, &body),
            keys(&[
                "approved_for_web",
                "variants.overview_theme",
                "variants.summary_theme",
            ])
        );
    }

    #[test]
    fn names_never_contain_text_values() {
        let body = with("/name", json!("SECRET-VALUE"));
        let all = changed_fields_on_create(&body).join(",");
        assert!(!all.contains("SECRET-VALUE"));
    }

    #[test]
    fn record_fills_every_love_key_and_computes_missing_fields_in_daily_order() {
        let order = keys(&["single", "crush", "complicated"]);
        let record = daily_card_record(&sample(), &order);
        assert_eq!(
            record.missing_fields,
            Some(keys(&[
                "content.love_by_status.crush",
                "content.love_by_status.complicated",
            ]))
        );
        let map = &record.content.love_by_status;
        assert_eq!(map.len(), 3);
        assert_eq!(map.get("single"), Some(&Some("a".to_string())));
        assert_eq!(map.get("complicated"), Some(&None));
    }

    #[test]
    fn record_ignores_missing_fields_sent_by_the_client() {
        let body = with("/missing_fields", json!(["bogus"]));
        let record = daily_card_record(&body, &keys(&["single", "crush"]));
        assert_eq!(
            record.missing_fields,
            Some(keys(&["content.love_by_status.crush"]))
        );
    }

    #[test]
    fn storage_form_drops_null_texts_and_missing_fields() {
        let body = with("/missing_fields", json!(["bogus"]));
        let stored = storage_form(&body);
        assert_eq!(stored.missing_fields, None);
        assert_eq!(stored.content.love_by_status.len(), 1);
        assert!(stored.content.love_by_status.contains_key("single"));
    }

    #[test]
    fn unknown_love_key_finds_null_valued_keys_too() {
        let known = keys(&["single", "crush"]);
        assert_eq!(unknown_love_key(&sample(), &known), None);
        let mut body = sample();
        body.content
            .love_by_status
            .insert("widowed".to_string(), None);
        assert_eq!(unknown_love_key(&body, &known), Some("widowed"));
    }

    #[test]
    fn metadata_update_lists_only_writable_fields_that_differ() {
        let stored: DailyMetadata = serde_json::from_value(json!({
            "schema_version": 1,
            "version": "daily-v1-draft-2026-10-20",
            "updated": "2026-10-20",
            "status": "draft",
            "scope": "daily",
            "auto_fallback_to_general_or_spread": true
        }))
        .unwrap();
        let same: DailyMetadataWrite = serde_json::from_value(json!({
            "schema_version": 1,
            "status": "draft",
            "scope": "daily",
            "auto_fallback_to_general_or_spread": true
        }))
        .unwrap();
        assert_eq!(
            changed_fields_on_metadata_update(&stored, &same),
            Vec::<String>::new()
        );
        let changed: DailyMetadataWrite = serde_json::from_value(json!({
            "schema_version": 2,
            "status": "live",
            "scope": "daily",
            "auto_fallback_to_general_or_spread": false
        }))
        .unwrap();
        assert_eq!(
            changed_fields_on_metadata_update(&stored, &changed),
            keys(&[
                "auto_fallback_to_general_or_spread",
                "schema_version",
                "status",
            ])
        );
    }
}
