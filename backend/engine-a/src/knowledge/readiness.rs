use super::{evidence::text_record, *};
use std::collections::{BTreeMap, BTreeSet};

mod launch_deck;

const LAUNCH_STATUSES: &[&str] = &[
    "single",
    "crush",
    "talking",
    "complicated",
    "partnered",
    "ex_partner",
];

fn launch_contexts() -> BTreeMap<ContextKey, AnswerMode> {
    use Category::{Life, Love, Money, Work};
    use Intent::{Breakup, Clarify, Commitment, Contact, Direction, Feelings, Outcome, Reconcile};

    let mut contexts = BTreeMap::new();
    for &category in Category::ALL {
        for intent in [Direction, Clarify] {
            contexts.insert(ContextKey { category, intent }, AnswerMode::Advice);
        }
    }
    for intent in [Commitment, Breakup, Reconcile, Contact, Feelings] {
        contexts.insert(
            ContextKey {
                category: Love,
                intent,
            },
            AnswerMode::Verdict,
        );
    }
    for category in [Work, Money, Life] {
        contexts.insert(
            ContextKey {
                category,
                intent: Outcome,
            },
            AnswerMode::Verdict,
        );
    }
    contexts
}

fn launch_issues(snapshot: &ReleaseSnapshot, issues: &mut Vec<Diagnostic>) {
    for &card in launch_deck::KEYS {
        if !snapshot
            .cards
            .contains_key(&card.parse().expect("valid launch card key"))
        {
            issues.push(Diagnostic::new(
                DiagnosticCode::Missing,
                format!("cards/{card}"),
                "card_key",
            ));
        }
    }
    for card in snapshot.cards.keys() {
        if launch_deck::KEYS.binary_search(&card.as_str()).is_err() {
            issues.push(Diagnostic::new(
                DiagnosticCode::InvalidValue,
                format!("cards/{card}"),
                "card_key",
            ));
        }
    }
    for &status in LAUNCH_STATUSES {
        if !snapshot.supports_status(&status.parse().expect("valid launch status key")) {
            issues.push(Diagnostic::new(
                DiagnosticCode::Missing,
                format!("statuses/{status}"),
                "status_key",
            ));
        }
    }
    let expected = launch_contexts();
    for (context, mode) in &expected {
        let code = match snapshot.mode_for(*context) {
            Some(actual) if actual == *mode => continue,
            Some(_) => DiagnosticCode::InvalidValue,
            None => DiagnosticCode::Missing,
        };
        issues.push(Diagnostic::new(code, context_record(*context), "mode"));
    }
    for &context in snapshot.contexts.keys() {
        if !expected.contains_key(&context) {
            issues.push(Diagnostic::new(
                DiagnosticCode::InvalidValue,
                context_record(context),
                "mode",
            ));
        }
    }
}

fn context_record(key: ContextKey) -> String {
    format!("contexts/{}/{}", key.category, key.intent)
}

fn require(required: &mut BTreeSet<FieldKey>, record: &str, field: &str) {
    required.insert(FieldKey {
        record: record.into(),
        field: field.into(),
    });
}

fn require_text(required: &mut BTreeSet<FieldKey>, record: &str, mode: AnswerMode) {
    require(required, record, "keyword");
    require(required, record, "meaning");
    if mode == AnswerMode::Advice {
        require(required, record, "advice");
    }
}

fn mentions_person_trait(parts: &[TemplatePart]) -> bool {
    parts.iter().any(|part| match part {
        TemplatePart::Field(field) => *field == TemplateField::PersonTrait,
        TemplatePart::Optional(children) => mentions_person_trait(children),
        TemplatePart::Literal(_) => false,
    })
}

/// Counts and items of the publication readiness check. `complete` counts required fields
/// whose current value has valid evidence; `missing` and `unconfirmed` count the issues with
/// those codes. The release is ready when `issues` is empty.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct PublicationReport {
    pub complete: u32,
    pub missing: u32,
    pub unconfirmed: u32,
    pub issues: Vec<Diagnostic>,
}

impl PublicationReport {
    pub fn is_ready(&self) -> bool {
        self.issues.is_empty()
    }
}

pub fn publication_issues(
    snapshot: &ReleaseSnapshot,
    evidence: &[Evidence],
    first_publication: bool,
) -> Vec<Diagnostic> {
    publication_report(snapshot, evidence, first_publication).issues
}

