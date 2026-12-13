use backend_knowledge_store::{Active, Param, ReleaseState, Stmt, StoreError};

#[test]
fn literals_keep_values_as_data() {
    let stmt = Stmt::new(
        "SELECT ?1, CAST(?2 AS INTEGER), ?3, ?4",
        vec![
            Param::Text("a'\0;".into()),
            Param::Int(-5),
            Param::Blob(vec![0, 255]),
            Param::Null,
        ],
    );
    assert_eq!(
        stmt.to_literal_sql(),
        "SELECT CAST(X'6127003B' AS TEXT), CAST(-5 AS INTEGER), X'00FF', NULL"
    );
    assert_eq!(stmt.max_placeholder(), 4);
}

#[test]
fn markers_inside_string_literals_and_double_digits_are_handled() {
    let params = (1..=10).map(Param::Int).collect();
    let stmt = Stmt::new("SELECT '?1', ?10, ?1 WHERE x = 'a?2'", params);
    assert_eq!(stmt.to_literal_sql(), "SELECT '?1', 10, 1 WHERE x = 'a?2'");
    assert_eq!(stmt.max_placeholder(), 10);
}

#[test]
fn a_marker_without_a_parameter_renders_null_and_bare_question_marks_stay() {
    let stmt = Stmt::new("SELECT ?2, ?", vec![Param::Int(1)]);
    assert_eq!(stmt.to_literal_sql(), "SELECT NULL, ?");
    assert_eq!(stmt.max_placeholder(), 2);
}

#[test]
fn release_states_round_trip_their_column_values() {
    for state in [
        ReleaseState::Draft,
        ReleaseState::InReview,
        ReleaseState::Published,
    ] {
        assert_eq!(ReleaseState::parse(state.as_str()), Some(state));
    }
    assert_eq!(ReleaseState::parse("Draft"), None);
    assert_eq!(Active::NONE.generation, 0);
    assert!(Active::NONE.release_id.is_none());
}

#[test]
fn store_errors_display_no_content() {
    let error = StoreError::StaleRevision { current: 4 };
    assert_eq!(error.to_string(), "release revision is not current");
}
