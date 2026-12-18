use super::{
    wire::{Document, WireRules},
    CardText, Category, ReleaseSnapshot, RowKey,
};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::str::FromStr;

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct FieldKey {
    pub record: String,
    pub field: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Evidence {
    pub field: FieldKey,
    pub value_digest: [u8; 32],
    pub actor_id: String,
    pub confirmed_at_unix_ms: i64,
    pub review_ref: String,
}

pub(super) type FieldDigests = BTreeMap<FieldKey, [u8; 32]>;

/// A named set of evidence records (D58). A category group holds that category's base rows
/// with their texts, overrides, contexts and verdict texts. `Rules` holds the `rules` record.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum ConfirmGroup {
    Category(Category),
    Rules,
}

impl ConfirmGroup {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Category(category) => category.as_str(),
            Self::Rules => "rules",
        }
    }
}

impl FromStr for ConfirmGroup {
    type Err = UnknownSelection;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        if name == "rules" {
            return Ok(Self::Rules);
        }
        name.parse()
            .map(Self::Category)
            .map_err(|_| UnknownSelection)
    }
}

/// One item of a confirmation request: a single evidence record or a group.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ConfirmSelection {
    Record(String),
    Group(ConfirmGroup),
}

/// The selection names no field of this release.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct UnknownSelection;

impl ReleaseSnapshot {
    pub fn field_digest(&self, field: &FieldKey) -> Option<[u8; 32]> {
        self.digests.get(field).copied()
    }

    /// Every present field the selection covers, in `FieldKey` order. A record or group with
    /// no present field is unknown. Card names, status labels and templates belong to no group.
    pub fn fields_of(
        &self,
        selection: &ConfirmSelection,
    ) -> Result<Vec<FieldKey>, UnknownSelection> {
        let fields: Vec<FieldKey> = self
            .digests
            .keys()
            .filter(|key| match selection {
                ConfirmSelection::Record(record) => key.record == *record,
                ConfirmSelection::Group(group) => group_of(&key.record) == Some(*group),
            })
            .cloned()
            .collect();
        if fields.is_empty() {
            Err(UnknownSelection)
        } else {
            Ok(fields)
        }
    }
}

fn group_of(record: &str) -> Option<ConfirmGroup> {
    let mut segments = record.split('/');
    let category = match segments.next()? {
        "rules" => return Some(ConfirmGroup::Rules),
        "base_rows" | "overrides" => segments.nth(1)?,
        "contexts" | "verdicts" => segments.next()?,
        _ => return None,
    };
    category.parse().ok().map(ConfirmGroup::Category)
}

pub(super) fn add<T: Serialize>(
    digests: &mut FieldDigests,
    record: &str,
    field: &str,
    value: Option<T>,
) -> Result<(), serde_json::Error> {
    if let Some(value) = value {
        let mut hasher = Sha256::new();
        hasher.update(b"engine-a/field/v1");
        for part in [
            record.as_bytes(),
            field.as_bytes(),
            serde_json::to_vec(&value)?.as_slice(),
        ] {
            hasher.update((part.len() as u64).to_be_bytes());
            hasher.update(part);
        }
        digests.insert(
            FieldKey {
                record: record.into(),
                field: field.into(),
            },
            hasher.finalize().into(),
        );
    }
    Ok(())
}

pub(super) fn text_record(
    row: impl std::fmt::Display,
    status: Option<&super::StatusKey>,
) -> String {
    format!(
        "{row}/texts/{}",
        status.map_or("default", super::StatusKey::as_str)
    )
}

pub(super) fn add_card_text(
    digests: &mut FieldDigests,
    record: &str,
    text: &CardText,
) -> Result<(), serde_json::Error> {
    for (field, value) in [
        ("keyword", &text.keyword),
        ("meaning", &text.meaning),
        ("condition", &text.condition),
        ("person_trait", &text.person_trait),
        ("advice", &text.advice),
    ] {
        add(digests, record, field, value.as_deref())?;
    }
    Ok(())
}

pub(super) fn add_rules(
    digests: &mut FieldDigests,
    rules: &WireRules,
) -> Result<(), serde_json::Error> {
    add(
        digests,
        "rules",
        "four_weights",
        rules.four_weights.as_ref(),
    )?;
    add(
        digests,
        "rules",
        "turn_weights",
        rules.turn_weights.as_ref(),
    )?;
    add(digests, "rules", "bounds", rules.bounds.as_ref())
}

pub(super) fn build_digests(doc: &Document) -> Result<FieldDigests, serde_json::Error> {
    use super::{ContextKey, Score};

    let mut digests = FieldDigests::new();
    for item in &doc.cards {
        add(
            &mut digests,
            &format!("cards/{}", item.card_key),
            "display_name",
            item.display_name.as_deref(),
        )?;
    }
    for item in &doc.statuses {
        add(
            &mut digests,
            &format!("statuses/{}", item.status_key),
            "label",
            item.label.as_deref(),
        )?;
    }
    for item in &doc.contexts {
        add(
            &mut digests,
            &format!("contexts/{}/{}", item.category, item.intent),
            "mode",
            Some(item.mode),
        )?;
    }
    add_rules(&mut digests, &doc.rules)?;
    let mut row = |key: RowKey, score: Option<Score>, texts: &[CardText]| {
        add(&mut digests, &key.record(), "score", score)?;
        for text in texts {
            add_card_text(
                &mut digests,
                &text_record(&key, text.status_key.as_ref()),
                text,
            )?;
        }
        Ok::<(), serde_json::Error>(())
    };
    for item in &doc.base_rows {
        row(
            RowKey::Base(item.card_key.clone(), item.category),
            item.score,
            &item.texts,
        )?;
    }
    for item in &doc.overrides {
        row(
            RowKey::Override(
                item.card_key.clone(),
                ContextKey {
                    category: item.category,
                    intent: item.intent,
                },
            ),
            item.score,
            &item.texts,
        )?;
    }
    for item in &doc.templates {
        let record = format!("templates/{}", item.key);
        add(&mut digests, &record, "text", item.text.as_deref())?;
        add(&mut digests, &record, "advice_target", item.advice_target)?;
    }
    for item in &doc.verdicts {
        add(
            &mut digests,
            &format!(
                "verdicts/{}/{}/{}",
                item.category,
                item.intent,
                item.level.get()
            ),
            "text",
            item.text.as_deref(),
        )?;
    }
    Ok(digests)
}
