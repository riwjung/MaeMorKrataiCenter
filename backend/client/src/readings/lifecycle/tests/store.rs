use super::super::super::store::{
    ActiveRelease, AuthorizedReading, CatalogRevision, Confirmation, ExpansionCommit,
    ExpansionWrite, IntakeId, IssuedScreening, NewScreening, PolicyIdentity, PolicyRecord,
    PublishedRelease, PurgeStream, ReadingId, ReadingStore, RefreshResult, SessionProof,
    StartCommit, StartWrite, StoreError,
};
use async_trait::async_trait;
use backend_engine_a::knowledge::ReleaseId;
use std::collections::VecDeque;
use std::sync::Mutex;

pub(super) const START_TIME: u64 = 1_000;
pub(super) const READING_EXPIRY: u64 = START_TIME + 30 * 24 * 60 * 60;
pub(super) const READING_KEY: &str = "AQEBAQEBAQEBAQEBAQEBAQ";

pub(super) enum ExpansionReply {
    Save(Box<AuthorizedReading>),
    Return(Result<ExpansionCommit, StoreError>),
}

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
    Published(PublishedRelease),
    Reading(Option<Box<AuthorizedReading>>),
    Expansion(ExpansionReply),
    Delete(bool),
    Purge(PurgeStream, Result<u32, StoreError>),
}

pub(super) struct ScriptStore {
    steps: Mutex<VecDeque<Step>>,
    pub(super) starts: Mutex<Vec<StartWrite>>,
    pub(super) expansions: Mutex<Vec<ExpansionWrite>>,
    pub(super) saved_authority: Mutex<Vec<(ReadingId, [u8; 32])>>,
}

impl ScriptStore {
    pub(super) fn new(steps: impl IntoIterator<Item = Step>) -> Self {
        Self {
            steps: Mutex::new(steps.into_iter().collect()),
            starts: Mutex::new(Vec::new()),
            expansions: Mutex::new(Vec::new()),
            saved_authority: Mutex::new(Vec::new()),
        }
    }

    fn next(&self) -> Step {
        self.steps
            .lock()
            .unwrap()
            .pop_front()
            .expect("unexpected store call")
    }

    fn record_authority(&self, id: &ReadingId, proof: &SessionProof) {
        let intake_id = super::outcome_command(3).intake_id;
        self.saved_authority
            .lock()
            .unwrap()
            .push((id.clone(), proof.verifier(&intake_id)));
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

    async fn load_published(&self, id: &ReleaseId) -> Result<PublishedRelease, StoreError> {
        let Step::Published(release) = self.next() else {
            panic!("unexpected pinned-release read")
        };
        assert_eq!(release.snapshot.id(), id);
        Ok(release)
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
        id: &ReadingId,
        proof: &SessionProof,
    ) -> Result<Option<AuthorizedReading>, StoreError> {
        self.record_authority(id, proof);
        let Step::Reading(result) = self.next() else {
            panic!("unexpected saved-reading read")
        };
        Ok(result.map(|reading| *reading))
    }

    async fn commit_expansion(&self, write: ExpansionWrite) -> Result<ExpansionCommit, StoreError> {
        let Step::Expansion(reply) = self.next() else {
            panic!("unexpected expansion")
        };
        let result = match reply {
            ExpansionReply::Save(mut reading) => {
                assert_eq!(write.id, reading.id);
                assert_eq!(write.expected_baseline, reading.baseline);
                reading.expansion = Some(write.expansion.clone());
                Ok(ExpansionCommit::Created(reading))
            }
            ExpansionReply::Return(result) => result,
        };
        self.expansions.lock().unwrap().push(write);
        result
    }

    async fn delete_reading(
        &self,
        id: &ReadingId,
        proof: &SessionProof,
    ) -> Result<bool, StoreError> {
        self.record_authority(id, proof);
        let Step::Delete(result) = self.next() else {
            panic!("unexpected delete")
        };
        Ok(result)
    }

    async fn purge_stream(&self, stream: PurgeStream) -> Result<u32, StoreError> {
        let Step::Purge(expected, result) = self.next() else {
            panic!("unexpected cleanup")
        };
        assert_eq!(stream, expected);
        result
    }
}
