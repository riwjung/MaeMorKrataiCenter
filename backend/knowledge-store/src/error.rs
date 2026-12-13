use crate::release::{Active, ReleaseState};
use backend_engine_a::knowledge::{Diagnostic, PublicationReport};
use std::fmt;

/// Rule failures of the release store. Adapters map their own I/O failures; this type has no
/// database variant.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum StoreError {
    MissingRelease,
    ReleaseIdMismatch,
    MissingSource,
    InvalidKnowledge(Vec<Diagnostic>),
    StaleRevision {
        current: u64,
    },
    StaleActive {
        active: Active,
        current_revision: u64,
    },
    WrongState(ReleaseState),
    InvalidConfirmation,
    UnconfirmableField,
    NotReady(PublicationReport),
    NeverPublished,
    Corrupt,
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Self::MissingRelease => "release not found",
            Self::ReleaseIdMismatch => "release ID does not match the target",
            Self::MissingSource => "source release not found",
            Self::InvalidKnowledge(_) => "release JSON is invalid",
            Self::StaleRevision { .. } => "release revision is not current",
            Self::StaleActive { .. } => "active release changed",
            Self::WrongState(_) => "release state does not allow this change",
            Self::InvalidConfirmation => "confirmation is invalid",
            Self::UnconfirmableField => "confirmation names an unknown record or group",
            Self::NotReady(_) => "release is not ready for publication",
            Self::NeverPublished => "rollback target was never published",
            Self::Corrupt => "stored release data is corrupt",
        };
        f.write_str(text)
    }
}

impl std::error::Error for StoreError {}
