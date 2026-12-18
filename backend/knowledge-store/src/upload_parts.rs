//! Checks part sizes, order and identical replay before the store advances its checkpoint.
//! The store must apply append with a guard on the same job and next index.

use crate::{guard, upload_checkpoint::UPLOAD_MAX_BYTES, Param, Stmt};

pub const TRANSFER_PART_MAX_BYTES: usize = 8192;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct UploadPart {
    pub offset: usize,
    pub length: usize,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct UploadLayout {
    bytes: usize,
    part_bytes: usize,
}

impl UploadLayout {
    pub fn new(bytes: usize, part_bytes: usize) -> Result<Self, PartError> {
        if !(1..=UPLOAD_MAX_BYTES).contains(&bytes)
            || !(1..=TRANSFER_PART_MAX_BYTES).contains(&part_bytes)
        {
            return Err(PartError::InvalidLayout);
        }
        Ok(Self { bytes, part_bytes })
    }

    pub fn part_count(self) -> usize {
        self.bytes.div_ceil(self.part_bytes)
    }

    pub fn part(self, index: usize) -> Option<UploadPart> {
        if index >= self.part_count() {
            return None;
        }
        let offset = index * self.part_bytes;
        Some(UploadPart {
            offset,
            length: (self.bytes - offset).min(self.part_bytes),
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct UploadProgress {
    layout: UploadLayout,
    next_index: usize,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AcceptPart {
    Append { next_index: usize },
    Replay,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PartError {
    InvalidLayout,
    InconsistentStorage,
    UnexpectedIndex { expected: usize },
    WrongLength { expected: usize },
    DifferentReplay,
}

impl UploadProgress {
    pub fn new(layout: UploadLayout, next_index: usize) -> Result<Self, PartError> {
        if next_index > layout.part_count() {
            return Err(PartError::InconsistentStorage);
        }
        Ok(Self { layout, next_index })
    }

    pub fn complete(self) -> bool {
        self.next_index == self.layout.part_count()
    }

    pub fn accepted_bytes(self) -> usize {
        self.layout
            .part(self.next_index)
            .map_or(self.layout.bytes, |part| part.offset)
    }

    pub fn accept(
        self,
        index: usize,
        proposed: &[u8],
        stored: Option<&[u8]>,
    ) -> Result<AcceptPart, PartError> {
        let unexpected = PartError::UnexpectedIndex {
            expected: self.next_index,
        };
        let part = self.layout.part(index).ok_or(unexpected)?;
        if index > self.next_index {
            return Err(unexpected);
        }
        if proposed.len() != part.length {
            return Err(PartError::WrongLength {
                expected: part.length,
            });
        }
        match (index == self.next_index, stored) {
            (true, None) => Ok(AcceptPart::Append {
                next_index: index + 1,
            }),
            (false, Some(previous)) if previous == proposed => Ok(AcceptPart::Replay),
            (false, Some(previous)) if previous.len() == part.length => {
                Err(PartError::DifferentReplay)
            }
            _ => Err(PartError::InconsistentStorage),
        }
    }
}

const APPEND_GUARD: &str = "
INSERT INTO knowledge_write_guard (singleton, passed)
VALUES (1, EXISTS (
    SELECT 1
    FROM knowledge_upload_jobs AS job
    JOIN users AS actor ON actor.id = job.actor_user_id
    WHERE job.upload_id = ?1
      AND job.actor_user_id = ?2
      AND actor.is_active = 1 AND actor.role IN ('admin', 'owner')
      AND job.expires_at > CAST(?3 AS INTEGER)
      AND job.state = 'receiving'
      AND job.next_part = CAST(?4 AS INTEGER)
      AND CAST(?5 AS INTEGER) = min(job.part_bytes, job.payload_bytes - job.next_part * job.part_bytes)
))";

const INSERT_PART: &str = "
INSERT INTO knowledge_upload_parts (upload_id, part, payload)
VALUES (?1, CAST(?2 AS INTEGER), unhex(?3))";

const ADVANCE_PART: &str = "
UPDATE knowledge_upload_jobs SET next_part = next_part + 1 WHERE upload_id = ?1";

/// Plans an atomic write after the caller resolves replay or append from current job state.
pub fn plan_part_append(
    upload_id: &str,
    actor: &str,
    unix_secs: i64,
    index: usize,
    payload: &[u8],
) -> Vec<Stmt> {
    let job = Param::Text(upload_id.to_owned());
    let index = Param::Int(i64::try_from(index).unwrap_or(i64::MAX));
    let bytes = Param::Int(i64::try_from(payload.len()).unwrap_or(i64::MAX));
    let guard = Stmt::new(
        APPEND_GUARD,
        vec![
            job.clone(),
            Param::Text(actor.to_owned()),
            Param::Int(unix_secs),
            index.clone(),
            bytes,
        ],
    );
    let changes = vec![
        Stmt::new(
            INSERT_PART,
            vec![job.clone(), index, Param::HexBlob(payload.to_vec())],
        ),
        Stmt::new(ADVANCE_PART, vec![job]),
    ];
    guard::guarded(guard, changes, None)
}

const SEAL_GUARD: &str = "
INSERT INTO knowledge_write_guard (singleton, passed)
VALUES (1, EXISTS (
    SELECT 1
    FROM knowledge_upload_jobs AS job
    JOIN users AS actor ON actor.id = job.actor_user_id
    WHERE job.upload_id = ?1
      AND job.actor_user_id = ?2
      AND actor.is_active = 1 AND actor.role IN ('admin', 'owner')
      AND job.expires_at > CAST(?3 AS INTEGER)
      AND job.state = 'receiving'
      AND job.next_part = (job.payload_bytes + job.part_bytes - 1) / job.part_bytes
))";

const SEAL_TRANSFER: &str = "
UPDATE knowledge_upload_jobs SET state = 'validating' WHERE upload_id = ?1";

/// Freezes the ordered parts after transfer. Appending each part and incrementing
/// next_part are atomic, so a completed count confirms that no index is missing.
pub fn plan_seal(upload_id: &str, actor: &str, unix_secs: i64) -> Vec<Stmt> {
    let job = Param::Text(upload_id.to_owned());
    let guard = Stmt::new(
        SEAL_GUARD,
        vec![
            job.clone(),
            Param::Text(actor.to_owned()),
            Param::Int(unix_secs),
        ],
    );
    guard::guarded(guard, vec![Stmt::new(SEAL_TRANSFER, vec![job])], None)
}
