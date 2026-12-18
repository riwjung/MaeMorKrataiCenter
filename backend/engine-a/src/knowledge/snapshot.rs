use super::{
    evidence::{build_digests, text_record, FieldDigests},
    wire::*,
    *,
};
use serde_path_to_error::Segment;
use std::collections::BTreeMap;

#[derive(Clone, Debug)]
pub struct CardRow {
    score: Option<Score>,
    pub(super) texts: BTreeMap<Option<StatusKey>, CardText>,
}
impl CardRow {
    pub fn score(&self) -> Option<Score> {
        self.score
    }
    pub fn text(&self, status: Option<&StatusKey>) -> Option<&CardText> {
        self.texts.get(&status.cloned())
    }
}

#[derive(Debug)]
pub struct ReleaseSnapshot {
    pub(super) id: ReleaseId,
    canonical: Vec<u8>,
    pub(super) digests: FieldDigests,
    pub(super) cards: BTreeMap<CardKey, Option<String>>,
    pub(super) statuses: BTreeMap<StatusKey, Option<String>>,
    pub(super) contexts: BTreeMap<ContextKey, AnswerMode>,
    pub(super) rows: BTreeMap<RowKey, CardRow>,
    pub(super) templates: BTreeMap<TemplateKey, Template>,
    pub(super) verdicts: BTreeMap<(ContextKey, Level), Option<String>>,
    rules: Rules,
}
impl ReleaseSnapshot {
    pub fn id(&self) -> &ReleaseId {
        &self.id
    }
    pub fn canonical_json(&self) -> Vec<u8> {
        self.canonical.clone()
    }
    pub fn card_keys(&self) -> impl Iterator<Item = &CardKey> {
        self.cards.keys()
    }
    pub fn contexts(&self) -> impl Iterator<Item = (ContextKey, AnswerMode)> + '_ {
        self.contexts.iter().map(|(&key, &mode)| (key, mode))
    }
    pub fn status_options(&self) -> impl Iterator<Item = (&StatusKey, &str)> {
        self.statuses
            .iter()
            .filter_map(|(key, label)| Some((key, label.as_deref()?)))
    }
    pub fn card_name(&self, key: &CardKey) -> Option<&str> {
        self.cards.get(key)?.as_deref()
    }
    pub fn supports_status(&self, key: &StatusKey) -> bool {
        self.statuses.contains_key(key)
    }
    pub fn status_label(&self, key: &StatusKey) -> Option<&str> {
        self.statuses.get(key)?.as_deref()
    }
    pub fn mode_for(&self, key: ContextKey) -> Option<AnswerMode> {
        self.contexts.get(&key).copied()
    }
    pub fn effective_row(&self, card: &CardKey, key: ContextKey) -> Option<(&RowKey, &CardRow)> {
        self.rows
            .get_key_value(&RowKey::Override(card.clone(), key))
            .or_else(|| {
                self.rows
                    .get_key_value(&RowKey::Base(card.clone(), key.category))
            })
    }
    pub fn template(&self, key: TemplateKey) -> Option<&Template> {
        self.templates.get(&key)
    }
    pub fn verdict(&self, key: ContextKey, level: Level) -> Option<&str> {
        self.verdicts.get(&(key, level))?.as_deref()
    }
    pub fn rules(&self) -> &Rules {
        &self.rules
    }
}

