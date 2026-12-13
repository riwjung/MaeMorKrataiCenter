mod fixture;

use super::*;
use backend_engine_a::knowledge::{ContextKey, Intent};

fn command(category: Category, status: Option<&str>) -> ConfirmCommand {
    ConfirmCommand {
        intake_id: "AAAAAAAAAAAAAAAAAAAAAA".parse().unwrap(),
        release_generation: 3,
        selection: Selection {
            category,
            question_type: Intent::Direction,
            relationship_status: status.map(|key| key.parse().unwrap()),
        },
    }
}

#[test]
fn typed_selection_can_change_to_another_supported_pair() {
    let release = fixture::active("a", 3, false);
    for category in [Category::Work, Category::Money] {
        assert_eq!(
            command(category, None).check(&ScreenedSource::Typed, 3, &release),
            ConfirmationCheck::Eligible
        );
    }
    assert_eq!(
        command(Category::Life, None).check(&ScreenedSource::Typed, 3, &release),
        ConfirmationCheck::Reselect(SelectionProblem::Pair)
    );
}

#[test]
fn a_predefined_suggestion_keeps_the_configured_pair() {
    let release = fixture::active("a", 3, false);
    let source = ScreenedSource::Predefined {
        suggestion_id: "suggestion-one".to_owned(),
        text_revision: 1,
        text_digest: [2; 32],
        configured_pair: ContextKey {
            category: Category::Work,
            intent: Intent::Direction,
        },
    };
    assert_eq!(
        command(Category::Money, None).check(&source, 3, &release),
        ConfirmationCheck::Reselect(SelectionProblem::SuggestionPair)
    );
    assert_eq!(
        command(Category::Work, None).check(&source, 3, &release),
        ConfirmationCheck::Eligible
    );
    let ScreenedSource::Predefined {
        suggestion_id,
        text_revision,
        text_digest,
        ..
    } = source
    else {
        unreachable!()
    };
    let retired = ScreenedSource::Predefined {
        suggestion_id,
        text_revision,
        text_digest,
        configured_pair: ContextKey {
            category: Category::Life,
            intent: Intent::Direction,
        },
    };
    assert_eq!(
        command(Category::Life, None).check(&retired, 3, &release),
        ConfirmationCheck::Reselect(SelectionProblem::SuggestionPair)
    );
}

#[test]
fn love_accepts_only_the_presented_release_status_keys() {
    let a = fixture::active("a", 3, false);
    let b = fixture::active("b", 3, true);
    for status in [None, Some("published_new"), Some("unknown")] {
        assert_eq!(
            command(Category::Love, status).check(&ScreenedSource::Typed, 3, &a),
            ConfirmationCheck::Reselect(SelectionProblem::RelationshipStatus)
        );
    }
    assert_eq!(
        command(Category::Love, Some("published_new")).check(&ScreenedSource::Typed, 3, &b),
        ConfirmationCheck::Eligible
    );
    assert_eq!(
        command(Category::Work, Some("single")).check(&ScreenedSource::Typed, 3, &a),
        ConfirmationCheck::Reselect(SelectionProblem::RelationshipStatus)
    );
}

#[test]
fn old_or_guessed_generation_requires_reconfirmation() {
    let rolled_back_a = fixture::active("a", 5, false);
    let mut request = command(Category::Work, None);
    assert_eq!(
        request.check(&ScreenedSource::Typed, 3, &rolled_back_a),
        ConfirmationCheck::Reconfirm
    );
    request.release_generation = 5;
    assert_eq!(
        request.check(&ScreenedSource::Typed, 3, &rolled_back_a),
        ConfirmationCheck::Reconfirm
    );
    assert_eq!(
        request.check(&ScreenedSource::Typed, 5, &rolled_back_a),
        ConfirmationCheck::Eligible
    );
}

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

use store::ExpansionReply;

fn saved_with_baseline(active: &ActiveRelease, selection: Selection) -> AuthorizedReading {
    let (baseline, _) = projection::calculate_baseline(
        &active.release.snapshot,
        &selection,
        ["card-01", "card-02", "card-76"].map(|key| key.parse().unwrap()),
    )
    .unwrap();
    AuthorizedReading {
        release_id: active.release.snapshot.id().clone(),
        selection,
        baseline,
        ..saved()
    }
}

