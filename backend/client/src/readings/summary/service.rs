//! `POST /v1/readings/{id}/summary` behaviour (SPEC-006 §3.3–3.8). The Engine A reading is
//! never changed: every failure leaves the customer with the original result.

use super::ledger::{SummaryLedger, SummaryReservation};
use super::proof::{ProofSubject, SummaryKey};
use super::{
    accept, model_input, Rejection, Summary, SummaryCard, SummaryFacts, SUMMARY_QUESTION_MAX_CHARS,
    SUMMARY_RESERVE_NEURONS,
};
use crate::ports::Clock;
use crate::readings::intake::{PolicyMode, ValidatedPolicy};
use crate::readings::store::{
    AuthorizedReading, ReadingId, ReadingStore, SessionProof, StageText, StoreError,
};
use async_trait::async_trait;
use serde_json::Value;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ModelError {
    Unavailable,
    Deadline,
}

#[async_trait]
pub trait SummaryModel: Send + Sync {
    async fn run(&self, input: Value) -> Result<Value, ModelError>;
}

/// The two reads the summary needs from the reading store.
#[async_trait]
pub trait SummaryReadings: Send + Sync {
    async fn load_reading(
        &self,
        id: &ReadingId,
        proof: &SessionProof,
    ) -> Result<Option<AuthorizedReading>, StoreError>;
    /// The active policy generation, only when the policy is valid and accepts typed questions.
    async fn typed_policy_generation(&self) -> Result<Option<u64>, StoreError>;
}

#[async_trait]
impl<S: ReadingStore + ?Sized> SummaryReadings for S {
    async fn load_reading(
        &self,
        id: &ReadingId,
        proof: &SessionProof,
    ) -> Result<Option<AuthorizedReading>, StoreError> {
        ReadingStore::load_reading(self, id, proof).await
    }

    async fn typed_policy_generation(&self) -> Result<Option<u64>, StoreError> {
        Ok(ReadingStore::load_policy(self)
            .await?
            .and_then(|record| ValidatedPolicy::from_record(record).ok())
            .filter(|policy| policy.mode() == PolicyMode::Typed)
            .map(|policy| policy.identity.generation))
    }
}

pub struct SummaryRequest {
    pub question_text: String,
    pub summary_proof: String,
}

/// Why no summary was shown. Carries no question or model text, so it is safe to log.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Skip {
    /// Proof expired, policy changed, stage not answered, or facts outside the contract.
    Ineligible,
    /// The reading already used its attempt, or the day's summary cap is full.
    NotReserved,
    StoreFailure,
    ProviderFailure,
    ProviderTimeout,
    Rejected(Rejection),
}

#[derive(Debug, PartialEq)]
pub enum SummaryOutcome {
    Ready(Summary),
    Skipped(Skip),
    Inaccessible,
}

pub struct SummaryService {
    readings: Arc<dyn SummaryReadings>,
    ledger: Arc<dyn SummaryLedger>,
    model: Arc<dyn SummaryModel>,
    key: Arc<SummaryKey>,
    style: Option<String>,
    clock: Arc<dyn Clock>,
}

fn answered(stage: &StageText) -> Option<&[String]> {
    match stage {
        StageText::Ready(text) if !text.is_empty() => Some(text),
        _ => None,
    }
}

fn reported_neurons(output: &Value) -> Option<u32> {
    let neurons = output.pointer("/usage/neurons")?.as_f64()?;
    (neurons.is_finite() && neurons >= 0.0)
        .then(|| neurons.ceil())
        .filter(|n| *n <= f64::from(SUMMARY_RESERVE_NEURONS))
        .map(|n| n as u32)
}

