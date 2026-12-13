use crate::knowledge::{
    AnswerMode, CardKey, CardText, Category, Diagnostic, DiagnosticCode, Position, ReadingContext,
    ReleaseId, ReleaseSnapshot, RowKey, Score, TemplateField, TemplateKey, TemplatePart,
};

pub const UNAVAILABLE_ANSWER: &str = "ข้อมูลสำหรับคำอ่านนี้ยังไม่พร้อม";

#[derive(Debug, PartialEq, Eq)]
pub enum InputError {
    DisabledContext,
    InvalidStatus,
    ReleaseMismatch,
}

#[derive(Debug, Clone)]
pub struct PositionReading {
    pub position: Position,
    pub card_key: CardKey,
    pub text: String,
}

#[derive(Debug, Clone)]
pub struct Baseline {
    pub release_id: ReleaseId,
    pub context: ReadingContext,
    pub cards: [CardKey; 3],
    pub readings: [PositionReading; 3],
    pub scores: [Score; 3],
    pub row_keys: [RowKey; 3],
}

#[derive(Debug)]
pub struct NeedsOwner {
    pub release_id: ReleaseId,
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Debug)]
pub enum BaselineOutcome {
    Ready(Box<Baseline>),
    NeedsOwner(NeedsOwner),
}

fn missing(record: String, field: &str) -> Diagnostic {
    Diagnostic {
        code: DiagnosticCode::Missing,
        record,
        field: field.into(),
    }
}

fn mode(release: &ReleaseSnapshot, context: &ReadingContext) -> Result<AnswerMode, InputError> {
    let mode = release
        .mode_for(context.key)
        .ok_or(InputError::DisabledContext)?;
    match (&context.status, context.key.category) {
        (Some(key), Category::Love) if release.supports_status(key) => Ok(mode),
        (None, category) if category != Category::Love => Ok(mode),
        _ => Err(InputError::InvalidStatus),
    }
}

struct Selected<'a> {
    key: &'a RowKey,
    score: Score,
    text: &'a CardText,
    name: &'a str,
}

fn selected<'a>(
    release: &'a ReleaseSnapshot,
    context: &ReadingContext,
    card: &CardKey,
    require_action: bool,
) -> Result<Selected<'a>, Vec<Diagnostic>> {
    let Some((key, row)) = release.effective_row(card, context.key) else {
        return Err(vec![missing(
            format!("base_rows/{card}/{}", context.key.category),
            "score",
        )]);
    };
    let record = key.record();
    let variant = format!(
        "{record}/texts/{}",
        context.status.as_ref().map_or("default", |s| s.as_str())
    );
    let mut issues = Vec::new();
    let name = release.card_name(card);
    if name.is_none() {
        issues.push(missing(format!("cards/{card}"), "display_name"));
    }
    let score = row.score();
    if score.is_none() {
        issues.push(missing(record, "score"));
    }
    let text = row.text(context.status.as_ref());
    for (field, value) in [
        ("keyword", text.and_then(|t| t.keyword.as_deref())),
        ("meaning", text.and_then(|t| t.meaning.as_deref())),
    ] {
        if value.is_none() {
            issues.push(missing(variant.clone(), field));
        }
    }
    if require_action && text.and_then(|t| t.advice.as_deref()).is_none() {
        issues.push(missing(variant, "advice"));
    }
    match (name, score, text) {
        (Some(name), Some(score), Some(text)) if issues.is_empty() => Ok(Selected {
            key,
            score,
            text,
            name,
        }),
        _ => Err(issues),
    }
}

#[derive(Default)]
struct Rendered {
    text: String,
    has_action: bool,
    has_verdict: bool,
    has_condition: bool,
}

impl Rendered {
    fn append(&mut self, phrase: Self) {
        self.text.push_str(&phrase.text);
        self.has_action |= phrase.has_action;
        self.has_verdict |= phrase.has_verdict;
        self.has_condition |= phrase.has_condition;
    }
}

