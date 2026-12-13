use async_trait::async_trait;
use backend_engine_a::knowledge::{ContextKey, ReleaseId, ReleaseSnapshot};
use std::sync::Arc;

mod cleanup;
mod expansion;
mod policy;
mod port;
mod proof;
mod release;
mod saved;
mod screening;
mod sql;
pub use proof::{
    IntakeId, ReadingEntropy, ReadingId, SecureReadingEntropy, SessionBearer, SessionProof,
};
pub use sql::{ReadingSqlPort, SqlParameter, SqlReadingStore, SqlStatement};
// The saved record types live in Engine A so the admin trace view decodes the same JSON (D58).
pub use backend_engine_a::reading_records::{
    BaselineRecord, ExpansionRecord, ReadingCard, Selection, StageText, TraceDiagnostic,
    TraceRecord, TraceVerdict, TraceWeights,
};

pub const SCREENING_TTL_SECS: u64 = 600;
pub const READING_TTL_SECS: u64 = 30 * 24 * 60 * 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StoreError {
    Unavailable,
    Corrupt,
    InvalidInput,
    MissingRelease,
    ReleaseChanged,
    ScreeningStale,
}

#[derive(Debug, Clone)]
pub struct PublishedRelease {
    pub snapshot: Arc<ReleaseSnapshot>,
    pub digest: [u8; 32],
}

#[derive(Debug, Clone)]
pub struct ActiveRelease {
    pub generation: u64,
    pub release: PublishedRelease,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseIdentity {
    pub id: ReleaseId,
    pub generation: u64,
    pub digest: [u8; 32],
}

impl ActiveRelease {
    pub fn identity(&self) -> ReleaseIdentity {
        ReleaseIdentity {
            id: self.release.snapshot.id().clone(),
            generation: self.generation,
            digest: self.release.digest,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PolicyIdentity {
    pub version: String,
    pub generation: u64,
    pub digest: [u8; 32],
}

#[derive(Clone)]
pub struct PolicyRecord {
    pub identity: PolicyIdentity,
    pub material: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogText {
    pub text_digest: [u8; 32],
    pub configured_pair: ContextKey,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogRevision {
    pub suggestion_id: String,
    pub text_revision: u64,
    pub current: Option<CatalogText>,
}

pub struct PolicySwitch {
    pub expected: Option<PolicyIdentity>,
    pub version: String,
    pub material: Vec<u8>,
    pub catalog: Vec<CatalogRevision>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PolicySwitchResult {
    Applied(PolicyIdentity),
    Conflict,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScreenedSource {
    Typed,
    Predefined {
        suggestion_id: String,
        text_revision: u64,
        text_digest: [u8; 32],
        configured_pair: ContextKey,
    },
}

#[derive(Debug, Clone)]
pub struct NewScreening {
    pub source: ScreenedSource,
    pub policy: PolicyIdentity,
    pub presented_release: ReleaseIdentity,
    pub completed_at: u64,
}

#[derive(Debug)]
pub struct IssuedScreening {
    pub intake_id: IntakeId,
    pub bearer: SessionBearer,
    pub expires_at: u64,
}

#[derive(Debug, Clone)]
pub struct Clearance {
    pub intake_id: IntakeId,
    pub source: ScreenedSource,
    pub policy: PolicyIdentity,
    pub presented_release: ReleaseIdentity,
    pub completed_at: u64,
    pub expires_at: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthorizedReading {
    pub id: ReadingId,
    pub release_id: ReleaseId,
    pub selection: Selection,
    pub started_at: u64,
    pub expires_at: u64,
    pub baseline: BaselineRecord,
    pub expansion: Option<ExpansionRecord>,
}

#[derive(Debug, Clone)]
pub enum Confirmation {
    Pending(Box<Clearance>),
    ExpiredPending,
    Committed(Box<AuthorizedReading>),
    Inaccessible,
}

pub struct StartWrite {
    pub intake_id: IntakeId,
    pub proof: SessionProof,
    pub selection: Selection,
    pub expected_release: ReleaseIdentity,
    pub policy: PolicyIdentity,
    pub source: ScreenedSource,
    pub baseline: BaselineRecord,
    pub trace: TraceRecord,
}

#[derive(Debug, Clone)]
pub enum StartCommit {
    Created(Box<AuthorizedReading>),
    Existing(Box<AuthorizedReading>),
    ChangedSelection,
    ReleaseStale,
    ScreeningStale,
    Inaccessible,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RefreshResult {
    Refreshed,
    Committed(Box<AuthorizedReading>),
    ReleaseStale,
    ScreeningStale,
    Inaccessible,
}

pub struct ExpansionWrite {
    pub id: ReadingId,
    pub proof: SessionProof,
    pub expected_baseline: BaselineRecord,
    pub expansion: ExpansionRecord,
    pub trace: TraceRecord,
}

#[derive(Debug, Clone)]
pub enum ExpansionCommit {
    Created(Box<AuthorizedReading>),
    Existing(Box<AuthorizedReading>),
    BaselineIneligible,
    Inaccessible,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PurgeStream {
    Pending,
    Readings,
}

impl PurgeStream {
    pub fn limit(self) -> u32 {
        match self {
            Self::Pending => 100,
            Self::Readings => 25,
        }
    }
}

#[async_trait]
pub trait ReadingStore: Send + Sync {
    async fn load_active(&self) -> Result<Option<ActiveRelease>, StoreError>;
    async fn load_published(&self, id: &ReleaseId) -> Result<PublishedRelease, StoreError>;
    async fn load_policy(&self) -> Result<Option<PolicyRecord>, StoreError>;
    async fn load_catalog(
        &self,
        policy: &PolicyIdentity,
    ) -> Result<Option<Vec<CatalogRevision>>, StoreError>;
    async fn issue_screening(&self, input: NewScreening) -> Result<IssuedScreening, StoreError>;
    async fn load_confirmation(
        &self,
        id: &IntakeId,
        proof: &SessionProof,
    ) -> Result<Confirmation, StoreError>;
    async fn refresh_presentation(
        &self,
        id: &IntakeId,
        proof: &SessionProof,
        policy: &PolicyIdentity,
        from_generation: u64,
        active_release: &ActiveRelease,
    ) -> Result<RefreshResult, StoreError>;
    async fn commit_start(&self, input: StartWrite) -> Result<StartCommit, StoreError>;
    async fn load_reading(
        &self,
        id: &ReadingId,
        proof: &SessionProof,
    ) -> Result<Option<AuthorizedReading>, StoreError>;
    async fn commit_expansion(&self, input: ExpansionWrite) -> Result<ExpansionCommit, StoreError>;
    async fn delete_reading(
        &self,
        id: &ReadingId,
        proof: &SessionProof,
    ) -> Result<bool, StoreError>;
    async fn purge_stream(&self, stream: PurgeStream) -> Result<u32, StoreError>;
}

#[async_trait]
pub trait PolicyAuthority: Send + Sync {
    async fn switch_policy(&self, input: PolicySwitch) -> Result<PolicySwitchResult, StoreError>;
}
