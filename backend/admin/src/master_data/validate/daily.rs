//! Validation of daily entry and daily metadata write bodies (SPEC-002 section 4.5, contract
//! v0.3.0). Unknown fields, wrong types and missing fields fail earlier, in serde.
//! `missing_fields` is accepted and ignored (it is computed).

use super::text::{
    card_id, long_text, love_text_map, opt_long_text, positive_int, short_text, sort_order,
    LONG_TEXT_MAX,
};
use super::{Validate, Violation};
use crate::master_data::model::{DailyCardWrite, DailyMetadataWrite};

impl Validate for DailyCardWrite {
    fn validate(&self) -> Result<(), Violation> {
        card_id("card_id", &self.card_id)?;
        short_text("name", &self.name)?;
        if self.arcana != "major" && self.arcana != "minor" {
            return Err(Violation {
                field: "arcana",
                rule: "must be major or minor",
            });
        }
        short_text("reading_mode", &self.reading_mode)?;
        short_text("time_horizon", &self.time_horizon)?;
        short_text("orientation", &self.orientation)?;
        short_text("content_status", &self.content_status)?;
        opt_long_text(
            "variants.summary_theme",
            self.variants.summary_theme.as_deref(),
        )?;
        opt_long_text(
            "variants.overview_theme",
            self.variants.overview_theme.as_deref(),
        )?;
        long_text("content.theme", &self.content.theme)?;
        long_text("content.overview", &self.content.overview)?;
        long_text("content.work", &self.content.work)?;
        long_text("content.money", &self.content.money)?;
        love_text_map(
            "content.love_by_status",
            &self.content.love_by_status,
            LONG_TEXT_MAX,
        )?;
        long_text("content.rabbit_message", &self.content.rabbit_message)?;
        short_text("content.colors", &self.content.colors)?;
        long_text("content.affirmation", &self.content.affirmation)?;
        sort_order("sort_order", self.sort_order)?;
        Ok(())
    }
}

impl Validate for DailyMetadataWrite {
    fn validate(&self) -> Result<(), Violation> {
        positive_int("schema_version", self.schema_version)?;
        short_text("status", &self.status)?;
        long_text("scope", &self.scope)?;
        Ok(())
    }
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

    fn card_json_with(pointer: &str, value: Value) -> Value {
        let mut json = sample_json();
        let (parent, key) = pointer.rsplit_once('/').unwrap();
        json.pointer_mut(parent)
            .unwrap()
            .as_object_mut()
            .unwrap()
            .insert(key.to_string(), value);
        json
    }

    fn card_with(pointer: &str, value: Value) -> DailyCardWrite {
        serde_json::from_value(card_json_with(pointer, value)).unwrap()
    }

    fn metadata(status: &str, scope: &str, schema_version: i64) -> DailyMetadataWrite {
        serde_json::from_value(json!({
            "schema_version": schema_version,
            "status": status,
            "scope": scope,
            "auto_fallback_to_general_or_spread": true
        }))
        .unwrap()
    }

    #[test]
    fn the_sample_entry_is_valid() {
        let card: DailyCardWrite = serde_json::from_value(sample_json()).unwrap();
        assert!(card.validate().is_ok());
    }

    #[test]
    fn rejected_values_name_the_field() {
        let short_limit = "a".repeat(201);
        let long_limit = "a".repeat(2001);
        let cases: Vec<(&str, Value, &str)> = vec![
            ("/card_id", json!("The Fool"), "card_id"),
            ("/name", json!(""), "name"),
            ("/name", json!("   "), "name"),
            ("/name", json!("bell\u{7}"), "name"),
            ("/arcana", json!("wild"), "arcana"),
            ("/reading_mode", json!(short_limit.clone()), "reading_mode"),
            ("/time_horizon", json!(""), "time_horizon"),
            ("/orientation", json!(""), "orientation"),
            ("/content_status", json!(""), "content_status"),
            (
                "/variants/summary_theme",
                json!(""),
                "variants.summary_theme",
            ),
            (
                "/variants/overview_theme",
                json!(long_limit.clone()),
                "variants.overview_theme",
            ),
            ("/content/theme", json!(long_limit.clone()), "content.theme"),
            ("/content/overview", json!(""), "content.overview"),
            ("/content/work", json!("bell\u{7}"), "content.work"),
            ("/content/money", json!("   "), "content.money"),
            (
                "/content/love_by_status",
                json!({"Widowed": "x"}),
                "content.love_by_status",
            ),
            (
                "/content/love_by_status",
                json!({"single": long_limit.clone()}),
                "content.love_by_status",
            ),
            (
                "/content/rabbit_message",
                json!(long_limit),
                "content.rabbit_message",
            ),
            ("/content/colors", json!(short_limit), "content.colors"),
            (
                "/content/affirmation",
                json!("\u{0}"),
                "content.affirmation",
            ),
            ("/sort_order", json!(10001), "sort_order"),
            ("/sort_order", json!(-1), "sort_order"),
        ];
        for (pointer, value, field) in cases {
            let card = card_with(pointer, value);
            let violation = card.validate().expect_err(pointer);
            assert_eq!(violation.field, field, "{pointer}");
        }
    }

    #[test]
    fn accepted_values_at_the_limits() {
        let accepted: Vec<(&str, Value)> = vec![
            ("/name", json!("a".repeat(200))),
            ("/name", json!("\u{a0}")),
            ("/content/theme", json!("\u{0e01}".repeat(2000))),
            ("/content/theme", json!("line one\nline two")),
            ("/variants/summary_theme", Value::Null),
            ("/content/love_by_status", json!({"single": null})),
            ("/content/love_by_status", json!({})),
            ("/sort_order", json!(0)),
            ("/sort_order", json!(10000)),
            ("/approved_for_web", json!(true)),
            ("/missing_fields", json!(["content.love_by_status.crush"])),
        ];
        for (pointer, value) in accepted {
            let card = card_with(pointer, value);
            assert!(card.validate().is_ok(), "{pointer}");
        }
    }

    #[test]
    fn unknown_wrong_typed_and_missing_fields_fail_to_deserialize() {
        let bad: Vec<Value> = vec![
            card_json_with("/extra", json!(1)),
            card_json_with("/approved_for_web", json!("yes")),
            card_json_with("/missing_fields", json!("content.love_by_status.crush")),
            card_json_with("/content/extra", json!(1)),
            card_json_with("/variants/extra", json!(1)),
        ];
        for json in bad {
            assert!(serde_json::from_value::<DailyCardWrite>(json).is_err());
        }
        let mut missing = sample_json();
        missing["content"].as_object_mut().unwrap().remove("money");
        assert!(serde_json::from_value::<DailyCardWrite>(missing).is_err());
    }

    #[test]
    fn metadata_rules() {
        assert!(metadata("draft", "daily", 1).validate().is_ok());
        let bad = [
            (metadata("draft", "daily", 0), "schema_version"),
            (metadata("", "daily", 1), "status"),
            (metadata("draft", "", 1), "scope"),
            (metadata("draft", "bell\u{7}", 1), "scope"),
            (metadata(&"a".repeat(201), "daily", 1), "status"),
        ];
        for (body, field) in bad {
            assert_eq!(body.validate().expect_err(field).field, field);
        }
    }

    #[test]
    fn metadata_rejects_server_set_and_unknown_fields() {
        for extra in ["version", "updated", "unknown"] {
            let json = json!({
                "schema_version": 1,
                "status": "draft",
                "scope": "daily",
                "auto_fallback_to_general_or_spread": true,
                extra: "x"
            });
            assert!(serde_json::from_value::<DailyMetadataWrite>(json).is_err());
        }
    }
}
