---
model: sonnet
effort: medium
reason: Apply the guarded start orchestration, system entropy and baseline projection with scripted store tests.
---

# Task 02. Start a reading and replay its committed result

The service checks the recorded confirmation state before reading any pending-only inputs. A preflight snapshot can produce a private candidate. The guarded store result is the authority for disclosure and replay. A release race that loses the commit can only refresh presentation in that request. The bounded loop uses at most three observation passes.

## Harness

In `client/src/readings/lifecycle/tests/fixture.rs`, add `use sha2::Digest;` after the `serde_json` import and append this code. The fixture intentionally includes synthetic Thai release text and 78 keys. It includes a release-defined status in release B and supports an omitted score for stage-specific tests.

```rust
pub(super) fn deck(id: &str, generation: u64, absent_score: Option<usize>) -> ActiveRelease {
    let mut status_keys = vec!["single"];
    if id == "b" {
        status_keys.push("published_new");
    }
    let statuses: Vec<_> = status_keys
        .iter()
        .map(|key| json!({"status_key":key,"label":format!("สถานะ {id} {key}")}))
        .collect();
    let keys: Vec<_> = (0..78)
        .map(|number| match (id, number) {
            ("b", 0) => "b-only-00".to_owned(),
            _ => format!("card-{number:02}"),
        })
        .collect();
    let cards: Vec<_> = keys
        .iter()
        .map(|key| json!({"card_key":key,"display_name":format!("ไพ่ {id} {key}")}))
        .collect();
    let mut rows = Vec::new();
    for (number, key) in keys.iter().enumerate() {
        let score = (Some(number) != absent_score).then_some(if number == 75 { 7 } else { 3 });
        rows.push(json!({
            "card_key":key,"category":"work","score":score,
            "texts":[{"keyword":"งาน","meaning":format!("ความหมาย {id} {key}")}]
        }));
        let love_texts: Vec<_> = status_keys
            .iter()
            .map(|status| {
                json!({
                    "status_key":status,"keyword":"ความรัก",
                    "meaning":format!("ความหมาย {id} {status} {key}"),
                    "advice":format!("คำแนะนำ {id} {status} {key}")
                })
            })
            .collect();
        rows.push(json!({"card_key":key,"category":"love","score":score,"texts":love_texts}));
    }
    let templates: Vec<_> = [
        "past",
        "present",
        "future",
        "amplify",
        "cap",
        "confirm",
        "turn_after",
    ]
    .map(|key| {
        let target = (id == "b" && key == "confirm").then_some("past");
        json!({"key":key,"text":"{meaning}","advice_target":target})
    })
    .into();
    let verdicts: Vec<_> = (1..=4)
        .map(|level| {
            json!({
                "category":"work","intent":"outcome","level":level,
                "text":format!("ข้อสรุป {id} {level}")
            })
        })
        .collect();
    let bytes = serde_json::to_vec(&json!({
        "schema_version":1,"release_id":id,"cards":cards,"statuses":statuses,
        "contexts":[
            {"category":"work","intent":"outcome","mode":"verdict"},
            {"category":"love","intent":"direction","mode":"advice"}
        ],
        "templates":templates,"base_rows":rows,"verdicts":verdicts,
        "rules":{
            "four_weights":{"numerators":{"past":1,"present":2,"future":3,"expansion":4},"denominator":10},
            "turn_weights":{"numerators":{"past":2,"present":3,"future":5},"denominator":10},
            "bounds":{
                "low":{"numerator":4,"denominator":1},
                "middle":{"numerator":11,"denominator":2},
                "high":{"numerator":7,"denominator":1}
            }
        }
    }))
    .unwrap();
    ActiveRelease {
        generation,
        release: PublishedRelease {
            digest: sha2::Sha256::digest(&bytes).into(),
            snapshot: Arc::new(parse_release_json(&bytes).unwrap()),
        },
    }
}
```

Create `client/src/readings/lifecycle/tests/store.rs`.

