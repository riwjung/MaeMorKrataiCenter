use super::support::{run, LocalSql};
use backend_client::readings::store::{
    CatalogRevision, CatalogText, PolicyAuthority, PolicyIdentity, PolicySwitch,
    PolicySwitchResult, SqlReadingStore, StoreError,
};
use backend_engine_a::knowledge::{Category, ContextKey, Intent};
use d1_local::D1Local;
use std::sync::Arc;

pub(super) fn suggestion(revision: u64, digest: Option<u8>) -> CatalogRevision {
    CatalogRevision {
        suggestion_id: "today".into(),
        text_revision: revision,
        current: digest.map(|value| CatalogText {
            text_digest: [value; 32],
            configured_pair: ContextKey {
                category: Category::Life,
                intent: Intent::Direction,
            },
        }),
    }
}

pub(super) fn switch(
    expected: Option<PolicyIdentity>,
    version: &str,
    material: &[u8],
    catalog: Vec<CatalogRevision>,
) -> PolicySwitch {
    PolicySwitch {
        expected,
        version: version.into(),
        material: material.to_vec(),
        catalog,
    }
}

pub(super) fn applied(result: PolicySwitchResult) -> PolicyIdentity {
    let PolicySwitchResult::Applied(identity) = result else {
        panic!("policy did not activate")
    };
    identity
}

#[test]
#[ignore = "needs local Wrangler and D1; run with make test-d1"]
fn policy_material_is_immutable_and_catalog_revisions_survive_rollback() {
    run(async {
        let db = Arc::new(LocalSql(D1Local::migrated("reading_store_policy")));
        let store = SqlReadingStore::new(db.clone());
        assert!(store.load_policy().await.unwrap().is_none());
        let a = applied(
            store
                .switch_policy(switch(
                    None,
                    "a",
                    b"approved-a",
                    vec![suggestion(1, Some(1))],
                ))
                .await
                .unwrap(),
        );
        assert_eq!(
            store
                .switch_policy(switch(None, "other", b"x", vec![]))
                .await
                .unwrap(),
            PolicySwitchResult::Conflict
        );
        let edited = applied(
            store
                .switch_policy(switch(
                    Some(a.clone()),
                    "b",
                    b"approved-b",
                    vec![suggestion(2, Some(2))],
                ))
                .await
                .unwrap(),
        );
        assert_eq!(
            store
                .switch_policy(switch(
                    Some(edited.clone()),
                    "a",
                    b"changed-a",
                    vec![suggestion(3, Some(1))]
                ))
                .await
                .unwrap(),
            PolicySwitchResult::Conflict
        );
        assert_eq!(
            store
                .switch_policy(switch(
                    Some(edited.clone()),
                    "a",
                    b"approved-a",
                    vec![suggestion(1, Some(1))]
                ))
                .await
                .unwrap_err(),
            StoreError::InvalidInput
        );
        let removed = applied(
            store
                .switch_policy(switch(
                    Some(edited),
                    "removed",
                    b"approved-r",
                    vec![suggestion(3, None)],
                ))
                .await
                .unwrap(),
        );
        assert_eq!(
            store
                .switch_policy(switch(Some(removed.clone()), "a", b"approved-a", vec![]))
                .await
                .unwrap_err(),
            StoreError::InvalidInput
        );
        let rollback = applied(
            store
                .switch_policy(switch(
                    Some(removed),
                    "a",
                    b"approved-a",
                    vec![suggestion(4, Some(1))],
                ))
                .await
                .unwrap(),
        );
        assert_eq!(rollback.digest, a.digest);
        assert_eq!(rollback.generation, 4);
        assert!(store.load_catalog(&a).await.unwrap().is_none());
        let same_text = applied(
            store
                .switch_policy(switch(
                    Some(rollback),
                    "review",
                    b"same reviewed text",
                    vec![suggestion(4, Some(1))],
                ))
                .await
                .unwrap(),
        );
        assert_eq!(
            store.load_policy().await.unwrap().unwrap().identity,
            same_text
        );
        assert_eq!(
            store.load_catalog(&same_text).await.unwrap().unwrap(),
            vec![suggestion(4, Some(1))]
        );
        assert_eq!(db.0.count("reading_policy_activations"), 5);
        assert_eq!(db.0.count("reading_policy_versions"), 4);
    });
}
