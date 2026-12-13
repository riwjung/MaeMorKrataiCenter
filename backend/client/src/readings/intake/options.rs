use super::{PolicyMode, SuggestionPolicy, ValidatedPolicy};
use crate::readings::store::ActiveRelease;
use backend_engine_a::knowledge::{ContextKey, StatusKey};

pub const UNAVAILABLE_MESSAGE: &str = "ระบบอ่านไพ่ยังไม่พร้อมให้บริการ";

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReadingOptions {
    pub release_generation: u64,
    pub supported_pairs: Vec<ContextKey>,
    pub relationship_statuses: Vec<RelationshipOption>,
    pub suggestions: Vec<SuggestionOption>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RelationshipOption {
    pub key: StatusKey,
    pub label: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SuggestionOption {
    pub id: String,
    pub text: String,
    pub pair: ContextKey,
}

pub fn build_options(active: &ActiveRelease, policy: &ValidatedPolicy) -> ReadingOptions {
    reading_options(active, Some(policy))
}

pub fn reading_options(active: &ActiveRelease, policy: Option<&ValidatedPolicy>) -> ReadingOptions {
    let snapshot = &active.release.snapshot;
    let suggestions = policy
        .filter(|policy| policy.mode() != PolicyMode::Closed)
        .into_iter()
        .flat_map(ValidatedPolicy::suggestions)
        .filter(|(_, row)| snapshot.mode_for(row.pair()).is_some())
        .map(|(id, row)| SuggestionOption {
            id: id.to_owned(),
            text: row.text().to_owned(),
            pair: row.pair(),
        })
        .collect();
    ReadingOptions {
        release_generation: active.generation,
        supported_pairs: snapshot.contexts().map(|(key, _)| key).collect(),
        relationship_statuses: snapshot
            .status_options()
            .map(|(key, label)| RelationshipOption {
                key: key.clone(),
                label: label.to_owned(),
            })
            .collect(),
        suggestions,
    }
}

#[derive(Clone, Copy)]
pub enum SourceInput<'a> {
    Typed(&'a str),
    Predefined(&'a str),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InputIssue {
    ChooseSource,
    CorrectText,
    ReselectSuggestion,
    TypedDisabled,
}

pub enum Question<'a> {
    Typed(&'a str),
    Predefined(&'a str, &'a SuggestionPolicy),
}

impl Question<'_> {
    pub fn text(&self) -> &str {
        match self {
            Self::Typed(text) => text,
            Self::Predefined(_, suggestion) => suggestion.text(),
        }
    }
}

pub fn source_input<'a>(
    suggestion: Option<&'a str>,
    typed: Option<&'a str>,
) -> Result<SourceInput<'a>, InputIssue> {
    match (suggestion, typed) {
        (Some(id), None) if !id.is_empty() => Ok(SourceInput::Predefined(id)),
        (None, Some(text)) => {
            let text = text.trim();
            if text.is_empty() || text.chars().take(301).count() > 300 {
                return Err(InputIssue::CorrectText);
            }
            Ok(SourceInput::Typed(text))
        }
        _ => Err(InputIssue::ChooseSource),
    }
}

pub fn resolve<'a>(
    input: SourceInput<'a>,
    active: &ActiveRelease,
    policy: &'a ValidatedPolicy,
) -> Result<Question<'a>, InputIssue> {
    match input {
        SourceInput::Typed(text) if policy.mode() == PolicyMode::Typed => Ok(Question::Typed(text)),
        SourceInput::Typed(_) => Err(InputIssue::TypedDisabled),
        SourceInput::Predefined(id) => policy
            .suggestion(id)
            .filter(|suggestion| {
                active
                    .release
                    .snapshot
                    .mode_for(suggestion.pair())
                    .is_some()
            })
            .map(|suggestion| Question::Predefined(id, suggestion))
            .ok_or(InputIssue::ReselectSuggestion),
    }
}

#[cfg(test)]
pub(super) mod tests;
