---
model: sonnet
effort: medium
reason: "Preserve the pinned baseline while saving one expansion and its private trace."
---

# Read authorized sessions and commit one expansion

Read [00_OVERVIEW.md](00_OVERVIEW.md) first. Run from `backend/` after Task 04. Follow its [patch instructions](00_OVERVIEW.md#applying-patches).

## Harness

Reuse the local D1 fixture and deterministic clock from Task 04. Supply two distinct synthetic fourth-card candidates.

## Tests

```diff
diff --git a/client/tests/d1_readings_store.rs b/client/tests/d1_readings_store.rs
index e99603c..33134b6 100644
--- a/client/tests/d1_readings_store.rs
+++ b/client/tests/d1_readings_store.rs
@@ -26,6 +26,8 @@ fn upgrade_0004_preserves_0003_and_has_no_default_authority() {
     assert_eq!(db.count("reading_stage_parts"), 0);
 }
 
+#[path = "d1_readings_store/expansion.rs"]
+mod expansion;
 #[path = "d1_readings_store/policy.rs"]
 mod policy;
 #[path = "d1_readings_store/release.rs"]
diff --git a/client/tests/d1_readings_store/expansion.rs b/client/tests/d1_readings_store/expansion.rs
new file mode 100644
index 0000000..adab747
--- /dev/null
+++ b/client/tests/d1_readings_store/expansion.rs
@@ -0,0 +1,171 @@
+use super::screening::{trace, Fixture};
+use super::support::{run, TestEntropy};
+use backend_client::readings::store::*;
+use backend_engine_a::knowledge::Position;
+
+pub(super) fn expand(
+    reading: &AuthorizedReading,
+    proof: SessionProof,
+    card: &str,
+) -> ExpansionWrite {
+    ExpansionWrite {
+        id: reading.id.clone(),
+        proof,
+        expected_baseline: reading.baseline.clone(),
+        expansion: ExpansionRecord {
+            card: ReadingCard {
+                card_key: card.parse().unwrap(),
+                position: Position::Expansion,
+                display_name: "ไพ่ใบที่สี่".into(),
+            },
+            result: StageText::NeedsOwner,
+            advice_target: None,
+        },
+        trace: trace(),
+    }
+}
+
+#[test]
+#[ignore = "needs local Wrangler and D1; run with make test-d1"]
+fn expansion_needs_authority_and_preserves_the_saved_baseline_and_fourth_card() {
+    run(async {
+        let f = Fixture::new("reading_store_expansion").await;
+        let grant = f.issue(ScreenedSource::Typed).await;
+        let proof = grant.bearer.proof();
+        let StartCommit::Created(reading) = f
+            .store
+            .commit_start(f.start(&grant, ScreenedSource::Typed))
+            .await
+            .unwrap()
+        else {
+            panic!("start failed")
+        };
+        let wrong = SessionBearer::generate(&TestEntropy::new())
+            .unwrap()
+            .proof();
+        assert!(f
+            .store
+            .load_reading(&reading.id, &wrong)
+            .await
+            .unwrap()
+            .is_none());
+        assert!(matches!(
+            f.store
+                .commit_expansion(expand(&reading, wrong, "d"))
+                .await
+                .unwrap(),
+            ExpansionCommit::Inaccessible
+        ));
+        assert_eq!(
+            f.store
+                .commit_expansion(expand(&reading, proof.clone(), "a"))
+                .await
+                .unwrap_err(),
+            StoreError::InvalidInput
+        );
+        assert_eq!(f.db.0.count("reading_traces"), 1);
+        f.db.0
+            .exec("UPDATE knowledge_active SET release_id='b',generation=2")
+            .unwrap();
+        let ExpansionCommit::Created(expanded) = f
+            .store
+            .commit_expansion(expand(&reading, proof.clone(), "d"))
+            .await
+            .unwrap()
+        else {
+            panic!("expand failed")
+        };
+        assert_eq!(expanded.baseline, reading.baseline);
+        assert_eq!(expanded.release_id, reading.release_id);
+        assert_eq!(
+            expanded
+                .expansion
+                .as_ref()
+                .unwrap()
+                .result
+                .unavailable_message(),
+            Some("ข้อมูลสำหรับคำอ่านนี้ยังไม่พร้อม")
+        );
+        let ExpansionCommit::Existing(retry) = f
+            .store
+            .commit_expansion(expand(&reading, proof.clone(), "e"))
+            .await
+            .unwrap()
+        else {
+            panic!("expand retry failed")
+        };
+        assert_eq!(retry, expanded);
+        assert_eq!(
+            f.store
+                .load_reading(&reading.id, &proof)
+                .await
+                .unwrap()
+                .unwrap(),
+            *expanded
+        );
+        assert_eq!(f.db.0.count("reading_traces"), 2);
+    });
+}
+
+#[test]
+#[ignore = "needs local Wrangler and D1; run with make test-d1"]
+fn needs_owner_baseline_cannot_be_expanded() {
+    run(async {
+        let f = Fixture::new("reading_store_needs_owner").await;
+        let grant = f.issue(ScreenedSource::Typed).await;
+        let mut start = f.start(&grant, ScreenedSource::Typed);
+        start.baseline.result = StageText::NeedsOwner;
+        let StartCommit::Created(reading) = f.store.commit_start(start).await.unwrap() else {
+            panic!("start failed")
+        };
+        let outcome = f
+            .store
+            .commit_expansion(expand(&reading, grant.bearer.proof(), "d"))
+            .await
+            .unwrap();
+        assert!(matches!(outcome, ExpansionCommit::BaselineIneligible));
+        assert_eq!(f.db.0.count("reading_traces"), 1);
+    });
+}
+
+#[test]
+#[ignore = "needs local Wrangler and D1; run with make test-d1"]
+fn large_utf8_expansion_and_advice_target_round_trip_and_replay() {
+    run(async {
+        use backend_engine_a::knowledge::Position;
+        let fixture = Fixture::new("reading_store_large_expansion").await;
+        let grant = fixture.issue(ScreenedSource::Typed).await;
+        let proof = grant.bearer.proof();
+        let StartCommit::Created(reading) = fixture
+            .store
+            .commit_start(fixture.start(&grant, ScreenedSource::Typed))
+            .await
+            .unwrap()
+        else {
+            panic!("start failed")
+        };
+        let mut input = expand(&reading, proof.clone(), "d");
+        let text = "คำแนะนำจำลอง".repeat(18_000);
+        assert!(text.len() > 524_288);
+        input.expansion.result = StageText::Ready(vec![text]);
+        input.expansion.advice_target = Some(Position::Past);
+        let expected = input.expansion.clone();
+        let ExpansionCommit::Created(committed) =
+            fixture.store.commit_expansion(input).await.unwrap()
+        else {
+            panic!("large expansion did not commit")
+        };
+        assert_eq!(committed.expansion.as_ref(), Some(&expected));
+        let ExpansionCommit::Existing(replayed) = fixture
+            .store
+            .commit_expansion(expand(&reading, proof, "e"))
+            .await
+            .unwrap()
+        else {
+            panic!("large expansion did not replay")
+        };
+        assert_eq!(committed, replayed);
+        assert_eq!(replayed.baseline, reading.baseline);
+        assert_eq!(fixture.db.0.count("reading_traces"), 2);
+    });
+}
```

## Red

```sh
cargo test --locked -p backend-client --test d1_readings_store expansion:: -- --ignored --test-threads=1
```

The tests fail to compile because the store has no `load_reading` or `commit_expansion` methods.

## Implementation

Read saved records with the live proof check. Update an eligible session only when the saved baseline manifest matches and expansion is empty. Insert the expansion manifest, ordered UTF-8 parts and private trace in the same batch.

```diff
diff --git a/client/src/readings/store.rs b/client/src/readings/store.rs
index 1bb6678..72d3884 100644
--- a/client/src/readings/store.rs
+++ b/client/src/readings/store.rs
@@ -7,6 +7,7 @@ use backend_engine_a::knowledge::{
 use serde::{Deserialize, Serialize};
 use std::sync::Arc;
 
+mod expansion;
 mod policy;
 mod proof;
 mod release;
diff --git a/client/src/readings/store/expansion.rs b/client/src/readings/store/expansion.rs
new file mode 100644
index 0000000..d611cea
--- /dev/null
+++ b/client/src/readings/store/expansion.rs
@@ -0,0 +1,147 @@
+use super::{
+    policy::parse_digest,
+    saved::{encode_stage, saved, trace_json, valid_expansion, AuthorizedRow, BY_READING},
+    sql::one,
+    AuthorizedReading, ExpansionCommit, ExpansionWrite, IntakeId, ReadingId, SessionProof,
+    SqlReadingStore, SqlStatement, StageText, StoreError,
+};
+
+use serde::Deserialize;
+
+const ACCESS: &str = "
+    SELECT json_object('intake', intake_id, 'verifier', verifier) AS row_json
+    FROM reading_sessions WHERE reading_id = ?1
+        AND expires_at > COALESCE(CAST(?2 AS INTEGER), unixepoch())";
+
+#[derive(Deserialize)]
+struct ProofRow {
+    intake: String,
+    verifier: String,
+}
+
+const EXPAND: &str = "
+    UPDATE reading_sessions SET expansion_json = ?5
+    WHERE reading_id = ?1 AND verifier = ?2
+        AND expires_at > COALESCE(CAST(?3 AS INTEGER), unixepoch())
+        AND baseline_json = ?4
+        AND expansion_json IS NULL";
+
+const EXPANSION_TRACE: &str = "
+    INSERT INTO reading_traces (reading_id, stage, trace_json)
+    SELECT ?1, 2, ?2 WHERE changes() = 1";
+
+const APPLIED: &str = "SELECT CAST(changes() AS TEXT) AS row_json";
+
+impl SqlReadingStore {
+    pub(super) async fn reading_verifier(
+        &self,
+        id: &ReadingId,
+        proof: &SessionProof,
+    ) -> Result<Option<String>, StoreError> {
+        let Some(row) = one(self
+            .query::<ProofRow>(SqlStatement::new(ACCESS, [id.as_str().into(), self.now()]))
+            .await?)?
+        else {
+            return Ok(None);
+        };
+        let intake = row
+            .intake
+            .parse::<IntakeId>()
+            .map_err(|_| StoreError::Corrupt)?;
+        Ok(proof
+            .matches(&intake, &parse_digest(&row.verifier)?)
+            .then_some(row.verifier))
+    }
+
+    fn saved_by_reading(&self, id: &ReadingId, verifier: &str) -> SqlStatement {
+        SqlStatement::new(
+            BY_READING,
+            [id.as_str().into(), self.now(), verifier.into()],
+        )
+    }
+
+    async fn authenticate_reading(
+        &self,
+        id: &ReadingId,
+        proof: &SessionProof,
+    ) -> Result<Option<AuthorizedRow>, StoreError> {
+        let Some(verifier) = self.reading_verifier(id, proof).await? else {
+            return Ok(None);
+        };
+        let mut sets = self.run(vec![self.saved_by_reading(id, &verifier)]).await?;
+        saved(sets.pop().ok_or(StoreError::Corrupt)?, proof)
+    }
+
+    pub async fn load_reading(
+        &self,
+        id: &ReadingId,
+        proof: &SessionProof,
+    ) -> Result<Option<AuthorizedReading>, StoreError> {
+        Ok(self
+            .authenticate_reading(id, proof)
+            .await?
+            .map(|row| row.reading))
+    }
+
+    pub async fn commit_expansion(
+        &self,
+        input: ExpansionWrite,
+    ) -> Result<ExpansionCommit, StoreError> {
+        let Some(row) = self.authenticate_reading(&input.id, &input.proof).await? else {
+            return Ok(ExpansionCommit::Inaccessible);
+        };
+        let reading = row.reading;
+        if reading.expansion.is_some() {
+            return Ok(ExpansionCommit::Existing(Box::new(reading)));
+        }
+        if reading.baseline != input.expected_baseline
+            || !matches!(reading.baseline.result, StageText::Ready(_))
+        {
+            return Ok(ExpansionCommit::BaselineIneligible);
+        }
+        if !valid_expansion(&input.expansion, &reading.baseline) {
+            return Err(StoreError::InvalidInput);
+        }
+        let mut cards = reading.baseline.cards.to_vec();
+        cards.push(input.expansion.card.clone());
+        let trace = trace_json(&input.trace, &cards, &reading.selection)?;
+        let id = input.id.as_str();
+        let (manifest, parts) = encode_stage(&input.expansion, &input.id, 2)?;
+        let mut statements = vec![SqlStatement::new(
+            EXPAND,
+            [
+                id.into(),
+                row.verifier.as_str().into(),
+                self.now(),
+                row.baseline_manifest.into(),
+                manifest.into(),
+            ],
+        )];
+        statements.extend(parts);
+        let tail = statements.len();
+        statements.extend([
+            SqlStatement::new(EXPANSION_TRACE, [id.into(), trace.into()]),
+            SqlStatement::new(APPLIED, []),
+            self.saved_by_reading(&input.id, &row.verifier),
+        ]);
+        let mut sets = self.run(statements).await?;
+        let [_, applied, winner]: [Vec<String>; 3] = sets
+            .split_off(tail)
+            .try_into()
+            .map_err(|_| StoreError::Corrupt)?;
+        let written = match applied.as_slice() {
+            [value] if value == "1" => true,
+            [value] if value == "0" => false,
+            _ => return Err(StoreError::Corrupt),
+        };
+        let Some(winner) = saved(winner, &input.proof)? else {
+            return Ok(ExpansionCommit::Inaccessible);
+        };
+        match (written, winner.reading.expansion.is_some()) {
+            (true, true) => Ok(ExpansionCommit::Created(Box::new(winner.reading))),
+            (false, true) => Ok(ExpansionCommit::Existing(Box::new(winner.reading))),
+            (false, false) => Ok(ExpansionCommit::BaselineIneligible),
+            (true, false) => Err(StoreError::Corrupt),
+        }
+    }
+}
diff --git a/client/src/readings/store/saved.rs b/client/src/readings/store/saved.rs
index 9d7f435..c519bfe 100644
--- a/client/src/readings/store/saved.rs
+++ b/client/src/readings/store/saved.rs
@@ -1,6 +1,6 @@
 use super::{
-    policy::parse_digest, release::hex_digest, AuthorizedReading, BaselineRecord, IntakeId,
-    ReadingId, Selection, SessionProof, SqlStatement, StageText, StoreError, TraceRecord,
+    policy::parse_digest, release::hex_digest, AuthorizedReading, BaselineRecord, ExpansionRecord,
+    IntakeId, ReadingId, Selection, SessionProof, SqlStatement, StageText, StoreError, TraceRecord,
     READING_TTL_SECS,
 };
 use backend_engine_a::knowledge::{Position, ReleaseId, RowKey};
@@ -28,6 +28,7 @@ macro_rules! saved_query {
 }
 
 pub(super) const BY_INTAKE: &str = saved_query!("intake_id");
+pub(super) const BY_READING: &str = saved_query!("reading_id");
 
 #[derive(Deserialize)]
 pub(super) struct SavedRow {
@@ -44,6 +45,8 @@ pub(super) struct SavedRow {
 
 pub(super) struct AuthorizedRow {
     pub reading: AuthorizedReading,
+    pub verifier: String,
+    pub baseline_manifest: String,
 }
 
 pub(super) fn saved(
@@ -65,17 +68,24 @@ pub(super) fn saved(
     }
     let selection: Selection = parse_saved(&row.selection)?;
     let baseline = decode_stage(&row.baseline, 1, &mut rows)?;
-    if row.expansion.is_some() {
-        return Err(StoreError::Corrupt);
-    }
+    let expansion: Option<ExpansionRecord> = row
+        .expansion
+        .as_deref()
+        .map(|manifest| decode_stage(manifest, 2, &mut rows))
+        .transpose()?;
     if rows.next().is_some()
         || row.started_at.checked_add(READING_TTL_SECS) != Some(row.expires_at)
         || !selection.is_normalized()
         || !valid_baseline(&baseline)
+        || expansion
+            .as_ref()
+            .is_some_and(|value| !valid_expansion(value, &baseline))
     {
         return Err(StoreError::Corrupt);
     }
     Ok(Some(AuthorizedRow {
+        verifier: row.verifier,
+        baseline_manifest: row.baseline,
         reading: AuthorizedReading {
             id: row
                 .id
@@ -86,7 +96,7 @@ pub(super) fn saved(
             started_at: row.started_at,
             expires_at: row.expires_at,
             baseline,
-            expansion: None,
+            expansion,
         },
     }))
 }
@@ -252,3 +262,16 @@ pub(super) fn trace_json(
     }
     encode(trace)
 }
+
+pub(super) fn valid_expansion(record: &ExpansionRecord, baseline: &BaselineRecord) -> bool {
+    record.card.position == Position::Expansion
+        && !record.card.display_name.trim().is_empty()
+        && baseline
+            .cards
+            .iter()
+            .all(|card| card.card_key != record.card.card_key)
+        && matches!(baseline.result, StageText::Ready(_))
+        && record.advice_target != Some(Position::Expansion)
+        && (record.advice_target.is_none() || matches!(record.result, StageText::Ready(_)))
+        && valid_stage(&record.result, 1, 3)
+}
```

## Green

```sh
cargo test --locked -p backend-client --test d1_readings_store expansion:: -- --ignored --test-threads=1
```

All three expansion cases pass, including a large UTF-8 expansion and replay of the same advice target. An authorized retry returns the first saved fourth card. A `NeedsOwner` baseline retains its three cards and one trace.

## Standards

```sh
cargo fmt --all --check
cargo clippy --locked -p backend-client -p backend-engine-a --all-targets -- -D warnings
cargo clippy --locked -p backend-client -p backend-engine-a --target wasm32-unknown-unknown -- -D warnings
```

Expect all commands to exit successfully.
