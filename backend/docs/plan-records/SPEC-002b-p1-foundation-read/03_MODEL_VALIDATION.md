---
model: sonnet
effort: medium
reason: "Complete serde types and hand-written validators with a full conformance table; no I/O."
---

# Task 03: Write model types and the validation toolkit

- **Executor / Coder Rule**:
  1. ALWAYS read [00_OVERVIEW.md](./00_OVERVIEW.md) first before starting execution.
  2. Execute ONLY this single task. When done and verified, terminate so a fresh Executor / Coder agent handles the next task.
  3. Apply exact code below without assumption or improvisation. Order: harness, tests, red, implementation, green, standards check.
  4. A compile, clippy or rustfmt error in the supplied code is a plan defect: stop and report it. Never add `#[allow]`, never improvise a fix.

Lean environment for every command (from `backend/`):
```bash
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=4 PATH="$HOME/.cargo/bin:$PATH"
```

## 1. Action Items
- [ ] Create `admin/src/master_data/mod.rs` with only `pub mod model; pub mod validate;` for now (task 05 completes it)
- [ ] Add `pub mod master_data;` to `admin/src/lib.rs` (after `pub mod error;`)
- [ ] Create `admin/src/master_data/model.rs`, `admin/src/master_data/validate/{mod,text}.rs` and the four entity stubs `validate/{cards,card_art,daily,taxonomy}.rs`
- [ ] Red (tests only), implementation, green, standards check

## 2. Harness
None.

## 3. Tests
Write each file below with its `#[cfg(test)]` module first and the implementation part replaced by nothing; the red run proves the tests reference missing items. Then add the implementation (section 5). The final file content is the full code in section 5; the test modules there are the tests of this section.

- `model.rs`: 5 tests (`card_write_requires_art_even_when_null`, `unknown_fields_are_rejected_everywhere`, `daily_missing_fields_is_optional_and_skipped_when_absent`, `card_art_uses_the_client_wire_names`, `integers_reject_fractions_and_text`).
- `validate/text.rs`: 12 tests (listed in section 5).

## 4. Red
```bash
cargo test -p backend-admin --lib master_data
```
Expected: FAIL to compile, `error[E0412]: cannot find type `CardWrite` in this scope` (model tests) and `error[E0425]: cannot find function `short_text` in this scope` (text tests).

## 5. Implementation

### File: `admin/src/master_data/mod.rs` (temporary; task 05 replaces it)
```rust
//! Admin master-data management (SPEC-002b).

pub mod model;
pub mod validate;
```

### File: `admin/src/master_data/model.rs`
```rust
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
        assert!(serde_json::to_value(&entry).unwrap().get("missing_fields").is_none());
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
```

### File: `admin/src/master_data/validate/mod.rs`
```rust
//! Server-side validation of admin write bodies (SPEC-002 4.5, contract v0.3.0 schemas).
//! `text` holds the shared rules; the entity files hold `impl Validate` for their write
//! types (filled by SPEC-002b p2, p3 and p4).

pub mod card_art;
pub mod cards;
pub mod daily;
pub mod taxonomy;
pub mod text;

/// The first rule a body breaks. The 400 message names the field and the rule, never the
/// submitted value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Violation {
    pub field: &'static str,
    pub rule: &'static str,
}

impl Violation {
    pub fn message(&self) -> String {
        format!("Field `{}` violates rule `{}`.", self.field, self.rule)
    }
}

pub trait Validate {
    fn validate(&self) -> Result<(), Violation>;
}
```

### Files: `admin/src/master_data/validate/cards.rs`, `card_art.rs`, `daily.rs`, `taxonomy.rs`
Each file contains exactly one line (the owner plan appends its `impl Validate` blocks):
- `cards.rs`: `//! `Validate` for `CardWrite` (SPEC-002b-p3).`
- `card_art.rs`: `//! `Validate` for `CardArtWrite` (SPEC-002b-p3).`
- `daily.rs`: `//! `Validate` for `DailyCardWrite` and `DailyMetadataWrite` (SPEC-002b-p4).`
- `taxonomy.rs`: `//! `Validate` for categories, situations, suggestions, positions and love statuses (SPEC-002b-p2 and p3).`

