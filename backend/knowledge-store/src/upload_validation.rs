//! Advances a sealed upload's syntax, digest and typed records together.
//! Persist the private checkpoint and records in the same guarded D1 transaction.

use crate::upload_checkpoint::{UploadHash, UploadHashError, HASH_STEP_MAX_BYTES};
use backend_engine_a::knowledge::{
    upload_json::{JsonScan, JsonScanError, MAX_SCAN_BYTES},
    upload_records::{UploadRecord, UploadRecords},
    Diagnostic, ReleaseId,
};

mod sql;
pub use sql::{plan_record_step, read_record_progress};

const _: () = assert!(MAX_SCAN_BYTES <= HASH_STEP_MAX_BYTES);
const FORMAT_VERSION: u8 = 1;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ValidationError {
    Json(JsonScanError),
    Hash(UploadHashError),
    Record(Diagnostic),
    InvalidCheckpoint,
    ReleaseIdMismatch,
}

#[derive(Debug, PartialEq)]
pub struct ValidationStep {
    start: usize,
    pub consumed: usize,
    pub records: Vec<UploadRecord>,
}

pub struct UploadValidation {
    json: JsonScan,
    sha: UploadHash,
    records: UploadRecords,
    failed: bool,
}

impl UploadValidation {
    pub fn new(total: usize) -> Result<Self, ValidationError> {
        Ok(Self {
            json: JsonScan::new(total).map_err(ValidationError::Json)?,
            sha: UploadHash::new(total).map_err(ValidationError::Hash)?,
            records: UploadRecords::new(),
            failed: false,
        })
    }

    pub fn resume(total: usize, offset: usize, saved: &[u8]) -> Result<Self, ValidationError> {
        let Some((&FORMAT_VERSION, fields)) = saved.split_first() else {
            return Err(ValidationError::InvalidCheckpoint);
        };
        let (json, fields) = take_checkpoint(fields)?;
        let (sha, records) = take_checkpoint(fields)?;
        Ok(Self {
            json: JsonScan::resume(total, offset, json).map_err(ValidationError::Json)?,
            sha: UploadHash::resume(total, offset, sha).map_err(ValidationError::Hash)?,
            records: UploadRecords::resume(records)
                .map_err(|_| ValidationError::InvalidCheckpoint)?,
            failed: false,
        })
    }

    pub fn offset(&self) -> usize {
        self.json.offset()
    }

    pub fn checkpoint(&self) -> Result<Vec<u8>, ValidationError> {
        if self.failed {
            return Err(ValidationError::InvalidCheckpoint);
        }
        let json = self.json.checkpoint().map_err(ValidationError::Json)?;
        let sha = self.sha.checkpoint();
        let records = self
            .records
            .checkpoint()
            .map_err(|_| ValidationError::InvalidCheckpoint)?;
        let mut saved = Vec::with_capacity(9 + json.len() + sha.len() + records.len());
        saved.push(FORMAT_VERSION);
        for part in [&json, &sha] {
            let size = u32::try_from(part.len()).map_err(|_| ValidationError::InvalidCheckpoint)?;
            saved.extend(size.to_le_bytes());
            saved.extend_from_slice(part);
        }
        saved.extend(records);
        Ok(saved)
    }

    pub fn advance(
        &mut self,
        offset: usize,
        bytes: &[u8],
        event_limit: usize,
    ) -> Result<ValidationStep, ValidationError> {
        if self.failed {
            return Err(ValidationError::InvalidCheckpoint);
        }
        self.failed = true;
        let step = self
            .json
            .advance(offset, bytes, event_limit)
            .map_err(ValidationError::Json)?;
        if step.consumed > 0 {
            self.sha
                .advance(offset, &bytes[..step.consumed])
                .map_err(ValidationError::Hash)?;
        }
        let mut records = Vec::new();
        for event in step.events {
            if let Some(record) = self
                .records
                .accept(event)
                .map_err(ValidationError::Record)?
            {
                records.push(record);
            }
        }
        self.failed = false;
        Ok(ValidationStep {
            start: offset,
            consumed: step.consumed,
            records,
        })
    }

    /// Complete the file checks. Referential validation runs over the typed records next.
    pub fn finish(self, expected: [u8; 32], target: &ReleaseId) -> Result<(), ValidationError> {
        if self.failed {
            return Err(ValidationError::InvalidCheckpoint);
        }
        self.json.finish().map_err(ValidationError::Json)?;
        self.sha.finish(expected).map_err(ValidationError::Hash)?;
        let id = self.records.finish().map_err(ValidationError::Record)?;
        if &id != target {
            return Err(ValidationError::ReleaseIdMismatch);
        }
        Ok(())
    }
}

fn take_checkpoint(bytes: &[u8]) -> Result<(&[u8], &[u8]), ValidationError> {
    let Some((length, rest)) = bytes.split_first_chunk::<4>() else {
        return Err(ValidationError::InvalidCheckpoint);
    };
    rest.split_at_checked(u32::from_le_bytes(*length) as usize)
        .ok_or(ValidationError::InvalidCheckpoint)
}
