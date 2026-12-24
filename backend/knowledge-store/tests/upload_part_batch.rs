use backend_knowledge_store::upload_parts::plan_part_append;
use backend_knowledge_store::Param;

#[test]
fn append_plan_guards_identity_expiry_state_and_order_before_changes() {
    let statements = plan_part_append("job-1", "owner-1", 1234, 2, b"data");
    assert_eq!(statements.len(), 4);
    let guard = statements[0].to_literal_sql();
    for condition in [
        "actor_user_id",
        "expires_at",
        "receiving",
        "next_part",
        "is_active",
        "role",
    ] {
        assert!(guard.contains(condition), "guard missing {condition}");
    }
    assert!(statements[1]
        .sql
        .contains("INSERT INTO knowledge_upload_parts"));
    assert!(statements[1].sql.contains("unhex(?3)"));
    assert_eq!(statements[1].params[2], Param::HexBlob(b"data".to_vec()));
    assert!(statements[2].sql.contains("next_part = next_part + 1"));
    assert!(statements[3]
        .sql
        .contains("DELETE FROM knowledge_write_guard"));
    assert!(statements
        .iter()
        .all(|stmt| stmt.max_placeholder() == stmt.params.len()));
}
