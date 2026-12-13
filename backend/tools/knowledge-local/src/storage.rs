use crate::bridge::{self, local_actor};
use crate::d1::{Db, DbError};
use backend_engine_a::knowledge::{parse_release_json, Diagnostic, ReleaseId, ReleaseSnapshot};
use backend_knowledge_store::write::plan_upload;
use std::path::Path;

pub use backend_knowledge_store::release::{Active, ReleaseState};

pub const MAX_INPUT_BYTES: usize = backend_knowledge_store::release::MAX_RELEASE_BYTES;

#[derive(Debug)]
pub enum StoreError {
    UnsafePath,
    MissingTool,
    Database,
    Corrupt,
    MissingRelease,
    ReleaseIdMismatch,
    InvalidKnowledge(Vec<Diagnostic>),
    StaleRevision { current: u64 },
    WrongState(ReleaseState),
    InvalidConfirmation,
    UnconfirmableField,
    NotReady(Vec<Diagnostic>),
    StaleEvidence,
    StaleActive(Active),
}

impl From<DbError> for StoreError {
    fn from(error: DbError) -> Self {
        match error {
            DbError::UnsafePath => Self::UnsafePath,
            DbError::MissingTool => Self::MissingTool,
            DbError::Failed => Self::Database,
        }
    }
}

pub struct StoredRelease {
    pub state: ReleaseState,
    pub revision: u64,
    pub evidence_generation: u64,
    pub snapshot: ReleaseSnapshot,
}

pub struct Store {
    pub(crate) db: Db,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImportOutcome {
    Loaded,
    AlreadyLoaded,
    Conflict,
}

impl Store {
    pub fn open(state: &Path) -> Result<Self, StoreError> {
        Ok(Self {
            db: Db::open(state)?,
        })
    }

    pub fn initialize(&self) -> Result<(), StoreError> {
        self.db.migrate()?;
        Ok(())
    }

    pub fn import(&self, input: &[u8]) -> Result<ImportOutcome, StoreError> {
        let snapshot = validate(input)?;
        self.initialize()?;
        let actor = local_actor()?;
        let batch = plan_upload(snapshot.id(), input, None, None, None, Some(&actor))?;
        if self.db.run_batch(&batch).is_ok() {
            return Ok(ImportOutcome::Loaded);
        }
        match self.load(snapshot.id()) {
            Ok(existing) if existing.snapshot.canonical_json() == snapshot.canonical_json() => {
                Ok(ImportOutcome::AlreadyLoaded)
            }
            Ok(_) => Ok(ImportOutcome::Conflict),
            Err(StoreError::MissingRelease) => Err(StoreError::Database),
            Err(error) => Err(error),
        }
    }

    pub fn load(&self, id: &ReleaseId) -> Result<StoredRelease, StoreError> {
        let (header, snapshot) = bridge::read_release(&self.db, id)?;
        Ok(StoredRelease {
            state: header.state,
            revision: header.revision,
            evidence_generation: header.evidence_generation,
            snapshot,
        })
    }
}

pub(crate) fn validate(input: &[u8]) -> Result<ReleaseSnapshot, StoreError> {
    use backend_engine_a::knowledge::DiagnosticCode;
    if input.len() > MAX_INPUT_BYTES {
        return Err(StoreError::InvalidKnowledge(vec![Diagnostic {
            code: DiagnosticCode::InvalidValue,
            record: "$".into(),
            field: "input_size".into(),
        }]));
    }
    parse_release_json(input).map_err(StoreError::InvalidKnowledge)
}
