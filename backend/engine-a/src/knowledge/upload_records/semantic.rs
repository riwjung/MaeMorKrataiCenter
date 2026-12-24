use super::{invalid, record_path, typed, Section, UploadRecord};
use crate::knowledge::{
    evidence::{add, add_card_text, add_rules, FieldDigests},
    snapshot::{check_card_text, reference, text_ok},
    wire::{Base, Card, Context, Override, Status, TemplateRecord, Verdict, WireRules},
    AnswerMode, CardKey, CardText, ContextKey, Diagnostic, DiagnosticCode, FieldKey, RowKey, Score,
    StatusKey, Template,
};

/// Catalog facts can be indexed before checking references, regardless of file order.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum CatalogEntry {
    Card(CardKey),
    Status(StatusKey),
    Context(ContextKey, AnswerMode),
}

/// A caller can satisfy these lookups with an index scoped to the sealed job.
pub trait UploadCatalog {
    fn has_card(&self, card: &CardKey) -> bool;
    fn has_status(&self, status: &StatusKey) -> bool;
    fn mode_for(&self, context: ContextKey) -> Option<AnswerMode>;
}

#[derive(Debug)]
pub struct ValidatedRecord {
    /// The existing Engine A record identity, even when no fields have a digest.
    pub record: String,
    pub identity_field: &'static str,
    pub catalog_entry: Option<CatalogEntry>,
    pub field_digests: FieldDigests,
}

impl ValidatedRecord {
    fn new(record: String, identity_field: &'static str) -> Self {
        Self {
            record,
            identity_field,
            catalog_entry: None,
            field_digests: FieldDigests::new(),
        }
    }

    fn add<T: serde::Serialize>(
        &mut self,
        field: &str,
        value: Option<T>,
    ) -> Result<(), Diagnostic> {
        add(&mut self.field_digests, &self.record, field, value)
            .map_err(|_| invalid("input", "json"))
    }

    pub fn duplicate_diagnostic(&self) -> Diagnostic {
        Diagnostic::new(
            DiagnosticCode::DuplicateKey,
            &self.record,
            self.identity_field,
        )
    }

    pub fn fields(&self) -> impl Iterator<Item = (&FieldKey, &[u8; 32])> {
        self.field_digests.iter()
    }
}

impl UploadRecord {
    /// Validate one typed record. A text item needs the parent with the same file ordinal.
    /// The caller checks uniqueness across returned identities before committing the job.
    pub fn validate(
        &self,
        parent: Option<&Self>,
        catalog: &impl UploadCatalog,
    ) -> Result<ValidatedRecord, Diagnostic> {
        let path = record_path(self.section, self.index);
        match self.section {
            Section::SchemaVersion | Section::ReleaseId => {
                let field = self.section.name();
                Ok(ValidatedRecord::new(format!("input/{field}"), field))
            }
            Section::Cards => {
                let card: Card = typed(self.value(), &path, "json")?;
                let mut out = ValidatedRecord::new(format!("cards/{}", card.card_key), "card_key");
                text_ok(card.display_name.as_deref(), &out.record, "display_name")?;
                out.add("display_name", card.display_name.as_deref())?;
                out.catalog_entry = Some(CatalogEntry::Card(card.card_key));
                Ok(out)
            }
            Section::Statuses => {
                let status: Status = typed(self.value(), &path, "json")?;
                let mut out =
                    ValidatedRecord::new(format!("statuses/{}", status.status_key), "status_key");
                text_ok(status.label.as_deref(), &out.record, "label")?;
                out.add("label", status.label.as_deref())?;
                out.catalog_entry = Some(CatalogEntry::Status(status.status_key));
                Ok(out)
            }
            Section::Contexts => {
                let c: Context = typed(self.value(), &path, "json")?;
                let context = ContextKey {
                    category: c.category,
                    intent: c.intent,
                };
                let mut out =
                    ValidatedRecord::new(format!("contexts/{}/{}", c.category, c.intent), "intent");
                out.add("mode", Some(c.mode))?;
                out.catalog_entry = Some(CatalogEntry::Context(context, c.mode));
                Ok(out)
            }
            Section::Rules => {
                let rules: WireRules = typed(self.value(), &path, "rules")?;
                let mut out = ValidatedRecord::new("rules".to_owned(), "rules");
                add_rules(&mut out.field_digests, &rules).map_err(|_| invalid("input", "json"))?;
                Ok(out)
            }
            Section::BaseRows | Section::Overrides => self.validate_row(parent, catalog, &path),
            Section::Templates => {
                let t: TemplateRecord = typed(self.value(), &path, "json")?;
                let mut out = ValidatedRecord::new(format!("templates/{}", t.key), "key");
                Template::parse(t.key, t.text.as_deref(), t.advice_target)
                    .map_err(|field| invalid(&out.record, field))?;
                out.add("text", t.text.as_deref())?;
                out.add("advice_target", t.advice_target)?;
                Ok(out)
            }
            Section::Verdicts => {
                let v: Verdict = typed(self.value(), &path, "json")?;
                let context = ContextKey {
                    category: v.category,
                    intent: v.intent,
                };
                let mut out = ValidatedRecord::new(
                    format!("verdicts/{}/{}/{}", v.category, v.intent, v.level.get()),
                    "level",
                );
                reference(
                    catalog.mode_for(context) == Some(AnswerMode::Verdict),
                    &out.record,
                    "intent",
                )?;
                text_ok(v.text.as_deref(), &out.record, "text")?;
                out.add("text", v.text.as_deref())?;
                Ok(out)
            }
        }
    }

    fn validate_row(
        &self,
        parent: Option<&Self>,
        catalog: &impl UploadCatalog,
        path: &str,
    ) -> Result<ValidatedRecord, Diagnostic> {
        let row = match self.text_index {
            None => self,
            Some(_) => parent
                .filter(|p| {
                    p.section == self.section && p.index == self.index && p.text_index.is_none()
                })
                .ok_or_else(|| invalid(path, "texts"))?,
        };
        let (key, score): (RowKey, Option<Score>) = match row.section {
            Section::BaseRows => {
                let b: Base = typed(row.value(), path, "json")?;
                (RowKey::Base(b.card_key, b.category), b.score)
            }
            Section::Overrides => {
                let b: Override = typed(row.value(), path, "json")?;
                let context = ContextKey {
                    category: b.category,
                    intent: b.intent,
                };
                (RowKey::Override(b.card_key, context), b.score)
            }
            _ => return Err(invalid(path, "texts")),
        };
        let row_record = key.record();
        let (card, category) = match &key {
            RowKey::Base(card, category) => (card, *category),
            RowKey::Override(card, context) => {
                reference(catalog.mode_for(*context).is_some(), &row_record, "intent")?;
                (card, context.category)
            }
        };
        reference(catalog.has_card(card), &row_record, "card_key")?;
        let Some(text_index) = self.text_index else {
            let mut out = ValidatedRecord::new(row_record, "card_key");
            out.add("score", score)?;
            return Ok(out);
        };
        let mut text: CardText =
            typed(self.value(), &format!("{path}/texts/{text_index}"), "json")?;
        let text_record = check_card_text(&row_record, category, &mut text, |status| {
            catalog.has_status(status)
        })?;
        let mut out = ValidatedRecord::new(text_record, "status_key");
        add_card_text(&mut out.field_digests, &out.record, &text)
            .map_err(|_| invalid("input", "json"))?;
        Ok(out)
    }
}
