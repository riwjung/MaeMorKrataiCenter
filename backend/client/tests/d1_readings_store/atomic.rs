use super::expansion::expand;
use super::screening::Fixture;
use super::support::{render, run, LocalSql, TestEntropy};
use async_trait::async_trait;
use backend_client::readings::store::*;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const TIMEOUT: Duration = Duration::from_secs(60);

struct FailingSql {
    local: Arc<LocalSql>,
}

#[async_trait]
impl ReadingSqlPort for FailingSql {
    async fn batch(&self, mut batch: Vec<SqlStatement>) -> Result<Vec<Vec<String>>, StoreError> {
        if let Some(trace) = batch
            .iter_mut()
            .find(|statement| statement.sql.contains("INSERT INTO reading_traces"))
        {
            trace.parameters[1] = "invalid trace JSON".into();
        }
        if batch.iter().any(|statement| {
            statement
                .sql
                .contains("DELETE FROM reading_sessions WHERE reading_id IN")
        }) {
            batch.push(SqlStatement::new(
                "INSERT INTO reading_traces VALUES ('unknown', 1, 'invalid trace JSON')",
                [],
            ));
        }
        self.local.batch(batch).await
    }
}

struct PausingSql {
    local: Arc<LocalSql>,
    before_sql: &'static str,
    pause: Mutex<Option<(Sender<()>, Receiver<()>)>>,
}

#[async_trait]
impl ReadingSqlPort for PausingSql {
    async fn batch(&self, batch: Vec<SqlStatement>) -> Result<Vec<Vec<String>>, StoreError> {
        if batch
            .iter()
            .any(|statement| statement.sql.contains(self.before_sql))
        {
            let pause = self.pause.lock().unwrap().take();
            if let Some((entered, resume)) = pause {
                entered.send(()).unwrap();
                resume.recv_timeout(TIMEOUT).unwrap();
            }
        }
        self.local.batch(batch).await
    }
}

fn delayed(f: &Fixture, before_sql: &'static str) -> (SqlReadingStore, Receiver<()>, Sender<()>) {
    let (entered_tx, entered_rx) = channel();
    let (resume_tx, resume_rx) = channel();
    let store = SqlReadingStore::new(Arc::new(PausingSql {
        local: f.db.clone(),
        before_sql,
        pause: Mutex::new(Some((entered_tx, resume_rx))),
    }))
    .with_test_inputs(f.clock.clone(), Arc::new(TestEntropy::new()));
    (store, entered_rx, resume_tx)
}

