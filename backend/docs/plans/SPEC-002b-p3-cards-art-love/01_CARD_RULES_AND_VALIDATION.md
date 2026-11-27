---
model: sonnet
effort: medium
reason: "Complete code supplied; pure rule and validation functions with unit tests, no I/O."
---

# Task 01: Card, card-art and love-status rules and validation

- **Executor / Coder Rule**:
  1. ALWAYS read [00_OVERVIEW.md](./00_OVERVIEW.md) first, including its Preflight and Cross-Plan Assumptions.
  2. Execute ONLY this single task. When done and verified, terminate so a fresh Executor / Coder agent handles the next task.
  3. Apply exact code below without assumption or improvisation. Order: harness, tests, red, implementation, green, standards check.
  4. A compile, clippy or rustfmt error in the supplied code is a **plan defect**. Stop and report it as a deviation (workflow 03). Never silence it with `#[allow]`, never improvise a fix. If the error comes from a p1 name or signature that differs from Cross-Plan Assumptions A1 to A4, report that instead of editing p1 files.

Lean environment for every command (from `backend/`):
```bash
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=4 PATH="$HOME/.cargo/bin:$PATH"
```

## 1. Action Items
- [ ] Add the line `pub mod card_rules;` to `admin/src/master_data/mod.rs` next to the other `pub mod` lines (the only edit p3 makes to a p1 file; p2 adds `pub mod taxonomy_diff;` the same way). Skip if p1 already declares it.
- [ ] Create `admin/src/master_data/card_rules.rs` (tests first, then the implementation above them)
- [ ] Replace the whole content of `admin/src/master_data/validate/cards.rs` and `admin/src/master_data/validate/card_art.rs` (p1 creates each with a one-line doc comment; p3 owns both files)
- [ ] Append the `impl Validate for LoveStatusWrite` block to `admin/src/master_data/validate/taxonomy.rs` (p1's file comment names p2 and p3; p2 appends its five impls to the same file). Put it after the existing impls and above any `#[cfg(test)]` module. It uses full paths, no `use` lines, so it cannot collide with p2's code.
- [ ] Red, implement, green, standards check

Why a new module: the facts and check functions are shared by the D1 adapter (tasks 02 to 04) and the memory adapter. The Shared Contract gives p3 no pure module outside `validate/`, and these are store rules, not payload validation. Audit field lists are not computed here: both adapters call p1's `write::all_fields` (create) and `write::changed_fields` (update).

## 2. Harness
None. The tests build model values directly.

## 3. Tests

### File: `admin/src/master_data/card_rules.rs` (step 1 of 2: write only this test module)
```rust
#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::StatusCode;
    use std::collections::BTreeMap;

    const FOOL_ART: &str = "/cards/v3/the-fool-e11e1ee168a4.webp";

    fn card() -> CardWrite {
        CardWrite {
            id: "the-fool".to_string(),
            name: "The Fool".to_string(),
            keyword: "beginning".to_string(),
            art: Some(FOOL_ART.to_string()),
            meanings: BTreeMap::from([
                ("single".to_string(), Some("new love".to_string())),
                ("crush".to_string(), None),
            ]),
            details: BTreeMap::from([("single".to_string(), Some("long text".to_string()))]),
            sort_order: 10,
        }
    }

    fn keys() -> BTreeSet<String> {
        ["single", "crush", "talking"]
            .into_iter()
            .map(String::from)
            .collect()
    }

    fn facts(stored: Option<CardWrite>, art_entry: Option<&str>, daily: bool) -> CardFacts {
        CardFacts {
            stored,
            art_entry: art_entry.map(String::from),
            has_daily_entry: daily,
            love_status_keys: keys(),
        }
    }

    fn art() -> CardArtWrite {
        CardArtWrite {
            id: "the-fool".to_string(),
            art: FOOL_ART.to_string(),
            width: 637,
            height: 1024,
            rendered_width: 600,
            rendered_height: 965,
            sha256: "a".repeat(64),
            bytes: 51_234,
        }
    }

    fn love_status() -> LoveStatusWrite {
        LoveStatusWrite {
            key: "widowed".to_string(),
            daily_label: "Daily".to_string(),
            reading_label: "Reading".to_string(),
            daily_sort_order: 70,
            reading_sort_order: 70,
        }
    }

    fn code(result: Result<(), AppError>) -> (StatusCode, &'static str) {
        let err = result.expect_err("the rule must reject this write");
        (err.status, err.code)
    }

    #[test]
    fn card_create_rules() {
        assert!(facts(None, None, false).check_create(&card()).is_ok());
        assert_eq!(
            code(facts(Some(card()), None, false).check_create(&card())),
            (StatusCode::CONFLICT, "CONFLICT")
        );
        let mut unknown_null = card();
        unknown_null.meanings.insert("widowed".to_string(), None);
        assert_eq!(
            code(facts(None, None, false).check_create(&unknown_null)),
            (StatusCode::BAD_REQUEST, "INVALID_REFERENCE")
        );
        let mut unknown_detail = card();
        unknown_detail
            .details
            .insert("widowed".to_string(), Some("text".to_string()));
        assert_eq!(
            code(facts(None, None, false).check_create(&unknown_detail)),
            (StatusCode::BAD_REQUEST, "INVALID_REFERENCE")
        );
    }

    #[test]
    fn card_update_rules() {
        assert_eq!(
            code(facts(None, None, false).check_update(&card())),
            (StatusCode::NOT_FOUND, "NOT_FOUND")
        );
        let with_entry = facts(Some(card()), Some(FOOL_ART), true);
        let mut keyword = card();
        keyword.keyword = "fresh start".to_string();
        assert!(with_entry.check_update(&keyword).is_ok());
        let mut to_null = card();
        to_null.art = None;
        assert_eq!(
            code(with_entry.check_update(&to_null)),
            (StatusCode::CONFLICT, "CONFLICT")
        );
        let mut to_other = card();
        to_other.art = Some("/cards/v3/the-fool-new.webp".to_string());
        assert_eq!(
            code(with_entry.check_update(&to_other)),
            (StatusCode::CONFLICT, "CONFLICT")
        );
        assert!(facts(Some(card()), None, false)
            .check_update(&to_other)
            .is_ok());
        let mut unknown = card();
        unknown.meanings.insert("widowed".to_string(), None);
        assert_eq!(
            code(with_entry.check_update(&unknown)),
            (StatusCode::BAD_REQUEST, "INVALID_REFERENCE")
        );
    }

    #[test]
    fn card_delete_rules() {
        assert_eq!(
            code(facts(None, None, false).check_delete()),
            (StatusCode::NOT_FOUND, "NOT_FOUND")
        );
        assert_eq!(
            code(facts(Some(card()), None, true).check_delete()),
            (StatusCode::CONFLICT, "CONFLICT")
        );
        assert_eq!(
            code(facts(Some(card()), Some(FOOL_ART), false).check_delete()),
            (StatusCode::CONFLICT, "CONFLICT")
        );
        assert!(facts(Some(card()), None, false).check_delete().is_ok());
    }

    #[test]
    fn card_art_rules() {
        let card_has_art = |stored: Option<CardArtWrite>| CardArtFacts {
            stored,
            card_art: Some(Some(FOOL_ART.to_string())),
        };
        assert!(card_has_art(None).check_create(&art()).is_ok());
        assert_eq!(
            code(card_has_art(Some(art())).check_create(&art())),
            (StatusCode::CONFLICT, "CONFLICT")
        );
        let no_card = CardArtFacts {
            stored: None,
            card_art: None,
        };
        assert_eq!(
            code(no_card.check_create(&art())),
            (StatusCode::BAD_REQUEST, "INVALID_REFERENCE")
        );
        let card_without_art = CardArtFacts {
            stored: None,
            card_art: Some(None),
        };
        assert_eq!(
            code(card_without_art.check_create(&art())),
            (StatusCode::BAD_REQUEST, "VALIDATION_FAILED")
        );
        let mut other = art();
        other.art = "/cards/v3/other.webp".to_string();
        assert_eq!(
            code(card_has_art(None).check_create(&other)),
            (StatusCode::BAD_REQUEST, "VALIDATION_FAILED")
        );
        assert_eq!(
            code(card_has_art(Some(art())).check_update(&other)),
            (StatusCode::BAD_REQUEST, "VALIDATION_FAILED")
        );
        assert!(card_has_art(Some(art())).check_update(&art()).is_ok());
        assert_eq!(
            code(card_has_art(None).check_update(&art())),
            (StatusCode::NOT_FOUND, "NOT_FOUND")
        );
        assert_eq!(
            code(card_has_art(None).check_delete()),
            (StatusCode::NOT_FOUND, "NOT_FOUND")
        );
        assert!(card_has_art(Some(art())).check_delete().is_ok());
    }

    #[test]
    fn love_status_rules() {
        let missing = LoveStatusFacts {
            stored: None,
            stored_texts: 0,
        };
        assert!(missing.check_create().is_ok());
        assert_eq!(
            code(missing.check_update()),
            (StatusCode::NOT_FOUND, "NOT_FOUND")
        );
        assert_eq!(
            code(missing.check_delete()),
            (StatusCode::NOT_FOUND, "NOT_FOUND")
        );
        let with_text = LoveStatusFacts {
            stored: Some(love_status()),
            stored_texts: 3,
        };
        assert_eq!(
            code(with_text.check_create()),
            (StatusCode::CONFLICT, "CONFLICT")
        );
        assert!(with_text.check_update().is_ok());
        assert_eq!(
            code(with_text.check_delete()),
            (StatusCode::CONFLICT, "CONFLICT")
        );
        let without_text = LoveStatusFacts {
            stored: Some(love_status()),
            stored_texts: 0,
        };
        assert!(without_text.check_delete().is_ok());
    }
}
```

### File: `admin/src/master_data/validate/cards.rs` (step 1 of 2: write only this test module)
```rust
#[cfg(test)]
mod tests {
    use super::*;
    use crate::master_data::model::LoveStatusWrite;
    use std::collections::BTreeMap;

    fn card() -> CardWrite {
        CardWrite {
            id: "the-fool".to_string(),
            name: "The Fool".to_string(),
            keyword: "การเริ่มต้น".to_string(),
            art: Some("/cards/v3/the-fool-e11e1ee168a4.webp".to_string()),
            meanings: BTreeMap::from([
                ("single".to_string(), Some("รักใหม่กำลังมา".to_string())),
                ("crush".to_string(), None),
            ]),
            details: BTreeMap::from([(
                "single".to_string(),
                Some("บรรทัดหนึ่ง\nบรรทัดสอง".to_string()),
            )]),
            sort_order: 10,
        }
    }

    fn rejected(value: &impl Validate) -> &'static str {
        value.validate().expect_err("must be rejected").field
    }

    #[test]
    fn card_write_validation() {
        assert!(card().validate().is_ok());
        let mut no_art = card();
        no_art.art = None;
        assert!(no_art.validate().is_ok());
        let mut longest = card();
        longest
            .details
            .insert("crush".to_string(), Some("ก".repeat(2000)));
        longest.sort_order = 10_000;
        assert!(longest.validate().is_ok());

        let mut empty_name = card();
        empty_name.name = String::new();
        assert_eq!(rejected(&empty_name), "name");
        let mut blank_name = card();
        blank_name.name = "   ".to_string();
        assert_eq!(rejected(&blank_name), "name");
        let mut bell = card();
        bell.name = "The\u{7}Fool".to_string();
        assert_eq!(rejected(&bell), "name");
        let mut long_detail = card();
        long_detail
            .details
            .insert("single".to_string(), Some("ก".repeat(2001)));
        assert_eq!(rejected(&long_detail), "details");
        let mut long_meaning = card();
        long_meaning
            .meanings
            .insert("single".to_string(), Some("ก".repeat(201)));
        assert_eq!(rejected(&long_meaning), "meanings");
        let mut bad_key = card();
        bad_key
            .meanings
            .insert("Widowed".to_string(), Some("x".to_string()));
        assert_eq!(rejected(&bad_key), "meanings");
        let mut evil_art = card();
        evil_art.art = Some("https://evil.example/x.webp".to_string());
        assert_eq!(rejected(&evil_art), "art");
        let mut high_sort = card();
        high_sort.sort_order = 10_001;
        assert_eq!(rejected(&high_sort), "sort_order");
        let mut bad_id = card();
        bad_id.id = "The-Fool".to_string();
        assert_eq!(rejected(&bad_id), "id");
    }

    #[test]
    fn love_status_write_validation() {
        let status = LoveStatusWrite {
            key: "widowed".to_string(),
            daily_label: "คนเป็นหม้าย".to_string(),
            reading_label: "หม้าย".to_string(),
            daily_sort_order: 70,
            reading_sort_order: 70,
        };
        assert!(status.validate().is_ok());
        let mut bad_key = status.clone();
        bad_key.key = "Widowed".to_string();
        assert_eq!(rejected(&bad_key), "key");
        let mut empty_label = status.clone();
        empty_label.daily_label = String::new();
        assert_eq!(rejected(&empty_label), "daily_label");
        let mut high_sort = status;
        high_sort.reading_sort_order = 10_001;
        assert_eq!(rejected(&high_sort), "reading_sort_order");
    }
}
```

### File: `admin/src/master_data/validate/card_art.rs` (step 1 of 2: write only this test module)
```rust
#[cfg(test)]
mod tests {
    use super::*;

    fn entry() -> CardArtWrite {
        CardArtWrite {
            id: "the-fool".to_string(),
            art: "/cards/v3/the-fool-e11e1ee168a4.webp".to_string(),
            width: 637,
            height: 1024,
            rendered_width: 600,
            rendered_height: 965,
            sha256: "0123456789abcdef".repeat(4),
            bytes: 51_234,
        }
    }

    fn rejected(value: &CardArtWrite) -> &'static str {
        value.validate().expect_err("must be rejected").field
    }

    #[test]
    fn card_art_write_validation() {
        assert!(entry().validate().is_ok());
        let mut zero_width = entry();
        zero_width.width = 0;
        assert_eq!(rejected(&zero_width), "width");
        let mut zero_rendered = entry();
        zero_rendered.rendered_height = 0;
        assert_eq!(rejected(&zero_rendered), "renderedHeight");
        let mut upper_hash = entry();
        upper_hash.sha256 = "0123456789ABCDEF".repeat(4);
        assert_eq!(rejected(&upper_hash), "sha256");
        let mut png = entry();
        png.art = "/cards/v3/the-fool.png".to_string();
        assert_eq!(rejected(&png), "art");
        let mut bad_id = entry();
        bad_id.id = "the--fool".to_string();
        assert_eq!(rejected(&bad_id), "id");
        let mut no_bytes = entry();
        no_bytes.bytes = 0;
        assert_eq!(rejected(&no_bytes), "bytes");
    }
}
```

## 4. Red (run before implementing)
```bash
cargo test -p backend-admin --lib -- card_rules:: validate::cards:: validate::card_art::
```
Expected: FAIL to compile. In `card_rules.rs`: `error[E0412]: cannot find type CardWrite` / `CardFacts` (no `use` lines yet). In the two validate files: `error[E0412]: cannot find type CardWrite` / `CardArtWrite` (the files have no `use` lines yet). No test runs.

## 5. Implementation

### File: `admin/src/master_data/card_rules.rs` (step 2 of 2: insert this block ABOVE the test module)
```rust
//! Store rules for cards, card art entries and love statuses (plan SPEC-002b-p3). Both
//! adapters gather the same facts and run the same check: before the write, and again when an
//! anchored batch reports that it wrote nothing. Messages name rules, never values. Audit
//! field lists come from p1's `write::{all_fields, changed_fields}`.

use crate::error::AppError;
use crate::master_data::model::{CardArtWrite, CardWrite, LoveStatusWrite};
use std::collections::BTreeSet;

/// What the store holds for one card id.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CardFacts {
    /// The stored card. Its maps hold only stored child rows; a `NULL` row reads as `None`.
    pub stored: Option<CardWrite>,
    /// The `art` of the card's art entry, if the card has one.
    pub art_entry: Option<String>,
    pub has_daily_entry: bool,
    pub love_status_keys: BTreeSet<String>,
}

impl CardFacts {
    pub fn check_create(&self, card: &CardWrite) -> Result<(), AppError> {
        if self.stored.is_some() {
            return Err(AppError::conflict("A card with this id already exists."));
        }
        self.check_love_status_keys(card)
    }

    pub fn check_update(&self, card: &CardWrite) -> Result<(), AppError> {
        let Some(stored) = &self.stored else {
            return Err(AppError::not_found("Card not found."));
        };
        if self.art_entry.is_some() && stored.art != card.art {
            return Err(AppError::conflict(
                "Card art cannot change while the card has an art entry. Delete the art entry first.",
            ));
        }
        self.check_love_status_keys(card)
    }

    pub fn check_delete(&self) -> Result<(), AppError> {
        if self.stored.is_none() {
            return Err(AppError::not_found("Card not found."));
        }
        if self.has_daily_entry || self.art_entry.is_some() {
            return Err(AppError::conflict(
                "Card is still used by a daily entry or an art entry. Delete them first.",
            ));
        }
        Ok(())
    }

    fn check_love_status_keys(&self, card: &CardWrite) -> Result<(), AppError> {
        let unknown = card
            .meanings
            .keys()
            .chain(card.details.keys())
            .any(|key| !self.love_status_keys.contains(key));
        if unknown {
            return Err(AppError::invalid_reference(
                "meanings or details name a love status that does not exist.",
            ));
        }
        Ok(())
    }
}

/// What the store holds for one art entry key.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CardArtFacts {
    pub stored: Option<CardArtWrite>,
    /// `None`: no card with this id. `Some(None)`: the card has `art: null`.
    pub card_art: Option<Option<String>>,
}

impl CardArtFacts {
    pub fn check_create(&self, entry: &CardArtWrite) -> Result<(), AppError> {
        if self.card_art.is_none() {
            return Err(AppError::invalid_reference("Card does not exist."));
        }
        if self.stored.is_some() {
            return Err(AppError::conflict("This card already has an art entry."));
        }
        self.check_matches_card(entry)
    }

    pub fn check_update(&self, entry: &CardArtWrite) -> Result<(), AppError> {
        if self.stored.is_none() {
            return Err(AppError::not_found("Art entry not found."));
        }
        self.check_matches_card(entry)
    }

    pub fn check_delete(&self) -> Result<(), AppError> {
        if self.stored.is_none() {
            return Err(AppError::not_found("Art entry not found."));
        }
        Ok(())
    }

    fn check_matches_card(&self, entry: &CardArtWrite) -> Result<(), AppError> {
        let card_art = self.card_art.as_ref().and_then(Option::as_deref);
        if card_art != Some(entry.art.as_str()) {
            return Err(AppError::validation_failed(
                "art must equal the card's art, and the card must have art.",
            ));
        }
        Ok(())
    }
}

/// What the store holds for one love-status key.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LoveStatusFacts {
    pub stored: Option<LoveStatusWrite>,
    /// Child rows with non-`NULL` text in `card_meanings`, `card_details` and `daily_love_texts`.
    pub stored_texts: i64,
}

impl LoveStatusFacts {
    pub fn check_create(&self) -> Result<(), AppError> {
        if self.stored.is_some() {
            return Err(AppError::conflict("A love status with this key already exists."));
        }
        Ok(())
    }

    pub fn check_update(&self) -> Result<(), AppError> {
        if self.stored.is_none() {
            return Err(AppError::not_found("Love status not found."));
        }
        Ok(())
    }

    pub fn check_delete(&self) -> Result<(), AppError> {
        self.check_update()?;
        if self.stored_texts > 0 {
            return Err(AppError::conflict(
                "Love status still has stored texts. Delete those texts first.",
            ));
        }
        Ok(())
    }
}
```

### File: `admin/src/master_data/validate/cards.rs` (step 2 of 2: insert this block ABOVE the test module)
```rust
//! `Validate` for `CardWrite` (SPEC-002 section 4.5, plan SPEC-002b-p3). The test module also
//! covers the `LoveStatusWrite` impl that lives in `taxonomy.rs`.

use super::text::{
    art_path, card_id, love_text_map, short_text, sort_order, LONG_TEXT_MAX, SHORT_TEXT_MAX,
};
use super::{Validate, Violation};
use crate::master_data::model::CardWrite;

impl Validate for CardWrite {
    fn validate(&self) -> Result<(), Violation> {
        card_id("id", &self.id)?;
        short_text("name", &self.name)?;
        short_text("keyword", &self.keyword)?;
        art_path("art", self.art.as_deref())?;
        love_text_map("meanings", &self.meanings, SHORT_TEXT_MAX)?;
        love_text_map("details", &self.details, LONG_TEXT_MAX)?;
        sort_order("sort_order", self.sort_order)
    }
}
```

### File: `admin/src/master_data/validate/taxonomy.rs` (append this block after the existing impls, above any `#[cfg(test)]` module)
```rust
/// Love statuses (plan SPEC-002b-p3). Tested in `validate::cards::tests`.
impl super::Validate for crate::master_data::model::LoveStatusWrite {
    fn validate(&self) -> Result<(), super::Violation> {
        super::text::key("key", &self.key)?;
        super::text::short_text("daily_label", &self.daily_label)?;
        super::text::short_text("reading_label", &self.reading_label)?;
        super::text::sort_order("daily_sort_order", self.daily_sort_order)?;
        super::text::sort_order("reading_sort_order", self.reading_sort_order)
    }
}
```

### File: `admin/src/master_data/validate/card_art.rs` (step 2 of 2: insert this block ABOVE the test module)
```rust
//! `Validate` for art entry bodies (SPEC-002 section 4.5). Field names in violations follow the
//! JSON body. Whether `art` equals the card's `art` is a store rule (`card_rules`).

use super::text::{art_path, card_id, positive_int, sha256_hex};
use super::{Validate, Violation};
use crate::master_data::model::CardArtWrite;

impl Validate for CardArtWrite {
    fn validate(&self) -> Result<(), Violation> {
        card_id("id", &self.id)?;
        art_path("art", Some(self.art.as_str()))?;
        positive_int("width", self.width)?;
        positive_int("height", self.height)?;
        positive_int("renderedWidth", self.rendered_width)?;
        positive_int("renderedHeight", self.rendered_height)?;
        sha256_hex("sha256", &self.sha256)?;
        positive_int("bytes", self.bytes)
    }
}
```

## 6. Green + Standards Check
```bash
cargo test -p backend-admin --lib -- card_rules:: validate::cards:: validate::card_art::
cargo fmt --all
cargo fmt --all
cargo fmt --all --check
cargo clippy -p backend-admin --all-targets --locked -- -D warnings
! grep -n "allow(" admin/src/master_data/card_rules.rs admin/src/master_data/validate/cards.rs admin/src/master_data/validate/card_art.rs admin/src/master_data/validate/taxonomy.rs
```
Expected: `test result: ok. 8 passed` (5 in `card_rules::tests`, 2 in `validate::cards::tests`, 1 in `validate::card_art::tests`). `cargo fmt` runs twice because one pass sometimes leaves a second change; `--check` then prints nothing. Clippy reports no warnings. The grep prints nothing.

If `love_text_map` reports a field other than the `field` argument (for example `meanings.Widowed`), the two `assert_eq!(rejected(..), "meanings"/"details")` lines fail: that is a p1 signature difference (p1 task 03 `text.rs`), report it.
