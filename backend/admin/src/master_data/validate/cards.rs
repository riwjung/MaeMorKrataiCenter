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
