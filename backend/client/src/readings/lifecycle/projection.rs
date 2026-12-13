use super::super::store::{
    BaselineRecord, ReadingCard, Selection, StageText, TraceDiagnostic, TraceRecord,
};
use super::LifecycleError;
use backend_engine_a::evaluation::{baseline, BaselineOutcome, NeedsOwner, UNAVAILABLE_ANSWER};
use backend_engine_a::knowledge::{CardKey, Position, ReleaseSnapshot};

fn card(release: &ReleaseSnapshot, card_key: CardKey, position: Position) -> ReadingCard {
    ReadingCard {
        display_name: release
            .card_name(&card_key)
            .unwrap_or(UNAVAILABLE_ANSWER)
            .into(),
        card_key,
        position,
    }
}

fn missing_trace(missing: NeedsOwner) -> TraceRecord {
    TraceRecord {
        scores: Vec::new(),
        row_keys: Vec::new(),
        role: None,
        weights: None,
        verdict: None,
        diagnostics: missing
            .diagnostics
            .into_iter()
            .map(|diagnostic| TraceDiagnostic {
                record: diagnostic.record,
                field: diagnostic.field,
            })
            .collect(),
    }
}

pub(super) fn calculate_baseline(
    release: &ReleaseSnapshot,
    selection: &Selection,
    keys: [CardKey; 3],
) -> Result<(BaselineRecord, TraceRecord), LifecycleError> {
    let cards = [
        card(release, keys[0].clone(), Position::Past),
        card(release, keys[1].clone(), Position::Present),
        card(release, keys[2].clone(), Position::Future),
    ];
    let (result, trace) =
        match baseline(release, &selection.context(), keys).map_err(|_| LifecycleError)? {
            BaselineOutcome::Ready(baseline) => (
                StageText::Ready(
                    baseline
                        .readings
                        .into_iter()
                        .map(|part| part.text)
                        .collect(),
                ),
                TraceRecord {
                    scores: baseline.scores.into(),
                    row_keys: baseline
                        .row_keys
                        .into_iter()
                        .map(|key| key.record())
                        .collect(),
                    role: None,
                    weights: None,
                    verdict: None,
                    diagnostics: Vec::new(),
                },
            ),
            BaselineOutcome::NeedsOwner(missing) => (StageText::NeedsOwner, missing_trace(missing)),
        };
    Ok((BaselineRecord { cards, result }, trace))
}

use super::super::store::{AuthorizedReading, ExpansionRecord, TraceVerdict, TraceWeights};
use backend_engine_a::evaluation::{expand, Baseline, Conclusion, FollowUpOutcome, VerdictTrace};

pub(super) fn reconstruct_baseline(
    release: &ReleaseSnapshot,
    reading: &AuthorizedReading,
) -> Result<Box<Baseline>, LifecycleError> {
    if release.id() != &reading.release_id {
        return Err(LifecycleError);
    }
    let keys = reading
        .baseline
        .cards
        .each_ref()
        .map(|card| card.card_key.clone());
    match baseline(release, &reading.selection.context(), keys).map_err(|_| LifecycleError)? {
        BaselineOutcome::Ready(baseline) => Ok(baseline),
        BaselineOutcome::NeedsOwner(_) => Err(LifecycleError),
    }
}

fn verdict_trace(verdict: &VerdictTrace) -> Result<TraceVerdict, LifecycleError> {
    Ok(TraceVerdict {
        total_numerator: i64::try_from(verdict.total.numerator).map_err(|_| LifecycleError)?,
        total_denominator: u64::try_from(verdict.total.denominator).map_err(|_| LifecycleError)?,
        rounded_hundredths: verdict.rounded_hundredths,
        level: verdict.level,
        level_before_turn: verdict.level_before_turn,
    })
}

pub(super) fn calculate_expansion(
    release: &ReleaseSnapshot,
    baseline: &Baseline,
    key: CardKey,
) -> Result<(ExpansionRecord, TraceRecord), LifecycleError> {
    let card = card(release, key.clone(), Position::Expansion);
    let (result, advice_target, trace) =
        match expand(release, baseline, key).map_err(|_| LifecycleError)? {
            FollowUpOutcome::Ready(follow_up) => {
                let result = StageText::Ready(
                    follow_up
                        .display_parts()
                        .into_iter()
                        .map(str::to_owned)
                        .collect(),
                );
                let advice_target = match &follow_up.conclusion {
                    Conclusion::Advice { target, .. } => Some(*target),
                    Conclusion::Verdict { .. } => None,
                };
                let private = follow_up.trace;
                let weights = private.verdict.as_ref().map(|verdict| TraceWeights {
                    numerators: verdict.weights.numerators.clone(),
                    denominator: verdict.weights.denominator,
                });
                (
                    result,
                    advice_target,
                    TraceRecord {
                        scores: private.scores.into(),
                        row_keys: private
                            .row_keys
                            .into_iter()
                            .map(|key| key.record())
                            .collect(),
                        role: Some(private.role),
                        weights,
                        verdict: private.verdict.as_ref().map(verdict_trace).transpose()?,
                        diagnostics: Vec::new(),
                    },
                )
            }
            FollowUpOutcome::NeedsOwner { missing, .. } => {
                (StageText::NeedsOwner, None, missing_trace(missing))
            }
        };
    Ok((
        ExpansionRecord {
            card,
            result,
            advice_target,
        },
        trace,
    ))
}
