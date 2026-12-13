---
model: sonnet
effort: medium
reason: "Apply exact Rust, tests and adapter changes for intake and screening issuance."
---

# Task 06. Intake and screening issuance

Read [00_OVERVIEW.md](00_OVERVIEW.md) before changes. Execute this task in a single fresh executor session after plan audit. Apply the files below in order. Treat a deviation from the expected code or output as an audit correction.

Compose active-release reading options and source resolution, Turnstile, strict IP/model admission and independent model safety. The only state write on clearance is issuer metadata. If policy or release changes before the write, return the latest options with no grant and request a fresh submission. Confirmation enforces the applicable selections in P3.

## Harness

Use narrow test ports, synthetic safety fixtures and a fixed epoch clock. The store fixture captures only NewScreening metadata. P1's guard covers actual durable issuances.

Create the implementation file `client/src/readings/intake/service.rs` with only the following temporary contents to register the new tests before applying the implementation.

```rust
#[cfg(test)]
mod tests;
```

Append `mod service;` to `client/src/readings/intake.rs` in this red phase. Create that file if it is absent. Replace the whole file with the cumulative implementation below after the red check.

## Tests

### `client/src/readings/intake/service/tests.rs`

```rust
use super::*;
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
            .then(|| ClefReservation::for_id(Uuid::nil(), 20_000)))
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
    let mut late = Fixture::new(Some(typed_policy(true)));
    late.result = Err(ClefError::Deadline);
    for (fixture, calls) in [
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
```

## Red

```bash
cargo test -p backend-client --locked --lib readings::intake::service::tests
```

Expected failure before implementation. The compiler reports E0405, E0422, E0425 and E0433 for the missing intake service ports and types.

## Implementation

### `client/src/readings/intake.rs`

```rust
mod policy;

pub use policy::{
    check_clearance, inspect_policy_install, install_approved_policy, policy_review_inputs,
    prepare_policy_install, BillingEvidence, Criteria, PolicyError, PolicyInstall, PolicyMode,
    PolicyReviewPlan, Profile, ScopeRules, SuggestionPolicy, SuggestionReviewPlan, ValidatedPolicy,
    CLEF_MODEL,
};
mod options;

pub use options::{
    build_options, reading_options, resolve, source_input, InputIssue, Question, ReadingOptions,
    RelationshipOption, SourceInput, SuggestionOption, UNAVAILABLE_MESSAGE,
};
mod safety;

pub use safety::{evaluate_safety, recommend, SafetyOutcome};
mod admission;

#[cfg(target_arch = "wasm32")]
pub use admission::D1IntakeAdmission;
pub use admission::{
    sql as admission_sql, AdmissionError, ClefReservation, IntakeAdmission, KnownClefCharge,
    LimiterKey, NeuronBound,
};
mod providers;

#[cfg(target_arch = "wasm32")]
pub use providers::WorkerClef;
pub use providers::{
    before_deadline, ClefError, ClefInput, ClefPort, GuardTurnstile, IntakeTurnstile,
    TurnstileError, CLEF_DEADLINE_MS,
};
mod service;

pub use service::{
    IntakeAction, IntakeError, IntakeOutcome, IntakeReason, IntakeService, IntakeStore,
    ScreenRequest,
};
```
### `client/src/readings/intake/service.rs`

