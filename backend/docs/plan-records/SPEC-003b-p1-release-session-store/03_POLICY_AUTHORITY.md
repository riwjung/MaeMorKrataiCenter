---
model: sonnet
effort: medium
reason: "Preserve version immutability and ABA protection across concurrent activation."
---

# Persist policy identity and catalog history

Read [00_OVERVIEW.md](00_OVERVIEW.md) first. Run from `backend/` after Task 02. Follow its [patch instructions](00_OVERVIEW.md#applying-patches).

## Harness

Reuse the local D1 SQL adapter from Task 02. Synthetic material and entry digests exercise only persistence.

## Tests

```diff
diff --git a/client/tests/d1_readings_store.rs b/client/tests/d1_readings_store.rs
index f14cc67..268a007 100644
--- a/client/tests/d1_readings_store.rs
+++ b/client/tests/d1_readings_store.rs
@@ -26,6 +26,8 @@ fn upgrade_0004_preserves_0003_and_has_no_default_authority() {
     assert_eq!(db.count("reading_stage_parts"), 0);
 }
 
+#[path = "d1_readings_store/policy.rs"]
+mod policy;
 #[path = "d1_readings_store/release.rs"]
 mod release;
 #[path = "d1_readings_store/support.rs"]
diff --git a/client/tests/d1_readings_store/policy.rs b/client/tests/d1_readings_store/policy.rs
new file mode 100644
index 0000000..48fcbab
--- /dev/null
+++ b/client/tests/d1_readings_store/policy.rs
@@ -0,0 +1,159 @@
+use super::support::{run, LocalSql};
+use backend_client::readings::store::{
+    CatalogRevision, CatalogText, PolicyAuthority, PolicyIdentity, PolicySwitch,
+    PolicySwitchResult, SqlReadingStore, StoreError,
+};
+use backend_engine_a::knowledge::{Category, ContextKey, Intent};
+use d1_local::D1Local;
+use std::sync::Arc;
+
+pub(super) fn suggestion(revision: u64, digest: Option<u8>) -> CatalogRevision {
+    CatalogRevision {
+        suggestion_id: "today".into(),
+        text_revision: revision,
+        current: digest.map(|value| CatalogText {
+            text_digest: [value; 32],
+            configured_pair: ContextKey {
+                category: Category::Life,
+                intent: Intent::Direction,
+            },
+        }),
+    }
+}
+
+pub(super) fn switch(
+    expected: Option<PolicyIdentity>,
+    version: &str,
+    material: &[u8],
+    catalog: Vec<CatalogRevision>,
+) -> PolicySwitch {
+    PolicySwitch {
+        expected,
+        version: version.into(),
+        material: material.to_vec(),
+        catalog,
+    }
+}
+
+pub(super) fn applied(result: PolicySwitchResult) -> PolicyIdentity {
+    let PolicySwitchResult::Applied(identity) = result else {
+        panic!("policy did not activate")
+    };
+    identity
+}
+
+#[test]
+#[ignore = "needs local Wrangler and D1; run with make test-d1"]
+fn policy_material_is_immutable_and_catalog_revisions_survive_rollback() {
+    run(async {
+        let db = Arc::new(LocalSql(D1Local::migrated("reading_store_policy")));
+        let store = SqlReadingStore::new(db.clone());
+        assert!(store.load_policy().await.unwrap().is_none());
+        let a = applied(
+            store
+                .switch_policy(switch(
+                    None,
+                    "a",
+                    b"approved-a",
+                    vec![suggestion(1, Some(1))],
+                ))
+                .await
+                .unwrap(),
+        );
+        assert_eq!(
+            store
+                .switch_policy(switch(None, "other", b"x", vec![]))
+                .await
+                .unwrap(),
+            PolicySwitchResult::Conflict
+        );
+        let edited = applied(
+            store
+                .switch_policy(switch(
+                    Some(a.clone()),
+                    "b",
+                    b"approved-b",
+                    vec![suggestion(2, Some(2))],
+                ))
+                .await
+                .unwrap(),
+        );
+        assert_eq!(
+            store
+                .switch_policy(switch(
+                    Some(edited.clone()),
+                    "a",
+                    b"changed-a",
+                    vec![suggestion(3, Some(1))]
+                ))
+                .await
+                .unwrap(),
+            PolicySwitchResult::Conflict
+        );
+        assert_eq!(
+            store
+                .switch_policy(switch(
+                    Some(edited.clone()),
+                    "a",
+                    b"approved-a",
+                    vec![suggestion(1, Some(1))]
+                ))
+                .await
+                .unwrap_err(),
+            StoreError::InvalidInput
+        );
+        let removed = applied(
+            store
+                .switch_policy(switch(
+                    Some(edited),
+                    "removed",
+                    b"approved-r",
+                    vec![suggestion(3, None)],
+                ))
+                .await
+                .unwrap(),
+        );
+        assert_eq!(
+            store
+                .switch_policy(switch(Some(removed.clone()), "a", b"approved-a", vec![]))
+                .await
+                .unwrap_err(),
+            StoreError::InvalidInput
+        );
+        let rollback = applied(
+            store
+                .switch_policy(switch(
+                    Some(removed),
+                    "a",
+                    b"approved-a",
+                    vec![suggestion(4, Some(1))],
+                ))
+                .await
+                .unwrap(),
+        );
+        assert_eq!(rollback.digest, a.digest);
+        assert_eq!(rollback.generation, 4);
+        assert!(store.load_catalog(&a).await.unwrap().is_none());
+        let same_text = applied(
+            store
+                .switch_policy(switch(
+                    Some(rollback),
+                    "review",
+                    b"same reviewed text",
+                    vec![suggestion(4, Some(1))],
+                ))
+                .await
+                .unwrap(),
+        );
+        assert_eq!(
+            store.load_policy().await.unwrap().unwrap().identity,
+            same_text
+        );
+        assert_eq!(
+            store.load_catalog(&same_text).await.unwrap().unwrap(),
+            vec![suggestion(4, Some(1))]
+        );
+        assert_eq!(db.0.count("reading_policy_activations"), 5);
+        assert_eq!(db.0.count("reading_policy_versions"), 4);
+    });
+}
```

## Red

```sh
cargo test --locked -p backend-client --test d1_readings_store policy:: -- --ignored --test-threads=1
```

The local test fails to compile because `SqlReadingStore` does not implement `PolicyAuthority` and has no policy or catalog read.

## Implementation

Validate material and encode catalog history. Compare-and-swap the activation generation in a D1 batch. Material bytes under a version stay immutable. Catalog tombstones preserve revisions across removal, recreation and rollback.

```diff
diff --git a/client/src/readings/store.rs b/client/src/readings/store.rs
index a574b19..e612ec6 100644
--- a/client/src/readings/store.rs
+++ b/client/src/readings/store.rs
@@ -7,6 +7,7 @@ use backend_engine_a::knowledge::{
 use serde::{Deserialize, Serialize};
 use std::sync::Arc;
 
+mod policy;
 mod proof;
 mod release;
 mod sql;
diff --git a/client/src/readings/store/policy.rs b/client/src/readings/store/policy.rs
new file mode 100644
index 0000000..dc8f351
--- /dev/null
+++ b/client/src/readings/store/policy.rs
@@ -0,0 +1,266 @@
+use super::{
+    sql::{one, MAX_INTEGER},
+    CatalogRevision, CatalogText, PolicyAuthority, PolicyIdentity, PolicyRecord, PolicySwitch,
+    PolicySwitchResult, SqlReadingStore, SqlStatement, StoreError,
+};
+use async_trait::async_trait;
+use backend_engine_a::knowledge::{Category, ContextKey, Intent};
+use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
+use serde::{Deserialize, Serialize};
+use sha2::{Digest, Sha256};
+use std::collections::BTreeMap;
+
+const MAX_MATERIAL: usize = 65_536;
+const MAX_CATALOG_JSON: usize = 131_072;
+
+const LOAD: &str = "
+    SELECT json_object('version', v.version, 'generation', a.generation,
+                       'digest', v.digest, 'material', v.material,
+                       'catalog', a.catalog_json) AS row_json
+    FROM reading_policy_activations a JOIN reading_policy_versions v USING (version)
+    ORDER BY a.generation DESC LIMIT 1";
+
+const INSERT_VERSION: &str = "
+    INSERT INTO reading_policy_versions (version, digest, material)
+    SELECT ?1, ?2, ?3
+    WHERE COALESCE((SELECT MAX(generation) FROM reading_policy_activations), 0) = CAST(?4 AS INTEGER)
+    ON CONFLICT(version) DO NOTHING";
+
+const ACTIVATE: &str = "
+    INSERT INTO reading_policy_activations (generation, version, catalog_json)
+    SELECT CAST(?5 AS INTEGER), v.version, ?6
+    FROM reading_policy_versions v
+    WHERE v.version = ?1 AND v.digest = ?2 AND v.material = ?3
+      AND COALESCE((SELECT MAX(generation) FROM reading_policy_activations), 0) = CAST(?4 AS INTEGER)";
+
+const APPLIED: &str = "SELECT CAST(changes() AS TEXT) AS row_json";
+
+#[derive(Deserialize)]
+struct AuthorityRow {
+    version: String,
+    generation: u64,
+    digest: String,
+    material: String,
+    catalog: String,
+}
+
+#[derive(Serialize, Deserialize)]
+#[serde(deny_unknown_fields)]
+struct WireRevision {
+    revision: u64,
+    text_digest: Option<String>,
+    category: Option<Category>,
+    intent: Option<Intent>,
+}
+
+pub(super) fn protected_digest(value: &[u8; 32]) -> String {
+    URL_SAFE_NO_PAD.encode(value)
+}
+
+pub(super) fn parse_digest(value: &str) -> Result<[u8; 32], StoreError> {
+    if value.len() != 43 {
+        return Err(StoreError::Corrupt);
+    }
+    URL_SAFE_NO_PAD
+        .decode(value)
+        .map_err(|_| StoreError::Corrupt)?
+        .try_into()
+        .map_err(|_| StoreError::Corrupt)
+}
+
+pub(super) fn valid_key(value: &str) -> bool {
+    (1..=64).contains(&value.len())
+        && value
+            .bytes()
+            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.'))
+}
+
+fn indexed(entries: &[CatalogRevision]) -> Result<BTreeMap<&str, &CatalogRevision>, StoreError> {
+    let mut index = BTreeMap::new();
+    for entry in entries {
+        if !valid_key(&entry.suggestion_id)
+            || !(1..=MAX_INTEGER).contains(&entry.text_revision)
+            || index.insert(entry.suggestion_id.as_str(), entry).is_some()
+        {
+            return Err(StoreError::InvalidInput);
+        }
+    }
+    Ok(index)
+}
+
+fn encode_catalog(
+    previous: &[CatalogRevision],
+    next: &[CatalogRevision],
+) -> Result<String, StoreError> {
+    let old = indexed(previous)?;
+    let next = indexed(next)?;
+    if old.keys().any(|id| !next.contains_key(id)) {
+        return Err(StoreError::InvalidInput);
+    }
+    let mut wire = BTreeMap::new();
+    for (id, entry) in next {
+        let new_digest = entry.current.as_ref().map(|text| text.text_digest);
+        let expected_revision = match old.get(id) {
+            Some(before) => {
+                before.text_revision
+                    + u64::from(before.current.as_ref().map(|text| text.text_digest) != new_digest)
+            }
+            None if entry.current.is_some() => 1,
+            None => return Err(StoreError::InvalidInput),
+        };
+        if entry.text_revision != expected_revision {
+            return Err(StoreError::InvalidInput);
+        }
+        let pair = entry.current.as_ref().map(|text| text.configured_pair);
+        wire.insert(
+            id,
+            WireRevision {
+                revision: entry.text_revision,
+                text_digest: new_digest.as_ref().map(protected_digest),
+                category: pair.map(|key| key.category),
+                intent: pair.map(|key| key.intent),
+            },
+        );
+    }
+    let encoded = serde_json::to_string(&wire).map_err(|_| StoreError::InvalidInput)?;
+    if encoded.len() > MAX_CATALOG_JSON {
+        return Err(StoreError::InvalidInput);
+    }
+    Ok(encoded)
+}
+
+fn decode_catalog(encoded: &str) -> Result<Vec<CatalogRevision>, StoreError> {
+    if encoded.len() > MAX_CATALOG_JSON {
+        return Err(StoreError::Corrupt);
+    }
+    let wire: BTreeMap<String, WireRevision> =
+        serde_json::from_str(encoded).map_err(|_| StoreError::Corrupt)?;
+    let entries = wire
+        .into_iter()
+        .map(|(suggestion_id, wire)| {
+            let current = match (wire.text_digest, wire.category, wire.intent) {
+                (Some(digest), Some(category), Some(intent)) => Some(CatalogText {
+                    text_digest: parse_digest(&digest)?,
+                    configured_pair: ContextKey { category, intent },
+                }),
+                (None, None, None) => None,
+                _ => return Err(StoreError::Corrupt),
+            };
+            Ok(CatalogRevision {
+                suggestion_id,
+                text_revision: wire.revision,
+                current,
+            })
+        })
+        .collect::<Result<Vec<_>, _>>()?;
+    indexed(&entries).map_err(|_| StoreError::Corrupt)?;
+    Ok(entries)
+}
+
+impl SqlReadingStore {
+    async fn load_authority(
+        &self,
+    ) -> Result<Option<(PolicyRecord, Vec<CatalogRevision>)>, StoreError> {
+        let row = one(self
+            .query::<AuthorityRow>(SqlStatement::new(LOAD, []))
+            .await?)?;
+        row.map(|row| {
+            let material = URL_SAFE_NO_PAD
+                .decode(&row.material)
+                .map_err(|_| StoreError::Corrupt)?;
+            let digest = parse_digest(&row.digest)?;
+            if !valid_key(&row.version)
+                || !(1..=MAX_INTEGER).contains(&row.generation)
+                || !(1..=MAX_MATERIAL).contains(&material.len())
+                || Sha256::digest(&material)[..] != digest
+            {
+                return Err(StoreError::Corrupt);
+            }
+            let record = PolicyRecord {
+                identity: PolicyIdentity {
+                    version: row.version,
+                    generation: row.generation,
+                    digest,
+                },
+                material,
+            };
+            Ok((record, decode_catalog(&row.catalog)?))
+        })
+        .transpose()
+    }
+
+    pub async fn load_policy(&self) -> Result<Option<PolicyRecord>, StoreError> {
+        Ok(self.load_authority().await?.map(|(record, _)| record))
+    }
+
+    pub async fn load_catalog(
+        &self,
+        policy: &PolicyIdentity,
+    ) -> Result<Option<Vec<CatalogRevision>>, StoreError> {
+        Ok(self
+            .load_authority()
+            .await?
+            .and_then(|(record, catalog)| (record.identity == *policy).then_some(catalog)))
+    }
+}
+
+#[async_trait]
+impl PolicyAuthority for SqlReadingStore {
+    async fn switch_policy(&self, input: PolicySwitch) -> Result<PolicySwitchResult, StoreError> {
+        let previous = self.load_authority().await?;
+        let identity = previous.as_ref().map(|(record, _)| &record.identity);
+        if identity != input.expected.as_ref() {
+            return Ok(PolicySwitchResult::Conflict);
+        }
+        let prior = identity.map_or(0, |policy| policy.generation);
+        let generation = prior + 1;
+        if generation > MAX_INTEGER
+            || !valid_key(&input.version)
+            || !(1..=MAX_MATERIAL).contains(&input.material.len())
+        {
+            return Err(StoreError::InvalidInput);
+        }
+        let catalog = encode_catalog(
+            previous
+                .as_ref()
+                .map_or(&[], |(_, catalog)| catalog.as_slice()),
+            &input.catalog,
+        )?;
+        let digest = Sha256::digest(&input.material).into();
+        let material = URL_SAFE_NO_PAD.encode(&input.material);
+        let mut sets = self
+            .run(vec![
+                SqlStatement::new(
+                    INSERT_VERSION,
+                    [
+                        input.version.as_str().into(),
+                        protected_digest(&digest).into(),
+                        material.as_str().into(),
+                        prior.into(),
+                    ],
+                ),
+                SqlStatement::new(
+                    ACTIVATE,
+                    [
+                        input.version.as_str().into(),
+                        protected_digest(&digest).into(),
+                        material.into(),
+                        prior.into(),
+                        generation.into(),
+                        catalog.into(),
+                    ],
+                ),
+                SqlStatement::new(APPLIED, []),
+            ])
+            .await?;
+        match sets.pop().ok_or(StoreError::Corrupt)?.as_slice() {
+            [applied] if applied == "1" => Ok(PolicySwitchResult::Applied(PolicyIdentity {
+                version: input.version,
+                generation,
+                digest,
+            })),
+            [applied] if applied == "0" => Ok(PolicySwitchResult::Conflict),
+            _ => Err(StoreError::Corrupt),
+        }
+    }
+}
```

## Green

```sh
cargo test --locked -p backend-client --test d1_readings_store policy:: -- --ignored --test-threads=1
```

The policy case passes with five activations, four immutable versions and revision 4 surviving an ABA transition.

## Standards

```sh
cargo fmt --all --check
cargo clippy --locked -p backend-client -p backend-engine-a --all-targets -- -D warnings
cargo clippy --locked -p backend-client -p backend-engine-a --target wasm32-unknown-unknown -- -D warnings
```

Expect all commands to exit successfully.
