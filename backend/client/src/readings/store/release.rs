use super::{
    sql::{one, MAX_INTEGER},
    ActiveRelease, PublishedRelease, SqlReadingStore, SqlStatement, StoreError,
};
use backend_engine_a::knowledge::{parse_release_json, ReleaseId};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::sync::Arc;

const CHUNK_BYTES: usize = 32768;
const MAX_BYTES: usize = 16 * 1024 * 1024;
const PAGE_PARTS: usize = 64;

const ACTIVE: &str = "
    SELECT json_object('id', a.release_id, 'generation', a.generation, 'state', r.state,
                       'bytes', r.payload_bytes, 'digest', hex(r.payload_digest)) AS row_json
    FROM knowledge_active a LEFT JOIN knowledge_releases r ON r.release_id = a.release_id
    WHERE a.singleton = 1";
const PUBLISHED: &str = "
    SELECT json_object('id', release_id, 'state', state, 'bytes', payload_bytes,
                       'digest', hex(payload_digest)) AS row_json
    FROM knowledge_releases WHERE release_id = ?1 AND state = 'published'";
const CHUNKS: &str = "
    SELECT json_object('part', part, 'bytes', hex(payload)) AS row_json
    FROM knowledge_chunks WHERE release_id = ?1 AND part >= CAST(?2 AS INTEGER)
    ORDER BY part LIMIT 64";

#[derive(Deserialize)]
struct Header {
    id: ReleaseId,
    generation: Option<u64>,
    state: String,
    bytes: usize,
    digest: String,
}

#[derive(Deserialize)]
struct Chunk {
    part: usize,
    bytes: String,
}

pub(super) fn hex_digest(bytes: &[u8; 32]) -> String {
    use std::fmt::Write;
    let mut encoded = String::with_capacity(64);
    for value in bytes {
        write!(encoded, "{value:02X}").expect("String write");
    }
    encoded
}

fn from_hex(hex: &[u8], buffer: &mut Vec<u8>) -> Result<(), StoreError> {
    fn digit(byte: u8) -> Result<u8, StoreError> {
        match byte {
            b'0'..=b'9' => Ok(byte - b'0'),
            b'A'..=b'F' => Ok(byte - b'A' + 10),
            _ => Err(StoreError::Corrupt),
        }
    }
    if hex.len() % 2 != 0 {
        return Err(StoreError::Corrupt);
    }
    for pair in hex.chunks_exact(2) {
        buffer.push((digit(pair[0])? << 4) | digit(pair[1])?);
    }
    Ok(())
}

pub(super) fn decode_hex_digest(hex: &str) -> Result<[u8; 32], StoreError> {
    if hex.len() != 64 {
        return Err(StoreError::Corrupt);
    }
    let mut digest = Vec::with_capacity(32);
    from_hex(hex.as_bytes(), &mut digest)?;
    digest.try_into().map_err(|_| StoreError::Corrupt)
}

impl SqlReadingStore {
    pub async fn load_active(&self) -> Result<Option<ActiveRelease>, StoreError> {
        let Some(header) = one(self.query::<Header>(SqlStatement::new(ACTIVE, [])).await?)? else {
            return Ok(None);
        };
        let generation = header
            .generation
            .filter(|value| (1..=MAX_INTEGER).contains(value))
            .ok_or(StoreError::Corrupt)?;
        let release = self.read_release(header).await?;
        Ok(Some(ActiveRelease {
            generation,
            release,
        }))
    }

    pub async fn load_published(&self, id: &ReleaseId) -> Result<PublishedRelease, StoreError> {
        let header = one(self
            .query::<Header>(SqlStatement::new(PUBLISHED, [id.as_str().into()]))
            .await?)?
        .ok_or(StoreError::MissingRelease)?;
        if &header.id != id {
            return Err(StoreError::Corrupt);
        }
        self.read_release(header).await
    }

    async fn read_release(&self, header: Header) -> Result<PublishedRelease, StoreError> {
        if header.state != "published" || !(1..=MAX_BYTES).contains(&header.bytes) {
            return Err(StoreError::Corrupt);
        }
        let digest = decode_hex_digest(&header.digest)?;
        let part_count = header.bytes.div_ceil(CHUNK_BYTES);
        let mut bytes = Vec::with_capacity(header.bytes);
        let mut part = 0;
        loop {
            let page = self
                .query::<Chunk>(SqlStatement::new(
                    CHUNKS,
                    [header.id.as_str().into(), (part as u64).into()],
                ))
                .await?;
            if page.is_empty() {
                break;
            }
            if page.len() > PAGE_PARTS {
                return Err(StoreError::Corrupt);
            }
            let page_len = page.len();
            for chunk in page {
                if part >= part_count
                    || chunk.part != part
                    || chunk.bytes.len() != 2 * (header.bytes - bytes.len()).min(CHUNK_BYTES)
                {
                    return Err(StoreError::Corrupt);
                }
                from_hex(chunk.bytes.as_bytes(), &mut bytes)?;
                part += 1;
            }
            if page_len < PAGE_PARTS || part == MAX_BYTES / CHUNK_BYTES {
                break;
            }
        }
        if part != part_count || bytes.len() != header.bytes || Sha256::digest(&bytes)[..] != digest
        {
            return Err(StoreError::Corrupt);
        }
        let snapshot = parse_release_json(&bytes).map_err(|_| StoreError::Corrupt)?;
        if snapshot.id() != &header.id {
            return Err(StoreError::Corrupt);
        }
        Ok(PublishedRelease {
            snapshot: Arc::new(snapshot),
            digest,
        })
    }
}
