use super::{missing, Diagnostic};
use crate::knowledge::{AnswerMode, ExpansionRole, Fraction, Level, Rules, Score, WeightSet};
use std::cmp::Ordering;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppliedWeights {
    pub numerators: Vec<u32>,
    pub denominator: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExactTotal {
    pub numerator: i128,
    pub denominator: i128,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerdictTrace {
    pub weights: AppliedWeights,
    pub total: ExactTotal,
    pub rounded_hundredths: u16,
    pub level: Level,
    pub level_before_turn: Option<Level>,
}

pub(super) fn role(future: Score, expansion: Score) -> ExpansionRole {
    let future = i16::from(future.get());
    let expansion = i16::from(expansion.get());
    if (future - 5) * (expansion - 5) < 0 {
        return ExpansionRole::TurnAfter;
    }
    match expansion - future {
        2.. => ExpansionRole::Amplify,
        ..=-2 => ExpansionRole::Cap,
        _ => ExpansionRole::Confirm,
    }
}

fn total<const N: usize>(
    scores: [Score; N],
    weights: &WeightSet<N>,
) -> (ExactTotal, AppliedWeights) {
    let numerator = scores
        .iter()
        .zip(weights.numerators)
        .map(|(s, n)| i128::from(s.get()) * i128::from(n))
        .sum();
    (
        ExactTotal {
            numerator,
            denominator: weights.denominator.into(),
        },
        AppliedWeights {
            numerators: weights.numerators.to_vec(),
            denominator: weights.denominator,
        },
    )
}

pub(super) fn verdict(
    rules: &Rules,
    mode: AnswerMode,
    scores: [Score; 4],
    role: ExpansionRole,
) -> Result<Option<VerdictTrace>, Diagnostic> {
    if mode == AnswerMode::Advice {
        return Ok(None);
    }
    let need = |field| missing("rules".into(), field);
    let bounds = rules.bounds.as_ref().ok_or_else(|| need("bounds"))?;
    let turn = role == ExpansionRole::TurnAfter;
    let (total, weights) = if turn {
        let [p, q, r, _] = scores;
        total(
            [p, q, r],
            rules
                .turn_weights
                .as_ref()
                .ok_or_else(|| need("turn_weights"))?,
        )
    } else {
        total(
            scores,
            rules
                .four_weights
                .as_ref()
                .ok_or_else(|| need("four_weights"))?,
        )
    };
    let compare = |bound: &Fraction| {
        let left = total
            .numerator
            .checked_mul(i128::from(bound.denominator))
            .expect("validated fraction");
        let right = total
            .denominator
            .checked_mul(i128::from(bound.numerator))
            .expect("validated fraction");
        left.cmp(&right)
    };
    let base: u8 = if compare(&bounds[0]) == Ordering::Less {
        1
    } else if compare(&bounds[1]) == Ordering::Less {
        2
    } else if compare(&bounds[2]) != Ordering::Greater {
        3
    } else {
        4
    };
    let adjusted = if role == ExpansionRole::Amplify {
        (base + 1).min(4)
    } else {
        base
    };
    let level = Level::new(adjusted).expect("four-level ladder");
    let rounded = (200 * total.numerator + total.denominator) / (2 * total.denominator);
    Ok(Some(VerdictTrace {
        total,
        weights,
        rounded_hundredths: rounded.try_into().expect("score at most ten"),
        level,
        level_before_turn: turn.then_some(level),
    }))
}
