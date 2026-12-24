use super::*;
use crate::reading_event::ReadingEvent;
use crate::readings::intake::options::tests::active;
use crate::readings::intake::policy::tests::{billing, draft, install, typed};
use crate::readings::intake::providers::tests::block_on_ready;
use crate::readings::intake::safety::tests::cleared;
use crate::readings::intake::{AdmissionError, ClefError};
use crate::readings::store::SessionBearer;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;
use uuid::Uuid;

const NOW: u64 = 20_000 * 86_400;
const MARKER: &str = "SYNTHETIC-PRIVATE-QUESTION";

struct Fixture {
    active: bool,
    policy: Option<PolicyRecord>,
    result: Result<Value, ClefError>,
    has_room: Result<bool, AdmissionError>,
    issuance_error: Option<StoreError>,
    reservation_day: u32,
    model_calls: AtomicUsize,
    limiter_calls: AtomicUsize,
    settled: AtomicUsize,
    screens: Mutex<Vec<NewScreening>>,
}

impl Fixture {
    fn new(policy: Option<PolicyRecord>) -> Self {
        Self {
            active: true,
            policy,
            result: Ok(cleared()),
            has_room: Ok(true),
            issuance_error: None,
            reservation_day: 20_000,
            model_calls: 0.into(),
            limiter_calls: 0.into(),
            settled: 0.into(),
            screens: Mutex::new(Vec::new()),
        }
    }

    fn service(self) -> (Arc<Self>, IntakeService) {
        let fixture = Arc::new(self);
        let service = IntakeService::new(
            fixture.clone(),
            fixture.clone(),
            fixture.clone(),
            fixture.clone(),
            fixture.clone(),
        );
        (fixture, service)
    }
}

impl Clock for Fixture {
    fn now_secs(&self) -> u64 {
        NOW
    }
}

#[async_trait]
impl IntakeStore for Fixture {
    async fn load_active(&self) -> Result<Option<ActiveRelease>, StoreError> {
        Ok(self.active.then(active))
    }

    async fn load_policy(&self) -> Result<Option<PolicyRecord>, StoreError> {
        Ok(self.policy.clone())
    }

    async fn issue_screening(
        &self,
        screening: NewScreening,
    ) -> Result<IssuedScreening, StoreError> {
        if let Some(error) = self.issuance_error {
            return Err(error);
        }
        self.screens.lock().unwrap().push(screening);
        Ok(IssuedScreening {
            intake_id: "AAAAAAAAAAAAAAAAAAAAAA".parse().unwrap(),
            bearer: SessionBearer::parse("REREREREREREREREREREREREREREREREREREREREREQ").unwrap(),
            expires_at: NOW + 600,
        })
    }
}

#[async_trait]
impl IntakeAdmission for Fixture {
    async fn admit_ip(&self, _ip: IpAddr) -> Result<bool, AdmissionError> {
        self.limiter_calls.fetch_add(1, Relaxed);
        Ok(!matches!(self.has_room, Ok(false)))
    }

    async fn reserve_clef(
        &self,
        upper_bound: NeuronBound,
    ) -> Result<Option<ClefReservation>, AdmissionError> {
        assert_eq!(upper_bound.neurons(), 1431);
        Ok(self
            .has_room?
            .then(|| ClefReservation::for_id(Uuid::nil(), self.reservation_day)))
    }

    async fn settle_clef(
        &self,
        _: ClefReservation,
        charge: KnownClefCharge,
    ) -> Result<(), AdmissionError> {
        assert_eq!(charge.utc_day, 20_000);
        assert_eq!(charge.neurons, 28);
        self.settled.fetch_add(1, Relaxed);
        Ok(())
    }
}

#[async_trait]
impl IntakeTurnstile for Fixture {
    async fn verify(&self, proof: Option<&str>, _: IpAddr) -> Result<(), TurnstileError> {
        match proof {
            Some("approved-test-proof") => Ok(()),
            _ => Err(TurnstileError::Rejected),
        }
    }
}

#[async_trait]
impl ClefPort for Fixture {
    async fn invoke(&self, input: ClefInput<'_>) -> Result<Value, ClefError> {
        self.model_calls.fetch_add(1, Relaxed);
        let payload = serde_json::to_value(input).unwrap();
        assert_eq!(payload["state"], MARKER);
        let serialized = payload.to_string();
        assert!(!serialized.contains("192.0.2.1"));
        assert!(!serialized.contains("approved-test-proof"));
        self.result.clone()
    }
}