impl Selected<'_> {
    fn render(
        &self,
        release: &ReleaseSnapshot,
        key: TemplateKey,
        verdict: Option<&str>,
        inline_action: bool,
    ) -> Result<Rendered, Diagnostic> {
        let parts = release
            .template(key)
            .and_then(|t| t.parts.as_deref())
            .ok_or_else(|| missing(format!("templates/{key}"), "text"))?;
        let mut text = Rendered::default();
        for part in parts {
            match part {
                TemplatePart::Optional(group) => {
                    let mut phrase = Rendered {
                        has_action: text.has_action,
                        has_verdict: text.has_verdict,
                        has_condition: text.has_condition,
                        ..Rendered::default()
                    };
                    if group
                        .iter()
                        .all(|part| self.append(&mut phrase, part, verdict, inline_action))
                    {
                        text.append(phrase);
                    }
                }
                part => {
                    self.append(&mut text, part, verdict, inline_action);
                }
            }
        }
        if key == TemplateKey::TurnAfter && !text.has_condition {
            if let Some(condition) = self.text.condition.as_deref() {
                if !text.text.is_empty() {
                    text.text.push(' ');
                }
                text.text.push_str(condition);
            }
        }
        if text.text.trim().is_empty() {
            return Err(missing(format!("templates/{key}"), "text"));
        }
        Ok(text)
    }

    fn append(
        &self,
        output: &mut Rendered,
        part: &TemplatePart,
        verdict: Option<&str>,
        inline_action: bool,
    ) -> bool {
        let value = match part {
            TemplatePart::Literal(s) => Some(s.as_str()),
            TemplatePart::Field(field) => match field {
                TemplateField::Card => Some(self.name),
                TemplateField::Keyword => self.text.keyword.as_deref(),
                TemplateField::Meaning => self.text.meaning.as_deref(),
                TemplateField::Condition => self.text.condition.as_deref(),
                TemplateField::PersonTrait => self.text.person_trait.as_deref(),
                TemplateField::Advice if inline_action => self.text.advice.as_deref(),
                TemplateField::Advice => None,
                TemplateField::Verdict => verdict,
            },
            TemplatePart::Optional(_) => None,
        };
        if let Some(value) = value {
            // Each chosen field is rendered once. An omitted phrase discards its flags.
            let flag = match part {
                TemplatePart::Field(TemplateField::Advice) => &mut output.has_action,
                TemplatePart::Field(TemplateField::Verdict) => &mut output.has_verdict,
                TemplatePart::Field(TemplateField::Condition) => &mut output.has_condition,
                _ => {
                    output.text.push_str(value);
                    return true;
                }
            };
            if !*flag {
                output.text.push_str(value);
                *flag = true;
            }
            true
        } else {
            false
        }
    }
}

pub fn baseline(
    release: &ReleaseSnapshot,
    context: &ReadingContext,
    cards: [CardKey; 3],
) -> Result<BaselineOutcome, InputError> {
    let answer = mode(release, context)?;
    let positions = [
        (Position::Past, TemplateKey::Past),
        (Position::Present, TemplateKey::Present),
        (Position::Future, TemplateKey::Future),
    ];
    let mut rows = Vec::new();
    let mut diagnostics = Vec::new();
    for (card, (position, key)) in cards.iter().zip(positions) {
        match selected(release, context, card, answer == AnswerMode::Advice) {
            Ok(row) => match row.render(release, key, None, false) {
                Ok(text) => rows.push((
                    PositionReading {
                        position,
                        card_key: card.clone(),
                        text: text.text,
                    },
                    row.score,
                    row.key.clone(),
                )),
                Err(issue) => diagnostics.push(issue),
            },
            Err(issues) => diagnostics.extend(issues),
        }
    }
    if !diagnostics.is_empty() {
        return Ok(BaselineOutcome::NeedsOwner(NeedsOwner {
            release_id: release.id().clone(),
            diagnostics,
        }));
    }
    let rows: [(_, _, _); 3] = rows.try_into().expect("three complete baseline positions");
    let [(past, p, pk), (present, q, qk), (future, r, rk)] = rows;
    Ok(BaselineOutcome::Ready(Box::new(Baseline {
        release_id: release.id().clone(),
        context: context.clone(),
        cards,
        readings: [past, present, future],
        scores: [p, q, r],
        row_keys: [pk, qk, rk],
    })))
}

mod numerical;
use crate::knowledge::ExpansionRole;
pub use numerical::{AppliedWeights, ExactTotal, VerdictTrace};

