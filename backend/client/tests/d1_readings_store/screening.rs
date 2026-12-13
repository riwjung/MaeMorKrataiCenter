use super::policy::{applied, suggestion, switch};
use super::support::{run, seed_release, LocalSql, TestClock, TestEntropy};
use backend_client::readings::store::*;
use backend_engine_a::knowledge::{Category, ContextKey, Intent, Position};
use d1_local::D1Local;
use std::sync::Arc;

pub(super) struct Fixture {
    pub(super) db: Arc<LocalSql>,
    pub(super) store: SqlReadingStore,
    pub(super) clock: Arc<TestClock>,
    pub(super) policy: PolicyIdentity,
    pub(super) release: ReleaseIdentity,
}

impl Fixture {
    pub(super) async fn new(name: &str) -> Self {
        let db = Arc::new(LocalSql(D1Local::migrated(name)));
        let clock = Arc::new(TestClock(1000.into()));
        let store = SqlReadingStore::new(db.clone())
            .with_test_inputs(clock.clone(), Arc::new(TestEntropy::new()));
        seed_release(
            &db.0,
            "a",
            "published",
            br#"{"schema_version":1,"release_id":"a"}"#,
        );
        seed_release(
            &db.0,
            "b",
            "published",
            br#"{"schema_version":1,"release_id":"b"}"#,
        );
        db.0.exec("INSERT INTO knowledge_active VALUES (1,'a',1)")
            .unwrap();
        let release = store.load_active().await.unwrap().unwrap().identity();
        let policy = applied(
            store
                .switch_policy(switch(None, "a", b"policy-a", vec![suggestion(1, Some(1))]))
                .await
                .unwrap(),
        );
        Self {
            db,
            store,
            clock,
            policy,
            release,
        }
    }

    pub(super) async fn issue(&self, source: ScreenedSource) -> IssuedScreening {
        self.store
            .issue_screening(NewScreening {
                source,
                policy: self.policy.clone(),
                presented_release: self.release.clone(),
                completed_at: 1000,
            })
            .await
            .unwrap()
    }

    pub(super) fn start(&self, grant: &IssuedScreening, source: ScreenedSource) -> StartWrite {
        StartWrite {
            intake_id: grant.intake_id.clone(),
            proof: grant.bearer.proof(),
            selection: Selection {
                category: Category::Life,
                question_type: Intent::Direction,
                relationship_status: None,
            },
            expected_release: self.release.clone(),
            policy: self.policy.clone(),
            source,
            baseline: baseline(),
            trace: trace(),
        }
    }
}

pub(super) fn baseline() -> BaselineRecord {
    BaselineRecord {
        cards: [
            ("a", Position::Past),
            ("b", Position::Present),
            ("c", Position::Future),
        ]
        .map(|(key, position)| ReadingCard {
            card_key: key.parse().unwrap(),
            position,
            display_name: "ชื่อไพ่".into(),
        }),
        result: StageText::Ready(vec!["อดีต".into(), "ปัจจุบัน".into(), "อนาคต".into()]),
    }
}

pub(super) fn trace() -> TraceRecord {
    TraceRecord {
        scores: Vec::new(),
        row_keys: Vec::new(),
        role: None,
        weights: None,
        verdict: None,
        diagnostics: Vec::new(),
    }
}

fn predefined() -> ScreenedSource {
    ScreenedSource::Predefined {
        suggestion_id: "today".into(),
        text_revision: 1,
        text_digest: [1; 32],
        configured_pair: ContextKey {
            category: Category::Life,
            intent: Intent::Direction,
        },
    }
}

#[test]
#[ignore = "needs local Wrangler and D1; run with make test-d1"]
fn only_server_refresh_authorizes_new_generation_and_replay_outlives_screening() {
    run(async {
        let f = Fixture::new("reading_store_start").await;
        let grant = f.issue(ScreenedSource::Typed).await;
        let proof = grant.bearer.proof();
        let other = SessionBearer::generate(&TestEntropy::new())
            .unwrap()
            .proof();
        assert!(matches!(
            f.store
                .load_confirmation(&grant.intake_id, &other)
                .await
                .unwrap(),
            Confirmation::Inaccessible
        ));
        f.db.0.exec("UPDATE knowledge_active SET release_id='b',generation=2; UPDATE knowledge_active SET release_id='a',generation=3").unwrap();
        let active = f.store.load_active().await.unwrap().unwrap();
        let mut guess = f.start(&grant, ScreenedSource::Typed);
        guess.expected_release = active.identity();
        assert!(matches!(
            f.store.commit_start(guess).await.unwrap(),
            StartCommit::ReleaseStale
        ));
        assert_eq!(
            f.store
                .refresh_presentation(&grant.intake_id, &proof, &f.policy, 1, &active)
                .await
                .unwrap(),
            RefreshResult::Refreshed
        );
        assert_eq!(
            f.store
                .refresh_presentation(&grant.intake_id, &proof, &f.policy, 3, &active)
                .await
                .unwrap(),
            RefreshResult::Refreshed
        );
        let Confirmation::Pending(clearance) = f
            .store
            .load_confirmation(&grant.intake_id, &proof)
            .await
            .unwrap()
        else {
            panic!("clearance should remain pending")
        };
        assert_eq!(clearance.expires_at, 1600);
        assert_eq!(clearance.presented_release.generation, 3);
        let mut start = f.start(&grant, ScreenedSource::Typed);
        start.expected_release = active.identity();
        let StartCommit::Created(reading) = f.store.commit_start(start).await.unwrap() else {
            panic!("reading did not commit")
        };
        assert_eq!(reading.baseline, baseline());
        assert_eq!(f.db.0.count("reading_clearances"), 0);
        assert_eq!(f.db.0.count("reading_sessions"), 1);
        assert_eq!(f.db.0.count("reading_traces"), 1);
        f.clock.set(1600);
        let StartCommit::Existing(replay) = f
            .store
            .commit_start(f.start(&grant, ScreenedSource::Typed))
            .await
            .unwrap()
        else {
            panic!("reading did not replay")
        };
        assert_eq!(reading, replay);
        let mut changed = f.start(&grant, ScreenedSource::Typed);
        changed.selection.question_type = Intent::Clarify;
        assert!(matches!(
            f.store.commit_start(changed).await.unwrap(),
            StartCommit::ChangedSelection
        ));
        assert_eq!(
            f.store
                .refresh_presentation(&grant.intake_id, &proof, &f.policy, 1, &active)
                .await
                .unwrap(),
            RefreshResult::Committed(reading)
        );
    });
}