impl SummaryService {
    pub fn new(
        readings: Arc<dyn SummaryReadings>,
        ledger: Arc<dyn SummaryLedger>,
        model: Arc<dyn SummaryModel>,
        key: Arc<SummaryKey>,
        style: Option<String>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            readings,
            ledger,
            model,
            key,
            style: style.filter(|s| !s.trim().is_empty()),
            clock,
        }
    }

    pub async fn summarize(
        &self,
        id: &ReadingId,
        session: &SessionProof,
        request: SummaryRequest,
    ) -> SummaryOutcome {
        let question = request.question_text.trim();
        if question.is_empty() || question.chars().count() > SUMMARY_QUESTION_MAX_CHARS {
            return SummaryOutcome::Inaccessible;
        }
        let reading = match self.readings.load_reading(id, session).await {
            Ok(Some(reading)) => reading,
            Ok(None) => return SummaryOutcome::Inaccessible,
            Err(_) => return SummaryOutcome::Skipped(Skip::StoreFailure),
        };
        let subject = ProofSubject {
            session,
            release_id: &reading.release_id,
            pair: reading.selection.context_key(),
            question,
        };
        // A foreign, altered or replayed-elsewhere proof looks the same as a missing reading.
        let Some(proof) = self.key.verify(&request.summary_proof, &subject) else {
            return SummaryOutcome::Inaccessible;
        };
        let now = self.clock.now_secs();
        if now >= proof.expires_at || now >= reading.expires_at {
            return SummaryOutcome::Skipped(Skip::Ineligible);
        }
        match self.readings.typed_policy_generation().await {
            Ok(Some(generation)) if generation == proof.policy_generation => {}
            Ok(_) => return SummaryOutcome::Skipped(Skip::Ineligible),
            Err(_) => return SummaryOutcome::Skipped(Skip::StoreFailure),
        }
        let Some(expansion) = reading.expansion.as_ref() else {
            return SummaryOutcome::Skipped(Skip::Ineligible);
        };
        let (Some(baseline_text), Some(expansion_text)) = (
            answered(&reading.baseline.result),
            answered(&expansion.result),
        ) else {
            return SummaryOutcome::Skipped(Skip::Ineligible);
        };
        let [past, present, future] = &reading.baseline.cards;
        let facts = SummaryFacts {
            question,
            category: reading.selection.category,
            cards: [past, present, future, &expansion.card].map(|card| SummaryCard {
                position: card.position,
                name: &card.display_name,
            }),
            baseline_text,
            expansion_text,
            advice_target: expansion.advice_target,
        };
        let Some(input) = model_input(&facts, self.style.as_deref()) else {
            return SummaryOutcome::Skipped(Skip::Ineligible);
        };

        let reservation = match self.ledger.reserve(id, SUMMARY_RESERVE_NEURONS).await {
            Ok(Some(reservation)) => reservation,
            Ok(None) => return SummaryOutcome::Skipped(Skip::NotReserved),
            Err(_) => return SummaryOutcome::Skipped(Skip::StoreFailure),
        };
        // Never dispatch a delayed reservation against a different UTC budget.
        if self.clock.now_secs() / 86_400 != u64::from(reservation.utc_day) {
            return SummaryOutcome::Skipped(Skip::StoreFailure);
        }
        let output = match self.model.run(input).await {
            Ok(output) => output,
            Err(ModelError::Deadline) => return SummaryOutcome::Skipped(Skip::ProviderTimeout),
            Err(ModelError::Unavailable) => return SummaryOutcome::Skipped(Skip::ProviderFailure),
        };
        self.settle(&reservation, &output).await;

        // Drop a late answer if the reading was deleted or changed while the model ran.
        match self.readings.load_reading(id, session).await {
            Ok(Some(current)) if current == reading => {}
            Ok(_) => return SummaryOutcome::Inaccessible,
            Err(_) => return SummaryOutcome::Skipped(Skip::StoreFailure),
        }
        match accept(&output, &facts) {
            Ok(summary) => SummaryOutcome::Ready(summary),
            Err(rejection) => SummaryOutcome::Skipped(Skip::Rejected(rejection)),
        }
    }

    async fn settle(&self, reservation: &SummaryReservation, output: &Value) {
        let same_day = self.clock.now_secs() / 86_400 == u64::from(reservation.utc_day);
        if let (true, Some(neurons)) = (same_day, reported_neurons(output)) {
            // A failed settle keeps the full hold, which only under-spends the cap.
            let _ = self.ledger.settle(reservation, neurons).await;
        }
    }
}

#[cfg(test)]
mod tests;
