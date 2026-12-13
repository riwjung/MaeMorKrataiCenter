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
