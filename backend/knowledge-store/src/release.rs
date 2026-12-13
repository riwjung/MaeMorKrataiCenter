//! Release row types shared by the admin Worker and `knowledge-local`.

use backend_engine_a::knowledge::ReleaseId;

/// Stored payload part size (`knowledge_chunks.payload`, migration 0003).
pub const CHUNK_BYTES: usize = 32 * 1024;
/// Largest stored release (`knowledge_releases.payload_bytes`, 512 parts).
pub const MAX_RELEASE_BYTES: usize = 16 * 1024 * 1024;
/// Parts read per chunk page.
pub const CHUNK_PAGE_PARTS: u32 = 64;
/// Largest integer the schema stores (`9007199254740991`).
pub const MAX_SAFE_INTEGER: u64 = 9_007_199_254_740_991;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ReleaseState {
    Draft,
    InReview,
    Published,
}

impl ReleaseState {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::InReview => "in_review",
            Self::Published => "published",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "draft" => Some(Self::Draft),
            "in_review" => Some(Self::InReview),
            "published" => Some(Self::Published),
            _ => None,
        }
    }
}

/// One `knowledge_releases` row without its ID.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Header {
    pub state: ReleaseState,
    pub revision: u64,
    pub evidence_generation: u64,
    pub payload_bytes: usize,
    pub digest: [u8; 32],
}

/// The `knowledge_active` pointer. No row is `{ release_id: None, generation: 0 }`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Active {
    pub release_id: Option<ReleaseId>,
    pub generation: u64,
}

impl Active {
    pub const NONE: Self = Self {
        release_id: None,
        generation: 0,
    };
}

/// One entry of the release list.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReleaseSummary {
    pub release_id: ReleaseId,
    pub state: ReleaseState,
    pub revision: u64,
    pub payload_bytes: usize,
    pub digest: [u8; 32],
}
