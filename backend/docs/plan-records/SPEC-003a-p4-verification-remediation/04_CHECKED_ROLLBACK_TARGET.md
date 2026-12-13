---
model: sonnet
effort: medium
reason: "Keep the current release active and readable when the rollback target is damaged."
---

# Verify release payload integrity before rollback

Read [00_OVERVIEW.md](00_OVERVIEW.md) first. Commands run from `backend/`. This task uses [the patch instructions](00_OVERVIEW.md#applying-patches).

## Harness

Use the existing local D1 test that publishes two synthetic releases and rolls back after live metadata changes. Its fixed corruption fixture modifies only a chunk in its isolated database.

## Tests

````diff
--- a/backend/tools/knowledge-local/src/activation.rs
+++ b/backend/tools/knowledge-local/src/activation.rs
@@ -229,5 +229,22 @@
         assert_eq!(older.id(), &a);
         assert_eq!(older.card_name(&card), Some("Old card"));
         assert_eq!(older.status_label(&status), Some("Old status"));
-    }
-}
+
+        let previous = store.active().unwrap();
+        assert_eq!(previous.release_id.as_ref(), Some(&a));
+        store
+            .db
+            .run("UPDATE knowledge_chunks SET payload = zeroblob(length(payload)) WHERE release_id = 'b' AND part = 0;")
+            .unwrap();
+        assert!(matches!(store.load_published(&b), Err(StoreError::Corrupt)));
+        assert!(matches!(
+            store.rollback(&b, &previous),
+            Err(StoreError::Corrupt)
+        ));
+        let (after, readable) = store.load_active().unwrap();
+        assert_eq!(after, previous);
+        let readable = readable.unwrap().snapshot;
+        assert_eq!(readable.id(), &a);
+        assert_eq!(readable.card_name(&card), Some("Old card"));
+    }
+}
````

## Red

```sh
cargo test --locked -p knowledge-local --lib release_metadata_survives_live_rename_delete_and_rollback -- --ignored --test-threads=1
```

The assertion on `rollback` fails because the header-only switch accepts the unreadable target.

## Implementation

Reuse full decoding with the same header returned by the chunk read. Keep the current active-generation check before that read and keep the existing guarded switch.

````diff
--- a/backend/tools/knowledge-local/src/activation.rs
+++ b/backend/tools/knowledge-local/src/activation.rs
@@ -61,7 +61,7 @@
 
     pub fn rollback(&self, target: &ReleaseId, expected: &Active) -> Result<Active, StoreError> {
         self.check_active(expected)?;
-        let header = self.header(target)?;
+        let (header, _) = self.read_release(target)?;
         check(&header, header.revision, ReleaseState::Published)?;
         self.switch(target, &header, expected, "")
     }
--- a/backend/tools/knowledge-local/src/storage.rs
+++ b/backend/tools/knowledge-local/src/storage.rs
@@ -103,15 +103,21 @@
     }
 
     pub fn load(&self, id: &ReleaseId) -> Result<StoredRelease, StoreError> {
-        let sql = format!("{} {}", header_query(id), chunk_query(id));
-        let sets = self.db.run(&sql)?;
-        let (header, snapshot) = decode_release(id, &sets)?;
+        let (header, snapshot) = self.read_release(id)?;
         Ok(StoredRelease {
             state: header.state,
             revision: header.revision,
             evidence_generation: header.evidence_generation,
             snapshot,
         })
+    }
+
+    pub(crate) fn read_release(
+        &self,
+        id: &ReleaseId,
+    ) -> Result<(Header, ReleaseSnapshot), StoreError> {
+        let sql = format!("{} {}", header_query(id), chunk_query(id));
+        decode_release(id, &self.db.run(&sql)?)
     }
 
     pub(crate) fn insert(
````

## Green

```sh
cargo test --locked -p knowledge-local --lib -- --ignored --test-threads=1
cargo fmt --all --check
cargo clippy --locked -p knowledge-local --all-targets -- -D warnings
```

Four isolated library D1 cases pass. The strengthened case asserts corrupt rollback failure, the previous active ID and generation, and the still-readable old snapshot.
