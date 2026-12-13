---
model: sonnet
effort: medium
---

# Separate the bounded expiry passes

Read [00_OVERVIEW.md](00_OVERVIEW.md) first. Apply the tasks in manifest order.

## Harness and tests

Apply the test patch. It updates the previous combined-pass assertions to the split port and adds a real local D1 cohort case. D1 state is isolated by the test harness.

```diff
diff --git a/client/tests/d1_readings_store/atomic.rs b/client/tests/d1_readings_store/atomic.rs
index cb967b3..9086f8d 100644
--- a/client/tests/d1_readings_store/atomic.rs
+++ b/client/tests/d1_readings_store/atomic.rs
@@ -1,6 +1,6 @@
 use super::expansion::expand;
 use super::screening::Fixture;
-use super::support::{run, LocalSql, TestEntropy};
+use super::support::{render, run, LocalSql, TestEntropy};
 use async_trait::async_trait;
 use backend_client::readings::store::*;
 use std::sync::mpsc::{channel, Receiver, Sender};
@@ -25,7 +25,7 @@ impl ReadingSqlPort for FailingSql {
         if batch.iter().any(|statement| {
             statement
                 .sql
-                .contains("ORDER BY expires_at, reading_id LIMIT 100")
+                .contains("DELETE FROM reading_sessions WHERE reading_id IN")
         }) {
             batch.push(SqlStatement::new(
                 "INSERT INTO reading_traces VALUES ('unknown', 1, 'invalid trace JSON')",
@@ -151,28 +151,35 @@ fn failed_start_expansion_and_purge_leave_prior_state_and_can_retry() {
             .unwrap()
             .is_none());
         assert!(!f.store.delete_reading(&reading.id, &proof).await.unwrap());
+        assert_eq!(failing.purge_stream(PurgeStream::Pending).await.unwrap(), 1);
         assert_eq!(
-            failing.purge_expired().await.unwrap_err(),
+            failing
+                .purge_stream(PurgeStream::Readings)
+                .await
+                .unwrap_err(),
             StoreError::Unavailable
         );
+        assert_eq!(f.db.0.count("reading_clearances"), 0);
         assert_eq!(f.db.0.count("reading_sessions"), 1);
         assert_eq!(f.db.0.count("reading_traces"), 2);
         assert_eq!(f.db.0.count("reading_stage_parts"), 2);
-        assert_eq!(f.db.0.count("reading_clearances"), 1);
+        assert!(f
+            .store
+            .load_reading(&reading.id, &proof)
+            .await
+            .unwrap()
+            .is_none());
         assert_eq!(
-            f.store.purge_expired().await.unwrap(),
-            PurgeResult {
-                pending: 1,
-                readings: 1
-            }
+            f.store.purge_stream(PurgeStream::Readings).await.unwrap(),
+            1
         );
         assert_eq!(
-            f.store.purge_expired().await.unwrap(),
-            PurgeResult {
-                pending: 0,
-                readings: 0
-            }
+            f.store.purge_stream(PurgeStream::Readings).await.unwrap(),
+            0
         );
+        assert_eq!(f.db.0.count("reading_sessions"), 0);
+        assert_eq!(f.db.0.count("reading_traces"), 0);
+        assert_eq!(f.db.0.count("reading_stage_parts"), 0);
         assert!(matches!(
             f.store
                 .load_confirmation(&expired_pending.intake_id, &expired_pending.bearer.proof())
@@ -308,18 +315,16 @@ fn purge_is_bounded_and_leaves_current_sessions() {
             .unwrap();
         f.clock.set(grant.expires_at);
         assert_eq!(
-            f.store.purge_expired().await.unwrap(),
-            PurgeResult {
-                pending: 100,
-                readings: 0
-            }
+            f.store.purge_stream(PurgeStream::Pending).await.unwrap(),
+            100
         );
         assert_eq!(
-            f.store.purge_expired().await.unwrap(),
-            PurgeResult {
-                pending: 10,
-                readings: 0
-            }
+            f.store.purge_stream(PurgeStream::Pending).await.unwrap(),
+            10
+        );
+        assert_eq!(
+            f.store.purge_stream(PurgeStream::Readings).await.unwrap(),
+            0
         );
         assert!(f
             .store
@@ -361,3 +366,164 @@ fn policy_and_release_switch_after_start_authorization_leave_no_cards() {
     assert_eq!(f.db.0.count("reading_sessions"), 0);
     assert_eq!(f.db.0.count("reading_traces"), 0);
 }
+
+struct ExpiryPlanSql {
+    local: Arc<LocalSql>,
+    expiry_index: &'static str,
+}
+
+#[async_trait]
+impl ReadingSqlPort for ExpiryPlanSql {
+    async fn batch(&self, statements: Vec<SqlStatement>) -> Result<Vec<Vec<String>>, StoreError> {
+        let [delete, _changes] = statements.as_slice() else {
+            panic!("purge must use one bounded two-statement batch");
+        };
+        let plan = self
+            .local
+            .0
+            .query(&format!("EXPLAIN QUERY PLAN {}", render(delete)));
+        assert!(
+            plan.iter().any(|row| {
+                row["detail"]
+                    .as_str()
+                    .is_some_and(|detail| detail.contains(self.expiry_index))
+            }),
+            "{plan:?}"
+        );
+        self.local.batch(statements).await
+    }
+}
+
+fn assert_retention_rows(f: &Fixture, sessions: i64, parts: i64, traces: i64) {
+    let rows = f.db.0.query(
+        "SELECT
+            (SELECT COUNT(*) FROM reading_sessions) AS sessions,
+            (SELECT COUNT(*) FROM reading_stage_parts) AS parts,
+            (SELECT COUNT(*) FROM reading_traces) AS traces",
+    );
+    assert_eq!(rows[0]["sessions"].as_i64(), Some(sessions));
+    assert_eq!(rows[0]["parts"].as_i64(), Some(parts));
+    assert_eq!(rows[0]["traces"].as_i64(), Some(traces));
+}
+
+#[test]
+#[ignore = "needs local Wrangler and D1; run with make test-d1"]
+fn reading_purge_drains_a_500_reading_cohort_in_indexed_cascade_batches() {
+    run(async {
+        let f = Fixture::new("reading_store_expiry_cohort").await;
+        let active = f.issue(ScreenedSource::Typed).await;
+        let pending = f.issue(ScreenedSource::Typed).await;
+        let heavy = f.issue(ScreenedSource::Typed).await;
+        let StartCommit::Created(template) = f
+            .store
+            .commit_start(f.start(&active, ScreenedSource::Typed))
+            .await
+            .unwrap()
+        else {
+            panic!("template did not commit")
+        };
+        assert!(matches!(
+            f.store
+                .commit_expansion(expand(&template, active.bearer.proof(), "d"))
+                .await
+                .unwrap(),
+            ExpansionCommit::Created(_)
+        ));
+        let text = "ข้อความจำลอง\"\\\n".repeat(24_000);
+        let mut large = f.start(&heavy, ScreenedSource::Typed);
+        large.baseline.result = StageText::Ready(vec![text.clone(), text.clone(), text]);
+        let StartCommit::Created(heavy_reading) = f.store.commit_start(large).await.unwrap() else {
+            panic!("heavy reading did not commit")
+        };
+        assert!(matches!(
+            f.store
+                .commit_expansion(expand(&heavy_reading, heavy.bearer.proof(), "e"))
+                .await
+                .unwrap(),
+            ExpansionCommit::Created(_)
+        ));
+        let heavy_parts = f.db.0.count("reading_stage_parts") - 2;
+        assert!(heavy_parts > 64);
+        let template_id = template.id.as_str();
+        let heavy_id = heavy_reading.id.as_str();
+        let now = template.expires_at - 1;
+        f.db.0
+            .exec(&format!(
+                "UPDATE reading_sessions
+                 SET started_at = started_at - 2, expires_at = expires_at - 2
+                 WHERE reading_id = '{heavy_id}';
+                 WITH RECURSIVE seq(n) AS (
+                    SELECT 1 UNION ALL SELECT n+1 FROM seq WHERE n < 499
+                 )
+                 INSERT INTO reading_sessions
+                 SELECT printf('R%021d', n), printf('I%021d', n), verifier, release_id,
+                        selection_json, baseline_json, expansion_json,
+                        started_at - 1, expires_at - 1
+                 FROM reading_sessions CROSS JOIN seq WHERE reading_id = '{template_id}';
+                 INSERT INTO reading_stage_parts
+                 SELECT copies.reading_id, template.stage, template.part, template.text
+                 FROM reading_stage_parts AS template CROSS JOIN reading_sessions AS copies
+                 WHERE template.reading_id = '{template_id}' AND copies.reading_id GLOB 'R[0-9]*';
+                 INSERT INTO reading_traces
+                 SELECT copies.reading_id, template.stage, template.trace_json
+                 FROM reading_traces AS template CROSS JOIN reading_sessions AS copies
+                 WHERE template.reading_id = '{template_id}' AND copies.reading_id GLOB 'R[0-9]*';"
+            ))
+            .unwrap();
+        f.clock.set(now);
+        assert_retention_rows(&f, 501, 1000 + heavy_parts, 1002);
+        assert!(f
+            .store
+            .load_reading(&heavy_reading.id, &heavy.bearer.proof())
+            .await
+            .unwrap()
+            .is_none());
+
+        let indexed = |expiry_index| {
+            SqlReadingStore::new(Arc::new(ExpiryPlanSql {
+                local: f.db.clone(),
+                expiry_index,
+            }))
+            .with_test_inputs(f.clock.clone(), Arc::new(TestEntropy::new()))
+        };
+        assert_eq!(
+            indexed("reading_clearances_expiry")
+                .purge_stream(PurgeStream::Pending)
+                .await
+                .unwrap(),
+            1
+        );
+        assert!(matches!(
+            f.store
+                .load_confirmation(&pending.intake_id, &pending.bearer.proof())
+                .await
+                .unwrap(),
+            Confirmation::Inaccessible
+        ));
+        assert_eq!(
+            indexed("reading_sessions_expiry")
+                .purge_stream(PurgeStream::Readings)
+                .await
+                .unwrap(),
+            25
+        );
+        assert_retention_rows(&f, 476, 952, 952);
+        for _ in 0..19 {
+            assert_eq!(
+                f.store.purge_stream(PurgeStream::Readings).await.unwrap(),
+                25
+            );
+        }
+        assert_eq!(
+            f.store.purge_stream(PurgeStream::Readings).await.unwrap(),
+            0
+        );
+        assert_retention_rows(&f, 1, 2, 2);
+        assert!(f
+            .store
+            .load_reading(&template.id, &active.bearer.proof())
+            .await
+            .unwrap()
+            .is_some());
+    });
+}
diff --git a/client/tests/d1_readings_store/support.rs b/client/tests/d1_readings_store/support.rs
index 3c0f37a..86e895f 100644
--- a/client/tests/d1_readings_store/support.rs
+++ b/client/tests/d1_readings_store/support.rs
@@ -33,7 +33,7 @@ fn literal(param: &SqlParameter) -> String {
 }
 
 // All production statement texts are ASCII. Numbered bind markers occur outside SQL literals.
-fn render(statement: &SqlStatement) -> String {
+pub(super) fn render(statement: &SqlStatement) -> String {
     let bytes = statement.sql.as_bytes();
     assert!(bytes.is_ascii());
     let mut pos = 0;
```

