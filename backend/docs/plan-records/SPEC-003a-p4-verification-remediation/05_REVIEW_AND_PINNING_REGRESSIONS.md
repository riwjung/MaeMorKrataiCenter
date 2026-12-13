---
model: sonnet
effort: medium
reason: "Make the local D1 workflow test distinguish the two releases numerically."
---

# Prove published evidence and numerical pinning

Read [00_OVERVIEW.md](00_OVERVIEW.md) first. Commands run from `backend/`. This task uses [the patch instructions](00_OVERVIEW.md#applying-patches).

## Harness

Use the existing local D1 activation workflow test. Its two complete releases have distinct text and metadata. Give release B a different love score and assert the full numerical reading before and after activation and rollback.

## Tests

````diff
--- a/backend/tools/knowledge-local/tests/d1/workflow.rs
+++ b/backend/tools/knowledge-local/tests/d1/workflow.rs
@@ -106,10 +106,16 @@
     result
 }
 
-fn reading_follow(
+fn assert_reading(
     snapshot: &backend_engine_a::knowledge::ReleaseSnapshot,
     base: &Baseline,
-) -> String {
+    expected_score: u8,
+    first_text: &str,
+    expansion_text: &str,
+) {
+    assert_eq!(&base.release_id, snapshot.id());
+    assert_eq!(base.scores.map(|score| score.get()), [expected_score; 3]);
+    assert_eq!(base.readings[0].text, first_text);
     let FollowUpOutcome::Ready(result) =
         expand(snapshot, base, "the-emperor".parse().unwrap()).unwrap()
     else {
@@ -119,7 +125,20 @@
         result.baseline.readings.each_ref().map(|row| &row.text),
         base.readings.each_ref().map(|row| &row.text)
     );
-    result.expansion.text
+    assert_eq!(&result.trace.release_id, snapshot.id());
+    assert_eq!(
+        result.trace.scores.map(|score| score.get()),
+        [expected_score; 4]
+    );
+    let total = result.trace.verdict.as_ref().unwrap().total;
+    assert_eq!(
+        (total.numerator, total.denominator),
+        (i128::from(expected_score) * 10, 10)
+    );
+    assert_eq!(
+        result.display_parts(),
+        [expansion_text, "Synthetic verdict", "A"]
+    );
 }
 
 #[test]
@@ -158,8 +177,32 @@
         Err(StoreError::WrongState(ReleaseState::Published))
     ));
 
-    let original = store.load_published(&a).unwrap().snapshot;
+    let published = store.load_published(&a).unwrap();
+    assert_eq!(published.revision, rev_a);
+    let evidence = store.evidence(&a).unwrap();
+    let key = FieldKey {
+        record: "rules".into(),
+        field: "four_weights".into(),
+    };
+    assert!(evidence.iter().any(|entry| entry.field == key));
+    assert!(matches!(
+        store.confirm(&a, published.revision, &[key], &confirm_as(99)),
+        Err(StoreError::WrongState(ReleaseState::Published))
+    ));
+    assert_eq!(store.evidence(&a).unwrap(), evidence);
+    assert_eq!(
+        store.load(&a).unwrap().evidence_generation,
+        published.evidence_generation
+    );
+    let original = published.snapshot;
     let original_base = reading_base(&original);
+    assert_reading(
+        &original,
+        &original_base,
+        7,
+        "Synthetic card — M",
+        "Synthetic card — M",
+    );
 
     let mut second = launch("b");
     for row in second["cards"].as_array_mut().unwrap() {
@@ -178,6 +221,7 @@
         .iter_mut()
         .filter(|row| row["category"] == "love")
     {
+        row["score"] = json!(9);
         row["texts"]
             .as_array_mut()
             .unwrap()
@@ -232,12 +276,21 @@
         matches!(store.rollback(&a, &a_active), Err(StoreError::StaleActive(value)) if value == b_active)
     );
     let current_base = reading_base(&current.snapshot);
-    assert_ne!(
-        current_base.readings[0].text,
-        original_base.readings[0].text
+    assert_reading(
+        &current.snapshot,
+        &current_base,
+        9,
+        "Changed again — M",
+        "Renamed card — M",
     );
     let old = store.load_published(&a).unwrap().snapshot;
-    assert_eq!(reading_follow(&old, &original_base), "Synthetic card — M");
+    assert_reading(
+        &old,
+        &original_base,
+        7,
+        "Synthetic card — M",
+        "Synthetic card — M",
+    );
     assert_eq!(old.status_label(&"new".parse().unwrap()), None);
     assert_eq!(
         old.status_label(&"single".parse().unwrap()),
@@ -251,11 +304,23 @@
     assert!(
         matches!(store.rollback(&b, &a_active), Err(StoreError::StaleActive(value)) if value == again)
     );
-    assert_eq!(store.load_active().unwrap().0, again);
+    let (selected, restored) = store.load_active().unwrap();
+    assert_eq!(selected, again);
+    let restored = restored.unwrap().snapshot;
+    assert_reading(
+        &restored,
+        &reading_base(&restored),
+        7,
+        "Synthetic card — M",
+        "Synthetic card — M",
+    );
     let still_pinned = store.load_published(&b).unwrap().snapshot;
-    assert_eq!(
-        reading_follow(&still_pinned, &current_base),
-        "Renamed card — M"
+    assert_reading(
+        &still_pinned,
+        &current_base,
+        9,
+        "Changed again — M",
+        "Renamed card — M",
     );
 }
 
````

## Red and implementation

This task tightens coverage for behavior already implemented. Apply the test diff only. The new assertions must pass with the existing production code. Release A uses four sevens and rounds to 7.00. B uses four nines and rounds to 9.00. The trace assertions use exact fractions. The published confirmation attempt uses a known field and the current revision, then compares the full prior evidence and generation.

## Green

```sh
cargo test --locked -p knowledge-local --test d1 -- workflow:: --ignored --test-threads=1
cargo fmt --all --check
cargo clippy --locked -p knowledge-local --all-targets -- -D warnings
```

Four workflow tests pass. The changed case also verifies display wording and that the active generation rejects stale requests after switching back to A.