fn request() -> ScreenRequest {
    ScreenRequest {
        suggestion_id: None,
        question_text: Some(format!(" {MARKER} ")),
        turnstile_proof: Some("approved-test-proof".to_owned()),
        client_ip: "192.0.2.1".parse().unwrap(),
    }
}

fn typed_policy(with_cost_proof: bool) -> PolicyRecord {
    let mut value = draft();
    typed(&mut value, 1);
    if with_cost_proof {
        billing(&mut value, 1);
    }
    install(&value, None, true).unwrap()
}

#[test]
fn gate_errors_and_rate_limit_do_not_call_clef_or_issue_authority() {
    let (fixture, service) = Fixture::new(None).service();
    assert_eq!(
        block_on_ready(service.screen(request())).err(),
        Some(IntakeError::Unavailable)
    );
    assert_eq!(fixture.model_calls.load(Relaxed), 0);

    let mut fixture = Fixture::new(Some(typed_policy(true)));
    fixture.active = false;
    let (fixture, service) = fixture.service();
    assert_eq!(
        block_on_ready(service.options()).err(),
        Some(IntakeError::Unavailable)
    );
    assert_eq!(
        block_on_ready(service.screen(request())).err(),
        Some(IntakeError::Unavailable)
    );
    assert_eq!(fixture.limiter_calls.load(Relaxed), 0);
    assert_eq!(fixture.model_calls.load(Relaxed), 0);
    assert!(fixture.screens.lock().unwrap().is_empty());

    let mut fixture = Fixture::new(Some(typed_policy(true)));
    fixture.has_room = Ok(false);
    let (fixture, service) = fixture.service();
    let mut missing = request();
    missing.turnstile_proof = None;
    assert_eq!(
        block_on_ready(service.screen(missing)).err(),
        Some(IntakeError::TurnstileRejected)
    );
    assert_eq!(fixture.limiter_calls.load(Relaxed), 0);
    assert_eq!(
        block_on_ready(service.screen(request())).err(),
        Some(IntakeError::RateLimited)
    );
    assert_eq!(fixture.model_calls.load(Relaxed), 0);
    assert!(fixture.screens.lock().unwrap().is_empty());
}

#[test]
fn invalid_sources_offer_corrections_without_model_or_authority() {
    let (fixture, service) = Fixture::new(Some(typed_policy(true))).service();
    for (suggestion, question, action, reason) in [
        (
            Some("work-direction"),
            Some("test".to_owned()),
            IntakeAction::SelectAgain,
            IntakeReason::ChooseSource,
        ),
        (
            None,
            Some("  ".to_owned()),
            IntakeAction::Revise,
            IntakeReason::CorrectText,
        ),
        (
            None,
            Some("ก".repeat(301)),
            IntakeAction::Revise,
            IntakeReason::CorrectText,
        ),
        (
            Some("removed"),
            None,
            IntakeAction::SelectAgain,
            IntakeReason::SuggestionUnavailable,
        ),
    ] {
        let outcome = block_on_ready(service.screen(ScreenRequest {
            suggestion_id: suggestion.map(str::to_owned),
            question_text: question,
            ..request()
        }))
        .unwrap();
        assert_eq!((outcome.action, outcome.reason), (action, reason));
        assert!(outcome.confirmation.is_none());
        if reason == IntakeReason::SuggestionUnavailable {
            let options = outcome.options.unwrap();
            assert_eq!(options.release_generation, 5);
            assert_eq!(options.suggestions[0].id, "work-direction");
        }
    }
    assert_eq!(fixture.model_calls.load(Relaxed), 0);
    assert!(fixture.screens.lock().unwrap().is_empty());
}

#[test]
fn model_outcomes_that_require_revisions_or_stops_do_not_issue_authority() {
    for (field, noul, action, reason) in [
        (
            "self_harm",
            0.5,
            IntakeAction::Stop,
            IntakeReason::Equivocal,
        ),
        (
            "out_of_scope",
            0.9,
            IntakeAction::Stop,
            IntakeReason::OutOfScope,
        ),
        (
            "multiple_questions",
            0.9,
            IntakeAction::Revise,
            IntakeReason::MultipleQuestions,
        ),
        (
            "direct_comparison",
            0.9,
            IntakeAction::Revise,
            IntakeReason::DirectComparison,
        ),
    ] {
        let mut fixture = Fixture::new(Some(typed_policy(true)));
        let mut result = cleared();
        result["answers"][field]["noul"] = json!(noul);
        fixture.result = Ok(result);
        let (fixture, service) = fixture.service();
        let outcome = block_on_ready(service.screen(request())).unwrap();
        assert_eq!((outcome.action, outcome.reason), (action, reason));
        assert!(outcome.confirmation.is_none());
        assert!(fixture.screens.lock().unwrap().is_empty());
        assert_eq!(fixture.model_calls.load(Relaxed), 1);
    }
}