```rust
use super::super::super::store::{
    ActiveRelease, AuthorizedReading, CatalogRevision, Confirmation, ExpansionCommit,
    ExpansionWrite, IntakeId, IssuedScreening, NewScreening, PolicyIdentity, PolicyRecord,
    PublishedRelease, PurgeResult, ReadingId, ReadingStore, RefreshResult, SessionProof,
    StartCommit, StartWrite, StoreError,
};
use async_trait::async_trait;
use backend_engine_a::knowledge::ReleaseId;
use std::collections::VecDeque;
use std::sync::Mutex;

pub(super) const START_TIME: u64 = 1_000;
pub(super) const READING_EXPIRY: u64 = START_TIME + 30 * 24 * 60 * 60;
pub(super) const READING_KEY: &str = "AQEBAQEBAQEBAQEBAQEBAQ";

pub(super) enum Step {
    Confirmation(Confirmation),
    Active(Option<ActiveRelease>),
    Policy(Option<PolicyRecord>),
    Refresh {
        from: u64,
        to: u64,
        result: RefreshResult,
    },
    Start(Result<Option<StartCommit>, StoreError>),
}

pub(super) struct ScriptStore {
    steps: Mutex<VecDeque<Step>>,
    pub(super) starts: Mutex<Vec<StartWrite>>,
}

impl ScriptStore {
    pub(super) fn new(steps: impl IntoIterator<Item = Step>) -> Self {
        Self {
            steps: Mutex::new(steps.into_iter().collect()),
            starts: Mutex::new(Vec::new()),
        }
    }

    fn next(&self) -> Step {
        self.steps
            .lock()
            .unwrap()
            .pop_front()
            .expect("unexpected store call")
    }

    pub(super) fn assert_finished(&self) {
        assert!(self.steps.lock().unwrap().is_empty());
    }
}

#[async_trait]
impl ReadingStore for ScriptStore {
    async fn load_active(&self) -> Result<Option<ActiveRelease>, StoreError> {
        let Step::Active(active) = self.next() else {
            panic!("unexpected active-release read")
        };
        Ok(active)
    }

    async fn load_published(&self, _id: &ReleaseId) -> Result<PublishedRelease, StoreError> {
        panic!("unexpected pinned-release read")
    }

    async fn load_policy(&self) -> Result<Option<PolicyRecord>, StoreError> {
        let Step::Policy(policy) = self.next() else {
            panic!("unexpected policy read")
        };
        Ok(policy)
    }

    async fn load_catalog(
        &self,
        _policy: &PolicyIdentity,
    ) -> Result<Option<Vec<CatalogRevision>>, StoreError> {
        panic!("lifecycle must not load the install catalog")
    }

    async fn issue_screening(&self, _write: NewScreening) -> Result<IssuedScreening, StoreError> {
        panic!("lifecycle must not issue screening")
    }

    async fn load_confirmation(
        &self,
        _id: &IntakeId,
        _proof: &SessionProof,
    ) -> Result<Confirmation, StoreError> {
        let Step::Confirmation(result) = self.next() else {
            panic!("unexpected confirmation read")
        };
        Ok(result)
    }

    async fn refresh_presentation(
        &self,
        _id: &IntakeId,
        _proof: &SessionProof,
        _policy: &PolicyIdentity,
        from_generation: u64,
        active: &ActiveRelease,
    ) -> Result<RefreshResult, StoreError> {
        let Step::Refresh { from, to, result } = self.next() else {
            panic!("unexpected presentation refresh")
        };
        assert_eq!((from_generation, active.generation), (from, to));
        Ok(result)
    }

    async fn commit_start(&self, write: StartWrite) -> Result<StartCommit, StoreError> {
        let Step::Start(result) = self.next() else {
            panic!("unexpected start")
        };
        let candidate = AuthorizedReading {
            id: READING_KEY.parse().unwrap(),
            release_id: write.expected_release.id.clone(),
            selection: write.selection.clone(),
            started_at: START_TIME,
            expires_at: READING_EXPIRY,
            baseline: write.baseline.clone(),
            expansion: None,
        };
        self.starts.lock().unwrap().push(write);
        Ok(result?.unwrap_or(StartCommit::Created(Box::new(candidate))))
    }

    async fn load_reading(
        &self,
        _id: &ReadingId,
        _proof: &SessionProof,
    ) -> Result<Option<AuthorizedReading>, StoreError> {
        panic!("unexpected saved-reading read")
    }

    async fn commit_expansion(
        &self,
        _write: ExpansionWrite,
    ) -> Result<ExpansionCommit, StoreError> {
        panic!("unexpected expansion")
    }

    async fn delete_reading(
        &self,
        _id: &ReadingId,
        _proof: &SessionProof,
    ) -> Result<bool, StoreError> {
        panic!("unexpected delete")
    }

    async fn purge_expired(&self) -> Result<PurgeResult, StoreError> {
        panic!("unexpected cleanup")
    }
}
```

## Tests

Append this code to `client/src/readings/lifecycle/tests.rs`.

