//! SHA-256 progress for sealed uploads. The job store owns the checkpoint and commits it
//! with the expected offset. Keep the format version stable while jobs may be resumed.

use sha2_checkpoint::{
    digest::common::hazmat::{SerializableState, SerializedState},
    Digest, Sha256,
};

pub const UPLOAD_MAX_BYTES: usize = 2_097_152;
pub const HASH_STEP_MAX_BYTES: usize = 8192;

const VERSION: u8 = 1;
const HEADER_BYTES: usize = 9;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum UploadHashError {
    InvalidSize,
    InvalidCheckpoint,
    UnexpectedOffset,
    InvalidSlice,
    Incomplete,
    DigestMismatch,
}

pub struct UploadHash {
    total: usize,
    offset: usize,
    hasher: Sha256,
}

impl UploadHash {
    pub fn new(total: usize) -> Result<Self, UploadHashError> {
        if !(1..=UPLOAD_MAX_BYTES).contains(&total) {
            return Err(UploadHashError::InvalidSize);
        }
        Ok(Self {
            total,
            offset: 0,
            hasher: Sha256::new(),
        })
    }

    pub fn resume(total: usize, offset: usize, checkpoint: &[u8]) -> Result<Self, UploadHashError> {
        let mut hash = Self::new(total)?;
        let (header, body) = checkpoint
            .split_at_checked(HEADER_BYTES)
            .ok_or(UploadHashError::InvalidCheckpoint)?;
        if offset > total || header != header_for(total, offset) {
            return Err(UploadHashError::InvalidCheckpoint);
        }
        let serialized = SerializedState::<Sha256>::try_from(body)
            .map_err(|_| UploadHashError::InvalidCheckpoint)?;
        hash.hasher =
            Sha256::deserialize(&serialized).map_err(|_| UploadHashError::InvalidCheckpoint)?;
        hash.offset = offset;
        Ok(hash)
    }

    pub fn offset(&self) -> usize {
        self.offset
    }

    pub fn advance(&mut self, expected_offset: usize, bytes: &[u8]) -> Result<(), UploadHashError> {
        if expected_offset != self.offset {
            return Err(UploadHashError::UnexpectedOffset);
        }
        let remaining = self.total - self.offset;
        if bytes.is_empty() || bytes.len() > remaining.min(HASH_STEP_MAX_BYTES) {
            return Err(UploadHashError::InvalidSlice);
        }
        self.hasher.update(bytes);
        self.offset += bytes.len();
        Ok(())
    }

    pub fn checkpoint(&self) -> Vec<u8> {
        let header = header_for(self.total, self.offset);
        let state = self.hasher.serialize();
        let mut saved = Vec::with_capacity(header.len() + state.len());
        saved.extend(header);
        saved.extend(state);
        saved
    }

    pub fn finish(self, expected: [u8; 32]) -> Result<(), UploadHashError> {
        if self.offset != self.total {
            return Err(UploadHashError::Incomplete);
        }
        if <[u8; 32]>::from(self.hasher.finalize()) != expected {
            return Err(UploadHashError::DigestMismatch);
        }
        Ok(())
    }
}

fn header_for(total: usize, offset: usize) -> [u8; HEADER_BYTES] {
    // Both numbers are bounded by UPLOAD_MAX_BYTES before serialization.
    let mut header = [VERSION; HEADER_BYTES];
    header[1..5].copy_from_slice(&(total as u32).to_be_bytes());
    header[5..9].copy_from_slice(&(offset as u32).to_be_bytes());
    header
}
