//! The memory adapter (host route tests) and the SQL store (production) give the same
//! result for the same request sequence.

use crate::fixtures::{base_record, launch, rules_release};
use crate::support::{block_on, owner, rid, staff, store};
use backend_admin::adapters::memory_knowledge::MemoryKnowledge;
use backend_admin::knowledge::store::KnowledgeAdminStore;
use backend_engine_a::knowledge::{Category, ConfirmGroup, ConfirmSelection};
use backend_knowledge_store::Active;
use std::collections::BTreeSet;

/// Confirms `selections` at `revision` with the shared review reference.
fn confirm(
    store: &dyn KnowledgeAdminStore,
    revision: u64,
    selections: Vec<ConfirmSelection>,
) -> String {
    format!(
        "{:?}",
        block_on(store.confirm(
            &staff(),
            &rid("r"),
            revision,
            selections,
            "session-3".to_string()
        ))
    )
}

/// One line per step: the `Debug` form of each result.
fn script(store: &dyn KnowledgeAdminStore) -> Vec<String> {
    let none = Active::NONE;
    let mut out = Vec::new();
    let mut log = |line: String| out.push(line);
    log(format!(
        "{:?}",
        block_on(store.upload(&staff(), &rid("r"), launch("r", 8, 7), None, None))
    ));
    log(format!(
        "{:?}",
        block_on(store.upload(&staff(), &rid("r"), launch("r", 8, 6), Some(9), None))
    ));
    log(format!(
        "{:?}",
        block_on(store.upload(&staff(), &rid("r"), rules_release("q", 4), Some(1), None))
    ));
    log(format!(
        "{:?}",
        block_on(store.submit(&staff(), &rid("r"), 1))
    ));
    log(confirm(
        store,
        1,
        vec![ConfirmSelection::Group(ConfirmGroup::Rules)],
    ));
    log(confirm(
        store,
        2,
        vec![ConfirmSelection::Group(ConfirmGroup::Category(
            Category::Love,
        ))],
    ));
    log(confirm(
        store,
        2,
        vec![ConfirmSelection::Record("cards/nope".to_string())],
    ));
    log(format!(
        "{:?}",
        block_on(store.publish(&owner(), &rid("r"), 2, none.clone()))
    ));
    log(format!("{:?}", block_on(store.read_release(&rid("r")))));
    let view = block_on(store.read_release(&rid("r"))).unwrap();
    let rest: BTreeSet<String> = view
        .readiness
        .issues
        .into_iter()
        .map(|issue| issue.record)
        .filter(|record| *record != base_record(3, "money"))
        .collect();
    log(confirm(
        store,
        2,
        rest.into_iter().map(ConfirmSelection::Record).collect(),
    ));
    log(format!(
        "{:?}",
        block_on(store.publish(&owner(), &rid("r"), 2, none.clone()))
    ));
    log(confirm(
        store,
        2,
        vec![ConfirmSelection::Record(base_record(3, "money"))],
    ));
    let published = block_on(store.publish(&owner(), &rid("r"), 2, none.clone()));
    log(format!("{published:?}"));
    let active = published.unwrap();
    log(format!(
        "{:?}",
        block_on(store.upload(&staff(), &rid("t"), launch("t", 8, 6), None, Some(rid("r"))))
    ));
    log(format!("{:?}", block_on(store.read_release(&rid("t")))));
    log(format!(
        "{:?}",
        block_on(store.rollback(&owner(), &rid("t"), active.clone()))
    ));
    log(format!(
        "{:?}",
        block_on(store.rollback(&owner(), &rid("r"), none.clone()))
    ));
    log(format!(
        "{:?}",
        block_on(store.delete_draft(&staff(), &rid("t"), 1))
    ));
    log(format!(
        "{:?}",
        block_on(store.delete_draft(&staff(), &rid("r"), 2))
    ));
    log(format!("{:?}", block_on(store.list_releases())));
    log(format!(
        "{:?}",
        block_on(store.read_content(&rid("r"))).map(|content| content.bytes == launch("r", 8, 7))
    ));
    out
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-knowledge-admin"]
fn memory_and_sql_stores_agree_step_by_step() {
    let sql = store("knowledge_admin_parity");
    let memory = MemoryKnowledge::default();
    let expected = script(&sql);
    let actual = script(&memory);
    assert_eq!(expected.len(), actual.len());
    for (step, (sql_line, memory_line)) in expected.iter().zip(&actual).enumerate() {
        assert_eq!(sql_line, memory_line, "step {step} differs");
    }
}