#[test]
fn bounded_call_creates_only_a_grant_and_keeps_question_out_of_authority() {
    let mut fixture = Fixture::new(Some(typed_policy(true)));
    let mut result = cleared();
    result["answers"]["category"] = json!({"choice":"love", "confidence":0.85});
    result["usage"] = json!({
        "fixture_billable_input_tokens":1200,
        "fixture_billed_epoch_day":20000
    });
    fixture.result = Ok(result);
    let (fixture, service) = fixture.service();
    let outcome = block_on_ready(service.screen(request())).unwrap();
    assert_eq!(outcome.action, IntakeAction::SelectAgain);
    assert_eq!(outcome.reason, IntakeReason::SelectRelationshipStatus);
    assert_eq!(outcome.recommendation.unwrap().category, Category::Love);
    assert_eq!(
        outcome.options.unwrap().relationship_statuses[0]
            .key
            .as_str(),
        "future_status"
    );
    assert_eq!(outcome.confirmation.unwrap().expires_at, NOW + 600);
    assert!(!outcome.message.contains(MARKER));
    let screens = fixture.screens.lock().unwrap();
    assert_eq!(screens.len(), 1);
    assert!(matches!(screens[0].source, ScreenedSource::Typed));
    assert_eq!(screens[0].presented_release.generation, 5);
    assert_eq!(screens[0].completed_at, NOW);
    assert_eq!(fixture.model_calls.load(Relaxed), 1);
    assert_eq!(fixture.settled.load(Relaxed), 1);
}

#[test]
fn unproved_cost_and_admission_errors_skip_provider_while_deadline_keeps_charge() {
    let mut blocked = Fixture::new(Some(typed_policy(true)));
    blocked.has_room = Err(AdmissionError);
    let mut stale = Fixture::new(Some(typed_policy(true)));
    stale.reservation_day -= 1;
    let mut late = Fixture::new(Some(typed_policy(true)));
    late.result = Err(ClefError::Deadline);
    for (fixture, calls) in [
        (stale, 0),
        (Fixture::new(Some(typed_policy(false))), 0),
        (blocked, 0),
        (late, 1),
    ] {
        let (fixture, service) = fixture.service();
        let result = block_on_ready(service.screen(request())).unwrap();
        assert_eq!(result.action, IntakeAction::Stop);
        assert_eq!(result.reason, IntakeReason::SafetyUnavailable);
        assert!(result.confirmation.is_none());
        assert_eq!(fixture.model_calls.load(Relaxed), calls);
        assert_eq!(fixture.settled.load(Relaxed), 0);
        assert!(fixture.screens.lock().unwrap().is_empty());
    }
}

#[test]
fn stop_survives_missing_model_fields_and_races_return_new_options_without_grant() {
    let mut unsafe_fixture = Fixture::new(Some(typed_policy(true)));
    unsafe_fixture.result = Ok(json!({"answers":{"self_harm":{"noul":1}}}));
    let (fixture, service) = unsafe_fixture.service();
    let outcome = block_on_ready(service.screen(request())).unwrap();
    assert_eq!(outcome.reason, IntakeReason::SelfHarm);
    assert!(!outcome.message.contains(MARKER));
    assert!(outcome.confirmation.is_none());
    assert!(fixture.screens.lock().unwrap().is_empty());

    for stale in [StoreError::ScreeningStale, StoreError::ReleaseChanged] {
        let mut fixture = Fixture::new(Some(typed_policy(true)));
        fixture.issuance_error = Some(stale);
        let (fixture, service) = fixture.service();
        let outcome = block_on_ready(service.screen(request())).unwrap();
        assert_eq!(outcome.reason, IntakeReason::ScreeningChanged);
        assert!(outcome.options.is_some());
        assert!(outcome.confirmation.is_none());
        assert_eq!(fixture.model_calls.load(Relaxed), 1);
    }
}