#[test]
fn expansion_uses_pinned_release_and_preserves_stored_baseline_text() {
    let mut original = saved();
    original.baseline.result = StageText::Ready(vec![
        "ข้อความเดิมหนึ่ง".into(),
        "ข้อความเดิมสอง".into(),
        "ข้อความเดิมสาม".into(),
    ]);
    let pinned = fixture::deck("a", 3, None).release;
    let steps = [
        pending(3, ScreenedSource::Typed),
        Step::Active(Some(fixture::deck("b", 4, None))),
        Step::Policy(Some(policy(6, 1))),
        Step::Refresh {
            from: 3,
            to: 4,
            result: RefreshResult::Refreshed,
        },
        Step::Reading(Some(Box::new(original.clone()))),
        Step::Published(pinned),
        Step::Expansion(ExpansionReply::Save(Box::new(original.clone()))),
    ];
    let (service, store, words) = services(steps, [0]);
    assert!(matches!(
        execute_confirm(&service, outcome_command(3)).unwrap(),
        ConfirmOutcome::Reconfirm(_)
    ));
    let ExpandOutcome::Ready(reading) = run(service.expand(&original.id, Some(&proof()))).unwrap()
    else {
        panic!("expected saved expansion")
    };
    assert_eq!(reading.baseline, original.baseline);
    let stage = reading.expansion.unwrap();
    assert_eq!(stage.card.display_name, "ไพ่ a card-75");
    assert_eq!(stage.card.position, Position::Expansion);
    assert_eq!(stage.advice_target, None);
    assert_eq!(
        stage.result,
        StageText::Ready(vec!["ข้อสรุป a 1".into(), "ความหมาย a card-75".into()])
    );
    let writes = store.expansions.lock().unwrap();
    assert_eq!(writes[0].expected_baseline, original.baseline);
    assert_eq!(
        writes[0]
            .trace
            .scores
            .iter()
            .map(|score| score.get())
            .collect::<Vec<_>>(),
        [3, 3, 3, 7]
    );
    assert_eq!(
        writes[0].trace.row_keys,
        [
            "base_rows/card-00/work",
            "base_rows/card-77/work",
            "base_rows/card-76/work",
            "base_rows/card-75/work"
        ]
    );
    let weights = writes[0].trace.weights.as_ref().unwrap();
    assert_eq!(
        (&weights.numerators[..], weights.denominator),
        (&[2, 3, 5][..], 10)
    );
    let verdict = writes[0].trace.verdict.as_ref().unwrap();
    assert_eq!(
        (
            verdict.total_numerator,
            verdict.total_denominator,
            verdict.level.get()
        ),
        (30, 10, 1)
    );
    assert_eq!(words.remaining(), 0);
    store.assert_finished();
}

#[test]
fn rollback_draw_uses_older_keys_and_b_expands_with_its_release_only_status() {
    let active_a = fixture::deck("a", 5, None);
    let pinned_b = fixture::deck("b", 4, None);
    assert!(pinned_b
        .release
        .snapshot
        .card_name(&"card-00".parse().unwrap())
        .is_none());
    let original = saved_with_baseline(
        &pinned_b,
        Selection {
            category: Category::Love,
            question_type: Intent::Direction,
            relationship_status: Some("published_new".parse().unwrap()),
        },
    );
    assert!(active_a
        .release
        .snapshot
        .status_label(original.selection.relationship_status.as_ref().unwrap())
        .is_none());
    let steps = [
        pending(5, ScreenedSource::Typed),
        Step::Active(Some(active_a)),
        Step::Policy(Some(policy(6, 1))),
        Step::Start(Ok(None)),
        Step::Reading(Some(Box::new(original.clone()))),
        Step::Published(pinned_b.release),
        Step::Expansion(ExpansionReply::Save(Box::new(original.clone()))),
    ];
    let (service, store, _) = services(steps, [0, 0, 0, 0]);
    let ConfirmOutcome::Created(new_reading) =
        execute_confirm(&service, outcome_command(5)).unwrap()
    else {
        panic!("expected a reading after rollback")
    };
    assert_eq!(new_reading.baseline.cards[0].display_name, "ไพ่ a card-00");
    let ExpandOutcome::Ready(expanded) = run(service.expand(&original.id, Some(&proof()))).unwrap()
    else {
        panic!("expected expansion on release b")
    };
    assert_eq!(expanded.release_id.as_str(), "b");
    assert_eq!(expanded.baseline, original.baseline);
    let stage = expanded.expansion.unwrap();
    let StageText::Ready(blocks) = stage.result else {
        panic!("expected a ready advice stage")
    };
    assert_eq!(stage.advice_target, Some(Position::Past));
    assert!(stage.card.display_name.starts_with("ไพ่ b "));
    assert_eq!(
        blocks,
        [
            "ความหมาย b published_new b-only-00",
            "คำแนะนำ b published_new b-only-00"
        ]
    );
    store.assert_finished();
}

