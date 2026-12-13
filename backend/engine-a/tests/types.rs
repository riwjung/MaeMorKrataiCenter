use backend_engine_a::knowledge::*;
#[test]
fn stable_keys_and_scores_enforce_wire_limits() {
    for key in ["", "A", "a/b", "ก", &"a".repeat(65)] {
        assert!(key.parse::<CardKey>().is_err());
    }
    assert_eq!(
        "the-fool_1".parse::<CardKey>().unwrap().as_str(),
        "the-fool_1"
    );
    assert_eq!(Score::new(10).unwrap().get(), 10);
    assert_eq!(Score::new(11), None);
    assert_eq!(Level::new(0), None);
    assert_eq!(Position::Future.as_str(), "future");
    assert_eq!("turn_after".parse(), Ok(ExpansionRole::TurnAfter));
}
