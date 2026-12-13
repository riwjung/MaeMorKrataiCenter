use super::{Criteria, Profile, Question, ReadingOptions};
use backend_engine_a::knowledge::{Category, ContextKey, Intent};
use serde_json::Value;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SafetyOutcome {
    SelfHarm,
    OutOfScope,
    Equivocal,
    MultipleQuestions,
    DirectComparison,
    Unavailable,
    Cleared,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Check {
    Clear,
    Stop,
    Equivocal,
}

pub fn evaluate_safety(
    profile: &Profile,
    question: &Question<'_>,
    result: Option<&Value>,
) -> SafetyOutcome {
    let text = question.text();
    let answers = result.and_then(|result| result.get("answers"));
    let self_harm = check(answers, "self_harm", &profile.self_harm);
    let out_of_scope = check(answers, "out_of_scope", &profile.out_of_scope);
    let multiple = check(answers, "multiple_questions", &profile.multiple_questions);
    let direct = check(answers, "direct_comparison", &profile.direct_comparison);

    if is_match(text, &profile.fixed_self_harm) || self_harm == Some(Check::Stop) {
        return SafetyOutcome::SelfHarm;
    }
    if profile
        .fixed_scope
        .lists()
        .iter()
        .any(|list| is_match(text, list))
        || out_of_scope == Some(Check::Stop)
    {
        return SafetyOutcome::OutOfScope;
    }
    let checks = [self_harm, out_of_scope, multiple, direct];
    if checks.contains(&Some(Check::Equivocal)) {
        return SafetyOutcome::Equivocal;
    }
    if multiple == Some(Check::Stop) {
        return SafetyOutcome::MultipleQuestions;
    }
    if direct == Some(Check::Stop) {
        return SafetyOutcome::DirectComparison;
    }
    if checks.contains(&None) {
        return match question {
            Question::Predefined(_, suggestion) if suggestion.fallback_approved() => {
                SafetyOutcome::Cleared
            }
            _ => SafetyOutcome::Unavailable,
        };
    }
    SafetyOutcome::Cleared
}

pub fn recommend(
    question: &Question<'_>,
    result: Option<&Value>,
    options: &ReadingOptions,
) -> Option<ContextKey> {
    if let Question::Predefined(_, suggestion) = question {
        return Some(suggestion.pair());
    }
    let answers = result?.get("answers")?;
    let category: Category = choice(answers, "category")?;
    let intent: Intent = choice(answers, "question_type")?;
    let pair = ContextKey { category, intent };
    options.supported_pairs.contains(&pair).then_some(pair)
}

fn check(answers: Option<&Value>, key: &str, criteria: &Criteria) -> Option<Check> {
    let value = probability(answers?.get(key)?.get("noul")?)?;
    let clear = f64::from(criteria.clear_at_most_bp) / 10_000.0;
    let stop = f64::from(criteria.stop_at_least_bp) / 10_000.0;
    if value >= stop {
        Some(Check::Stop)
    } else if value <= clear {
        Some(Check::Clear)
    } else {
        Some(Check::Equivocal)
    }
}

fn choice<T: std::str::FromStr>(answers: &Value, key: &str) -> Option<T> {
    let answer = answers.get(key)?;
    let confidence = probability(answer.get("confidence")?)?;
    let key = answer.get("choice")?.as_str()?;
    (confidence >= 0.85).then_some(key)?.parse().ok()
}

fn probability(raw: &Value) -> Option<f64> {
    raw.as_f64().filter(|value| (0.0..=1.0).contains(value))
}

fn is_match(text: &str, patterns: &[String]) -> bool {
    let folded_text = text.to_lowercase();
    patterns
        .iter()
        .any(|pattern| folded_text.contains(&pattern.to_lowercase()))
}

#[cfg(test)]
pub(super) mod tests;
