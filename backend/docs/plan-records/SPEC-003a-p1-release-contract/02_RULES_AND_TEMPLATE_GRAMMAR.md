---
model: sonnet
effort: medium
reason: "This task adds exact rational validation and parses the versioned template grammar."
---

# Task 02 · Exact rules and template grammar

Read [00_OVERVIEW.md](00_OVERVIEW.md) first. Apply the steps in order from the backend workspace root.

## Objective

Validate and reduce B and A weight sets and the ordered ladder bounds. Validate template syntax, placeholders and advice targets before evaluation.

## Harness

Use the crate and Cargo harness from Task 01.

## Tests

Write `engine-a/tests/grammar.rs`.

````rust
use backend_engine_a::knowledge::*;
#[test]
fn scenario_4_weight_sets_normalize_b_and_equal_thirds() {
    let four = WeightSet::checked([10, 20, 30, 40], 100).unwrap();
    assert_eq!((four.numerators, four.denominator), ([1, 2, 3, 4], 10));
    assert_eq!(
        WeightSet::checked([20, 30, 50], 100).unwrap().numerators,
        [2, 3, 5]
    );
    assert_eq!(WeightSet::checked([9, 9, 9], 27).unwrap().denominator, 3);
    for d in [0, 1, 1_000_001] {
        assert!(WeightSet::checked([u32::MAX, 4, 5], d).is_none());
    }
    let bound = |n, d| Fraction {
        numerator: n,
        denominator: d,
    };
    assert_eq!(
        Rules::checked_bounds([bound(8, 2), bound(11, 2), bound(7, 1)]).unwrap()[0],
        bound(4, 1)
    );
    for triple in [
        [bound(0, 1), bound(2, 1), bound(7, 1)],
        [bound(4, 1), bound(8, 2), bound(7, 1)],
        [bound(4, 1), bound(11, 2), bound(7, 0)],
    ] {
        assert!(Rules::checked_bounds(triple).is_none());
    }
}
#[test]
fn scenario_47_templates_check_targets_placeholders_and_optional_groups() {
    use TemplateKey::*;
    assert!(Template::parse(
        Confirm,
        Some("{card}[[ — {condition}]]"),
        Some(Position::Past)
    )
    .is_ok());
    assert!(Template::parse(Amplify, None, Some(Position::Expansion)).is_err());
    assert!(Template::parse(Present, None, Some(Position::Past)).is_err());
    for s in [
        "{unknown}",
        "[[ [[{keyword}]] ]]",
        "[[{keyword}",
        "{condition}",
        "{keyword}}",
        "[[{advice}]]",
    ] {
        assert!(Template::parse(Future, Some(s), None).is_err());
    }
    assert!(Template::parse(TurnAfter, Some("[[{condition}]]"), None).is_err());
    assert!(Template::parse(Confirm, Some("{card}[[ A {advice}]][[ B {advice}]]"), None).is_err());
}
````

## Red

```sh
cargo test --locked -p backend-engine-a --test grammar
```

Compilation exits 101 with E0422/E0433 for the absent `Fraction`, `WeightSet`, `Rules` and `Template`. Record this before registering the grammar module.

## Implementation

Replace `engine-a/src/knowledge.rs`.

````rust
mod types;
pub use types::*;
mod grammar;
pub use grammar::*;
````

Write `engine-a/src/knowledge/grammar.rs`.

````rust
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
````

## Green

```sh
cargo test --locked -p backend-engine-a --test grammar
cargo test --locked -p backend-engine-a
```

The selected integration test reports 2 passed. The crate reports 3 passing integration tests in total.

```sh
cargo fmt --all --check
cargo clippy --locked -p backend-engine-a --all-targets -- -D warnings
cargo clippy --locked -p backend-engine-a --target wasm32-unknown-unknown -- -D warnings
```

All three checks exit 0.