#[test]
fn needs_owner_baseline_returns_three_cards_without_a_fourth_draw() {
    let release = fixture::deck("a", 3, Some(0));
    let mut expected = saved();
    let (baseline, trace) = projection::calculate_baseline(
        &release.release.snapshot,
        &expected.selection,
        expected
            .baseline
            .cards
            .each_ref()
            .map(|card| card.card_key.clone()),
    )
    .unwrap();
    expected.baseline = baseline;
    let steps = [
        pending(3, ScreenedSource::Typed),
        Step::Active(Some(release)),
        Step::Policy(Some(policy(6, 1))),
        Step::Start(Ok(None)),
        Step::Reading(Some(Box::new(expected.clone()))),
    ];
    let (service, store, words) = services(steps, [0, 0, 0, 17]);
    let ConfirmOutcome::Created(created) = execute_confirm(&service, outcome_command(3)).unwrap()
    else {
        panic!("the unavailable stage must be saved with its three cards")
    };
    assert_eq!(created.baseline, expected.baseline);
    assert_eq!(created.baseline.result, StageText::NeedsOwner);
    assert_eq!(
        store.starts.lock().unwrap()[0].trace.diagnostics[0].field,
        trace.diagnostics[0].field
    );
    let ExpandOutcome::BaselineNeedsOwner(reading) =
        run(service.expand(&expected.id, Some(&proof()))).unwrap()
    else {
        panic!("the unavailable baseline must be returned")
    };
    assert_eq!(reading.baseline, expected.baseline);
    assert!(reading.expansion.is_none());
    assert_eq!(words.remaining(), 1);
    assert!(store.expansions.lock().unwrap().is_empty());
    store.assert_finished();
}

#[test]
fn needs_owner_expansion_saves_its_card_and_replays_the_same_stage() {
    let original = saved();
    let pinned = fixture::deck("a", 3, Some(75)).release;
    let mut committed = original.clone();
    let baseline = projection::reconstruct_baseline(&pinned.snapshot, &committed).unwrap();
    committed.expansion = Some(
        projection::calculate_expansion(&pinned.snapshot, &baseline, "card-75".parse().unwrap())
            .unwrap()
            .0,
    );
    let steps = [
        Step::Reading(Some(Box::new(original.clone()))),
        Step::Published(pinned),
        Step::Expansion(ExpansionReply::Save(Box::new(original.clone()))),
        Step::Reading(Some(Box::new(committed))),
    ];
    let (service, store, words) = services(steps, [0, 91]);
    for _ in 0..2 {
        let ExpandOutcome::Ready(reading) =
            run(service.expand(&original.id, Some(&proof()))).unwrap()
        else {
            panic!("the unavailable expansion must be saved and replayed")
        };
        assert_eq!(reading.baseline, original.baseline);
        let stage = reading.expansion.unwrap();
        assert_eq!(stage.card.card_key.as_str(), "card-75");
        assert_eq!(stage.result, StageText::NeedsOwner);
        assert_eq!(stage.advice_target, None);
    }
    let writes = store.expansions.lock().unwrap();
    assert_eq!(writes.len(), 1);
    assert!(writes[0].trace.scores.is_empty());
    assert_eq!(writes[0].trace.diagnostics[0].field, "score");
    assert_eq!(words.remaining(), 1);
    store.assert_finished();
}

