---
model: sonnet
effort: medium
reason: "Verify retention, trace removal and both guarded race orders on local D1."
---

# Delete authorized readings and purge expired state

Read [00_OVERVIEW.md](00_OVERVIEW.md) first. Run from `backend/` after Task 05. Follow its [patch instructions](00_OVERVIEW.md#applying-patches).

## Harness

Add a test transport that injects a later failing constraint or pauses a selected production batch before its D1 call. The existing SQL renderer executes each submitted batch against one isolated local D1 instance.

## Tests

```diff
diff --git a/client/tests/d1_readings_store.rs b/client/tests/d1_readings_store.rs
index 33134b6..3d4769c 100644
--- a/client/tests/d1_readings_store.rs
+++ b/client/tests/d1_readings_store.rs
@@ -26,6 +26,8 @@ fn upgrade_0004_preserves_0003_and_has_no_default_authority() {
     assert_eq!(db.count("reading_stage_parts"), 0);
 }
 
+#[path = "d1_readings_store/atomic.rs"]
+mod atomic;
 #[path = "d1_readings_store/expansion.rs"]
 mod expansion;
 #[path = "d1_readings_store/policy.rs"]
diff --git a/client/tests/d1_readings_store/atomic.rs b/client/tests/d1_readings_store/atomic.rs
new file mode 100644
index 0000000..cb967b3
--- /dev/null
+++ b/client/tests/d1_readings_store/atomic.rs
@@ -0,0 +1,363 @@
+use super::expansion::expand;
+use super::screening::Fixture;
+use super::support::{run, LocalSql, TestEntropy};
+use async_trait::async_trait;
+use backend_client::readings::store::*;
+use std::sync::mpsc::{channel, Receiver, Sender};
+use std::sync::{Arc, Mutex};
+use std::time::Duration;
+
+const TIMEOUT: Duration = Duration::from_secs(60);
+
+struct FailingSql {
+    local: Arc<LocalSql>,
+}
+
+#[async_trait]
+impl ReadingSqlPort for FailingSql {
+    async fn batch(&self, mut batch: Vec<SqlStatement>) -> Result<Vec<Vec<String>>, StoreError> {
+        if let Some(trace) = batch
+            .iter_mut()
+            .find(|statement| statement.sql.contains("INSERT INTO reading_traces"))
+        {
+            trace.parameters[1] = "invalid trace JSON".into();
+        }
+        if batch.iter().any(|statement| {
+            statement
+                .sql
+                .contains("ORDER BY expires_at, reading_id LIMIT 100")
+        }) {
+            batch.push(SqlStatement::new(
+                "INSERT INTO reading_traces VALUES ('unknown', 1, 'invalid trace JSON')",
+                [],
+            ));
+        }
+        self.local.batch(batch).await
+    }
+}
+
+struct PausingSql {
+    local: Arc<LocalSql>,
+    before_sql: &'static str,
+    pause: Mutex<Option<(Sender<()>, Receiver<()>)>>,
+}
+
+#[async_trait]
+impl ReadingSqlPort for PausingSql {
+    async fn batch(&self, batch: Vec<SqlStatement>) -> Result<Vec<Vec<String>>, StoreError> {
+        if batch
+            .iter()
+            .any(|statement| statement.sql.contains(self.before_sql))
+        {
+            let pause = self.pause.lock().unwrap().take();
+            if let Some((entered, resume)) = pause {
+                entered.send(()).unwrap();
+                resume.recv_timeout(TIMEOUT).unwrap();
+            }
+        }
+        self.local.batch(batch).await
+    }
+}
+
+fn delayed(f: &Fixture, before_sql: &'static str) -> (SqlReadingStore, Receiver<()>, Sender<()>) {
+    let (entered_tx, entered_rx) = channel();
+    let (resume_tx, resume_rx) = channel();
+    let store = SqlReadingStore::new(Arc::new(PausingSql {
+        local: f.db.clone(),
+        before_sql,
+        pause: Mutex::new(Some((entered_tx, resume_rx))),
+    }))
+    .with_test_inputs(f.clock.clone(), Arc::new(TestEntropy::new()));
+    (store, entered_rx, resume_tx)
+}
+
+#[test]
+#[ignore = "needs local Wrangler and D1; run with make test-d1"]
+fn failed_start_expansion_and_purge_leave_prior_state_and_can_retry() {
+    run(async {
+        let f = Fixture::new("reading_store_faults").await;
+        let grant = f.issue(ScreenedSource::Typed).await;
+        let proof = grant.bearer.proof();
+        let expired_pending = f.issue(ScreenedSource::Typed).await;
+        let failing = SqlReadingStore::new(Arc::new(FailingSql {
+            local: f.db.clone(),
+        }))
+        .with_test_inputs(f.clock.clone(), Arc::new(TestEntropy::new()));
+        assert_eq!(
+            failing
+                .commit_start(f.start(&grant, ScreenedSource::Typed))
+                .await
+                .unwrap_err(),
+            StoreError::Unavailable
+        );
+        assert_eq!(f.db.0.count("reading_clearances"), 2);
+        assert_eq!(f.db.0.count("reading_sessions"), 0);
+        assert_eq!(f.db.0.count("reading_traces"), 0);
+        assert_eq!(f.db.0.count("reading_stage_parts"), 0);
+        let StartCommit::Created(reading) = f
+            .store
+            .commit_start(f.start(&grant, ScreenedSource::Typed))
+            .await
+            .unwrap()
+        else {
+            panic!("start failed")
+        };
+        assert_eq!(
+            failing
+                .commit_expansion(expand(&reading, proof.clone(), "d"))
+                .await
+                .unwrap_err(),
+            StoreError::Unavailable
+        );
+        assert!(f
+            .store
+            .load_reading(&reading.id, &proof)
+            .await
+            .unwrap()
+            .unwrap()
+            .expansion
+            .is_none());
+        assert_eq!(f.db.0.count("reading_traces"), 1);
+        assert_eq!(f.db.0.count("reading_stage_parts"), 1);
+        assert!(matches!(
+            f.store
+                .commit_expansion(expand(&reading, proof.clone(), "e"))
+                .await
+                .unwrap(),
+            ExpansionCommit::Created(_)
+        ));
+        assert!(!f
+            .store
+            .delete_reading(
+                &reading.id,
+                &SessionBearer::generate(&TestEntropy::new())
+                    .unwrap()
+                    .proof()
+            )
+            .await
+            .unwrap());
+        f.clock.set(reading.expires_at - 1);
+        assert!(f
+            .store
+            .load_reading(&reading.id, &proof)
+            .await
+            .unwrap()
+            .is_some());
+        f.clock.set(reading.expires_at);
+        assert!(f
+            .store
+            .load_reading(&reading.id, &proof)
+            .await
+            .unwrap()
+            .is_none());
+        assert!(!f.store.delete_reading(&reading.id, &proof).await.unwrap());
+        assert_eq!(
+            failing.purge_expired().await.unwrap_err(),
+            StoreError::Unavailable
+        );
+        assert_eq!(f.db.0.count("reading_sessions"), 1);
+        assert_eq!(f.db.0.count("reading_traces"), 2);
+        assert_eq!(f.db.0.count("reading_stage_parts"), 2);
+        assert_eq!(f.db.0.count("reading_clearances"), 1);
+        assert_eq!(
+            f.store.purge_expired().await.unwrap(),
+            PurgeResult {
+                pending: 1,
+                readings: 1
+            }
+        );
+        assert_eq!(
+            f.store.purge_expired().await.unwrap(),
+            PurgeResult {
+                pending: 0,
+                readings: 0
+            }
+        );
+        assert!(matches!(
+            f.store
+                .load_confirmation(&expired_pending.intake_id, &expired_pending.bearer.proof())
+                .await
+                .unwrap(),
+            Confirmation::Inaccessible
+        ));
+        assert!(matches!(
+            f.store
+                .commit_start(f.start(&grant, ScreenedSource::Typed))
+                .await
+                .unwrap(),
+            StartCommit::Inaccessible
+        ));
+        assert_eq!(f.db.0.count("reading_traces"), 0);
+        assert_eq!(f.db.0.count("reading_stage_parts"), 0);
+    });
+}
+
+#[test]
+#[ignore = "needs local Wrangler and D1; run with make test-d1"]
+fn guarded_start_and_expansion_return_the_committed_winner() {
+    let f = run(Fixture::new("reading_store_winners"));
+    let grant = run(f.issue(ScreenedSource::Typed));
+    let (store, entered, resume) = delayed(&f, "INSERT INTO reading_sessions");
+    let candidate = f.start(&grant, ScreenedSource::Typed);
+    let later = std::thread::spawn(move || run(store.commit_start(candidate)).unwrap());
+    entered.recv_timeout(TIMEOUT).unwrap();
+    let outcome = run(f.store.commit_start(f.start(&grant, ScreenedSource::Typed)));
+    resume.send(()).unwrap();
+    let StartCommit::Created(reading) = outcome.unwrap() else {
+        panic!("first start failed")
+    };
+    let StartCommit::Existing(replay) = later.join().unwrap() else {
+        panic!("start race lost replay")
+    };
+    assert_eq!(reading, replay);
+
+    let (store, entered, resume) = delayed(&f, "UPDATE reading_sessions SET expansion_json");
+    let candidate = expand(&reading, grant.bearer.proof(), "d");
+    let later = std::thread::spawn(move || run(store.commit_expansion(candidate)).unwrap());
+    entered.recv_timeout(TIMEOUT).unwrap();
+    let outcome = run(f
+        .store
+        .commit_expansion(expand(&reading, grant.bearer.proof(), "e")));
+    resume.send(()).unwrap();
+    let ExpansionCommit::Created(first) = outcome.unwrap() else {
+        panic!("first expansion failed")
+    };
+    let ExpansionCommit::Existing(second) = later.join().unwrap() else {
+        panic!("expansion race lost winner")
+    };
+    assert_eq!(first, second);
+    assert_eq!(f.db.0.count("reading_sessions"), 1);
+    assert_eq!(f.db.0.count("reading_traces"), 2);
+}
+
+#[test]
+#[ignore = "needs local Wrangler and D1; run with make test-d1"]
+fn both_delete_expand_commit_orders_remove_all_data_and_replay_authority() {
+    let f = run(Fixture::new("reading_store_delete_race"));
+    for delete_first in [true, false] {
+        let grant = run(f.issue(ScreenedSource::Typed));
+        let proof = grant.bearer.proof();
+        let StartCommit::Created(reading) =
+            run(f.store.commit_start(f.start(&grant, ScreenedSource::Typed))).unwrap()
+        else {
+            panic!("start failed")
+        };
+        if delete_first {
+            let (store, entered, resume) =
+                delayed(&f, "UPDATE reading_sessions SET expansion_json");
+            let candidate = expand(&reading, proof.clone(), "d");
+            let later = std::thread::spawn(move || run(store.commit_expansion(candidate)).unwrap());
+            entered.recv_timeout(TIMEOUT).unwrap();
+            let outcome = run(f.store.delete_reading(&reading.id, &proof));
+            resume.send(()).unwrap();
+            assert!(outcome.unwrap());
+            assert!(matches!(
+                later.join().unwrap(),
+                ExpansionCommit::Inaccessible
+            ));
+        } else {
+            let (store, entered, resume) =
+                delayed(&f, "DELETE FROM reading_sessions WHERE reading_id =");
+            let id = reading.id.clone();
+            let waiting_proof = proof.clone();
+            let later =
+                std::thread::spawn(move || run(store.delete_reading(&id, &waiting_proof)).unwrap());
+            entered.recv_timeout(TIMEOUT).unwrap();
+            let outcome = run(f
+                .store
+                .commit_expansion(expand(&reading, proof.clone(), "d")));
+            resume.send(()).unwrap();
+            assert!(matches!(outcome.unwrap(), ExpansionCommit::Created(_)));
+            assert!(later.join().unwrap());
+        }
+        assert!(!run(f.store.delete_reading(&reading.id, &proof)).unwrap());
+        assert!(matches!(
+            run(f.store.commit_start(f.start(&grant, ScreenedSource::Typed))).unwrap(),
+            StartCommit::Inaccessible
+        ));
+        assert_eq!(f.db.0.count("reading_sessions"), 0);
+        assert_eq!(f.db.0.count("reading_traces"), 0);
+        assert_eq!(f.db.0.count("reading_stage_parts"), 0);
+    }
+}
+
+#[test]
+#[ignore = "needs local Wrangler and D1; run with make test-d1"]
+fn purge_is_bounded_and_leaves_current_sessions() {
+    run(async {
+        let f = Fixture::new("reading_store_bounded_purge").await;
+        let grant = f.issue(ScreenedSource::Typed).await;
+        let active = f.issue(ScreenedSource::Typed).await;
+        let StartCommit::Created(reading) = f
+            .store
+            .commit_start(f.start(&active, ScreenedSource::Typed))
+            .await
+            .unwrap()
+        else {
+            panic!("start failed")
+        };
+        f.db.0
+            .exec(
+                "WITH RECURSIVE seq(n) AS (
+            SELECT 1 UNION ALL SELECT n+1 FROM seq WHERE n < 109
+        ) INSERT INTO reading_clearances
+          SELECT printf('%022d', seq.n), verifier, source_json, policy_generation,
+                 release_id, release_generation, release_digest, completed_at, expires_at
+          FROM reading_clearances CROSS JOIN seq",
+            )
+            .unwrap();
+        f.clock.set(grant.expires_at);
+        assert_eq!(
+            f.store.purge_expired().await.unwrap(),
+            PurgeResult {
+                pending: 100,
+                readings: 0
+            }
+        );
+        assert_eq!(
+            f.store.purge_expired().await.unwrap(),
+            PurgeResult {
+                pending: 10,
+                readings: 0
+            }
+        );
+        assert!(f
+            .store
+            .load_reading(&reading.id, &active.bearer.proof())
+            .await
+            .unwrap()
+            .is_some());
+        assert_eq!(f.db.0.count("reading_traces"), 1);
+        assert_eq!(f.db.0.count("reading_stage_parts"), 1);
+    });
+}
+
+#[test]
+#[ignore = "needs local Wrangler and D1; run with make test-d1"]
+fn policy_and_release_switch_after_start_authorization_leave_no_cards() {
+    use super::policy::switch;
+    let f = run(Fixture::new("reading_store_switch_race"));
+    let grant = run(f.issue(ScreenedSource::Typed));
+    let (store, entered, resume) = delayed(&f, "INSERT INTO reading_sessions");
+    let candidate = f.start(&grant, ScreenedSource::Typed);
+    let waiting = std::thread::spawn(move || run(store.commit_start(candidate)).unwrap());
+    entered.recv_timeout(TIMEOUT).unwrap();
+    f.db.0
+        .exec("UPDATE knowledge_active SET release_id='b',generation=2")
+        .unwrap();
+    let switched = run(f.store.switch_policy(switch(
+        Some(f.policy.clone()),
+        "b",
+        b"new reviewed policy",
+        vec![super::policy::suggestion(1, Some(1))],
+    )));
+    resume.send(()).unwrap();
+    assert!(matches!(switched.unwrap(), PolicySwitchResult::Applied(_)));
+    assert!(matches!(
+        waiting.join().unwrap(),
+        StartCommit::ScreeningStale
+    ));
+    assert_eq!(f.db.0.count("reading_clearances"), 1);
+    assert_eq!(f.db.0.count("reading_sessions"), 0);
+    assert_eq!(f.db.0.count("reading_traces"), 0);
+}
```

## Red

```sh
cargo test --locked -p backend-client --test d1_readings_store atomic:: -- --ignored --test-threads=1
```

The test binary fails to compile because the prior store has no delete or purge methods.

## Implementation

Delete the authorized live session and cascade its traces. Purge up to 100 expired clearances and 100 expired sessions per call. Complete the object-safe store implementation.

```diff
diff --git a/client/src/readings/store.rs b/client/src/readings/store.rs
index 72d3884..1e3b2f2 100644
--- a/client/src/readings/store.rs
+++ b/client/src/readings/store.rs
@@ -7,8 +7,10 @@ use backend_engine_a::knowledge::{
 use serde::{Deserialize, Serialize};
 use std::sync::Arc;
 
+mod cleanup;
 mod expansion;
 mod policy;
+mod port;
 mod proof;
 mod release;
 mod saved;
diff --git a/client/src/readings/store/cleanup.rs b/client/src/readings/store/cleanup.rs
new file mode 100644
index 0000000..db9f456
--- /dev/null
+++ b/client/src/readings/store/cleanup.rs
@@ -0,0 +1,64 @@
+use super::{
+    sql::{decode, one},
+    PurgeResult, ReadingId, SessionProof, SqlReadingStore, SqlStatement, StoreError,
+};
+
+const DELETE: &str = "
+    DELETE FROM reading_sessions WHERE reading_id = ?1 AND verifier = ?2
+        AND expires_at > COALESCE(CAST(?3 AS INTEGER), unixepoch())";
+const DELETE_PENDING: &str = "
+    DELETE FROM reading_clearances WHERE intake_id IN (
+        SELECT intake_id FROM reading_clearances
+        WHERE expires_at <= COALESCE(CAST(?1 AS INTEGER), unixepoch())
+        ORDER BY expires_at, intake_id LIMIT 100
+    )";
+const DELETE_EXPIRED_READINGS: &str = "
+    DELETE FROM reading_sessions WHERE reading_id IN (
+        SELECT reading_id FROM reading_sessions
+        WHERE expires_at <= COALESCE(CAST(?1 AS INTEGER), unixepoch())
+        ORDER BY expires_at, reading_id LIMIT 100
+    )";
+const ROW_COUNT: &str = "SELECT CAST(changes() AS TEXT) AS row_json";
+
+fn count(rows: Vec<String>, max: u32) -> Result<u32, StoreError> {
+    one(decode::<u32>(rows)?)?
+        .filter(|value| *value <= max)
+        .ok_or(StoreError::Corrupt)
+}
+
+impl SqlReadingStore {
+    pub async fn delete_reading(
+        &self,
+        id: &ReadingId,
+        proof: &SessionProof,
+    ) -> Result<bool, StoreError> {
+        let Some(verifier) = self.reading_verifier(id, proof).await? else {
+            return Ok(false);
+        };
+        let sets = self
+            .run(vec![
+                SqlStatement::new(DELETE, [id.as_str().into(), verifier.into(), self.now()]),
+                SqlStatement::new(ROW_COUNT, []),
+            ])
+            .await?;
+        let [_, affected]: [Vec<String>; 2] = sets.try_into().map_err(|_| StoreError::Corrupt)?;
+        Ok(count(affected, 1)? == 1)
+    }
+
+    pub async fn purge_expired(&self) -> Result<PurgeResult, StoreError> {
+        let sets = self
+            .run(vec![
+                SqlStatement::new(DELETE_PENDING, [self.now()]),
+                SqlStatement::new(ROW_COUNT, []),
+                SqlStatement::new(DELETE_EXPIRED_READINGS, [self.now()]),
+                SqlStatement::new(ROW_COUNT, []),
+            ])
+            .await?;
+        let [_, pending, _, readings]: [Vec<String>; 4] =
+            sets.try_into().map_err(|_| StoreError::Corrupt)?;
+        Ok(PurgeResult {
+            pending: count(pending, 100)?,
+            readings: count(readings, 100)?,
+        })
+    }
+}
diff --git a/client/src/readings/store/port.rs b/client/src/readings/store/port.rs
new file mode 100644
index 0000000..ae9178a
--- /dev/null
+++ b/client/src/readings/store/port.rs
@@ -0,0 +1,76 @@
+use super::*;
+use async_trait::async_trait;
+
+#[async_trait]
+impl ReadingStore for SqlReadingStore {
+    async fn load_active(&self) -> Result<Option<ActiveRelease>, StoreError> {
+        self.load_active().await
+    }
+
+    async fn load_published(&self, id: &ReleaseId) -> Result<PublishedRelease, StoreError> {
+        self.load_published(id).await
+    }
+
+    async fn load_policy(&self) -> Result<Option<PolicyRecord>, StoreError> {
+        self.load_policy().await
+    }
+
+    async fn load_catalog(
+        &self,
+        policy: &PolicyIdentity,
+    ) -> Result<Option<Vec<CatalogRevision>>, StoreError> {
+        self.load_catalog(policy).await
+    }
+
+    async fn issue_screening(&self, input: NewScreening) -> Result<IssuedScreening, StoreError> {
+        self.issue_screening(input).await
+    }
+
+    async fn load_confirmation(
+        &self,
+        id: &IntakeId,
+        proof: &SessionProof,
+    ) -> Result<Confirmation, StoreError> {
+        self.load_confirmation(id, proof).await
+    }
+
+    async fn refresh_presentation(
+        &self,
+        id: &IntakeId,
+        proof: &SessionProof,
+        policy: &PolicyIdentity,
+        from_generation: u64,
+        active_release: &ActiveRelease,
+    ) -> Result<RefreshResult, StoreError> {
+        self.refresh_presentation(id, proof, policy, from_generation, active_release)
+            .await
+    }
+
+    async fn commit_start(&self, input: StartWrite) -> Result<StartCommit, StoreError> {
+        self.commit_start(input).await
+    }
+
+    async fn load_reading(
+        &self,
+        id: &ReadingId,
+        proof: &SessionProof,
+    ) -> Result<Option<AuthorizedReading>, StoreError> {
+        self.load_reading(id, proof).await
+    }
+
+    async fn commit_expansion(&self, input: ExpansionWrite) -> Result<ExpansionCommit, StoreError> {
+        self.commit_expansion(input).await
+    }
+
+    async fn delete_reading(
+        &self,
+        id: &ReadingId,
+        proof: &SessionProof,
+    ) -> Result<bool, StoreError> {
+        self.delete_reading(id, proof).await
+    }
+
+    async fn purge_expired(&self) -> Result<PurgeResult, StoreError> {
+        self.purge_expired().await
+    }
+}
```

## Green

```sh
cargo test --locked -p backend-client --test d1_readings_store -- --ignored --test-threads=1
cargo test --locked -p backend-client --test reading_store_types --test reading_release_bounds
```

All 16 local D1 store tests pass, including injected failures, retries, exact expiry, both delete/expand commit orders, and the release and policy switch between preflight and start commit.

## Standards

```sh
cargo fmt --all --check
cargo clippy --locked -p backend-client -p backend-engine-a --all-targets -- -D warnings
cargo clippy --locked -p backend-client -p backend-engine-a --target wasm32-unknown-unknown -- -D warnings
make check
```

Expect all commands to exit successfully.