```rust
mod store;

use super::super::intake::reading_options;
use super::super::store::{
    AuthorizedReading, Clearance, Confirmation, PolicyIdentity, PolicyRecord, RefreshResult,
    SessionBearer, StageText, StartCommit, StoreError,
};
use backend_engine_a::knowledge::{CardKey, Position};
use std::collections::VecDeque;
use std::future::Future;
use std::pin::pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker};
use store::{ScriptStore, Step, READING_EXPIRY, READING_KEY, START_TIME};

fn run<F: Future>(future: F) -> F::Output {
    let mut pinned = pin!(future);
    match pinned
        .as_mut()
        .poll(&mut Context::from_waker(Waker::noop()))
    {
        Poll::Ready(output) => output,
        Poll::Pending => panic!("the scripted store resolves each call immediately"),
    }
}

struct Words {
    words: Mutex<VecDeque<u32>>,
}

impl Words {
    fn new(words: impl IntoIterator<Item = u32>) -> Self {
        Self {
            words: Mutex::new(words.into_iter().collect()),
        }
    }

    fn remaining(&self) -> usize {
        self.words.lock().unwrap().len()
    }
}

impl DrawEntropy for Words {
    fn word(&self) -> Result<u32, LifecycleError> {
        self.words.lock().unwrap().pop_front().ok_or(LifecycleError)
    }
}

fn proof() -> SessionProof {
    SessionBearer::parse("AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA")
        .unwrap()
        .proof()
}

fn outcome_command(generation: u64) -> ConfirmCommand {
    let mut request = command(Category::Work, None);
    request.selection.question_type = Intent::Outcome;
    request.release_generation = generation;
    request
}

fn policy(generation: u64, source_identity: u8) -> PolicyRecord {
    PolicyRecord {
        identity: PolicyIdentity {
            version: "approved-v1".into(),
            generation,
            digest: [3; 32],
        },
        material: vec![source_identity],
    }
}

fn pending(generation: u64, source: ScreenedSource) -> Step {
    pending_on(&fixture::deck("a", generation, None), source)
}

fn pending_on(active: &ActiveRelease, source: ScreenedSource) -> Step {
    Step::Confirmation(Confirmation::Pending(Box::new(Clearance {
        intake_id: outcome_command(active.generation).intake_id,
        source,
        policy: policy(6, 1).identity,
        presented_release: active.identity(),
        completed_at: START_TIME,
        expires_at: START_TIME + 600,
    })))
}

fn presented(generation: u64) -> [Step; 3] {
    [
        pending(generation, ScreenedSource::Typed),
        Step::Active(Some(fixture::deck("a", generation, None))),
        Step::Policy(Some(policy(6, 1))),
    ]
}

fn policy_options(
    clearance: &Clearance,
    policy: &PolicyRecord,
    active: &ActiveRelease,
) -> Option<ReadingOptions> {
    let current_source = match &clearance.source {
        ScreenedSource::Typed => true,
        ScreenedSource::Predefined {
            text_revision,
            text_digest,
            ..
        } => policy.material.first().is_some_and(|revision| {
            *text_revision == u64::from(*revision) && *text_digest == [42; 32]
        }),
    };
    (current_source && clearance.policy == policy.identity).then(|| reading_options(active, None))
}

fn execute_confirm(
    service: &ReadingService,
    request: ConfirmCommand,
) -> Result<ConfirmOutcome, LifecycleError> {
    run(service.confirm_with(request, Some(&proof()), policy_options))
}

fn services(
    steps: impl IntoIterator<Item = Step>,
    words: impl IntoIterator<Item = u32>,
) -> (ReadingService, Arc<ScriptStore>, Arc<Words>) {
    let store = Arc::new(ScriptStore::new(steps));
    let words = Arc::new(Words::new(words));
    let service = ReadingService::with_entropy(store.clone(), words.clone());
    (service, store, words)
}

fn saved() -> AuthorizedReading {
    let request = outcome_command(3);
    let active = fixture::deck("a", 3, None);
    let (baseline, _) = projection::calculate_baseline(
        &active.release.snapshot,
        &request.selection,
        ["card-00", "card-77", "card-76"].map(|key| key.parse().unwrap()),
    )
    .unwrap();
    AuthorizedReading {
        id: READING_KEY.parse().unwrap(),
        release_id: active.release.snapshot.id().clone(),
        selection: request.selection,
        started_at: START_TIME,
        expires_at: READING_EXPIRY,
        baseline,
        expansion: None,
    }
}

#[test]
fn start_commits_three_distinct_cards_and_the_separate_baseline_trace() {
    let steps = presented(3).into_iter().chain([Step::Start(Ok(None))]);
    let (service, store, entropy) = services(steps, [u32::MAX, 77, 76, 75]);
    let ConfirmOutcome::Created(reading) = execute_confirm(&service, outcome_command(3)).unwrap()
    else {
        panic!("start must create")
    };
    assert_eq!(
        reading
            .baseline
            .cards
            .each_ref()
            .map(|card| card.card_key.as_str()),
        ["card-77", "card-76", "card-75"]
    );
    assert_eq!(
        reading.baseline.cards.each_ref().map(|card| card.position),
        [Position::Past, Position::Present, Position::Future]
    );
    assert_eq!(
        reading.baseline.result,
        StageText::Ready(
            [
                "ความหมาย a card-77",
                "ความหมาย a card-76",
                "ความหมาย a card-75"
            ]
            .map(String::from)
            .into()
        )
    );
    assert!(reading.expansion.is_none());
    let starts = store.starts.lock().unwrap();
    let write = &starts[0];
    assert_eq!(write.expected_release.generation, 3);
    assert_eq!(write.expected_release.id.as_str(), "a");
    assert_eq!(write.selection, reading.selection);
    assert_eq!(write.source, ScreenedSource::Typed);
    assert_eq!(
        write
            .trace
            .scores
            .iter()
            .map(|score| score.get())
            .collect::<Vec<_>>(),
        [3, 3, 7]
    );
    assert_eq!(
        write.trace.row_keys,
        [
            "base_rows/card-77/work",
            "base_rows/card-76/work",
            "base_rows/card-75/work"
        ]
    );
    assert!(write.trace.weights.is_none());
    assert!(write.trace.verdict.is_none());
    assert!(write.trace.diagnostics.is_empty());
    assert_eq!(entropy.remaining(), 0);
    store.assert_finished();
}

#[test]
fn entropy_failure_and_invalid_deck_produce_no_start() {
    let (service, store, _) = services(presented(3), [0, 0]);
    assert_eq!(
        execute_confirm(&service, outcome_command(3)).unwrap_err(),
        LifecycleError
    );
    assert!(store.starts.lock().unwrap().is_empty());
    store.assert_finished();

    let release = fixture::active("a", 3, false);
    let words = Words::new([10]);
    assert!(draw::draw::<3>(&release.release.snapshot, &[], &words).is_err());
    assert_eq!(words.remaining(), 1);

    let release = fixture::deck("a", 3, None);
    let words = Words::new([u32::MAX; 64]);
    assert!(draw::draw::<3>(&release.release.snapshot, &[], &words).is_err());
    assert_eq!(words.remaining(), 0);
}

#[test]
fn committed_replay_ignores_new_screening_preconditions_and_compares_all_selections() {
    let original = saved();
    let steps =
        (0..4).map(|_| Step::Confirmation(Confirmation::Committed(Box::new(original.clone()))));
    let (service, store, _) = services(steps, []);
    let request = outcome_command(1);
    let ConfirmOutcome::Replay(replay) = execute_confirm(&service, request.clone()).unwrap() else {
        panic!("committed replay must survive stale generation and absent policy")
    };
    assert_eq!(replay.id, original.id);
    assert_eq!(replay.baseline, original.baseline);
    for selection in [
        Selection {
            category: Category::Life,
            ..request.selection.clone()
        },
        Selection {
            question_type: Intent::Direction,
            ..request.selection.clone()
        },
        Selection {
            relationship_status: Some("single".parse().unwrap()),
            ..request.selection.clone()
        },
    ] {
        assert!(matches!(
            execute_confirm(
                &service,
                ConfirmCommand {
                    selection,
                    ..request.clone()
                }
            )
            .unwrap(),
            ConfirmOutcome::SelectionConflict
        ));
    }
    store.assert_finished();
    assert!(store.starts.lock().unwrap().is_empty());
}

#[test]
fn expired_pending_and_no_active_release_stop_before_entropy() {
    let (service, store, _) = services(
        [
            Step::Confirmation(Confirmation::ExpiredPending),
            pending(3, ScreenedSource::Typed),
            Step::Active(None),
            pending(3, ScreenedSource::Typed),
        ],
        [],
    );
    assert!(matches!(
        execute_confirm(&service, outcome_command(3)).unwrap(),
        ConfirmOutcome::Rescreen
    ));
    assert!(matches!(
        execute_confirm(&service, outcome_command(3)).unwrap(),
        ConfirmOutcome::Unavailable
    ));
    store.assert_finished();
}

#[test]
fn rollback_generation_requires_guarded_refresh_and_a_new_command() {
    let steps = [
        pending(3, ScreenedSource::Typed),
        Step::Active(Some(fixture::deck("a", 5, None))),
        Step::Policy(Some(policy(6, 1))),
        Step::Refresh {
            from: 3,
            to: 5,
            result: RefreshResult::Refreshed,
        },
    ]
    .into_iter()
    .chain(presented(5))
    .chain([Step::Start(Ok(None))]);
    let (service, store, entropy) = services(steps, [0; 3]);
    let ConfirmOutcome::Reconfirm(options) = execute_confirm(&service, outcome_command(5)).unwrap()
    else {
        panic!("a guessed generation must not substitute for the saved presentation")
    };
    assert_eq!(options.release_generation, 5);
    assert_eq!(entropy.remaining(), 3);
    assert!(store.starts.lock().unwrap().is_empty());
    assert!(matches!(
        execute_confirm(&service, outcome_command(5)).unwrap(),
        ConfirmOutcome::Created(_)
    ));
    store.assert_finished();
}

#[test]
fn stale_policy_or_predefined_revision_beats_release_refresh() {
    let source = ScreenedSource::Predefined {
        suggestion_id: "suggestion-one".into(),
        text_revision: 1,
        text_digest: [42; 32],
        configured_pair: ContextKey {
            category: Category::Work,
            intent: Intent::Outcome,
        },
    };
    for (saved_source, current) in [
        (ScreenedSource::Typed, policy(8, 1)),
        (source, policy(6, 3)),
    ] {
        let (service, store, _) = services(
            [
                pending(3, saved_source.clone()),
                Step::Active(Some(fixture::deck("a", 5, None))),
                Step::Policy(Some(current)),
                pending(3, saved_source),
            ],
            [],
        );
        assert!(matches!(
            execute_confirm(&service, outcome_command(5)).unwrap(),
            ConfirmOutcome::Rescreen
        ));
        store.assert_finished();
    }
}

#[test]
fn stale_screening_reported_at_start_or_refresh_wins_the_release_race() {
    let steps = presented(3)
        .into_iter()
        .chain([Step::Start(Ok(Some(StartCommit::ScreeningStale)))])
        .chain([
            pending(3, ScreenedSource::Typed),
            Step::Active(Some(fixture::deck("b", 4, None))),
            Step::Policy(Some(policy(6, 1))),
            Step::Refresh {
                from: 3,
                to: 4,
                result: RefreshResult::ScreeningStale,
            },
        ]);
    let (service, store, entropy) = services(steps, [0; 3]);
    for _ in 0..2 {
        assert!(matches!(
            execute_confirm(&service, outcome_command(3)).unwrap(),
            ConfirmOutcome::Rescreen
        ));
    }
    assert_eq!(store.starts.lock().unwrap().len(), 1);
    assert_eq!(entropy.remaining(), 0);
    store.assert_finished();
}

#[test]
fn release_racing_start_reobserves_the_release_without_another_draw() {
    let steps = presented(3)
        .into_iter()
        .chain([Step::Start(Ok(Some(StartCommit::ReleaseStale)))])
        .chain([
            pending(3, ScreenedSource::Typed),
            Step::Active(Some(fixture::deck("b", 4, None))),
            Step::Policy(Some(policy(6, 1))),
            Step::Refresh {
                from: 3,
                to: 4,
                result: RefreshResult::Refreshed,
            },
        ]);
    let (service, store, _) = services(steps, [0; 3]);
    let ConfirmOutcome::Reconfirm(options) = execute_confirm(&service, outcome_command(3)).unwrap()
    else {
        panic!("request requires explicit confirmation of the new options")
    };
    assert_eq!(options.release_generation, 4);
    assert_eq!(store.starts.lock().unwrap().len(), 1);
    store.assert_finished();
}

#[test]
fn overlapping_start_returns_only_the_committed_winners_cards() {
    let original = saved();
    let steps = presented(3)
        .into_iter()
        .chain([Step::Start(Ok(Some(StartCommit::Existing(Box::new(
            original.clone(),
        )))))]);
    let (service, store, _) = services(steps, [1, 2, 3]);
    let ConfirmOutcome::Replay(reading) = execute_confirm(&service, outcome_command(3)).unwrap()
    else {
        panic!("the committed winner must be returned")
    };
    let starts = store.starts.lock().unwrap();
    assert_ne!(starts[0].baseline.cards, original.baseline.cards);
    assert_eq!(reading.id, original.id);
    assert_eq!(reading.baseline, original.baseline);
    store.assert_finished();
}

#[test]
fn failed_write_returns_no_candidate_and_can_retry() {
    let steps = presented(3)
        .into_iter()
        .chain([Step::Start(Err(StoreError::Unavailable))])
        .chain(presented(3))
        .chain([Step::Start(Ok(None))]);
    let (service, store, _) = services(steps, [0; 6]);
    assert_eq!(
        execute_confirm(&service, outcome_command(3)).unwrap_err(),
        LifecycleError
    );
    assert!(matches!(
        execute_confirm(&service, outcome_command(3)).unwrap(),
        ConfirmOutcome::Created(_)
    ));
    store.assert_finished();
}

#[test]
fn sampler_excludes_the_three_baseline_cards_from_the_remaining_75() {
    let release = fixture::deck("a", 3, None);
    let excluded: [CardKey; 3] = ["card-77", "card-76", "card-75"].map(|key| key.parse().unwrap());
    let words = Words::new([u32::MAX, 74]);
    assert_eq!(
        draw::draw::<1>(&release.release.snapshot, &excluded, &words).unwrap()[0].as_str(),
        "card-74"
    );
    assert_eq!(words.remaining(), 0);
    let duplicate = [excluded[0].clone(), excluded[0].clone()];
    assert!(draw::draw::<1>(&release.release.snapshot, &duplicate, &words).is_err());
}

#[test]
fn retry_after_a_lost_refresh_response_can_present_the_same_current_generation() {
    let active = fixture::deck("b", 5, None);
    let (service, store, words) = services(
        [
            pending_on(&active, ScreenedSource::Typed),
            Step::Active(Some(active)),
            Step::Policy(Some(policy(6, 1))),
            Step::Refresh {
                from: 5,
                to: 5,
                result: RefreshResult::Refreshed,
            },
        ],
        [13],
    );
    let ConfirmOutcome::Reconfirm(options) = execute_confirm(&service, outcome_command(3)).unwrap()
    else {
        panic!("the browser needs the current options after losing a refresh response")
    };
    assert_eq!(options.release_generation, 5);
    assert!(options.relationship_statuses.iter().any(|status| {
        status.key.as_str() == "published_new" && status.label == "สถานะ b published_new"
    }));
    assert_eq!(words.remaining(), 1);
    store.assert_finished();
}

#[test]
fn committed_winner_during_preflight_beats_stale_policy_or_refresh() {
    let winner = saved();
    let (service, store, _) = services(
        [
            pending(3, ScreenedSource::Typed),
            Step::Active(Some(fixture::deck("b", 4, None))),
            Step::Policy(Some(policy(7, 1))),
            Step::Confirmation(Confirmation::Committed(Box::new(winner.clone()))),
            pending(3, ScreenedSource::Typed),
            Step::Active(Some(fixture::deck("b", 4, None))),
            Step::Policy(Some(policy(6, 1))),
            Step::Refresh {
                from: 3,
                to: 4,
                result: RefreshResult::Committed(Box::new(winner.clone())),
            },
        ],
        [],
    );
    for _ in 0..2 {
        let ConfirmOutcome::Replay(reading) =
            execute_confirm(&service, outcome_command(3)).unwrap()
        else {
            panic!("preflight and refresh must both return the authorized winner")
        };
        assert_eq!(reading.id, winner.id);
        assert_eq!(reading.baseline, winner.baseline);
    }
    store.assert_finished();
}

#[test]
fn reselect_options_match_the_release_and_never_draw_or_relabel_a_suggestion() {
    let current = fixture::deck("b", 5, None);
    let typed_life = ConfirmCommand {
        selection: Selection {
            category: Category::Life,
            ..outcome_command(5).selection
        },
        ..outcome_command(5)
    };
    let mut missing_status = command(Category::Love, None);
    missing_status.release_generation = 5;
    let predefined = ScreenedSource::Predefined {
        suggestion_id: "suggestion-one".into(),
        text_revision: 1,
        text_digest: [42; 32],
        configured_pair: ContextKey {
            category: Category::Life,
            intent: Intent::Outcome,
        },
    };
    let cases = [
        (typed_life, ScreenedSource::Typed, SelectionProblem::Pair),
        (
            outcome_command(5),
            predefined,
            SelectionProblem::SuggestionPair,
        ),
        (
            missing_status,
            ScreenedSource::Typed,
            SelectionProblem::RelationshipStatus,
        ),
    ];
    for (request, source, expected) in cases {
        let steps = [
            pending_on(&current, source),
            Step::Active(Some(current.clone())),
            Step::Policy(Some(policy(6, 1))),
        ];
        let (service, store, words) = services(steps, [11]);
        let ConfirmOutcome::Reselect { problem, options } =
            execute_confirm(&service, request).unwrap()
        else {
            panic!("expected the released choices for a supported new selection")
        };
        assert_eq!(problem, expected);
        assert_eq!(options.release_generation, 5);
        assert!(options.supported_pairs.iter().all(|pair| current
            .release
            .snapshot
            .mode_for(*pair)
            .is_some()));
        assert!(options
            .relationship_statuses
            .iter()
            .any(|status| status.label == "สถานะ b published_new"));
        assert_eq!(words.remaining(), 1);
        assert!(store.starts.lock().unwrap().is_empty());
        store.assert_finished();
    }
}
```