#[test]
#[ignore = "needs local Wrangler and D1; run with make test-d1"]
fn failed_start_expansion_and_purge_leave_prior_state_and_can_retry() {
    run(async {
        let f = Fixture::new("reading_store_faults").await;
        let grant = f.issue(ScreenedSource::Typed).await;
        let proof = grant.bearer.proof();
        let expired_pending = f.issue(ScreenedSource::Typed).await;
        let failing = SqlReadingStore::new(Arc::new(FailingSql {
            local: f.db.clone(),
        }))
        .with_test_inputs(f.clock.clone(), Arc::new(TestEntropy::new()));
        assert_eq!(
            failing
                .commit_start(f.start(&grant, ScreenedSource::Typed))
                .await
                .unwrap_err(),
            StoreError::Unavailable
        );
        assert_eq!(f.db.0.count("reading_clearances"), 2);
        assert_eq!(f.db.0.count("reading_sessions"), 0);
        assert_eq!(f.db.0.count("reading_traces"), 0);
        assert_eq!(f.db.0.count("reading_stage_parts"), 0);
        let StartCommit::Created(reading) = f
            .store
            .commit_start(f.start(&grant, ScreenedSource::Typed))
            .await
            .unwrap()
        else {
            panic!("start failed")
        };
        assert_eq!(
            failing
                .commit_expansion(expand(&reading, proof.clone(), "d"))
                .await
                .unwrap_err(),
            StoreError::Unavailable
        );
        assert!(f
            .store
            .load_reading(&reading.id, &proof)
            .await
            .unwrap()
            .unwrap()
            .expansion
            .is_none());
        assert_eq!(f.db.0.count("reading_traces"), 1);
        assert_eq!(f.db.0.count("reading_stage_parts"), 1);
        assert!(matches!(
            f.store
                .commit_expansion(expand(&reading, proof.clone(), "e"))
                .await
                .unwrap(),
            ExpansionCommit::Created(_)
        ));
        assert!(!f
            .store
            .delete_reading(
                &reading.id,
                &SessionBearer::generate(&TestEntropy::new())
                    .unwrap()
                    .proof()
            )
            .await
            .unwrap());
        f.clock.set(reading.expires_at - 1);
        assert!(f
            .store
            .load_reading(&reading.id, &proof)
            .await
            .unwrap()
            .is_some());
        f.clock.set(reading.expires_at);
        assert!(f
            .store
            .load_reading(&reading.id, &proof)
            .await
            .unwrap()
            .is_none());
        assert!(!f.store.delete_reading(&reading.id, &proof).await.unwrap());
        assert_eq!(failing.purge_stream(PurgeStream::Pending).await.unwrap(), 1);
        assert_eq!(
            failing
                .purge_stream(PurgeStream::Readings)
                .await
                .unwrap_err(),
            StoreError::Unavailable
        );
        assert_eq!(f.db.0.count("reading_clearances"), 0);
        assert_eq!(f.db.0.count("reading_sessions"), 1);
        assert_eq!(f.db.0.count("reading_traces"), 2);
        assert_eq!(f.db.0.count("reading_stage_parts"), 2);
        assert!(f
            .store
            .load_reading(&reading.id, &proof)
            .await
            .unwrap()
            .is_none());
        assert_eq!(
            f.store.purge_stream(PurgeStream::Readings).await.unwrap(),
            1
        );
        assert_eq!(
            f.store.purge_stream(PurgeStream::Readings).await.unwrap(),
            0
        );
        assert_eq!(f.db.0.count("reading_sessions"), 0);
        assert_eq!(f.db.0.count("reading_traces"), 0);
        assert_eq!(f.db.0.count("reading_stage_parts"), 0);
        assert!(matches!(
            f.store
                .load_confirmation(&expired_pending.intake_id, &expired_pending.bearer.proof())
                .await
                .unwrap(),
            Confirmation::Inaccessible
        ));
        assert!(matches!(
            f.store
                .commit_start(f.start(&grant, ScreenedSource::Typed))
                .await
                .unwrap(),
            StartCommit::Inaccessible
        ));
        assert_eq!(f.db.0.count("reading_traces"), 0);
        assert_eq!(f.db.0.count("reading_stage_parts"), 0);
    });
}

#[test]
#[ignore = "needs local Wrangler and D1; run with make test-d1"]
fn guarded_start_and_expansion_return_the_committed_winner() {
    let f = run(Fixture::new("reading_store_winners"));
    let grant = run(f.issue(ScreenedSource::Typed));
    let (store, entered, resume) = delayed(&f, "INSERT INTO reading_sessions");
    let candidate = f.start(&grant, ScreenedSource::Typed);
    let later = std::thread::spawn(move || run(store.commit_start(candidate)).unwrap());
    entered.recv_timeout(TIMEOUT).unwrap();
    let outcome = run(f.store.commit_start(f.start(&grant, ScreenedSource::Typed)));
    resume.send(()).unwrap();
    let StartCommit::Created(reading) = outcome.unwrap() else {
        panic!("first start failed")
    };
    let StartCommit::Existing(replay) = later.join().unwrap() else {
        panic!("start race lost replay")
    };
    assert_eq!(reading, replay);

    let (store, entered, resume) = delayed(&f, "UPDATE reading_sessions SET expansion_json");
    let candidate = expand(&reading, grant.bearer.proof(), "d");
    let later = std::thread::spawn(move || run(store.commit_expansion(candidate)).unwrap());
    entered.recv_timeout(TIMEOUT).unwrap();
    let outcome = run(f
        .store
        .commit_expansion(expand(&reading, grant.bearer.proof(), "e")));
    resume.send(()).unwrap();
    let ExpansionCommit::Created(first) = outcome.unwrap() else {
        panic!("first expansion failed")
    };
    let ExpansionCommit::Existing(second) = later.join().unwrap() else {
        panic!("expansion race lost winner")
    };
    assert_eq!(first, second);
    assert_eq!(f.db.0.count("reading_sessions"), 1);
    assert_eq!(f.db.0.count("reading_traces"), 2);
}