#[test]
fn expansion_returns_the_committed_winner_and_respects_delete_order() {
    let original = saved();
    let pinned = fixture::deck("a", 3, None).release;
    let mut winner = original.clone();
    let baseline = projection::reconstruct_baseline(&pinned.snapshot, &winner).unwrap();
    winner.expansion = Some(
        projection::calculate_expansion(&pinned.snapshot, &baseline, "card-11".parse().unwrap())
            .unwrap()
            .0,
    );
    let steps = [
        Step::Reading(Some(Box::new(original.clone()))),
        Step::Published(pinned.clone()),
        Step::Expansion(ExpansionReply::Return(Ok(ExpansionCommit::Existing(
            Box::new(winner.clone()),
        )))),
        Step::Reading(Some(Box::new(winner.clone()))),
        Step::Reading(Some(Box::new(original.clone()))),
        Step::Published(pinned),
        Step::Expansion(ExpansionReply::Return(Ok(ExpansionCommit::Inaccessible))),
        Step::Reading(None),
    ];
    let (service, store, _) = services(steps, [0, 0]);
    for _ in 0..2 {
        let ExpandOutcome::Ready(reading) =
            run(service.expand(&original.id, Some(&proof()))).unwrap()
        else {
            panic!("expected the committed winner")
        };
        assert_eq!(reading.expansion, winner.expansion);
    }
    for _ in 0..2 {
        assert!(matches!(
            run(service.expand(&original.id, Some(&proof()))).unwrap(),
            ExpandOutcome::Inaccessible
        ));
    }
    let writes = store.expansions.lock().unwrap();
    assert_eq!(writes.len(), 2);
    assert_eq!(writes[0].expansion.card.card_key.as_str(), "card-75");
    store.assert_finished();
}

#[test]
fn expansion_integrity_and_write_errors_leave_no_returned_candidate() {
    let original = saved();
    let steps = [
        Step::Reading(Some(Box::new(original.clone()))),
        Step::Published(fixture::deck("a", 3, Some(0)).release),
        Step::Reading(Some(Box::new(original.clone()))),
        Step::Published(fixture::deck("a", 3, None).release),
        Step::Expansion(ExpansionReply::Return(Err(StoreError::Unavailable))),
        Step::Reading(Some(Box::new(original.clone()))),
        Step::Published(fixture::deck("a", 3, None).release),
        Step::Expansion(ExpansionReply::Save(Box::new(original.clone()))),
    ];
    let (service, store, entropy) = services(steps, [0, 14]);
    for remaining in [2, 1] {
        assert_eq!(
            run(service.expand(&original.id, Some(&proof()))).unwrap_err(),
            LifecycleError
        );
        assert_eq!(entropy.remaining(), remaining);
    }
    assert!(matches!(
        run(service.expand(&original.id, Some(&proof()))).unwrap(),
        ExpandOutcome::Ready(_)
    ));
    assert_eq!(store.expansions.lock().unwrap().len(), 2);
    store.assert_finished();
}

#[test]
fn advice_target_defaults_to_future_with_exact_engine_text() {
    let pinned = fixture::deck("a", 3, None);
    let active = fixture::deck("b", 4, None);
    let original = saved_with_baseline(
        &pinned,
        Selection {
            category: Category::Love,
            question_type: Intent::Direction,
            relationship_status: Some("single".parse().unwrap()),
        },
    );
    let a_options = reading_options(&pinned, None);
    assert_eq!(a_options.relationship_statuses.len(), 1);
    assert_eq!(a_options.relationship_statuses[0].key.as_str(), "single");
    let b_options = reading_options(&active, None);
    assert!(b_options.relationship_statuses.iter().any(|status| {
        status.key.as_str() == "published_new" && status.label == "สถานะ b published_new"
    }));
    let request = ConfirmCommand {
        release_generation: 4,
        ..command(Category::Love, Some("published_new"))
    };
    let steps = [
        pending_on(&active, ScreenedSource::Typed),
        Step::Active(Some(active)),
        Step::Policy(Some(policy(6, 1))),
        Step::Start(Ok(None)),
        Step::Reading(Some(Box::new(original.clone()))),
        Step::Published(pinned.release),
        Step::Expansion(ExpansionReply::Save(Box::new(original.clone()))),
    ];
    let (service, store, _) = services(steps, [0, 0, 0, 7]);
    let ConfirmOutcome::Created(on_b) = execute_confirm(&service, request.clone()).unwrap() else {
        panic!("expected reading with the published B status")
    };
    assert_eq!(on_b.release_id.as_str(), "b");
    assert_eq!(on_b.selection, request.selection);
    assert!(matches!(
        on_b.baseline.result,
        StageText::Ready(parts) if parts[0] == "ความหมาย b published_new b-only-00"
    ));
    let ExpandOutcome::Ready(result) = run(service.expand(&original.id, Some(&proof()))).unwrap()
    else {
        panic!("expected ready advice stage")
    };
    assert_eq!(result.release_id.as_str(), "a");
    assert_eq!(result.selection, original.selection);
    assert_eq!(result.baseline, original.baseline);
    let stage = result.expansion.unwrap();
    assert_eq!(stage.advice_target, Some(Position::Future));
    assert_eq!(
        stage.result,
        StageText::Ready(vec![
            "ความหมาย a single card-07".into(),
            "คำแนะนำ a single card-07".into(),
        ])
    );
    store.assert_finished();
}