#[derive(Debug, Clone)]
pub struct Trace {
    pub release_id: ReleaseId,
    pub scores: [Score; 4],
    pub row_keys: [RowKey; 4],
    pub role: ExpansionRole,
    pub verdict: Option<VerdictTrace>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Conclusion {
    Verdict {
        text: String,
        advice: Option<String>,
    },
    Advice {
        action: String,
        target: Position,
    },
}

#[derive(Debug, Clone)]
pub struct FollowUp {
    pub baseline: Baseline,
    pub expansion: PositionReading,
    pub role: ExpansionRole,
    pub conclusion: Conclusion,
    pub trace: Trace,
    rendered_action: bool,
    rendered_verdict: bool,
}

impl FollowUp {
    pub fn display_parts(&self) -> Vec<&str> {
        let mut parts = Vec::with_capacity(3);
        match &self.conclusion {
            Conclusion::Verdict { text, advice } => {
                if self.role == ExpansionRole::TurnAfter {
                    parts.extend([text.as_str(), self.expansion.text.as_str()]);
                } else {
                    parts.push(self.expansion.text.as_str());
                    if !self.rendered_verdict {
                        parts.push(text);
                    }
                }
                if !self.rendered_action {
                    parts.extend(advice.as_deref());
                }
            }
            Conclusion::Advice { action, .. } => {
                parts.push(self.expansion.text.as_str());
                parts.push(action);
            }
        }
        parts
    }
}

#[derive(Debug)]
pub enum FollowUpOutcome {
    Ready(Box<FollowUp>),
    NeedsOwner {
        baseline: Box<Baseline>,
        missing: NeedsOwner,
    },
}

pub fn expand(
    release: &ReleaseSnapshot,
    baseline: &Baseline,
    card: CardKey,
) -> Result<FollowUpOutcome, InputError> {
    if release.id() != &baseline.release_id {
        return Err(InputError::ReleaseMismatch);
    }
    let answer = mode(release, &baseline.context)?;
    let unavailable = |diagnostics| FollowUpOutcome::NeedsOwner {
        baseline: Box::new(baseline.clone()),
        missing: NeedsOwner {
            release_id: release.id().clone(),
            diagnostics,
        },
    };
    let row = match selected(
        release,
        &baseline.context,
        &card,
        answer == AnswerMode::Advice,
    ) {
        Ok(row) => row,
        Err(issues) => return Ok(unavailable(issues)),
    };
    let [p, q, r] = baseline.scores;
    let scores = [p, q, r, row.score];
    let role = numerical::role(r, row.score);
    let key = match role {
        ExpansionRole::Amplify => TemplateKey::Amplify,
        ExpansionRole::Confirm => TemplateKey::Confirm,
        ExpansionRole::Cap => TemplateKey::Cap,
        ExpansionRole::TurnAfter => TemplateKey::TurnAfter,
    };
    let verdict = match numerical::verdict(release.rules(), answer, scores, role) {
        Ok(trace) => trace,
        Err(issue) => return Ok(unavailable(vec![issue])),
    };
    let context = baseline.context.key;
    let conclusion = match &verdict {
        Some(trace) => {
            let Some(text) = release.verdict(context, trace.level) else {
                return Ok(unavailable(vec![missing(
                    format!(
                        "verdicts/{}/{}/{}",
                        context.category,
                        context.intent,
                        trace.level.get()
                    ),
                    "text",
                )]));
            };
            Conclusion::Verdict {
                text: text.into(),
                advice: row.text.advice.clone(),
            }
        }
        None => Conclusion::Advice {
            action: row.text.advice.clone().expect("selected action"),
            target: release
                .template(key)
                .and_then(|t| t.advice_target)
                .unwrap_or(Position::Future),
        },
    };
    let wording = match &conclusion {
        Conclusion::Verdict { text, .. } if role != ExpansionRole::TurnAfter => Some(text.as_str()),
        Conclusion::Verdict { .. } => None,
        Conclusion::Advice { .. } => None,
    };
    let text = match row.render(release, key, wording, answer == AnswerMode::Verdict) {
        Ok(text) => text,
        Err(issue) => return Ok(unavailable(vec![issue])),
    };
    let [pk, qk, rk] = baseline.row_keys.clone();
    Ok(FollowUpOutcome::Ready(Box::new(FollowUp {
        baseline: baseline.clone(),
        expansion: PositionReading {
            position: Position::Expansion,
            card_key: card,
            text: text.text,
        },
        role,
        conclusion,
        rendered_action: text.has_action,
        rendered_verdict: text.has_verdict,
        trace: Trace {
            release_id: release.id().clone(),
            scores,
            row_keys: [pk, qk, rk, row.key.clone()],
            role,
            verdict,
        },
    })))
}

#[cfg(test)]
mod parity;