pub fn publication_report(
    snapshot: &ReleaseSnapshot,
    evidence: &[Evidence],
    first_publication: bool,
) -> PublicationReport {
    let mut issues = Vec::new();
    let mut required = BTreeSet::new();
    if snapshot.cards.len() != 78 {
        let code = if snapshot.cards.len() < 78 {
            DiagnosticCode::Missing
        } else {
            DiagnosticCode::InvalidValue
        };
        issues.push(Diagnostic::new(code, "cards", "deck_size"));
    }
    if first_publication {
        launch_issues(snapshot, &mut issues);
    }
    let uses_love = snapshot
        .contexts
        .keys()
        .any(|key| key.category == Category::Love);
    if uses_love && snapshot.statuses.is_empty() {
        issues.push(Diagnostic::new(
            DiagnosticCode::Missing,
            "statuses",
            "status_key",
        ));
    }
    for field in ["four_weights", "turn_weights", "bounds"] {
        require(&mut required, "rules", field);
    }
    let mut renders_person_trait = false;
    for key in TemplateKey::ALL {
        let record = format!("templates/{key}");
        require(&mut required, &record, "text");
        if let Some(template) = snapshot.template(*key) {
            if template.advice_target.is_some() {
                require(&mut required, &record, "advice_target");
            }
            renders_person_trait |= template.parts.as_deref().is_some_and(mentions_person_trait);
        }
    }
    for card in snapshot.cards.keys() {
        require(&mut required, &format!("cards/{card}"), "display_name");
        for &category in Category::ALL {
            require(
                &mut required,
                &RowKey::Base(card.clone(), category).record(),
                "score",
            );
        }
    }
    for status in snapshot.statuses.keys() {
        require(&mut required, &format!("statuses/{status}"), "label");
    }
    for (&context, mode) in &snapshot.contexts {
        let record = context_record(context);
        require(&mut required, &record, "mode");
        if *mode == AnswerMode::Verdict {
            for level in 1..=4 {
                require(
                    &mut required,
                    &format!("verdicts/{}/{}/{level}", context.category, context.intent),
                    "text",
                );
            }
        }
        for card in snapshot.cards.keys() {
            let selected = snapshot.effective_row(card, context);
            let base_key = RowKey::Base(card.clone(), context.category);
            let key = selected.map_or(&base_key, |(key, _)| key);
            require(&mut required, &key.record(), "score");

            let texts = selected.map(|(_, row)| &row.texts);
            // Report the first entirely missing variant for this row. Rechecking after
            // each correction finds the rest without expanding arbitrary draft statuses
            // into a deck-sized cross product of missing diagnostics.
            if context.category == Category::Love {
                if texts.map_or(0, BTreeMap::len) < snapshot.statuses.len() {
                    if let Some(status) = snapshot.statuses.keys().find(|&status| {
                        texts.is_none_or(|texts| !texts.contains_key(&Some(status.clone())))
                    }) {
                        require_text(&mut required, &text_record(key, Some(status)), *mode);
                    }
                }
            } else if texts.is_none_or(BTreeMap::is_empty) {
                require_text(&mut required, &text_record(key, None), *mode);
            }
            for (status, text) in texts.into_iter().flatten() {
                let record = text_record(key, status.as_ref());
                require_text(&mut required, &record, *mode);
                // Every selected card can be the expansion, whose advice and turn
                // condition can be included independently of the template.
                for (field, rendered) in [
                    ("advice", text.advice.is_some()),
                    ("condition", text.condition.is_some()),
                    (
                        "person_trait",
                        renders_person_trait && text.person_trait.is_some(),
                    ),
                ] {
                    if rendered {
                        require(&mut required, &record, field);
                    }
                }
            }
        }
    }
    let confirmed: BTreeSet<_> = evidence
        .iter()
        .filter(|e| {
            !e.actor_id.trim().is_empty()
                && !e.review_ref.trim().is_empty()
                && e.review_ref.len() <= 128
                && snapshot.field_digest(&e.field) == Some(e.value_digest)
        })
        .map(|e| &e.field)
        .collect();
    let mut complete: u32 = 0;
    for field in required {
        let code = if snapshot.field_digest(&field).is_none() {
            DiagnosticCode::Missing
        } else if confirmed.contains(&field) {
            complete = complete.saturating_add(1);
            continue;
        } else {
            DiagnosticCode::Unconfirmed
        };
        issues.push(Diagnostic::new(code, field.record, field.field));
    }
    issues.sort_unstable();
    issues.dedup();
    let count = |code: DiagnosticCode| {
        u32::try_from(issues.iter().filter(|issue| issue.code == code).count()).unwrap_or(u32::MAX)
    };
    PublicationReport {
        complete,
        missing: count(DiagnosticCode::Missing),
        unconfirmed: count(DiagnosticCode::Unconfirmed),
        issues,
    }
}
