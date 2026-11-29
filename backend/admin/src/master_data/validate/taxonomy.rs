//! `Validate` for categories, situations, suggestions, positions and love statuses (SPEC-002b-p2 and p3).

fn taxonomy_optional_key(field: &'static str, value: Option<&str>) -> Result<(), super::Violation> {
    match value {
        Some(key) => super::text::key(field, key),
        None => Ok(()),
    }
}

fn taxonomy_suggestion_body(
    category: Option<&str>,
    text: &str,
    sort_order: i64,
) -> Result<(), super::Violation> {
    taxonomy_optional_key("category", category)?;
    super::text::short_text("text", text)?;
    super::text::sort_order("sort_order", sort_order)
}

impl super::Validate for crate::master_data::model::CategoryWrite {
    fn validate(&self) -> Result<(), super::Violation> {
        super::text::key("key", &self.key)?;
        super::text::short_text("label", &self.label)?;
        super::text::short_text("icon", &self.icon)?;
        super::text::short_text("hint", &self.hint)?;
        super::text::sort_order("sort_order", self.sort_order)
    }
}

impl super::Validate for crate::master_data::model::SituationWrite {
    fn validate(&self) -> Result<(), super::Violation> {
        super::text::key("key", &self.key)?;
        taxonomy_optional_key("category", self.category.as_deref())?;
        if self.category.as_deref() == Some("love") {
            return Err(super::Violation {
                field: "category",
                rule: "must not be love, love situations come from love statuses",
            });
        }
        super::text::short_text("label", &self.label)?;
        super::text::sort_order("sort_order", self.sort_order)
    }
}

impl super::Validate for crate::master_data::model::SuggestionCreate {
    fn validate(&self) -> Result<(), super::Violation> {
        taxonomy_suggestion_body(self.category.as_deref(), &self.text, self.sort_order)
    }
}

impl super::Validate for crate::master_data::model::SuggestionRecord {
    fn validate(&self) -> Result<(), super::Violation> {
        let length = self.id.chars().count();
        if length == 0
            || length > super::text::SUGGESTION_ID_MAX
            || self.id.chars().any(char::is_control)
        {
            return Err(super::Violation {
                field: "id",
                rule: "1 to 64 characters, no control characters",
            });
        }
        taxonomy_suggestion_body(self.category.as_deref(), &self.text, self.sort_order)
    }
}

impl super::Validate for crate::master_data::model::PositionWrite {
    fn validate(&self) -> Result<(), super::Violation> {
        super::text::key("key", &self.key)?;
        super::text::short_text("label", &self.label)?;
        super::text::sort_order("sort_order", self.sort_order)
    }
}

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

#[cfg(test)]
mod core_taxonomy_tests {
    use crate::master_data::model::{
        CategoryWrite, PositionWrite, SituationWrite, SuggestionCreate, SuggestionRecord,
    };
    use crate::master_data::validate::Validate;

    fn category() -> CategoryWrite {
        CategoryWrite {
            key: "work".to_string(),
            label: "Work".to_string(),
            icon: "W".to_string(),
            hint: "Hint".to_string(),
            sort_order: 20,
        }
    }

    fn situation() -> SituationWrite {
        SituationWrite {
            key: "current_job".to_string(),
            category: Some("work".to_string()),
            label: "Job".to_string(),
            sort_order: 10,
        }
    }

    fn suggestion_create() -> SuggestionCreate {
        SuggestionCreate {
            category: Some("work".to_string()),
            text: "Question".to_string(),
            sort_order: 10,
        }
    }

    fn suggestion_record() -> SuggestionRecord {
        SuggestionRecord {
            id: "work-1".to_string(),
            category: Some("work".to_string()),
            text: "Question".to_string(),
            sort_order: 10,
        }
    }

    fn position() -> PositionWrite {
        PositionWrite {
            key: "past".to_string(),
            label: "Past".to_string(),
            sort_order: 10,
        }
    }