## Red

Run `cargo test --locked -p backend-client --lib readings::lifecycle::tests`. The new cases fail to compile where they reference the missing `ReadingService`, `ConfirmOutcome`, draw and projection.

## Implementation

In `client/src/readings/lifecycle.rs`, replace everything before `#[derive(Clone, Debug, PartialEq, Eq)]` on `ConfirmCommand` with the block below. Remove `#[cfg(test)]` immediately above the derive on `enum ConfirmationCheck` and immediately above `impl ConfirmCommand`. Keep `#[cfg(test)]` on `mod tests;`. The private evaluator now runs inside `ReadingService::confirm_with`.

```rust
use super::intake::{build_options, check_clearance, ReadingOptions};
use super::store::{
    ActiveRelease, AuthorizedReading, Clearance, Confirmation, IntakeId, PolicyRecord,
    ReadingStore, RefreshResult, ScreenedSource, Selection, SessionProof, StartCommit, StartWrite,
    StoreError,
};
use backend_engine_a::knowledge::Category;
use std::fmt;
use std::sync::Arc;

mod draw;
mod projection;

const MAX_CONFIRMATION_OBSERVATIONS: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LifecycleError;

impl fmt::Display for LifecycleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("reading lifecycle unavailable")
    }
}

impl std::error::Error for LifecycleError {}

impl From<StoreError> for LifecycleError {
    fn from(_: StoreError) -> Self {
        Self
    }
}

pub trait DrawEntropy: Send + Sync {
    fn word(&self) -> Result<u32, LifecycleError>;
}

#[derive(Debug)]
pub enum ConfirmOutcome {
    Created(AuthorizedReading),
    Replay(AuthorizedReading),
    Reselect {
        problem: SelectionProblem,
        options: ReadingOptions,
    },
    Reconfirm(ReadingOptions),
    Rescreen,
    Inaccessible,
    SelectionConflict,
    Unavailable,
}

#[derive(Clone)]
pub struct ReadingService {
    store: Arc<dyn ReadingStore>,
    entropy: Arc<dyn DrawEntropy>,
}

impl ReadingService {
    pub fn new(store: Arc<dyn ReadingStore>) -> Self {
        Self::with_entropy(store, Arc::new(draw::SystemDrawEntropy))
    }

    pub fn with_entropy(store: Arc<dyn ReadingStore>, entropy: Arc<dyn DrawEntropy>) -> Self {
        Self { store, entropy }
    }

    pub async fn confirm(
        &self,
        command: ConfirmCommand,
        proof: Option<&SessionProof>,
    ) -> Result<ConfirmOutcome, LifecycleError> {
        self.confirm_with(command, proof, |clearance, policy, active| {
            check_clearance(clearance, policy).map(|policy| build_options(active, &policy))
        })
        .await
    }

    async fn confirm_with(
        &self,
        command: ConfirmCommand,
        proof: Option<&SessionProof>,
        current_options: impl Fn(&Clearance, &PolicyRecord, &ActiveRelease) -> Option<ReadingOptions>,
    ) -> Result<ConfirmOutcome, LifecycleError> {
        let Some(proof) = proof else {
            return Ok(ConfirmOutcome::Inaccessible);
        };
        let mut refresh_only = false;
        for _ in 0..MAX_CONFIRMATION_OBSERVATIONS {
            let clearance = match self
                .store
                .load_confirmation(&command.intake_id, proof)
                .await?
            {
                Confirmation::Pending(clearance) => clearance,
                Confirmation::Committed(reading) => return Ok(replay(&command, *reading)),
                Confirmation::ExpiredPending => return Ok(ConfirmOutcome::Rescreen),
                Confirmation::Inaccessible => return Ok(ConfirmOutcome::Inaccessible),
            };
            let Some(active) = self.store.load_active().await? else {
                return self
                    .observe_failure(&command, proof, ConfirmOutcome::Unavailable)
                    .await;
            };
            let Some(policy) = self.store.load_policy().await? else {
                return self
                    .observe_failure(&command, proof, ConfirmOutcome::Rescreen)
                    .await;
            };
            let Some(options) = current_options(&clearance, &policy, &active) else {
                return self
                    .observe_failure(&command, proof, ConfirmOutcome::Rescreen)
                    .await;
            };
            let check = command.check(
                &clearance.source,
                clearance.presented_release.generation,
                &active,
            );
            if refresh_only || check == ConfirmationCheck::Reconfirm {
                match self
                    .store
                    .refresh_presentation(
                        &command.intake_id,
                        proof,
                        &policy.identity,
                        clearance.presented_release.generation,
                        &active,
                    )
                    .await?
                {
                    RefreshResult::Refreshed => return Ok(ConfirmOutcome::Reconfirm(options)),
                    RefreshResult::Committed(reading) => return Ok(replay(&command, *reading)),
                    RefreshResult::ScreeningStale => return Ok(ConfirmOutcome::Rescreen),
                    RefreshResult::Inaccessible => return Ok(ConfirmOutcome::Inaccessible),
                    RefreshResult::ReleaseStale => {
                        refresh_only = true;
                        continue;
                    }
                }
            }
            if let ConfirmationCheck::Reselect(problem) = check {
                return Ok(ConfirmOutcome::Reselect { problem, options });
            }
            let snapshot = &active.release.snapshot;
            let keys = draw::draw(snapshot, &[], self.entropy.as_ref())?;
            let (baseline, trace) =
                projection::calculate_baseline(snapshot, &command.selection, keys)?;
            match self
                .store
                .commit_start(StartWrite {
                    intake_id: command.intake_id.clone(),
                    proof: proof.clone(),
                    selection: command.selection.clone(),
                    expected_release: active.identity(),
                    policy: policy.identity,
                    source: clearance.source,
                    baseline,
                    trace,
                })
                .await?
            {
                StartCommit::Created(reading) => return Ok(ConfirmOutcome::Created(*reading)),
                StartCommit::Existing(reading) => return Ok(replay(&command, *reading)),
                StartCommit::ChangedSelection => return Ok(ConfirmOutcome::SelectionConflict),
                StartCommit::ScreeningStale => return Ok(ConfirmOutcome::Rescreen),
                StartCommit::Inaccessible => return Ok(ConfirmOutcome::Inaccessible),
                StartCommit::ReleaseStale => refresh_only = true,
            }
        }
        Err(LifecycleError)
    }

    async fn observe_failure(
        &self,
        command: &ConfirmCommand,
        proof: &SessionProof,
        failure: ConfirmOutcome,
    ) -> Result<ConfirmOutcome, LifecycleError> {
        Ok(
            match self
                .store
                .load_confirmation(&command.intake_id, proof)
                .await?
            {
                Confirmation::Committed(reading) => replay(command, *reading),
                Confirmation::ExpiredPending => ConfirmOutcome::Rescreen,
                Confirmation::Inaccessible => ConfirmOutcome::Inaccessible,
                Confirmation::Pending(_) => failure,
            },
        )
    }
}

fn replay(command: &ConfirmCommand, reading: AuthorizedReading) -> ConfirmOutcome {
    if command.selection == reading.selection {
        ConfirmOutcome::Replay(reading)
    } else {
        ConfirmOutcome::SelectionConflict
    }
}
```

