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