#[test]
#[ignore = "needs local Wrangler and D1; run with make test-d1"]
fn both_delete_expand_commit_orders_remove_all_data_and_replay_authority() {
    let f = run(Fixture::new("reading_store_delete_race"));
    for delete_first in [true, false] {
        let grant = run(f.issue(ScreenedSource::Typed));
        let proof = grant.bearer.proof();
        let StartCommit::Created(reading) =
            run(f.store.commit_start(f.start(&grant, ScreenedSource::Typed))).unwrap()
        else {
            panic!("start failed")
        };
        if delete_first {
            let (store, entered, resume) =
                delayed(&f, "UPDATE reading_sessions SET expansion_json");
            let candidate = expand(&reading, proof.clone(), "d");
            let later = std::thread::spawn(move || run(store.commit_expansion(candidate)).unwrap());
            entered.recv_timeout(TIMEOUT).unwrap();
            let outcome = run(f.store.delete_reading(&reading.id, &proof));
            resume.send(()).unwrap();
            assert!(outcome.unwrap());
            assert!(matches!(
                later.join().unwrap(),
                ExpansionCommit::Inaccessible
            ));
        } else {
            let (store, entered, resume) =
                delayed(&f, "DELETE FROM reading_sessions WHERE reading_id =");
            let id = reading.id.clone();
            let waiting_proof = proof.clone();
            let later =
                std::thread::spawn(move || run(store.delete_reading(&id, &waiting_proof)).unwrap());
            entered.recv_timeout(TIMEOUT).unwrap();
            let outcome = run(f
                .store
                .commit_expansion(expand(&reading, proof.clone(), "d")));
            resume.send(()).unwrap();
            assert!(matches!(outcome.unwrap(), ExpansionCommit::Created(_)));
            assert!(later.join().unwrap());
        }
        assert!(!run(f.store.delete_reading(&reading.id, &proof)).unwrap());
        assert!(matches!(
            run(f.store.commit_start(f.start(&grant, ScreenedSource::Typed))).unwrap(),
            StartCommit::Inaccessible
        ));
        assert_eq!(f.db.0.count("reading_sessions"), 0);
        assert_eq!(f.db.0.count("reading_traces"), 0);
        assert_eq!(f.db.0.count("reading_stage_parts"), 0);
    }
}

#[test]
#[ignore = "needs local Wrangler and D1; run with make test-d1"]
fn purge_is_bounded_and_leaves_current_sessions() {
    run(async {
        let f = Fixture::new("reading_store_bounded_purge").await;
        let grant = f.issue(ScreenedSource::Typed).await;
        let active = f.issue(ScreenedSource::Typed).await;
        let StartCommit::Created(reading) = f
            .store
            .commit_start(f.start(&active, ScreenedSource::Typed))
            .await
            .unwrap()
        else {
            panic!("start failed")
        };
        f.db.0
            .exec(
                "WITH RECURSIVE seq(n) AS (
            SELECT 1 UNION ALL SELECT n+1 FROM seq WHERE n < 109
        ) INSERT INTO reading_clearances
          SELECT printf('%022d', seq.n), verifier, source_json, policy_generation,
                 release_id, release_generation, release_digest, completed_at, expires_at
          FROM reading_clearances CROSS JOIN seq",
            )
            .unwrap();
        f.clock.set(grant.expires_at);
        assert_eq!(
            f.store.purge_stream(PurgeStream::Pending).await.unwrap(),
            100
        );
        assert_eq!(
            f.store.purge_stream(PurgeStream::Pending).await.unwrap(),
            10
        );
        assert_eq!(
            f.store.purge_stream(PurgeStream::Readings).await.unwrap(),
            0
        );
        assert!(f
            .store
            .load_reading(&reading.id, &active.bearer.proof())
            .await
            .unwrap()
            .is_some());
        assert_eq!(f.db.0.count("reading_traces"), 1);
        assert_eq!(f.db.0.count("reading_stage_parts"), 1);
    });
}