Create `client/src/readings/lifecycle/draw.rs`.

```rust
use super::{DrawEntropy, LifecycleError};
use backend_engine_a::knowledge::{CardKey, ReleaseSnapshot};

const DECK_SIZE: usize = 78;
const WORD_RANGE: u64 = 1u64 << u32::BITS;
const MAX_WORDS_PER_CARD: usize = 64;

pub(super) struct SystemDrawEntropy;

impl DrawEntropy for SystemDrawEntropy {
    fn word(&self) -> Result<u32, LifecycleError> {
        let mut bytes = [0; 4];
        getrandom::getrandom(&mut bytes).map_err(|_| LifecycleError)?;
        Ok(u32::from_le_bytes(bytes))
    }
}

fn sample_index(remaining: usize, entropy: &dyn DrawEntropy) -> Result<usize, LifecycleError> {
    let bound = u64::try_from(remaining).map_err(|_| LifecycleError)?;
    let limit = WORD_RANGE - WORD_RANGE % bound;
    for _ in 0..MAX_WORDS_PER_CARD {
        let word = u64::from(entropy.word()?);
        if word < limit {
            return usize::try_from(word % bound).map_err(|_| LifecycleError);
        }
    }
    Err(LifecycleError)
}

pub(super) fn draw<const N: usize>(
    release: &ReleaseSnapshot,
    excluded: &[CardKey],
    entropy: &dyn DrawEntropy,
) -> Result<[CardKey; N], LifecycleError> {
    let mut pool: Vec<_> = release.card_keys().cloned().collect();
    if pool.len() != DECK_SIZE {
        return Err(LifecycleError);
    }
    for key in excluded {
        let index = pool
            .iter()
            .position(|card| card == key)
            .ok_or(LifecycleError)?;
        pool.swap_remove(index);
    }
    if N > pool.len() {
        return Err(LifecycleError);
    }
    let mut selected = Vec::with_capacity(N);
    for _ in 0..N {
        let index = sample_index(pool.len(), entropy)?;
        selected.push(pool.swap_remove(index));
    }
    selected.try_into().map_err(|_| LifecycleError)
}
```