### File: `admin/src/master_data/validate/text.rs`
```rust
//! Hand-written validators for the SPEC-002 4.5 limits (no `regex`: 10 ms CPU budget and
//! wasm size). Text rules follow the contract `ShortText` / `LongText` pattern exactly:
//! characters are Unicode code points; U+0000 to U+0009, U+000B to U+001F and U+007F are
//! rejected (newline U+000A is allowed); at least one character above U+0020 other than
//! U+007F must be present. U+00A0 and zero-width characters therefore count as visible.

use super::Violation;

pub const SHORT_TEXT_MAX: usize = 200;
pub const LONG_TEXT_MAX: usize = 2000;
pub const SORT_ORDER_MAX: i64 = 10_000;
pub const ART_MAX: usize = 200;
pub const CARD_ID_MAX: usize = 64;
pub const SUGGESTION_ID_MAX: usize = 64;
pub const KEY_MAX: usize = 40;
const ART_PREFIX: &str = "/cards/v3/";
const ART_SUFFIX: &str = ".webp";

fn violation(field: &'static str, rule: &'static str) -> Violation {
    Violation { field, rule }
}

fn plain_text(field: &'static str, value: &str, max: usize) -> Result<(), Violation> {
    let mut count = 0usize;
    let mut visible = false;
    for c in value.chars() {
        count += 1;
        if count > max {
            return Err(violation(field, "max_length"));
        }
        let code = u32::from(c);
        if (code < 0x20 && c != '\n') || code == 0x7F {
            return Err(violation(field, "control_character"));
        }
        if code > 0x20 && code != 0x7F {
            visible = true;
        }
    }
    if visible {
        Ok(())
    } else {
        Err(violation(field, "not_blank"))
    }
}

/// Contract `ShortText`: 1 to 200 code points.
pub fn short_text(field: &'static str, value: &str) -> Result<(), Violation> {
    plain_text(field, value, SHORT_TEXT_MAX)
}

/// Contract `LongText`: 1 to 2,000 code points.
pub fn long_text(field: &'static str, value: &str) -> Result<(), Violation> {
    plain_text(field, value, LONG_TEXT_MAX)
}

/// `LongText` or `null`.
pub fn opt_long_text(field: &'static str, value: Option<&str>) -> Result<(), Violation> {
    value.map_or(Ok(()), |text| long_text(field, text))
}

/// Contract `Key`: `^[a-z][a-z0-9_]{0,39}$`.
pub fn key(field: &'static str, value: &str) -> Result<(), Violation> {
    let bytes = value.as_bytes();
    let ok = !bytes.is_empty()
        && bytes.len() <= KEY_MAX
        && bytes[0].is_ascii_lowercase()
        && bytes
            .iter()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'_');
    if ok {
        Ok(())
    } else {
        Err(violation(field, "key_pattern"))
    }
}

/// Contract `CardId`: `^[a-z0-9]+(-[a-z0-9]+)*$`, at most 64 characters.
pub fn card_id(field: &'static str, value: &str) -> Result<(), Violation> {
    let bytes = value.as_bytes();
    let ok = !bytes.is_empty()
        && bytes.len() <= CARD_ID_MAX
        && bytes
            .iter()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'-')
        && bytes[0] != b'-'
        && bytes[bytes.len() - 1] != b'-'
        && !value.contains("--");
    if ok {
        Ok(())
    } else {
        Err(violation(field, "card_id_pattern"))
    }
}

/// Contract `SuggestionId`: at most 64 characters, plain text.
pub fn suggestion_id(field: &'static str, value: &str) -> Result<(), Violation> {
    plain_text(field, value, SUGGESTION_ID_MAX)
}

/// A non-null art path: `^/cards/v3/[a-z0-9-]+\.webp$`, at most 200 characters.
pub fn art_value(field: &'static str, value: &str) -> Result<(), Violation> {
    let ok = value.len() <= ART_MAX
        && value
            .strip_prefix(ART_PREFIX)
            .and_then(|rest| rest.strip_suffix(ART_SUFFIX))
            .is_some_and(|name| {
                !name.is_empty()
                    && name
                        .bytes()
                        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
            });
    if ok {
        Ok(())
    } else {
        Err(violation(field, "art_pattern"))
    }
}

/// Contract `ArtPath`: `null` or a valid art path.
pub fn art_path(field: &'static str, value: Option<&str>) -> Result<(), Violation> {
    value.map_or(Ok(()), |path| art_value(field, path))
}

/// Contract `SortOrder`: 0 to 10,000.
pub fn sort_order(field: &'static str, value: i64) -> Result<(), Violation> {
    if (0..=SORT_ORDER_MAX).contains(&value) {
        Ok(())
    } else {
        Err(violation(field, "sort_order_range"))
    }
}

/// `width`, `height`, `renderedWidth`, `renderedHeight`, `bytes`, `schema_version`: at least 1.
pub fn positive_int(field: &'static str, value: i64) -> Result<(), Violation> {
    if value >= 1 {
        Ok(())
    } else {
        Err(violation(field, "minimum_1"))
    }
}

/// 64 lowercase hex characters.
pub fn sha256_hex(field: &'static str, value: &str) -> Result<(), Violation> {
    let ok = value.len() == 64
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    if ok {
        Ok(())
    } else {
        Err(violation(field, "sha256_pattern"))
    }
}

/// A love-status text map: every key matches `Key`, every non-null value is plain text of
/// at most `max` code points. Key existence is checked by the store (`INVALID_REFERENCE`).
pub fn love_text_map<'a>(
    field: &'static str,
    entries: impl IntoIterator<Item = (&'a String, &'a Option<String>)>,
    max: usize,
) -> Result<(), Violation> {
    for (status, text) in entries {
        key(field, status)?;
        if let Some(text) = text {
            plain_text(field, text, max)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn rule(result: Result<(), Violation>) -> Option<&'static str> {
        result.err().map(|v| v.rule)
    }

    #[test]
    fn short_text_accepts_and_rejects_the_d15_cases() {
        assert_eq!(rule(short_text("name", "The Fool")), None);
        assert_eq!(rule(short_text("name", "ไพ่ ทาโร่")), None);
        assert_eq!(rule(short_text("name", "")), Some("not_blank"));
        assert_eq!(rule(short_text("name", "   ")), Some("not_blank"));
        assert_eq!(rule(short_text("name", "a\u{0007}b")), Some("control_character"));
        assert_eq!(rule(short_text("name", &"ก".repeat(200))), None);
        assert_eq!(rule(short_text("name", &"ก".repeat(201))), Some("max_length"));
    }

    #[test]
    fn long_text_allows_newline_and_counts_code_points() {
        assert_eq!(rule(long_text("details", "line one\nline two")), None);
        assert_eq!(rule(long_text("details", &"ก".repeat(2000))), None);
        assert_eq!(rule(long_text("details", &"a".repeat(2001))), Some("max_length"));
        assert_eq!(rule(long_text("details", "\n\n")), Some("not_blank"));
    }

    #[test]
    fn control_characters_follow_the_contract_pattern() {
        for bad in ["a\tb", "a\rb", "a\u{0}b", "a\u{1b}b", "a\u{7f}b", "a\u{0b}b"] {
            assert_eq!(rule(short_text("name", bad)), Some("control_character"), "{bad:?}");
        }
        // The contract pattern does not exclude C1 controls; neither does the server.
        assert_eq!(rule(short_text("name", "a\u{85}b")), None);
    }

    #[test]
    fn unicode_spaces_count_as_visible_like_the_contract_pattern() {
        assert_eq!(rule(short_text("name", "\u{a0}")), None);
        assert_eq!(rule(short_text("name", "\u{200b}")), None);
        assert_eq!(rule(short_text("name", " \u{3000} ")), None);
        assert_eq!(rule(short_text("name", " \n ")), Some("not_blank"));
    }

    #[test]
    fn opt_long_text_accepts_null() {
        assert_eq!(rule(opt_long_text("variants.summary_theme", None)), None);
        assert_eq!(rule(opt_long_text("variants.summary_theme", Some(""))), Some("not_blank"));
    }

    #[test]
    fn keys_match_the_contract_key_pattern() {
        let forty = "a".repeat(40);
        let forty_one = "a".repeat(41);
        for good in ["single", "ex_partner", "a", "a1_b2", forty.as_str()] {
            assert_eq!(rule(key("key", good)), None, "{good}");
        }
        for bad in ["", "Single", "1abc", "_a", "a-b", "ก", forty_one.as_str()] {
            assert_eq!(rule(key("key", bad)), Some("key_pattern"), "{bad}");
        }
    }

    #[test]
    fn card_ids_match_the_contract_pattern() {
        let sixty_five = "a".repeat(65);
        for good in ["the-fool", "six-of-wands", "a", "x1-2"] {
            assert_eq!(rule(card_id("id", good)), None, "{good}");
        }
        for bad in ["", "-a", "a-", "a--b", "The-Fool", "a_b", sixty_five.as_str()] {
            assert_eq!(rule(card_id("id", bad)), Some("card_id_pattern"), "{bad}");
        }
    }

    #[test]
    fn art_paths_follow_art_path() {
        assert_eq!(rule(art_path("art", None)), None);
        assert_eq!(rule(art_path("art", Some("/cards/v3/the-fool-e11e1ee168a4.webp"))), None);
        for bad in [
            "https://evil.example/x.webp",
            "/cards/v3/.webp",
            "/cards/v3/The-Fool.webp",
            "/cards/v3/a.png",
            "/cards/v2/a.webp",
            "/cards/v3/../a.webp",
        ] {
            assert_eq!(rule(art_path("art", Some(bad))), Some("art_pattern"), "{bad}");
        }
        let long = format!("/cards/v3/{}.webp", "a".repeat(186));
        assert_eq!(long.len(), 201);
        assert_eq!(rule(art_value("art", &long)), Some("art_pattern"));
    }

    #[test]
    fn integer_bounds() {
        assert_eq!(rule(sort_order("sort_order", 0)), None);
        assert_eq!(rule(sort_order("sort_order", 10_000)), None);
        assert_eq!(rule(sort_order("sort_order", 10_001)), Some("sort_order_range"));
        assert_eq!(rule(sort_order("sort_order", -1)), Some("sort_order_range"));
        assert_eq!(rule(positive_int("width", 1)), None);
        assert_eq!(rule(positive_int("width", 0)), Some("minimum_1"));
    }

    #[test]
    fn sha256_and_suggestion_ids() {
        assert_eq!(rule(sha256_hex("sha256", &"0a".repeat(32))), None);
        assert_eq!(rule(sha256_hex("sha256", &"0A".repeat(32))), Some("sha256_pattern"));
        assert_eq!(rule(sha256_hex("sha256", "abc")), Some("sha256_pattern"));
        assert_eq!(rule(suggestion_id("id", "love-1")), None);
        assert_eq!(rule(suggestion_id("id", &"a".repeat(65))), Some("max_length"));
    }

    #[test]
    fn love_text_maps_check_keys_and_values() {
        let mut map: BTreeMap<String, Option<String>> = BTreeMap::new();
        map.insert("single".to_string(), Some("text".to_string()));
        map.insert("crush".to_string(), None);
        assert_eq!(rule(love_text_map("meanings", &map, SHORT_TEXT_MAX)), None);
        map.insert("Bad-Key".to_string(), None);
        assert_eq!(rule(love_text_map("meanings", &map, SHORT_TEXT_MAX)), Some("key_pattern"));
        map.remove("Bad-Key");
        map.insert("widowed".to_string(), Some("a".repeat(201)));
        assert_eq!(rule(love_text_map("meanings", &map, SHORT_TEXT_MAX)), Some("max_length"));
        assert_eq!(rule(love_text_map("details", &map, LONG_TEXT_MAX)), None);
    }

    #[test]
    fn contract_limits_have_not_drifted() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/api/admin/openapi.yaml");
        let Ok(contract) = std::fs::read_to_string(path) else {
            eprintln!("skipped: {path} not found (the contract lives outside backend/)");
            return;
        };
        for needle in [
            "maxLength: 200",
            "maxLength: 2000",
            "maximum: 10000",
            r"pattern: '^[^\x00-\x09\x0B-\x1F\x7F]*[^\x00-\x20\x7F][^\x00-\x09\x0B-\x1F\x7F]*$'",
            r#"pattern: "^/cards/v3/[a-z0-9-]+\\.webp$""#,
        ] {
            assert!(contract.contains(needle), "contract no longer contains {needle}");
        }
        assert_eq!(SHORT_TEXT_MAX, 200);
        assert_eq!(LONG_TEXT_MAX, 2000);
        assert_eq!(SORT_ORDER_MAX, 10_000);
    }
}
```

## 6. Green + standards check
```bash
cargo test -p backend-admin --lib master_data
cargo fmt --all && cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo clippy --workspace --exclude create-user --exclude seed-build --exclude d1-local --target wasm32-unknown-unknown --locked -- -D warnings
make check
```
Expected: `test result: ok. 17 passed` (5 model, 12 text); fmt, clippy and `make check` clean.
