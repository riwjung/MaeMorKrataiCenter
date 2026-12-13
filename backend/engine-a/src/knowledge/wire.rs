use super::*;
use serde::{Deserialize, Serialize};
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CardText {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) status_key: Option<StatusKey>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub keyword: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub meaning: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub condition: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub person_trait: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub advice: Option<String>,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Card {
    pub(super) card_key: CardKey,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) display_name: Option<String>,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Status {
    pub(super) status_key: StatusKey,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) label: Option<String>,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Context {
    pub(super) category: Category,
    pub(super) intent: Intent,
    pub(super) mode: AnswerMode,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Base {
    pub(super) card_key: CardKey,
    pub(super) category: Category,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) score: Option<Score>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(super) texts: Vec<CardText>,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Override {
    pub(super) card_key: CardKey,
    pub(super) category: Category,
    pub(super) intent: Intent,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) score: Option<Score>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(super) texts: Vec<CardText>,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct TemplateRecord {
    pub(super) key: TemplateKey,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) advice_target: Option<Position>,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Verdict {
    pub(super) category: Category,
    pub(super) intent: Intent,
    pub(super) level: Level,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) text: Option<String>,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Numerators {
    pub(super) past: u32,
    pub(super) present: u32,
    pub(super) future: u32,
    #[serde(
        skip_serializing_if = "Option::is_none",
        default,
        deserialize_with = "some_number"
    )]
    pub(super) expansion: Option<u32>,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Weights {
    pub(super) numerators: Numerators,
    pub(super) denominator: u32,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Bounds {
    pub(super) low: Fraction,
    pub(super) middle: Fraction,
    pub(super) high: Fraction,
}
#[derive(Clone, Debug, Deserialize, Serialize, Default)]
#[serde(deny_unknown_fields)]
pub(super) struct WireRules {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) four_weights: Option<Weights>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) turn_weights: Option<Weights>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) bounds: Option<Bounds>,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Document {
    pub(super) schema_version: u8,
    pub(super) release_id: ReleaseId,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(super) cards: Vec<Card>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(super) statuses: Vec<Status>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(super) contexts: Vec<Context>,
    #[serde(default, skip_serializing_if = "WireRules::empty")]
    pub(super) rules: WireRules,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(super) base_rows: Vec<Base>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(super) overrides: Vec<Override>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(super) templates: Vec<TemplateRecord>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(super) verdicts: Vec<Verdict>,
}

fn some_number<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<u32>, D::Error> {
    u32::deserialize(d).map(Some)
}
impl WireRules {
    fn empty(&self) -> bool {
        self.four_weights.is_none() && self.turn_weights.is_none() && self.bounds.is_none()
    }
    pub(super) fn normalize(&mut self) -> Result<Rules, Diagnostic> {
        let bad = |field| Diagnostic::new(DiagnosticCode::InvalidValue, "rules", field);
        let mut rules = Rules::default();
        if let Some(w) = &mut self.four_weights {
            let n = &mut w.numerators;
            let result = WeightSet::checked(
                [
                    n.past,
                    n.present,
                    n.future,
                    n.expansion.ok_or_else(|| bad("four_weights"))?,
                ],
                w.denominator,
            )
            .ok_or_else(|| bad("four_weights"))?;
            let [past, present, future, expansion] = result.numerators;
            *n = Numerators {
                past,
                present,
                future,
                expansion: Some(expansion),
            };
            w.denominator = result.denominator;
            rules.four_weights = Some(result);
        }
        if let Some(w) = &mut self.turn_weights {
            let n = &mut w.numerators;
            if n.expansion.is_some() {
                return Err(bad("turn_weights"));
            }
            let result = WeightSet::checked([n.past, n.present, n.future], w.denominator)
                .ok_or_else(|| bad("turn_weights"))?;
            [n.past, n.present, n.future] = result.numerators;
            w.denominator = result.denominator;
            rules.turn_weights = Some(result);
        }
        if let Some(b) = &mut self.bounds {
            let result =
                Rules::checked_bounds([b.low, b.middle, b.high]).ok_or_else(|| bad("bounds"))?;
            [b.low, b.middle, b.high] = result;
            rules.bounds = Some(result);
        }
        Ok(rules)
    }
}
