use super::{
    build_options, evaluate_safety, reading_options, recommend, resolve, source_input, ClefError,
    ClefInput, ClefPort, ClefReservation, InputIssue, IntakeAdmission, IntakeTurnstile,
    KnownClefCharge, NeuronBound, PolicyMode, Question, ReadingOptions, SafetyOutcome,
    TurnstileError, ValidatedPolicy,
};
use crate::ports::Clock;
use crate::reading_event::ReadingEvent;
use crate::readings::store::{
    ActiveRelease, IssuedScreening, NewScreening, PolicyRecord, ReadingStore, ScreenedSource,
    StoreError,
};
use crate::readings::summary::{ProofSubject, SummaryKey};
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
    /// SPEC-006: present only for a cleared typed question with a screened pair.
    pub summary_proof: Option<String>,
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
            summary_proof: None,
        }
    }
}

pub struct IntakeService {
    store: Arc<dyn IntakeStore>,
    admission: Arc<dyn IntakeAdmission>,
    turnstile: Arc<dyn IntakeTurnstile>,
    clef: Arc<dyn ClefPort>,
    clock: Arc<dyn Clock>,
    summary_key: Option<Arc<SummaryKey>>,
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
            summary_key: None,
        }
    }

    /// Issue SPEC-006 summary proofs. Without a key the intake response never carries one.
    pub fn with_summary_proofs(mut self, key: Arc<SummaryKey>) -> Self {
        self.summary_key = Some(key);
        self
    }

    pub async fn options(&self) -> Result<ReadingOptions, IntakeError> {
        let active = self.active().await?;
        let policy = self.policy().await?;
        Ok(reading_options(&active, policy.as_ref()))
    }

    pub async fn screen(&self, request: ScreenRequest) -> Result<IntakeOutcome, IntakeError> {
        self.screen_with_events(request, &|_| {}).await
    }

    pub(crate) async fn screen_with_events(
        &self,
        request: ScreenRequest,
        emit: &(impl Fn(ReadingEvent) + Sync),
    ) -> Result<IntakeOutcome, IntakeError> {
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
                TurnstileError::Rejected => {
                    emit(ReadingEvent::TurnstileRefused);
                    IntakeError::TurnstileRejected
                }
                TurnstileError::Unavailable => {
                    emit(ReadingEvent::TurnstileError);
                    IntakeError::Unavailable
                }
            })?;
        if !self
            .admission
            .admit_ip(request.client_ip)
            .await
            .map_err(|_| {
                emit(ReadingEvent::AdmissionFailure);
                IntakeError::Unavailable
            })?
        {
            emit(ReadingEvent::IpLimit);
            return Err(IntakeError::RateLimited);
        }

        let (result, settlement) = self.infer(&question, &policy, emit).await;
        let outcome = rejection(
            evaluate_safety(policy.profile(), &question, result.as_ref()),
            &policy,
        );
        let completed_at = self.clock.now_secs();
        if let Some((reservation, charge)) = settlement {
            if self
                .admission
                .settle_clef(reservation, charge)
                .await
                .is_err()
            {
                emit(ReadingEvent::AdmissionFailure);
            }
        }
        if let Some(outcome) = outcome {
            return Ok(outcome);
        }
        let options = build_options(&active, &policy);
        let recommendation = recommend(&question, result.as_ref(), &options);
        let typed_text = match question {
            Question::Typed(text) => Some(text.to_owned()),
            Question::Predefined(..) => None,
        };
        let source = match question {
            Question::Typed(_) => ScreenedSource::Typed,
            Question::Predefined(id, entry) => entry.screened_source(id),
        };
        let policy_generation = policy.identity.generation;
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
                "ลองเลือกสถานะที่ตรงกับความสัมพันธ์ของคุณตอนนี้ แล้วค่อยเปิดไพ่กันนะคะ",
            ),
            Some(_) => IntakeOutcome::new(
                IntakeAction::Proceed,
                IntakeReason::Ready,
                "ก่อนเปิดไพ่ ลองดูอีกครั้งว่าตัวเลือกตรงกับสิ่งที่อยากรู้ไหมคะ",
            ),
            None => IntakeOutcome::new(
                IntakeAction::SelectAgain,
                IntakeReason::SelectClassification,
                "ลองเลือกหมวดและมุมที่อยากรู้ เพื่อให้คำอ่านตรงกับคำถามของคุณนะคะ",
            ),
        };
        if let (Some(key), Some(text), Some(pair)) =
            (&self.summary_key, &typed_text, recommendation)
        {
            outcome.summary_proof = Some(key.issue(
                &ProofSubject {
                    session: &confirmation.bearer.proof(),
                    release_id: active.release.snapshot.id(),
                    pair,
                    question: text,
                },
                completed_at,
                policy_generation,
            ));
        }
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
        emit: &(impl Fn(ReadingEvent) + Sync),
    ) -> (Option<Value>, Option<(ClefReservation, KnownClefCharge)>) {
        let Some((evidence, bound)) = policy
            .billing()
            .and_then(|evidence| NeuronBound::reviewed(evidence).map(|bound| (evidence, bound)))
        else {
            emit(ReadingEvent::BillingUnverified);
            return (None, None);
        };
        let reservation = match self.admission.reserve_clef(bound).await {
            Ok(Some(reservation)) => reservation,
            Ok(None) => {
                emit(ReadingEvent::BudgetExhausted);
                return (None, None);
            }
            Err(_) => {
                emit(ReadingEvent::AdmissionFailure);
                return (None, None);
            }
        };
        let payload = ClefInput::for_question(question.text(), policy.profile());
        let dispatch_secs = self.clock.now_secs();
        // Never dispatch a delayed reservation against a different UTC budget.
        if dispatch_secs / 86_400 != u64::from(reservation.utc_day()) {
            emit(ReadingEvent::AdmissionFailure);
            return (None, None);
        }
        let result = match self.clef.invoke(payload).await {
            Ok(result) => result,
            Err(error) => {
                emit(match error {
                    ClefError::Unavailable => ReadingEvent::ProviderFailure,
                    ClefError::Deadline => ReadingEvent::ProviderTimeout,
                });
                return (None, None);
            }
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
            "เรื่องนี้อยู่นอกขอบเขตของการอ่านไพ่ ลองเลือกคำถามอื่นนะคะ",
        ),
        SafetyOutcome::Equivocal => (
            IntakeAction::Stop,
            IntakeReason::Equivocal,
            "ยังไม่สามารถประเมินคำถามนี้ได้ชัดเจน",
        ),
        SafetyOutcome::MultipleQuestions => (
            IntakeAction::Revise,
            IntakeReason::MultipleQuestions,
            "มีหลายเรื่องที่อยากรู้ ลองเลือกเรื่องที่สำคัญที่สุดมาถามก่อนนะคะ",
        ),
        SafetyOutcome::DirectComparison => (
            IntakeAction::Revise,
            IntakeReason::DirectComparison,
            "ถ้ากำลังชั่งใจ ลองถามแนวโน้มทีละทางเลือกนะคะ",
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