## Red

Run `cargo test --locked -p backend-client --test d1_readings_store --no-run`. Expect E0433 and E0599 for the absent `PurgeStream` and `purge_stream`.

## Implementation

```diff
diff --git a/client/src/adapters/reading_services.rs b/client/src/adapters/reading_services.rs
index 15286d4..444d257 100644
--- a/client/src/adapters/reading_services.rs
+++ b/client/src/adapters/reading_services.rs
@@ -5,7 +5,7 @@ use crate::readings::intake::{
     WorkerClef,
 };
 use crate::readings::lifecycle::ReadingService;
-use crate::readings::store::SqlReadingStore;
+use crate::readings::store::{PurgeStream, SqlReadingStore};
 use crate::routes::readings::ReadingServices;
 use crate::security::turnstile::{TurnstileGuard, WorkerTurnstileTransport};
 use async_trait::async_trait;
@@ -87,9 +87,10 @@ pub async fn cleanup(env: &Env) -> worker::Result<()> {
         .d1("DB")
         .map_err(|_| worker::Error::RustError("reading cleanup database unavailable".to_owned()))?;
     let lifecycle = ReadingService::new(Arc::new(SqlReadingStore::from_d1(db)));
-    lifecycle
-        .cleanup()
-        .await
+    let pending = lifecycle.cleanup(PurgeStream::Pending).await;
+    let readings = lifecycle.cleanup(PurgeStream::Readings).await;
+    pending
+        .and(readings)
         .map_err(|_| worker::Error::RustError("reading cleanup failed".to_owned()))?;
     Ok(())
 }
diff --git a/client/src/readings/lifecycle.rs b/client/src/readings/lifecycle.rs
index b26550b..65b1eb1 100644
--- a/client/src/readings/lifecycle.rs
+++ b/client/src/readings/lifecycle.rs
@@ -306,7 +306,7 @@ impl ReadingService {
     }
 }
 
-use super::store::PurgeResult;
+use super::store::PurgeStream;
 
 impl ReadingService {
     pub async fn retrieve(
@@ -331,7 +331,7 @@ impl ReadingService {
         Ok(self.store.delete_reading(id, proof).await?)
     }
 
-    pub async fn cleanup(&self) -> Result<PurgeResult, LifecycleError> {
-        Ok(self.store.purge_expired().await?)
+    pub async fn cleanup(&self, stream: PurgeStream) -> Result<u32, LifecycleError> {
+        Ok(self.store.purge_stream(stream).await?)
     }
 }
diff --git a/client/src/readings/lifecycle/tests.rs b/client/src/readings/lifecycle/tests.rs
index 085adbc..0f48fae 100644
--- a/client/src/readings/lifecycle/tests.rs
+++ b/client/src/readings/lifecycle/tests.rs
@@ -1152,29 +1152,26 @@ fn cleanup_failure_leaves_access_closed_and_another_pass_can_retry() {
     let (service, store, _) = services(
         [
             Step::Reading(None),
-            Step::Purge(Err(StoreError::Unavailable)),
+            Step::Purge(PurgeStream::Readings, Err(StoreError::Unavailable)),
             Step::Reading(None),
-            Step::Purge(Ok(PurgeResult {
-                pending: 100,
-                readings: 100,
-            })),
-            Step::Purge(Ok(PurgeResult {
-                pending: 0,
-                readings: 0,
-            })),
+            Step::Purge(PurgeStream::Readings, Ok(25)),
+            Step::Purge(PurgeStream::Readings, Ok(0)),
         ],
         [],
     );
     assert!(run(service.retrieve(&original.id, Some(&proof())))
         .unwrap()
         .is_none());
-    assert_eq!(run(service.cleanup()).unwrap_err(), LifecycleError);
+    assert_eq!(
+        run(service.cleanup(PurgeStream::Readings)).unwrap_err(),
+        LifecycleError
+    );
     assert!(run(service.retrieve(&original.id, Some(&proof())))
         .unwrap()
         .is_none());
-    let first_success = run(service.cleanup()).unwrap();
-    assert_eq!((first_success.pending, first_success.readings), (100, 100));
-    let following_pass = run(service.cleanup()).unwrap();
-    assert_eq!((following_pass.pending, following_pass.readings), (0, 0));
+    let first_success = run(service.cleanup(PurgeStream::Readings)).unwrap();
+    assert_eq!(first_success, 25);
+    let following_pass = run(service.cleanup(PurgeStream::Readings)).unwrap();
+    assert_eq!(following_pass, 0);
     store.assert_finished();
 }
diff --git a/client/src/readings/lifecycle/tests/store.rs b/client/src/readings/lifecycle/tests/store.rs
index 6704970..745c10d 100644
--- a/client/src/readings/lifecycle/tests/store.rs
+++ b/client/src/readings/lifecycle/tests/store.rs
@@ -1,7 +1,7 @@
 use super::super::super::store::{
     ActiveRelease, AuthorizedReading, CatalogRevision, Confirmation, ExpansionCommit,
     ExpansionWrite, IntakeId, IssuedScreening, NewScreening, PolicyIdentity, PolicyRecord,
-    PublishedRelease, PurgeResult, ReadingId, ReadingStore, RefreshResult, SessionProof,
+    PublishedRelease, PurgeStream, ReadingId, ReadingStore, RefreshResult, SessionProof,
     StartCommit, StartWrite, StoreError,
 };
 use async_trait::async_trait;
@@ -32,7 +32,7 @@ pub(super) enum Step {
     Reading(Option<Box<AuthorizedReading>>),
     Expansion(ExpansionReply),
     Delete(bool),
-    Purge(Result<PurgeResult, StoreError>),
+    Purge(PurgeStream, Result<u32, StoreError>),
 }
 
 pub(super) struct ScriptStore {
@@ -192,10 +192,11 @@ impl ReadingStore for ScriptStore {
         Ok(result)
     }
 
-    async fn purge_expired(&self) -> Result<PurgeResult, StoreError> {
-        let Step::Purge(result) = self.next() else {
+    async fn purge_stream(&self, stream: PurgeStream) -> Result<u32, StoreError> {
+        let Step::Purge(expected, result) = self.next() else {
             panic!("unexpected cleanup")
         };
+        assert_eq!(stream, expected);
         result
     }
 }
diff --git a/client/src/readings/store.rs b/client/src/readings/store.rs
index 1e3b2f2..8c5be14 100644
--- a/client/src/readings/store.rs
+++ b/client/src/readings/store.rs
@@ -308,9 +308,18 @@ pub enum ExpansionCommit {
 }
 
 #[derive(Debug, Clone, Copy, PartialEq, Eq)]
-pub struct PurgeResult {
-    pub pending: u32,
-    pub readings: u32,
+pub enum PurgeStream {
+    Pending,
+    Readings,
+}
+
+impl PurgeStream {
+    pub fn limit(self) -> u32 {
+        match self {
+            Self::Pending => 100,
+            Self::Readings => 25,
+        }
+    }
 }
 
 #[async_trait]
@@ -348,7 +357,7 @@ pub trait ReadingStore: Send + Sync {
         id: &ReadingId,
         proof: &SessionProof,
     ) -> Result<bool, StoreError>;
-    async fn purge_expired(&self) -> Result<PurgeResult, StoreError>;
+    async fn purge_stream(&self, stream: PurgeStream) -> Result<u32, StoreError>;
 }
 
 #[async_trait]
diff --git a/client/src/readings/store/cleanup.rs b/client/src/readings/store/cleanup.rs
index db9f456..7291698 100644
--- a/client/src/readings/store/cleanup.rs
+++ b/client/src/readings/store/cleanup.rs
@@ -1,6 +1,6 @@
 use super::{
     sql::{decode, one},
-    PurgeResult, ReadingId, SessionProof, SqlReadingStore, SqlStatement, StoreError,
+    PurgeStream, ReadingId, SessionProof, SqlReadingStore, SqlStatement, StoreError,
 };
 
 const DELETE: &str = "
@@ -10,13 +10,13 @@ const DELETE_PENDING: &str = "
     DELETE FROM reading_clearances WHERE intake_id IN (
         SELECT intake_id FROM reading_clearances
         WHERE expires_at <= COALESCE(CAST(?1 AS INTEGER), unixepoch())
-        ORDER BY expires_at, intake_id LIMIT 100
+        ORDER BY expires_at, intake_id LIMIT ?2
     )";
 const DELETE_EXPIRED_READINGS: &str = "
     DELETE FROM reading_sessions WHERE reading_id IN (
         SELECT reading_id FROM reading_sessions
         WHERE expires_at <= COALESCE(CAST(?1 AS INTEGER), unixepoch())
-        ORDER BY expires_at, reading_id LIMIT 100
+        ORDER BY expires_at, reading_id LIMIT ?2
     )";
 const ROW_COUNT: &str = "SELECT CAST(changes() AS TEXT) AS row_json";
 
@@ -45,20 +45,18 @@ impl SqlReadingStore {
         Ok(count(affected, 1)? == 1)
     }
 
-    pub async fn purge_expired(&self) -> Result<PurgeResult, StoreError> {
+    pub async fn purge_stream(&self, stream: PurgeStream) -> Result<u32, StoreError> {
+        let delete = match stream {
+            PurgeStream::Pending => DELETE_PENDING,
+            PurgeStream::Readings => DELETE_EXPIRED_READINGS,
+        };
         let sets = self
             .run(vec![
-                SqlStatement::new(DELETE_PENDING, [self.now()]),
-                SqlStatement::new(ROW_COUNT, []),
-                SqlStatement::new(DELETE_EXPIRED_READINGS, [self.now()]),
+                SqlStatement::new(delete, [self.now(), u64::from(stream.limit()).into()]),
                 SqlStatement::new(ROW_COUNT, []),
             ])
             .await?;
-        let [_, pending, _, readings]: [Vec<String>; 4] =
-            sets.try_into().map_err(|_| StoreError::Corrupt)?;
-        Ok(PurgeResult {
-            pending: count(pending, 100)?,
-            readings: count(readings, 100)?,
-        })
+        let [_, affected]: [Vec<String>; 2] = sets.try_into().map_err(|_| StoreError::Corrupt)?;
+        count(affected, stream.limit())
     }
 }
diff --git a/client/src/readings/store/port.rs b/client/src/readings/store/port.rs
index ae9178a..b083acf 100644
--- a/client/src/readings/store/port.rs
+++ b/client/src/readings/store/port.rs
@@ -70,7 +70,7 @@ impl ReadingStore for SqlReadingStore {
         self.delete_reading(id, proof).await
     }
 
-    async fn purge_expired(&self) -> Result<PurgeResult, StoreError> {
-        self.purge_expired().await
+    async fn purge_stream(&self, stream: PurgeStream) -> Result<u32, StoreError> {
+        self.purge_stream(stream).await
     }
 }
```

## Green and standards

Run `cargo test --locked -p backend-client --test d1_readings_store atomic:: -- --ignored --test-threads=1`. Expect six passing cases, including the 500-reading cohort, indexed oldest-first selection, expiry checks and cascade. Run `cargo test --locked -p backend-client --lib readings::lifecycle::tests`. Expect 28 passing cases. Run the standards in the overview.
