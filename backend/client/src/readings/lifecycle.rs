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
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfirmCommand {
    pub intake_id: IntakeId,
    pub release_generation: u64,
    pub selection: Selection,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectionProblem {
    Pair,
    SuggestionPair,
    RelationshipStatus,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ConfirmationCheck {
    Eligible,
    Reconfirm,
    Reselect(SelectionProblem),
}

impl ConfirmCommand {
    fn check(
        &self,
        source: &ScreenedSource,
        presented_generation: u64,
        active: &ActiveRelease,
    ) -> ConfirmationCheck {
        use ConfirmationCheck::{Eligible, Reconfirm, Reselect};

        if self.release_generation != active.generation || presented_generation != active.generation
        {
            return Reconfirm;
        }
        let release = &active.release.snapshot;
        let pair = self.selection.context_key();
        if let ScreenedSource::Predefined {
            configured_pair, ..
        } = source
        {
            if pair != *configured_pair || release.mode_for(*configured_pair).is_none() {
                return Reselect(SelectionProblem::SuggestionPair);
            }
        }
        if release.mode_for(pair).is_none() {
            return Reselect(SelectionProblem::Pair);
        }
        match (pair.category, self.selection.relationship_status.as_ref()) {
            (Category::Love, Some(status)) if release.status_label(status).is_some() => Eligible,
            (Category::Love, _) | (_, Some(_)) => Reselect(SelectionProblem::RelationshipStatus),
            (_, None) => Eligible,
        }
    }
}

#[cfg(test)]
mod tests;

use super::store::{ExpansionCommit, ExpansionWrite, ReadingId};

#[derive(Debug)]
pub enum ExpandOutcome {
    Ready(AuthorizedReading),
    BaselineNeedsOwner(AuthorizedReading),
    Inaccessible,
}

impl ReadingService {
    pub async fn expand(
        &self,
        id: &ReadingId,
        proof: Option<&SessionProof>,
    ) -> Result<ExpandOutcome, LifecycleError> {
        let Some(proof) = proof else {
            return Ok(ExpandOutcome::Inaccessible);
        };
        let Some(reading) = self.store.load_reading(id, proof).await? else {
            return Ok(ExpandOutcome::Inaccessible);
        };
        if reading.expansion.is_some() {
            return Ok(ExpandOutcome::Ready(reading));
        }
        if matches!(reading.baseline.result, super::store::StageText::NeedsOwner) {
            return Ok(ExpandOutcome::BaselineNeedsOwner(reading));
        }

        let pinned = self.store.load_published(&reading.release_id).await?;
        let snapshot = &pinned.snapshot;
        let baseline = projection::reconstruct_baseline(snapshot, &reading)?;
        let [key] = draw::draw(snapshot, &baseline.cards, self.entropy.as_ref())?;
        let (expansion, trace) = projection::calculate_expansion(snapshot, &baseline, key)?;
        let write = ExpansionWrite {
            id: id.clone(),
            proof: proof.clone(),
            expected_baseline: reading.baseline,
            expansion,
            trace,
        };
        match self.store.commit_expansion(write).await? {
            ExpansionCommit::Created(reading) | ExpansionCommit::Existing(reading) => {
                Ok(ExpandOutcome::Ready(*reading))
            }
            ExpansionCommit::BaselineIneligible => Err(LifecycleError),
            ExpansionCommit::Inaccessible => Ok(ExpandOutcome::Inaccessible),
        }
    }
}

use super::store::PurgeStream;

impl ReadingService {
    pub async fn retrieve(
        &self,
        id: &ReadingId,
        proof: Option<&SessionProof>,
    ) -> Result<Option<AuthorizedReading>, LifecycleError> {
        let Some(proof) = proof else {
            return Ok(None);
        };
        Ok(self.store.load_reading(id, proof).await?)
    }

    pub async fn delete(
        &self,
        id: &ReadingId,
        proof: Option<&SessionProof>,
    ) -> Result<bool, LifecycleError> {
        let Some(proof) = proof else {
            return Ok(false);
        };
        Ok(self.store.delete_reading(id, proof).await?)
    }

    pub async fn cleanup(&self, stream: PurgeStream) -> Result<u32, LifecycleError> {
        Ok(self.store.purge_stream(stream).await?)
    }
}