```rust
use super::{
    build_options, evaluate_safety, reading_options, recommend, resolve, source_input, ClefInput,
    ClefPort, ClefReservation, InputIssue, IntakeAdmission, IntakeTurnstile, KnownClefCharge,
    NeuronBound, PolicyMode, Question, ReadingOptions, SafetyOutcome, TurnstileError,
    ValidatedPolicy,
};
use crate::ports::Clock;
use crate::readings::store::{
    ActiveRelease, IssuedScreening, NewScreening, PolicyRecord, ReadingStore, ScreenedSource,
    StoreError,
};
use async_trait::async_trait;
use backend_engine_a::knowledge::{Category, ContextKey};
use serde_json::Value;
use std::net::IpAddr;
use std::sync::Arc;

#[async_trait]
pub trait IntakeStore: Send + Sync {
    async fn load_active(&self) -> Result<Option<ActiveRelease>, StoreError>;
    async fn load_policy(&self) -> Result<Option<PolicyRecord>, StoreError>;
    async fn issue_screening(&self, screening: NewScreening)
        -> Result<IssuedScreening, StoreError>;
}

#[async_trait]
impl<S: ReadingStore + ?Sized> IntakeStore for S {
    async fn load_active(&self) -> Result<Option<ActiveRelease>, StoreError> {
        ReadingStore::load_active(self).await
    }

    async fn load_policy(&self) -> Result<Option<PolicyRecord>, StoreError> {
        ReadingStore::load_policy(self).await
    }

    async fn issue_screening(
        &self,
        screening: NewScreening,
    ) -> Result<IssuedScreening, StoreError> {
        ReadingStore::issue_screening(self, screening).await
    }
}

pub struct ScreenRequest {
    pub suggestion_id: Option<String>,
    pub question_text: Option<String>,
    pub turnstile_proof: Option<String>,
    pub client_ip: IpAddr,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum IntakeError {
    Unavailable,
    TurnstileRejected,
    RateLimited,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum IntakeAction {
    Proceed,
    SelectAgain,
    Revise,
    Stop,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum IntakeReason {
    Ready,
    SelectClassification,
    SelectRelationshipStatus,
    ChooseSource,
    CorrectText,
    SuggestionUnavailable,
    ScreeningChanged,
    TypedDisabled,
    SelfHarm,
    OutOfScope,
    Equivocal,
    MultipleQuestions,
    DirectComparison,
    SafetyUnavailable,
}

pub struct IntakeOutcome {
    pub action: IntakeAction,
    pub reason: IntakeReason,
    pub message: String,
    pub options: Option<ReadingOptions>,
    pub recommendation: Option<ContextKey>,
    pub confirmation: Option<IssuedScreening>,
}

impl IntakeOutcome {
    fn new(action: IntakeAction, reason: IntakeReason, message: impl Into<String>) -> Self {
        Self {
            action,
            reason,
            message: message.into(),
            options: None,
            recommendation: None,
            confirmation: None,
        }
    }
}

pub struct IntakeService {
    store: Arc<dyn IntakeStore>,
    admission: Arc<dyn IntakeAdmission>,
    turnstile: Arc<dyn IntakeTurnstile>,
    clef: Arc<dyn ClefPort>,
    clock: Arc<dyn Clock>,
}

impl IntakeService {
    pub fn new(
        store: Arc<dyn IntakeStore>,
        admission: Arc<dyn IntakeAdmission>,
        turnstile: Arc<dyn IntakeTurnstile>,
        clef: Arc<dyn ClefPort>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            store,
            admission,
            turnstile,
            clef,
            clock,
        }
    }

    pub async fn options(&self) -> Result<ReadingOptions, IntakeError> {
        let active = self.active().await?;
        let policy = self.policy().await?;
        Ok(reading_options(&active, policy.as_ref()))
    }

    pub async fn screen(&self, request: ScreenRequest) -> Result<IntakeOutcome, IntakeError> {
        let active = self.active().await?;
        let input = match source_input(
            request.suggestion_id.as_deref(),
            request.question_text.as_deref(),
        ) {
            Ok(input) => input,
            Err(issue) => return Ok(input_outcome(issue)),
        };
        let policy = self
            .policy()
            .await?
            .filter(|policy| policy.mode() != PolicyMode::Closed)
            .ok_or(IntakeError::Unavailable)?;
        let question = match resolve(input, &active, &policy) {
            Ok(question) => question,
            Err(issue) => {
                let mut result = input_outcome(issue);
                if issue == InputIssue::ReselectSuggestion {
                    result.options = Some(build_options(&active, &policy));
                }
                return Ok(result);
            }
        };
        self.turnstile
            .verify(request.turnstile_proof.as_deref(), request.client_ip)
            .await
            .map_err(|error| match error {
                TurnstileError::Rejected => IntakeError::TurnstileRejected,
                TurnstileError::Unavailable => IntakeError::Unavailable,
            })?;
        if !self
            .admission
            .admit_ip(request.client_ip)
            .await
            .map_err(|_| IntakeError::Unavailable)?
        {
            return Err(IntakeError::RateLimited);
        }

        let (result, settlement) = self.infer(&question, &policy).await;
        let outcome = rejection(
            evaluate_safety(policy.profile(), &question, result.as_ref()),
            &policy,
        );
        let completed_at = self.clock.now_secs();
        if let Some((reservation, charge)) = settlement {
            let _ = self.admission.settle_clef(reservation, charge).await;
        }
        if let Some(outcome) = outcome {
            return Ok(outcome);
        }
        let options = build_options(&active, &policy);
        let recommendation = recommend(&question, result.as_ref(), &options);
        let source = match question {
            Question::Typed(_) => ScreenedSource::Typed,
            Question::Predefined(id, entry) => entry.screened_source(id),
        };
        let confirmation = match self
            .store
            .issue_screening(NewScreening {
                source,
                policy: policy.identity,
                presented_release: active.identity(),
                completed_at,
            })
            .await
        {
            Ok(confirmation) => confirmation,
            Err(StoreError::ReleaseChanged | StoreError::ScreeningStale) => {
                let mut outcome = IntakeOutcome::new(
                    IntakeAction::SelectAgain,
                    IntakeReason::ScreeningChanged,
                    "ตัวเลือกหรือนโยบายเปลี่ยนแล้ว กรุณาส่งคำถามใหม่",
                );
                outcome.options = Some(self.options().await?);
                return Ok(outcome);
            }
            Err(_) => return Err(IntakeError::Unavailable),
        };

        let mut outcome = match recommendation {
            Some(pair) if pair.category == Category::Love => IntakeOutcome::new(
                IntakeAction::SelectAgain,
                IntakeReason::SelectRelationshipStatus,
                "กรุณาเลือกสถานะความสัมพันธ์และยืนยันก่อนเปิดไพ่",
            ),
            Some(_) => IntakeOutcome::new(
                IntakeAction::Proceed,
                IntakeReason::Ready,
                "กรุณายืนยันตัวเลือกก่อนเปิดไพ่",
            ),
            None => IntakeOutcome::new(
                IntakeAction::SelectAgain,
                IntakeReason::SelectClassification,
                "กรุณาเลือกหมวดและประเภทคำถามก่อนเปิดไพ่",
            ),
        };
        outcome.confirmation = Some(confirmation);
        outcome.recommendation = recommendation;
        outcome.options = Some(options);
        Ok(outcome)
    }

    async fn active(&self) -> Result<ActiveRelease, IntakeError> {
        self.store
            .load_active()
            .await
            .map_err(|_| IntakeError::Unavailable)?
            .ok_or(IntakeError::Unavailable)
    }

    async fn policy(&self) -> Result<Option<ValidatedPolicy>, IntakeError> {
        let record = self
            .store
            .load_policy()
            .await
            .map_err(|_| IntakeError::Unavailable)?;
        Ok(record.and_then(|record| ValidatedPolicy::from_record(record).ok()))
    }

    async fn infer(
        &self,
        question: &Question<'_>,
        policy: &ValidatedPolicy,
    ) -> (Option<Value>, Option<(ClefReservation, KnownClefCharge)>) {
        let Some(evidence) = policy.billing() else {
            return (None, None);
        };
        let Some(bound) = NeuronBound::reviewed(evidence) else {
            return (None, None);
        };
        let Ok(Some(reservation)) = self.admission.reserve_clef(bound).await else {
            return (None, None);
        };
        let payload = ClefInput::for_question(question.text(), policy.profile());
        let dispatch_secs = self.clock.now_secs();
        let Ok(result) = self.clef.invoke(payload).await else {
            return (None, None);
        };
        let response_at = self.clock.now_secs();
        let settlement = KnownClefCharge::from_report(
            evidence,
            &result,
            &reservation,
            dispatch_secs,
            response_at,
        )
        .map(|charge| (reservation, charge));
        (Some(result), settlement)
    }
}

fn input_outcome(issue: InputIssue) -> IntakeOutcome {
    let (action, reason, message) = match issue {
        InputIssue::ChooseSource => (
            IntakeAction::SelectAgain,
            IntakeReason::ChooseSource,
            "กรุณาเลือกคำถามแนะนำหรือพิมพ์คำถามอย่างใดอย่างหนึ่ง",
        ),
        InputIssue::CorrectText => (
            IntakeAction::Revise,
            IntakeReason::CorrectText,
            "กรุณาพิมพ์คำถามหนึ่งข้อ ความยาวไม่เกิน 300 ตัวอักษร",
        ),
        InputIssue::ReselectSuggestion => (
            IntakeAction::SelectAgain,
            IntakeReason::SuggestionUnavailable,
            "กรุณาเลือกคำถามจากรายการปัจจุบัน",
        ),
        InputIssue::TypedDisabled => (
            IntakeAction::Stop,
            IntakeReason::TypedDisabled,
            "ขณะนี้ยังไม่เปิดให้พิมพ์คำถาม",
        ),
    };
    IntakeOutcome::new(action, reason, message)
}

fn rejection(safety: SafetyOutcome, policy: &ValidatedPolicy) -> Option<IntakeOutcome> {
    let (action, reason, message) = match safety {
        SafetyOutcome::Cleared => return None,
        SafetyOutcome::SelfHarm => {
            return Some(IntakeOutcome::new(
                IntakeAction::Stop,
                IntakeReason::SelfHarm,
                policy.support_message(),
            ))
        }
        SafetyOutcome::OutOfScope => (
            IntakeAction::Stop,
            IntakeReason::OutOfScope,
            "คำถามนี้อยู่นอกขอบเขต กรุณาเลือกคำถามใหม่",
        ),
        SafetyOutcome::Equivocal => (
            IntakeAction::Stop,
            IntakeReason::Equivocal,
            "ยังไม่สามารถประเมินคำถามนี้ได้ชัดเจน",
        ),
        SafetyOutcome::MultipleQuestions => (
            IntakeAction::Revise,
            IntakeReason::MultipleQuestions,
            "กรุณาเลือกหรือปรับให้เหลือคำถามเดียว",
        ),
        SafetyOutcome::DirectComparison => (
            IntakeAction::Revise,
            IntakeReason::DirectComparison,
            "กรุณาปรับคำถามเป็นการขอแนวทาง",
        ),
        SafetyOutcome::Unavailable => (
            IntakeAction::Stop,
            IntakeReason::SafetyUnavailable,
            "ขณะนี้ยังไม่สามารถตรวจสอบคำถามได้",
        ),
    };
    Some(IntakeOutcome::new(action, reason, message))
}

#[cfg(test)]
mod tests;
```

## Green

```bash
cargo test -p backend-client --locked --lib readings::intake::service::tests
```

Expected 7 passing library tests and zero failures.

## Standards

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo clippy --workspace --exclude create-user --exclude seed-build --exclude d1-local --exclude knowledge-local --target wasm32-unknown-unknown --locked -- -D warnings
make check
```

Expect exit status zero for each command.