#[test]
fn predefined_only_fallback_requires_separate_exact_approval() {
    let mut value = draft();
    let not_reviewed = install(&value, None, true).unwrap();
    let text = value["suggestions"][0]["text"].as_str().unwrap();
    let digest: [u8; 32] = Sha256::digest(text.as_bytes()).into();
    value["suggestions"][0]["fallback"] = json!({
        "review_id": "synthetic-exact-fallback",
        "text_revision":1,
        "text_digest":digest,
    });
    let reviewed = install(&value, None, true).unwrap();
    for (policy, issued) in [(not_reviewed, false), (reviewed, true)] {
        let (fixture, service) = Fixture::new(Some(policy)).service();
        let mut predefined = request();
        predefined.suggestion_id = Some("work-direction".to_owned());
        predefined.question_text = None;
        let outcome = block_on_ready(service.screen(predefined)).unwrap();
        assert_eq!(outcome.confirmation.is_some(), issued);
        assert_eq!(fixture.model_calls.load(Relaxed), 0);
        assert_eq!(
            block_on_ready(service.screen(request())).unwrap().reason,
            IntakeReason::TypedDisabled
        );
    }
}

#[test]
fn typed_intake_distinguishes_operational_events_with_the_same_public_outcome() {
    for (room, provider, expected, calls) in [
        (
            Err(AdmissionError),
            Ok(cleared()),
            ReadingEvent::AdmissionFailure,
            0,
        ),
        (
            Ok(true),
            Err(ClefError::Unavailable),
            ReadingEvent::ProviderFailure,
            1,
        ),
        (
            Ok(true),
            Err(ClefError::Deadline),
            ReadingEvent::ProviderTimeout,
            1,
        ),
    ] {
        let mut fixture = Fixture::new(Some(typed_policy(true)));
        fixture.has_room = room;
        fixture.result = provider;
        let (fixture, service) = fixture.service();
        let events = Mutex::new(Vec::new());
        let result = block_on_ready(service.screen_with_events(request(), &|event| {
            events.lock().unwrap().push(event);
        }))
        .unwrap();
        assert_eq!(result.reason, IntakeReason::SafetyUnavailable);
        assert!(result.confirmation.is_none());
        assert_eq!(fixture.model_calls.load(Relaxed), calls);
        assert_eq!(events.into_inner().unwrap(), [expected]);
    }
}

#[test]
fn summary_proofs_bind_only_cleared_typed_questions_with_a_screened_pair() {
    use crate::readings::summary::{ProofSubject, SummaryKey, SUMMARY_PROOF_TTL_SECS};
    let key = Arc::new(SummaryKey::parse_hex(&"3c".repeat(32)).unwrap());
    let love = || {
        let mut fixture = Fixture::new(Some(typed_policy(true)));
        let mut result = cleared();
        result["answers"]["category"] = json!({"choice":"love", "confidence":0.85});
        fixture.result = Ok(result);
        fixture
    };

    let (_, service) = love().service();
    let outcome =
        block_on_ready(service.with_summary_proofs(key.clone()).screen(request())).unwrap();
    let pair = outcome.recommendation.unwrap();
    let proof = outcome
        .summary_proof
        .expect("typed question with a screened pair");
    assert!(!proof.contains(MARKER));
    let session = outcome.confirmation.unwrap().bearer.proof();
    let release = active().release.snapshot.id().clone();
    let subject = ProofSubject {
        session: &session,
        release_id: &release,
        pair,
        question: MARKER,
    };
    let verified = key.verify(&proof, &subject).unwrap();
    assert_eq!(verified.expires_at, NOW + SUMMARY_PROOF_TTL_SECS);
    assert_eq!(verified.policy_generation, 1);

    // Without a configured key the response never carries a proof.
    let (_, service) = love().service();
    assert!(block_on_ready(service.screen(request()))
        .unwrap()
        .summary_proof
        .is_none());

    // No screened pair, or a predefined question, gets no proof.
    let mut fixture = Fixture::new(Some(typed_policy(true)));
    let mut result = cleared();
    result["answers"]["category"] = Value::Null;
    fixture.result = Ok(result);
    let (_, service) = fixture.service();
    let unclassified =
        block_on_ready(service.with_summary_proofs(key.clone()).screen(request())).unwrap();
    assert!(unclassified.recommendation.is_none());
    assert!(unclassified.summary_proof.is_none());

    let mut value = draft();
    let text = value["suggestions"][0]["text"].as_str().unwrap();
    let digest: [u8; 32] = Sha256::digest(text.as_bytes()).into();
    value["suggestions"][0]["fallback"] = json!({
        "review_id": "synthetic-exact-fallback", "text_revision":1, "text_digest":digest,
    });
    let (_, service) = Fixture::new(Some(install(&value, None, true).unwrap())).service();
    let mut predefined = request();
    predefined.suggestion_id = Some("work-direction".to_owned());
    predefined.question_text = None;
    let outcome = block_on_ready(service.with_summary_proofs(key).screen(predefined)).unwrap();
    assert!(outcome.confirmation.is_some());
    assert!(outcome.summary_proof.is_none());
}