fn invalid(record: &str, field: &str) -> Diagnostic {
    Diagnostic::new(DiagnosticCode::InvalidValue, record, field)
}
pub(super) fn text_ok(v: Option<&str>, record: &str, field: &str) -> Result<(), Diagnostic> {
    if v.is_some_and(|s| s.len() > 4096 || s.trim().is_empty()) {
        Err(invalid(record, field))
    } else {
        Ok(())
    }
}
fn insert<K: Ord, V>(
    map: &mut BTreeMap<K, V>,
    k: K,
    v: V,
    record: &str,
    field: &str,
) -> Result<(), Diagnostic> {
    if map.insert(k, v).is_some() {
        Err(Diagnostic::new(DiagnosticCode::DuplicateKey, record, field))
    } else {
        Ok(())
    }
}
pub(super) fn reference(valid: bool, record: &str, field: &str) -> Result<(), Diagnostic> {
    if valid {
        Ok(())
    } else {
        Err(Diagnostic::new(
            DiagnosticCode::InvalidReference,
            record,
            field,
        ))
    }
}
fn checked_row(
    doc: &ReleaseSnapshot,
    key: &RowKey,
    card: &CardKey,
    category: Category,
    score: Option<Score>,
    texts: &mut [CardText],
) -> Result<CardRow, Diagnostic> {
    let record = key.record();
    reference(doc.cards.contains_key(card), &record, "card_key")?;
    texts.sort_by(|a, b| a.status_key.cmp(&b.status_key));
    let mut entries = BTreeMap::new();
    for t in texts {
        let name = check_card_text(&record, category, t, |status| doc.supports_status(status))?;
        insert(
            &mut entries,
            t.status_key.clone(),
            t.clone(),
            &name,
            "status_key",
        )?;
    }
    Ok(CardRow {
        score,
        texts: entries,
    })
}

pub(super) fn check_card_text(
    row_record: &str,
    category: Category,
    text: &mut CardText,
    has_status: impl FnOnce(&StatusKey) -> bool,
) -> Result<String, Diagnostic> {
    reference(
        match &text.status_key {
            Some(status) => category == Category::Love && has_status(status),
            None => category != Category::Love,
        },
        row_record,
        "status_key",
    )?;
    let record = text_record(row_record, text.status_key.as_ref());
    for field in [&mut text.condition, &mut text.person_trait] {
        if field.as_deref() == Some("") {
            *field = None;
        }
    }
    for (field, value) in [
        ("keyword", &text.keyword),
        ("meaning", &text.meaning),
        ("condition", &text.condition),
        ("person_trait", &text.person_trait),
        ("advice", &text.advice),
    ] {
        text_ok(value.as_deref(), &record, field)?;
    }
    Ok(record)
}

pub fn parse_release_json(input: &[u8]) -> Result<ReleaseSnapshot, Vec<Diagnostic>> {
    parse(input, true).map_err(|d| vec![d])
}

/// Validate an upload that has no evidence to carry forward.
pub fn validate_release_json(input: &[u8]) -> Result<ReleaseId, Vec<Diagnostic>> {
    parse(input, false)
        .map(|snapshot| snapshot.id)
        .map_err(|d| vec![d])
}