#[test]
fn missing_bearer_never_resolves_authority_or_draws() {
    let (service, store, _) = services([], []);
    let id = saved().id;
    assert!(matches!(
        run(service.confirm(outcome_command(3), None)).unwrap(),
        ConfirmOutcome::Inaccessible
    ));
    assert!(run(service.retrieve(&id, None)).unwrap().is_none());
    assert!(matches!(
        run(service.expand(&id, None)).unwrap(),
        ExpandOutcome::Inaccessible
    ));
    assert!(!run(service.delete(&id, None)).unwrap());
    store.assert_finished();
}

#[test]
fn invalid_proof_is_inaccessible_and_valid_proof_can_delete_without_a_challenge() {
    let original = saved();
    let wrong = SessionBearer::parse("AQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQE")
        .unwrap()
        .proof();
    let (service, store, _) = services(
        [
            Step::Reading(None),
            Step::Reading(None),
            Step::Delete(false),
            Step::Reading(Some(Box::new(original.clone()))),
            Step::Delete(true),
            Step::Reading(None),
            Step::Reading(None),
            Step::Delete(false),
            Step::Confirmation(Confirmation::Inaccessible),
        ],
        [],
    );
    assert!(run(service.retrieve(&original.id, Some(&wrong)))
        .unwrap()
        .is_none());
    assert!(matches!(
        run(service.expand(&original.id, Some(&wrong))).unwrap(),
        ExpandOutcome::Inaccessible
    ));
    assert!(!run(service.delete(&original.id, Some(&wrong))).unwrap());
    let authorized = proof();
    let reading = run(service.retrieve(&original.id, Some(&authorized)))
        .unwrap()
        .unwrap();
    assert_eq!(reading.baseline, original.baseline);
    assert!(run(service.delete(&original.id, Some(&authorized))).unwrap());
    assert!(run(service.retrieve(&original.id, Some(&authorized)))
        .unwrap()
        .is_none());
    assert!(matches!(
        run(service.expand(&original.id, Some(&authorized))).unwrap(),
        ExpandOutcome::Inaccessible
    ));
    assert!(!run(service.delete(&original.id, Some(&authorized))).unwrap());
    assert!(matches!(
        execute_confirm(&service, outcome_command(3)).unwrap(),
        ConfirmOutcome::Inaccessible
    ));
    let intake_id = outcome_command(3).intake_id;
    let expected = [wrong.verifier(&intake_id); 3]
        .into_iter()
        .chain([authorized.verifier(&intake_id); 5])
        .map(|verifier| (original.id.clone(), verifier))
        .collect::<Vec<_>>();
    assert_eq!(*store.saved_authority.lock().unwrap(), expected);
    store.assert_finished();
}

#[test]
fn cleanup_failure_leaves_access_closed_and_another_pass_can_retry() {
    let original = saved();
    let (service, store, _) = services(
        [
            Step::Reading(None),
            Step::Purge(PurgeStream::Readings, Err(StoreError::Unavailable)),
            Step::Reading(None),
            Step::Purge(PurgeStream::Readings, Ok(25)),
            Step::Purge(PurgeStream::Readings, Ok(0)),
        ],
        [],
    );
    assert!(run(service.retrieve(&original.id, Some(&proof())))
        .unwrap()
        .is_none());
    assert_eq!(
        run(service.cleanup(PurgeStream::Readings)).unwrap_err(),
        LifecycleError
    );
    assert!(run(service.retrieve(&original.id, Some(&proof())))
        .unwrap()
        .is_none());
    let first_success = run(service.cleanup(PurgeStream::Readings)).unwrap();
    assert_eq!(first_success, 25);
    let following_pass = run(service.cleanup(PurgeStream::Readings)).unwrap();
    assert_eq!(following_pass, 0);
    store.assert_finished();
}
