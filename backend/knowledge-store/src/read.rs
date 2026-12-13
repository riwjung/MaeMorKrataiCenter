//! Read statements and pure decoding of their `row_json` rows. Every statement returns one TEXT
//! column `row_json` built with `json_object`; blobs travel as upper-case hex.

use crate::error::StoreError;
use crate::hex;
use crate::release::{
    Active, Header, ReleaseState, ReleaseSummary, CHUNK_BYTES, CHUNK_PAGE_PARTS, MAX_RELEASE_BYTES,
    MAX_SAFE_INTEGER,
};
use crate::stmt::{Param, Stmt};
use backend_engine_a::knowledge::{
    parse_release_json, Evidence, FieldKey, ReleaseId, ReleaseSnapshot,
};
use serde::Deserialize;
use sha2::{Digest, Sha256};

pub const HEADER_SQL: &str = "SELECT json_object('state', state, 'revision', revision, 'evidence_generation', evidence_generation, 'payload_bytes', payload_bytes, 'digest', hex(payload_digest)) AS row_json FROM knowledge_releases WHERE release_id = ?1";
pub const CHUNKS_SQL: &str = "SELECT json_object('part', part, 'payload', hex(payload)) AS row_json FROM knowledge_chunks WHERE release_id = ?1 AND part >= CAST(?2 AS INTEGER) ORDER BY part LIMIT 64";
pub const EVIDENCE_SQL: &str = "SELECT json_object('record', record, 'field', field, 'digest', hex(value_digest), 'actor_id', actor_id, 'confirmed_at_unix_ms', confirmed_at_unix_ms, 'review_ref', review_ref) AS row_json FROM knowledge_evidence WHERE release_id = ?1 ORDER BY record, field";
pub const LIST_SQL: &str = "SELECT json_object('release_id', release_id, 'state', state, 'revision', revision, 'payload_bytes', payload_bytes, 'digest', hex(payload_digest)) AS row_json FROM knowledge_releases ORDER BY release_id";
pub const ACTIVE_SQL: &str = "SELECT json_object('release_id', a.release_id, 'generation', a.generation, 'state', r.state) AS row_json FROM knowledge_active a LEFT JOIN knowledge_releases r ON r.release_id = a.release_id WHERE a.singleton = 1";

pub fn header_stmt(id: &ReleaseId) -> Stmt {
    Stmt::new(HEADER_SQL, vec![Param::Text(id.as_str().to_owned())])
}

pub fn chunks_stmt(id: &ReleaseId, from_part: u32) -> Stmt {
    Stmt::new(
        CHUNKS_SQL,
        vec![
            Param::Text(id.as_str().to_owned()),
            Param::Int(i64::from(from_part)),
        ],
    )
}

pub fn evidence_stmt(id: &ReleaseId) -> Stmt {
    Stmt::new(EVIDENCE_SQL, vec![Param::Text(id.as_str().to_owned())])
}

pub fn list_stmt() -> Stmt {
    Stmt::new(LIST_SQL, Vec::new())
}

pub fn active_stmt() -> Stmt {
    Stmt::new(ACTIVE_SQL, Vec::new())
}

#[derive(Deserialize)]
struct HeaderRow {
    state: String,
    revision: u64,
    evidence_generation: u64,
    payload_bytes: u64,
    digest: String,
}

#[derive(Deserialize)]
struct ChunkRow {
    part: u32,
    payload: String,
}

#[derive(Deserialize)]
struct EvidenceRow {
    record: String,
    field: String,
    digest: String,
    actor_id: String,
    confirmed_at_unix_ms: i64,
    review_ref: String,
}

#[derive(Deserialize)]
struct SummaryRow {
    release_id: String,
    state: String,
    revision: u64,
    payload_bytes: u64,
    digest: String,
}

#[derive(Deserialize)]
struct ActiveRow {
    release_id: String,
    generation: u64,
    state: Option<String>,
}

fn row<T: for<'de> Deserialize<'de>>(row_json: &str) -> Result<T, StoreError> {
    serde_json::from_str(row_json).map_err(|_| StoreError::Corrupt)
}

fn state(value: &str) -> Result<ReleaseState, StoreError> {
    ReleaseState::parse(value).ok_or(StoreError::Corrupt)
}

fn revision(value: u64) -> Result<u64, StoreError> {
    if (1..=MAX_SAFE_INTEGER).contains(&value) {
        Ok(value)
    } else {
        Err(StoreError::Corrupt)
    }
}

fn payload_bytes(value: u64) -> Result<usize, StoreError> {
    usize::try_from(value)
        .ok()
        .filter(|bytes| (1..=MAX_RELEASE_BYTES).contains(bytes))
        .ok_or(StoreError::Corrupt)
}

fn digest(value: &str) -> Result<[u8; 32], StoreError> {
    hex::decode_digest(value).ok_or(StoreError::Corrupt)
}

/// Decodes the rows of `header_stmt`. No row is `MissingRelease`.
pub fn parse_header(rows: &[String]) -> Result<Header, StoreError> {
    let [row_json] = rows else {
        return Err(if rows.is_empty() {
            StoreError::MissingRelease
        } else {
            StoreError::Corrupt
        });
    };
    let parsed: HeaderRow = row(row_json)?;
    if parsed.evidence_generation > MAX_SAFE_INTEGER {
        return Err(StoreError::Corrupt);
    }
    Ok(Header {
        state: state(&parsed.state)?,
        revision: revision(parsed.revision)?,
        evidence_generation: parsed.evidence_generation,
        payload_bytes: payload_bytes(parsed.payload_bytes)?,
        digest: digest(&parsed.digest)?,
    })
}

