---
model: sonnet
effort: medium
reason: "Complete code and tests supplied; pure functions and Validate impls, no I/O."
---

# Task 01: Daily validation and the pure daily write rules

- **Executor / Coder Rule**:
  1. ALWAYS read [00_OVERVIEW.md](./00_OVERVIEW.md) first before starting execution, and run its Preflight checks.
  2. Execute ONLY this single task. When done and verified, terminate so a fresh Executor / Coder agent handles the next task.
  3. Apply exact code below without assumption or improvisation. Order: harness, tests, red, implementation, green, standards check.
  4. A compile, clippy or rustfmt error in the supplied code is a **plan defect**. Stop and report it as a deviation (workflow 03). Never silence it with `#[allow]`, never improvise a fix. If the error is a p1 signature that differs from Cross-Plan Assumptions A1 to A3, report that instead of editing p1 files.

Lean environment for every command (from `backend/`):
```bash
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=4 PATH="$HOME/.cargo/bin:$PATH"
```

## 1. Action Items
- [ ] Preflight: `admin/src/master_data/mod.rs` declares `pub mod daily_diff;`. If the line is missing, add exactly that line beside the other `pub mod` lines (the only edit p4 makes to a p1 file; it runs after p3, which added `pub mod card_rules;`; p2 adds no line). `daily_diff.rs` holds thin wrappers over p1's `write::{all_fields, changed_fields}`, not a second diff algorithm. Create nothing else outside the two files below.
- [ ] Create `admin/src/master_data/daily_diff.rs` (tests first, then implementation)
- [ ] Replace `admin/src/master_data/validate/daily.rs` (tests first, then implementation)
- [ ] Red, implement, green, standards check

## 2. Harness
None. Tests build bodies from JSON through serde, so they also pin the wire shape that p1's model must accept (A1).

## 3. Tests

### File: `admin/src/master_data/daily_diff.rs` (step 1 of 2: the file contains only this test module for now)
```rust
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
        body.content.love_by_status.insert("single".to_string(), None);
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
        body.content.love_by_status.insert("widowed".to_string(), None);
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
```

### File: `admin/src/master_data/validate/daily.rs` (step 1 of 2: replace the whole file with only this test module)
```rust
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
            ("/variants/summary_theme", json!(""), "variants.summary_theme"),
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
            ("/content/affirmation", json!("\u{0}"), "content.affirmation"),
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
```

## 4. Red (run before implementing)
```bash
cargo test -p backend-admin --lib master_data
```
Expected: FAIL to compile. The errors name the missing items: `cannot find function 'changed_fields_on_create' in this scope`, `cannot find type 'DailyCardWrite'`, `cannot find type 'DailyMetadataWrite'` and `cannot find function 'daily_card_record'`. The two files hold 11 and 6 tests (`grep -c '#\[test\]'` prints 11 for `daily_diff.rs` and 6 for `validate/daily.rs`). If the crate does not compile for another reason, stop and report it.

## 5. Implementation

### File: `admin/src/master_data/daily_diff.rs` (step 2 of 2: insert this block above the test module)
```rust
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
    changed_fields(&storage_form(stored), &storage_form(body), &["missing_fields"])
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
    stored.content.love_by_status.retain(|_, text| text.is_some());
    stored
}
```

### File: `admin/src/master_data/validate/daily.rs` (step 2 of 2: insert this block above the test module)
```rust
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
        opt_long_text("variants.summary_theme", self.variants.summary_theme.as_deref())?;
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
```

## 6. Green + Standards Check
```bash
cargo test -p backend-admin --lib master_data
cargo fmt --all
cargo fmt --all
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
grep -n "allow(" admin/src/master_data/daily_diff.rs admin/src/master_data/validate/daily.rs
```
Expected: the 17 new tests pass (11 in `daily_diff`, 6 in `validate::daily`), together with p1's own tests under `master_data`; the second `cargo fmt` pass may change files, the `--check` prints nothing; clippy reports no warnings; the grep prints nothing.