#[test]
#[ignore = "needs local Wrangler and D1; run with make test-d1"]
fn stale_policy_beats_release_staleness_and_expiry_is_inclusive() {
    run(async {
        let f = Fixture::new("reading_store_stale").await;
        let mut unreviewed = predefined();
        if let ScreenedSource::Predefined { text_digest, .. } = &mut unreviewed {
            *text_digest = [2; 32];
        }
        assert_eq!(
            f.store
                .issue_screening(NewScreening {
                    source: unreviewed,
                    policy: f.policy.clone(),
                    presented_release: f.release.clone(),
                    completed_at: 1000,
                })
                .await
                .unwrap_err(),
            StoreError::ScreeningStale
        );
        let grant = f.issue(predefined()).await;
        assert!(matches!(
            f.store
                .commit_start(f.start(&grant, ScreenedSource::Typed))
                .await
                .unwrap(),
            StartCommit::ScreeningStale
        ));
        f.db.0
            .exec("UPDATE knowledge_active SET release_id='b',generation=2")
            .unwrap();
        let policy_b = applied(
            f.store
                .switch_policy(switch(
                    Some(f.policy.clone()),
                    "b",
                    b"policy-b",
                    vec![suggestion(2, Some(2))],
                ))
                .await
                .unwrap(),
        );
        let rollback = applied(
            f.store
                .switch_policy(switch(
                    Some(policy_b),
                    "a",
                    b"policy-a",
                    vec![suggestion(3, Some(1))],
                ))
                .await
                .unwrap(),
        );
        assert_eq!(rollback.digest, f.policy.digest);
        let active = f.store.load_active().await.unwrap().unwrap();
        assert!(matches!(
            f.store
                .commit_start(f.start(&grant, predefined()))
                .await
                .unwrap(),
            StartCommit::ScreeningStale
        ));
        assert_eq!(
            f.store
                .refresh_presentation(
                    &grant.intake_id,
                    &grant.bearer.proof(),
                    &f.policy,
                    1,
                    &active
                )
                .await
                .unwrap(),
            RefreshResult::ScreeningStale
        );
        f.clock.set(1600);
        assert!(matches!(
            f.store
                .load_confirmation(&grant.intake_id, &grant.bearer.proof())
                .await
                .unwrap(),
            Confirmation::ExpiredPending
        ));
        assert!(matches!(
            f.store
                .commit_start(f.start(&grant, predefined()))
                .await
                .unwrap(),
            StartCommit::ScreeningStale
        ));
        assert_eq!(f.db.0.count("reading_sessions"), 0);
        assert_eq!(f.db.0.count("reading_traces"), 0);
    });
}

#[test]
#[ignore = "needs local Wrangler and D1; run with make test-d1"]
fn large_utf8_baseline_round_trips_and_replays() {
    run(async {
        let fixture = Fixture::new("reading_store_large_baseline").await;
        let grant = fixture.issue(ScreenedSource::Typed).await;
        let proof = grant.bearer.proof();
        let mut input = fixture.start(&grant, ScreenedSource::Typed);
        let text = "ข้อความจำลอง\"\\\n".repeat(24_000);
        assert!(text.len() * 3 > 2_000_000);
        input.baseline.result = StageText::Ready(vec![text.clone(), text.clone(), text]);
        let expected = input.baseline.clone();
        let StartCommit::Created(committed) = fixture.store.commit_start(input).await.unwrap()
        else {
            panic!("large start did not commit")
        };
        assert_eq!(committed.baseline, expected);
        assert!(fixture.db.0.count("reading_stage_parts") > 64);
        let Confirmation::Committed(replayed) = fixture
            .store
            .load_confirmation(&grant.intake_id, &proof)
            .await
            .unwrap()
        else {
            panic!("large start did not replay")
        };
        assert_eq!(committed, replayed);
        assert_eq!(fixture.db.0.count("reading_traces"), 1);
    });
}