/// Decodes the rows of `evidence_stmt`.
pub fn parse_evidence(rows: &[String]) -> Result<Vec<Evidence>, StoreError> {
    rows.iter()
        .map(|row_json| {
            let parsed: EvidenceRow = row(row_json)?;
            Ok(Evidence {
                field: FieldKey {
                    record: parsed.record,
                    field: parsed.field,
                },
                value_digest: digest(&parsed.digest)?,
                actor_id: parsed.actor_id,
                confirmed_at_unix_ms: parsed.confirmed_at_unix_ms,
                review_ref: parsed.review_ref,
            })
        })
        .collect()
}

/// Decodes the rows of `list_stmt`.
pub fn parse_list(rows: &[String]) -> Result<Vec<ReleaseSummary>, StoreError> {
    rows.iter()
        .map(|row_json| {
            let parsed: SummaryRow = row(row_json)?;
            Ok(ReleaseSummary {
                release_id: parsed.release_id.parse().map_err(|_| StoreError::Corrupt)?,
                state: state(&parsed.state)?,
                revision: revision(parsed.revision)?,
                payload_bytes: payload_bytes(parsed.payload_bytes)?,
                digest: digest(&parsed.digest)?,
            })
        })
        .collect()
}

/// Decodes the rows of `active_stmt`. No row is `Active::NONE`; an active release that is
/// missing or not `published` is corrupt.
pub fn parse_active(rows: &[String]) -> Result<Active, StoreError> {
    let row_json = match rows {
        [] => return Ok(Active::NONE),
        [row_json] => row_json,
        _ => return Err(StoreError::Corrupt),
    };
    let parsed: ActiveRow = row(row_json)?;
    if parsed.state.as_deref() != Some(ReleaseState::Published.as_str()) {
        return Err(StoreError::Corrupt);
    }
    Ok(Active {
        release_id: Some(parsed.release_id.parse().map_err(|_| StoreError::Corrupt)?),
        generation: revision(parsed.generation)?,
    })
}

/// Collects payload parts page by page. Run `next_stmt` until it returns `None`, passing each
/// page's rows to `push_page`, then call `decode_release` or `assemble_payload` with `parts()`.
pub struct ChunkReader {
    id: ReleaseId,
    expected: u32,
    parts: Vec<Vec<u8>>,
}

impl ChunkReader {
    pub fn new(id: &ReleaseId, header: &Header) -> Self {
        let expected =
            u32::try_from(header.payload_bytes.div_ceil(CHUNK_BYTES)).unwrap_or(u32::MAX);
        Self {
            id: id.clone(),
            expected,
            parts: Vec::new(),
        }
    }

    fn next_part(&self) -> u32 {
        u32::try_from(self.parts.len()).unwrap_or(u32::MAX)
    }

    /// The next page statement, or `None` once every expected part is collected.
    pub fn next_stmt(&self) -> Option<Stmt> {
        (self.next_part() < self.expected).then(|| chunks_stmt(&self.id, self.next_part()))
    }

    /// Adds one page. Parts must continue the sequence; an empty page while parts are still
    /// expected, an extra part or a page larger than `CHUNK_PAGE_PARTS` is corrupt.
    pub fn push_page(&mut self, rows: &[String]) -> Result<(), StoreError> {
        if rows.is_empty() || rows.len() > CHUNK_PAGE_PARTS as usize {
            return Err(StoreError::Corrupt);
        }
        for row_json in rows {
            let parsed: ChunkRow = row(row_json)?;
            if parsed.part != self.next_part() || parsed.part >= self.expected {
                return Err(StoreError::Corrupt);
            }
            self.parts
                .push(hex::decode(&parsed.payload).ok_or(StoreError::Corrupt)?);
        }
        Ok(())
    }

    pub fn parts(&self) -> &[Vec<u8>] {
        &self.parts
    }
}

/// Joins the parts and checks part count, part sizes, total size and SHA-256 digest.
pub fn assemble_payload(header: &Header, parts: &[Vec<u8>]) -> Result<Vec<u8>, StoreError> {
    if parts.len() != header.payload_bytes.div_ceil(CHUNK_BYTES) {
        return Err(StoreError::Corrupt);
    }
    let mut bytes = Vec::with_capacity(header.payload_bytes);
    for part in parts {
        if part.len() != (header.payload_bytes - bytes.len()).min(CHUNK_BYTES) {
            return Err(StoreError::Corrupt);
        }
        bytes.extend_from_slice(part);
    }
    let digest: [u8; 32] = Sha256::digest(&bytes).into();
    if digest != header.digest {
        return Err(StoreError::Corrupt);
    }
    Ok(bytes)
}

/// Verifies the stored payload and parses it. The parsed release ID must equal `id`.
pub fn decode_release(
    id: &ReleaseId,
    header: &Header,
    parts: &[Vec<u8>],
) -> Result<ReleaseSnapshot, StoreError> {
    let bytes = assemble_payload(header, parts)?;
    let snapshot = parse_release_json(&bytes).map_err(|_| StoreError::Corrupt)?;
    if snapshot.id() != id {
        return Err(StoreError::Corrupt);
    }
    Ok(snapshot)
}