Create `client/src/readings/lifecycle/projection.rs`.

```rust
use super::super::store::{
    BaselineRecord, ReadingCard, Selection, StageText, TraceDiagnostic, TraceRecord,
};
use super::LifecycleError;
use backend_engine_a::evaluation::{baseline, BaselineOutcome, NeedsOwner, UNAVAILABLE_ANSWER};
use backend_engine_a::knowledge::{CardKey, Position, ReleaseSnapshot};

fn card(release: &ReleaseSnapshot, card_key: CardKey, position: Position) -> ReadingCard {
    ReadingCard {
        display_name: release
            .card_name(&card_key)
            .unwrap_or(UNAVAILABLE_ANSWER)
            .into(),
        card_key,
        position,
    }
}

fn missing_trace(missing: NeedsOwner) -> TraceRecord {
    TraceRecord {
        scores: Vec::new(),
        row_keys: Vec::new(),
        role: None,
        weights: None,
        verdict: None,
        diagnostics: missing
            .diagnostics
            .into_iter()
            .map(|diagnostic| TraceDiagnostic {
                record: diagnostic.record,
                field: diagnostic.field,
            })
            .collect(),
    }
}

pub(super) fn calculate_baseline(
    release: &ReleaseSnapshot,
    selection: &Selection,
    keys: [CardKey; 3],
) -> Result<(BaselineRecord, TraceRecord), LifecycleError> {
    let cards = [
        card(release, keys[0].clone(), Position::Past),
        card(release, keys[1].clone(), Position::Present),
        card(release, keys[2].clone(), Position::Future),
    ];
    let (result, trace) =
        match baseline(release, &selection.context(), keys).map_err(|_| LifecycleError)? {
            BaselineOutcome::Ready(baseline) => (
                StageText::Ready(
                    baseline
                        .readings
                        .into_iter()
                        .map(|part| part.text)
                        .collect(),
                ),
                TraceRecord {
                    scores: baseline.scores.into(),
                    row_keys: baseline
                        .row_keys
                        .into_iter()
                        .map(|key| key.record())
                        .collect(),
                    role: None,
                    weights: None,
                    verdict: None,
                    diagnostics: Vec::new(),
                },
            ),
            BaselineOutcome::NeedsOwner(missing) => (StageText::NeedsOwner, missing_trace(missing)),
        };
    Ok((BaselineRecord { cards, result }, trace))
}
```

## Green

Run `cargo test --locked -p backend-client --lib readings::lifecycle::tests`. Expect 18 tests to pass. The scripted store verifies call order, arguments and returned winners. D1 atomicity, the actual deadline clock and policy revision authority are p1 evidence. The production policy validator is exercised in p2 and assembled in p4.

Run `cargo test --locked -p backend-client` and the standards checks in [00_OVERVIEW](00_OVERVIEW.md). Expect success.