    #[test]
    fn category_rules() {
        assert!(category().validate().is_ok());

        let mut c = category();
        c.key = "Work".to_string();
        assert_eq!(c.validate().unwrap_err().field, "key");

        let mut c = category();
        c.label = "   ".to_string();
        assert_eq!(c.validate().unwrap_err().field, "label");

        let mut c = category();
        c.icon = String::new();
        assert_eq!(c.validate().unwrap_err().field, "icon");

        let mut c = category();
        c.hint = "x".repeat(201);
        assert_eq!(c.validate().unwrap_err().field, "hint");

        let mut c = category();
        c.label = "a\u{0007}b".to_string();
        assert_eq!(c.validate().unwrap_err().field, "label");

        let mut c = category();
        c.sort_order = 10_001;
        assert_eq!(c.validate().unwrap_err().field, "sort_order");

        let mut c = category();
        c.sort_order = -1;
        assert_eq!(c.validate().unwrap_err().field, "sort_order");
    }

    #[test]
    fn situation_rules_reject_love_and_accept_uncategorized() {
        assert!(situation().validate().is_ok());

        let mut s = situation();
        s.category = None;
        assert!(s.validate().is_ok());

        let mut s = situation();
        s.category = Some("love".to_string());
        assert_eq!(s.validate().unwrap_err().field, "category");

        let mut s = situation();
        s.category = Some("Bad Key".to_string());
        assert_eq!(s.validate().unwrap_err().field, "category");

        let mut s = situation();
        s.key = "1st".to_string();
        assert_eq!(s.validate().unwrap_err().field, "key");

        let mut s = situation();
        s.label = String::new();
        assert_eq!(s.validate().unwrap_err().field, "label");

        let mut s = situation();
        s.sort_order = 10_001;
        assert_eq!(s.validate().unwrap_err().field, "sort_order");
    }

    #[test]
    fn suggestion_create_rules_allow_love_and_null_category() {
        assert!(suggestion_create().validate().is_ok());

        let mut s = suggestion_create();
        s.category = Some("love".to_string());
        assert!(s.validate().is_ok());

        let mut s = suggestion_create();
        s.category = None;
        assert!(s.validate().is_ok());

        let mut s = suggestion_create();
        s.category = Some("Bad".to_string());
        assert_eq!(s.validate().unwrap_err().field, "category");

        let mut s = suggestion_create();
        s.text = String::new();
        assert_eq!(s.validate().unwrap_err().field, "text");

        let mut s = suggestion_create();
        s.text = "x".repeat(201);
        assert_eq!(s.validate().unwrap_err().field, "text");

        let mut s = suggestion_create();
        s.sort_order = 10_001;
        assert_eq!(s.validate().unwrap_err().field, "sort_order");
    }

    #[test]
    fn suggestion_record_id_rules() {
        assert!(suggestion_record().validate().is_ok());

        let mut s = suggestion_record();
        s.id = "3f2b8c1e-5d4a-4c1b-9e7a-0a1b2c3d4e5f".to_string();
        assert!(s.validate().is_ok());

        let mut s = suggestion_record();
        s.id = String::new();
        assert_eq!(s.validate().unwrap_err().field, "id");

        let mut s = suggestion_record();
        s.id = "x".repeat(65);
        assert_eq!(s.validate().unwrap_err().field, "id");

        let mut s = suggestion_record();
        s.id = "a\nb".to_string();
        assert_eq!(s.validate().unwrap_err().field, "id");

        let mut s = suggestion_record();
        s.text = "a\u{0007}b".to_string();
        assert_eq!(s.validate().unwrap_err().field, "text");
    }

    #[test]
    fn position_rules() {
        assert!(position().validate().is_ok());

        let mut p = position();
        p.key = "Past".to_string();
        assert_eq!(p.validate().unwrap_err().field, "key");

        let mut p = position();
        p.label = " ".to_string();
        assert_eq!(p.validate().unwrap_err().field, "label");

        let mut p = position();
        p.sort_order = 10_001;
        assert_eq!(p.validate().unwrap_err().field, "sort_order");
    }
}