fn parse(input: &[u8], build_artifacts: bool) -> Result<ReleaseSnapshot, Diagnostic> {
    if input.len() > 16 * 1024 * 1024 {
        return Err(invalid("input", "bytes"));
    }
    let mut de = serde_json::Deserializer::from_slice(input);
    let mut d: Document = serde_path_to_error::deserialize(&mut de)
        .map_err(|error| typed_diagnostic(error, "input".to_owned(), "json".to_owned()))?;
    de.end().map_err(|_| invalid("input", "json"))?;
    super::shape::check(input)?;
    if d.schema_version != 1 {
        return Err(invalid("input", "schema_version"));
    }
    d.cards.sort_by(|a, b| a.card_key.cmp(&b.card_key));
    d.statuses.sort_by(|a, b| a.status_key.cmp(&b.status_key));
    d.contexts.sort_by_key(|c| (c.category, c.intent));
    d.base_rows
        .sort_by(|a, b| (&a.card_key, a.category).cmp(&(&b.card_key, b.category)));
    d.overrides.sort_by(|a, b| {
        (&a.card_key, a.category, a.intent).cmp(&(&b.card_key, b.category, b.intent))
    });
    d.templates.sort_by_key(|t| t.key);
    d.verdicts.sort_by_key(|v| (v.category, v.intent, v.level));
    let mut s = ReleaseSnapshot {
        id: d.release_id.clone(),
        canonical: Vec::new(),
        digests: FieldDigests::new(),
        rules: d.rules.normalize()?,
        cards: BTreeMap::new(),
        statuses: BTreeMap::new(),
        contexts: BTreeMap::new(),
        rows: BTreeMap::new(),
        templates: BTreeMap::new(),
        verdicts: BTreeMap::new(),
    };
    for c in &d.cards {
        let r = format!("cards/{}", c.card_key);
        text_ok(c.display_name.as_deref(), &r, "display_name")?;
        insert(
            &mut s.cards,
            c.card_key.clone(),
            c.display_name.clone(),
            &r,
            "card_key",
        )?;
    }
    for t in &d.statuses {
        let r = format!("statuses/{}", t.status_key);
        text_ok(t.label.as_deref(), &r, "label")?;
        insert(
            &mut s.statuses,
            t.status_key.clone(),
            t.label.clone(),
            &r,
            "status_key",
        )?;
    }
    for c in &d.contexts {
        let k = ContextKey {
            category: c.category,
            intent: c.intent,
        };
        insert(
            &mut s.contexts,
            k,
            c.mode,
            &format!("contexts/{}/{}", k.category, k.intent),
            "intent",
        )?;
    }
    for b in &mut d.base_rows {
        let k = RowKey::Base(b.card_key.clone(), b.category);
        let row = checked_row(&s, &k, &b.card_key, b.category, b.score, &mut b.texts)?;
        let record = k.record();
        insert(&mut s.rows, k, row, &record, "card_key")?;
    }
    for b in &mut d.overrides {
        let ctx = ContextKey {
            category: b.category,
            intent: b.intent,
        };
        let k = RowKey::Override(b.card_key.clone(), ctx);
        let r = k.record();
        reference(s.mode_for(ctx).is_some(), &r, "intent")?;
        let row = checked_row(&s, &k, &b.card_key, b.category, b.score, &mut b.texts)?;
        insert(&mut s.rows, k, row, &r, "card_key")?;
    }
    for t in &d.templates {
        let r = format!("templates/{}", t.key);
        let template = Template::parse(t.key, t.text.as_deref(), t.advice_target)
            .map_err(|f| invalid(&r, f))?;
        insert(&mut s.templates, t.key, template, &r, "key")?;
    }
    for v in &d.verdicts {
        let ctx = ContextKey {
            category: v.category,
            intent: v.intent,
        };
        let r = format!("verdicts/{}/{}/{}", v.category, v.intent, v.level.get());
        reference(s.mode_for(ctx) == Some(AnswerMode::Verdict), &r, "intent")?;
        text_ok(v.text.as_deref(), &r, "text")?;
        insert(&mut s.verdicts, (ctx, v.level), v.text.clone(), &r, "level")?;
    }
    if build_artifacts {
        s.digests = build_digests(&d).map_err(|_| invalid("input", "json"))?;
        s.canonical = serde_json::to_vec(&d).map_err(|_| invalid("input", "json"))?;
    }
    Ok(s)
}

pub(super) const MEMBER_NAMES: &[&str] = &[
    "schema_version",
    "release_id",
    "cards",
    "statuses",
    "contexts",
    "rules",
    "base_rows",
    "overrides",
    "templates",
    "verdicts",
    "card_key",
    "display_name",
    "status_key",
    "label",
    "category",
    "intent",
    "mode",
    "score",
    "texts",
    "keyword",
    "meaning",
    "condition",
    "person_trait",
    "advice",
    "key",
    "text",
    "advice_target",
    "level",
    "four_weights",
    "turn_weights",
    "bounds",
    "numerators",
    "denominator",
    "numerator",
    "past",
    "present",
    "future",
    "expansion",
    "low",
    "middle",
    "high",
];

pub(super) fn typed_diagnostic(
    error: serde_path_to_error::Error<serde_json::Error>,
    mut record: String,
    mut field: String,
) -> Diagnostic {
    // Serde paths may contain hostile member names. Emit schema names and array offsets only.
    for segment in error.path().iter() {
        match segment {
            Segment::Seq { index } => {
                record.push_str(&format!("/{index}"));
                field = "json".into();
            }
            Segment::Map { key } if MEMBER_NAMES.contains(&key.as_str()) => {
                record.push('/');
                record.push_str(key);
                field = key.clone();
            }
            _ => {}
        }
    }
    let code = if error.inner().to_string().starts_with("duplicate field `") {
        DiagnosticCode::DuplicateKey
    } else {
        DiagnosticCode::InvalidValue
    };
    Diagnostic::new(code, record, field)
}