#[test]
#[ignore = "needs local Wrangler and D1; run with make test-d1"]
fn policy_and_release_switch_after_start_authorization_leave_no_cards() {
    use super::policy::switch;
    let f = run(Fixture::new("reading_store_switch_race"));
    let grant = run(f.issue(ScreenedSource::Typed));
    let (store, entered, resume) = delayed(&f, "INSERT INTO reading_sessions");
    let candidate = f.start(&grant, ScreenedSource::Typed);
    let waiting = std::thread::spawn(move || run(store.commit_start(candidate)).unwrap());
    entered.recv_timeout(TIMEOUT).unwrap();
    f.db.0
        .exec("UPDATE knowledge_active SET release_id='b',generation=2")
        .unwrap();
    let switched = run(f.store.switch_policy(switch(
        Some(f.policy.clone()),
        "b",
        b"new reviewed policy",
        vec![super::policy::suggestion(1, Some(1))],
    )));
    resume.send(()).unwrap();
    assert!(matches!(switched.unwrap(), PolicySwitchResult::Applied(_)));
    assert!(matches!(
        waiting.join().unwrap(),
        StartCommit::ScreeningStale
    ));
    assert_eq!(f.db.0.count("reading_clearances"), 1);
    assert_eq!(f.db.0.count("reading_sessions"), 0);
    assert_eq!(f.db.0.count("reading_traces"), 0);
}

struct ExpiryPlanSql {
    local: Arc<LocalSql>,
    expiry_index: &'static str,
}

#[async_trait]
impl ReadingSqlPort for ExpiryPlanSql {
    async fn batch(&self, statements: Vec<SqlStatement>) -> Result<Vec<Vec<String>>, StoreError> {
        let [delete, _changes] = statements.as_slice() else {
            panic!("purge must use one bounded two-statement batch");
        };
        let plan = self
            .local
            .0
            .query(&format!("EXPLAIN QUERY PLAN {}", render(delete)));
        assert!(
            plan.iter().any(|row| {
                row["detail"]
                    .as_str()
                    .is_some_and(|detail| detail.contains(self.expiry_index))
            }),
            "{plan:?}"
        );
        self.local.batch(statements).await
    }
}

fn assert_retention_rows(f: &Fixture, sessions: i64, parts: i64, traces: i64) {
    let rows = f.db.0.query(
        "SELECT
            (SELECT COUNT(*) FROM reading_sessions) AS sessions,
            (SELECT COUNT(*) FROM reading_stage_parts) AS parts,
            (SELECT COUNT(*) FROM reading_traces) AS traces",
    );
    assert_eq!(rows[0]["sessions"].as_i64(), Some(sessions));
    assert_eq!(rows[0]["parts"].as_i64(), Some(parts));
    assert_eq!(rows[0]["traces"].as_i64(), Some(traces));
}

