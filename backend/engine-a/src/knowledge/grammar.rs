use super::{Position, TemplateField, TemplateKey};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WeightSet<const N: usize> {
    pub numerators: [u32; N],
    pub denominator: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Fraction {
    pub numerator: u32,
    pub denominator: u32,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Rules {
    pub four_weights: Option<WeightSet<4>>,
    pub turn_weights: Option<WeightSet<3>>,
    pub bounds: Option<[Fraction; 3]>,
}

fn gcd(mut a: u32, mut b: u32) -> u32 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}
impl<const N: usize> WeightSet<N> {
    pub fn checked(numerators: [u32; N], denominator: u32) -> Option<Self> {
        if !(1..=1_000_000).contains(&denominator)
            || numerators.iter().map(|&n| u64::from(n)).sum::<u64>() != u64::from(denominator)
        {
            return None;
        }
        let divisor = numerators.iter().copied().fold(denominator, gcd);
        Some(Self {
            numerators: numerators.map(|n| n / divisor),
            denominator: denominator / divisor,
        })
    }
}

impl Fraction {
    fn in_score_range(self) -> Option<Self> {
        let Self {
            numerator: n,
            denominator: d,
        } = self;
        if !(1..=1_000_000).contains(&d) || n > 1_000_000 || n < d || n > 10 * d {
            return None;
        }
        let divisor = gcd(n, d);
        Some(Self {
            numerator: n / divisor,
            denominator: d / divisor,
        })
    }
    fn below(self, other: Self) -> bool {
        u64::from(self.numerator) * u64::from(other.denominator)
            < u64::from(other.numerator) * u64::from(self.denominator)
    }
}
impl Rules {
    pub fn checked_bounds([low, middle, high]: [Fraction; 3]) -> Option<[Fraction; 3]> {
        let (a, b, c) = (
            low.in_score_range()?,
            middle.in_score_range()?,
            high.in_score_range()?,
        );
        (a.below(b)
            && b.below(c)
            && a.numerator > a.denominator
            && c.numerator < 10 * c.denominator)
            .then_some([a, b, c])
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum TemplatePart {
    Literal(String),
    Field(TemplateField),
    Optional(Vec<TemplatePart>),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Template {
    pub parts: Option<Vec<TemplatePart>>,
    pub advice_target: Option<Position>,
}

impl TemplateKey {
    pub fn is_expansion(self) -> bool {
        !matches!(self, Self::Past | Self::Present | Self::Future)
    }
}

impl Template {
    pub fn parse(
        key: TemplateKey,
        text: Option<&str>,
        advice_target: Option<Position>,
    ) -> Result<Self, &'static str> {
        if advice_target.is_some()
            && (!key.is_expansion() || advice_target == Some(Position::Expansion))
        {
            return Err("advice_target");
        }
        let parts = text
            .map(|s| {
                if s.len() > 4096 || s.trim().is_empty() {
                    return Err("text");
                }
                let mut remaining = s;
                let parts = parse_parts(&mut remaining, key, false)?;
                validate_visible_parts(&parts)?;
                Ok(parts)
            })
            .transpose()?;
        Ok(Self {
            parts,
            advice_target,
        })
    }
}
fn validate_visible_parts(parts: &[TemplatePart]) -> Result<(), &'static str> {
    let always_visible = parts.iter().any(|part| match part {
        TemplatePart::Literal(text) => !text.trim().is_empty(),
        TemplatePart::Field(_) => true,
        TemplatePart::Optional(_) => false,
    });
    if !always_visible {
        return Err("text");
    }
    for field in [
        TemplateField::Advice,
        TemplateField::Verdict,
        TemplateField::Condition,
    ] {
        let occurrences = parts
            .iter()
            .flat_map(|part| match part {
                TemplatePart::Optional(parts) => parts.as_slice(),
                other => std::slice::from_ref(other),
            })
            .filter(|part| **part == TemplatePart::Field(field))
            .take(2)
            .count();
        if occurrences > 1 {
            return Err("text");
        }
    }
    Ok(())
}

fn parse_parts(
    rest: &mut &str,
    key: TemplateKey,
    optional: bool,
) -> Result<Vec<TemplatePart>, &'static str> {
    let mut parts = Vec::new();
    while !rest.is_empty() {
        if let Some(tail) = rest.strip_prefix("]]") {
            if !optional || !parts.iter().any(|p| matches!(p, TemplatePart::Field(_))) {
                return Err("text");
            }
            *rest = tail;
            return Ok(parts);
        }
        if let Some(tail) = rest.strip_prefix("[[") {
            if optional {
                return Err("text");
            }
            *rest = tail;
            parts.push(TemplatePart::Optional(parse_parts(rest, key, true)?));
        } else if let Some(tail) = rest.strip_prefix('{') {
            let (name, tail) = tail.split_once('}').ok_or("text")?;
            let field = name.parse::<TemplateField>().map_err(|_| "text")?;
            if (matches!(
                field,
                TemplateField::Condition
                    | TemplateField::PersonTrait
                    | TemplateField::Verdict
                    | TemplateField::Advice
            ) && !optional)
                || (matches!(field, TemplateField::Verdict | TemplateField::Advice)
                    && !key.is_expansion())
            {
                return Err("text");
            }
            parts.push(TemplatePart::Field(field));
            *rest = tail;
        } else if rest.starts_with('}') {
            return Err("text");
        } else {
            let stop = ["{", "}", "[[", "]]"]
                .iter()
                .filter_map(|token| rest.find(token))
                .min()
                .unwrap_or(rest.len());
            parts.push(TemplatePart::Literal(rest[..stop].to_owned()));
            *rest = &rest[stop..];
        }
    }
    if optional {
        Err("text")
    } else {
        Ok(parts)
    }
}
