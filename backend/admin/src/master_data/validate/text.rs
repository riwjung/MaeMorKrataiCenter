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
        assert_eq!(
            rule(short_text("name", "a\u{0007}b")),
            Some("control_character")
        );
        assert_eq!(rule(short_text("name", &"ก".repeat(200))), None);
        assert_eq!(
            rule(short_text("name", &"ก".repeat(201))),
            Some("max_length")
        );
    }

    #[test]
    fn long_text_allows_newline_and_counts_code_points() {
        assert_eq!(rule(long_text("details", "line one\nline two")), None);
        assert_eq!(rule(long_text("details", &"ก".repeat(2000))), None);
        assert_eq!(
            rule(long_text("details", &"a".repeat(2001))),
            Some("max_length")
        );
        assert_eq!(rule(long_text("details", "\n\n")), Some("not_blank"));
    }

    #[test]
    fn control_characters_follow_the_contract_pattern() {
        for bad in [
            "a\tb", "a\rb", "a\u{0}b", "a\u{1b}b", "a\u{7f}b", "a\u{0b}b",
        ] {
            assert_eq!(
                rule(short_text("name", bad)),
                Some("control_character"),
                "{bad:?}"
            );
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
        assert_eq!(
            rule(opt_long_text("variants.summary_theme", Some(""))),
            Some("not_blank")
        );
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
        for bad in [
            "",
            "-a",
            "a-",
            "a--b",
            "The-Fool",
            "a_b",
            sixty_five.as_str(),
        ] {
            assert_eq!(rule(card_id("id", bad)), Some("card_id_pattern"), "{bad}");
        }
    }

    #[test]
    fn art_paths_follow_art_path() {
        assert_eq!(rule(art_path("art", None)), None);
        assert_eq!(
            rule(art_path(
                "art",
                Some("/cards/v3/the-fool-e11e1ee168a4.webp")
            )),
            None
        );
        for bad in [
            "https://evil.example/x.webp",
            "/cards/v3/.webp",
            "/cards/v3/The-Fool.webp",
            "/cards/v3/a.png",
            "/cards/v2/a.webp",
            "/cards/v3/../a.webp",
        ] {
            assert_eq!(
                rule(art_path("art", Some(bad))),
                Some("art_pattern"),
                "{bad}"
            );
        }
        let long = format!("/cards/v3/{}.webp", "a".repeat(186));
        assert_eq!(long.len(), 201);
        assert_eq!(rule(art_value("art", &long)), Some("art_pattern"));
    }

    #[test]
    fn integer_bounds() {
        assert_eq!(rule(sort_order("sort_order", 0)), None);
        assert_eq!(rule(sort_order("sort_order", 10_000)), None);
        assert_eq!(
            rule(sort_order("sort_order", 10_001)),
            Some("sort_order_range")
        );
        assert_eq!(rule(sort_order("sort_order", -1)), Some("sort_order_range"));
        assert_eq!(rule(positive_int("width", 1)), None);
        assert_eq!(rule(positive_int("width", 0)), Some("minimum_1"));
    }

    #[test]
    fn sha256_and_suggestion_ids() {
        assert_eq!(rule(sha256_hex("sha256", &"0a".repeat(32))), None);
        assert_eq!(
            rule(sha256_hex("sha256", &"0A".repeat(32))),
            Some("sha256_pattern")
        );
        assert_eq!(rule(sha256_hex("sha256", "abc")), Some("sha256_pattern"));
        assert_eq!(rule(suggestion_id("id", "love-1")), None);
        assert_eq!(
            rule(suggestion_id("id", &"a".repeat(65))),
            Some("max_length")
        );
    }

    #[test]
    fn love_text_maps_check_keys_and_values() {
        let mut map: BTreeMap<String, Option<String>> = BTreeMap::new();
        map.insert("single".to_string(), Some("text".to_string()));
        map.insert("crush".to_string(), None);
        assert_eq!(rule(love_text_map("meanings", &map, SHORT_TEXT_MAX)), None);
        map.insert("Bad-Key".to_string(), None);
        assert_eq!(
            rule(love_text_map("meanings", &map, SHORT_TEXT_MAX)),
            Some("key_pattern")
        );
        map.remove("Bad-Key");
        map.insert("widowed".to_string(), Some("a".repeat(201)));
        assert_eq!(
            rule(love_text_map("meanings", &map, SHORT_TEXT_MAX)),
            Some("max_length")
        );
        assert_eq!(rule(love_text_map("details", &map, LONG_TEXT_MAX)), None);
    }

    #[test]
    fn contract_limits_have_not_drifted() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../docs/api/admin/openapi.yaml"
        );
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
            assert!(
                contract.contains(needle),
                "contract no longer contains {needle}"
            );
        }
        assert_eq!(SHORT_TEXT_MAX, 200);
        assert_eq!(LONG_TEXT_MAX, 2000);
        assert_eq!(SORT_ORDER_MAX, 10_000);
    }
}