#[test]
#[ignore = "needs local Wrangler and D1; run with make test-d1"]
fn reading_purge_drains_a_500_reading_cohort_in_indexed_cascade_batches() {
    run(async {
        let f = Fixture::new("reading_store_expiry_cohort").await;
        let active = f.issue(ScreenedSource::Typed).await;
        let pending = f.issue(ScreenedSource::Typed).await;
        let heavy = f.issue(ScreenedSource::Typed).await;
        let StartCommit::Created(template) = f
            .store
            .commit_start(f.start(&active, ScreenedSource::Typed))
            .await
            .unwrap()
        else {
            panic!("template did not commit")
        };
        assert!(matches!(
            f.store
                .commit_expansion(expand(&template, active.bearer.proof(), "d"))
                .await
                .unwrap(),
            ExpansionCommit::Created(_)
        ));
        let text = "ข้อความจำลอง\"\\\n".repeat(24_000);
        let mut large = f.start(&heavy, ScreenedSource::Typed);
        large.baseline.result = StageText::Ready(vec![text.clone(), text.clone(), text]);
        let StartCommit::Created(heavy_reading) = f.store.commit_start(large).await.unwrap() else {
            panic!("heavy reading did not commit")
        };
        assert!(matches!(
            f.store
                .commit_expansion(expand(&heavy_reading, heavy.bearer.proof(), "e"))
                .await
                .unwrap(),
            ExpansionCommit::Created(_)
        ));
        let heavy_parts = f.db.0.count("reading_stage_parts") - 2;
        assert!(heavy_parts > 64);
        let template_id = template.id.as_str();
        let heavy_id = heavy_reading.id.as_str();
        let now = template.expires_at - 1;
        f.db.0
            .exec(&format!(
                "UPDATE reading_sessions
                 SET started_at = started_at - 2, expires_at = expires_at - 2
                 WHERE reading_id = '{heavy_id}';
                 WITH RECURSIVE seq(n) AS (
                    SELECT 1 UNION ALL SELECT n+1 FROM seq WHERE n < 499
                 )
                 INSERT INTO reading_sessions
                 SELECT printf('R%021d', n), printf('I%021d', n), verifier, release_id,
                        selection_json, baseline_json, expansion_json,
                        started_at - 1, expires_at - 1
                 FROM reading_sessions CROSS JOIN seq WHERE reading_id = '{template_id}';
                 INSERT INTO reading_stage_parts
                 SELECT copies.reading_id, template.stage, template.part, template.text
                 FROM reading_stage_parts AS template CROSS JOIN reading_sessions AS copies
                 WHERE template.reading_id = '{template_id}' AND copies.reading_id GLOB 'R[0-9]*';
                 INSERT INTO reading_traces
                 SELECT copies.reading_id, template.stage, template.trace_json
                 FROM reading_traces AS template CROSS JOIN reading_sessions AS copies
                 WHERE template.reading_id = '{template_id}' AND copies.reading_id GLOB 'R[0-9]*';"
            ))
            .unwrap();
        f.clock.set(now);
        assert_retention_rows(&f, 501, 1000 + heavy_parts, 1002);
        assert!(f
            .store
            .load_reading(&heavy_reading.id, &heavy.bearer.proof())
            .await
            .unwrap()
            .is_none());

        let indexed = |expiry_index| {
            SqlReadingStore::new(Arc::new(ExpiryPlanSql {
                local: f.db.clone(),
                expiry_index,
            }))
            .with_test_inputs(f.clock.clone(), Arc::new(TestEntropy::new()))
        };
        assert_eq!(
            indexed("reading_clearances_expiry")
                .purge_stream(PurgeStream::Pending)
                .await
                .unwrap(),
            1
        );
        assert!(matches!(
            f.store
                .load_confirmation(&pending.intake_id, &pending.bearer.proof())
                .await
                .unwrap(),
            Confirmation::Inaccessible
        ));
        assert_eq!(
            indexed("reading_sessions_expiry")
                .purge_stream(PurgeStream::Readings)
                .await
                .unwrap(),
            25
        );
        assert_retention_rows(&f, 476, 952, 952);
        for _ in 0..19 {
            assert_eq!(
                f.store.purge_stream(PurgeStream::Readings).await.unwrap(),
                25
            );
        }
        assert_eq!(
            f.store.purge_stream(PurgeStream::Readings).await.unwrap(),
            0
        );
        assert_retention_rows(&f, 1, 2, 2);
        assert!(f
            .store
            .load_reading(&template.id, &active.bearer.proof())
            .await
            .unwrap()
            .is_some());
    });
}
