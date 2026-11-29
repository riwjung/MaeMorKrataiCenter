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
