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
            return Err(AppError::conflict(
                "A love status with this key already exists.",
            ));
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
