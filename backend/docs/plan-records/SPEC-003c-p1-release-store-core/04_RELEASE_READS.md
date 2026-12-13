---
model: sonnet
effort: medium
reason: "Complete file contents for one module, its test and the shared test support."
---

# Task 04: Release reads: statements, row decoding and payload verification

- **Executor / Coder Rule**:
  1. ALWAYS read [00_OVERVIEW.md](./00_OVERVIEW.md) first before starting execution.
  2. Execute ONLY this single task. When done and verified, terminate so a fresh Executor / Coder agent handles the next task.
  3. Apply exact code below without assumption or improvisation. Order: harness, tests, red, implementation, green, standards check.
  4. Work in `backend/`. Run every command from `backend/` after `export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=4 PATH="$HOME/.cargo/bin:$PATH"`.
  5. The working tree holds uncommitted work of other plans. Never revert, stash, clean or reformat files this task does not list. Do not commit.

## 1. Action Items
- [ ] Create `knowledge-store/tests/support/mod.rs` (harness shared by tasks 04 to 07)
- [ ] Create `knowledge-store/tests/read.rs`
- [ ] Run red, then write `knowledge-store/src/read.rs`, replace `knowledge-store/src/hex.rs` and `knowledge-store/src/lib.rs`
- [ ] Run green and the standards check

Read statements return one TEXT column `row_json` built with `json_object`, the project's D1 read pattern. Blobs travel as upper-case hex. Chunks are read in pages of at most 64 parts (`CHUNK_PAGE_PARTS`) with the part offset as `CAST(?2 AS INTEGER)`, like the client release reader. `ChunkReader` drives the paging so both adapters share it:

```rust
let header = parse_header(&run(header_stmt(&id))?)?;          // MissingRelease when no row
let mut reader = ChunkReader::new(&id, &header);
while let Some(stmt) = reader.next_stmt() {
    reader.push_page(&run(stmt)?)?;
}
let snapshot = decode_release(&id, &header, reader.parts())?; // or assemble_payload for download
```

`ACTIVE_SQL` uses a `LEFT JOIN`, so a pointer to a missing or unpublished release decodes as `Corrupt` instead of "no active release".

## 2. Harness

`#![allow(dead_code)]` at module level is the documented exception for test support shared by several test binaries of one crate (code-standards, Conventions). `launch_release` reads `seed/cards.json` like `engine-a/tests/readiness.rs`.

### File: `knowledge-store/tests/support/mod.rs` 

```rust
// Shared by several test binaries of this crate; each binary uses a different subset.
#![allow(dead_code)]

use backend_engine_a::knowledge::{Evidence, FieldKey, ReleaseId, ReleaseSnapshot};
use backend_knowledge_store::{Header, ReleaseState, Stmt, CHUNK_BYTES};
use sha2::{Digest, Sha256};
use std::fmt::Write as _;

pub const RULES: &str = r#"{
    "four_weights":{"numerators":{"past":10,"present":20,"future":30,"expansion":40},"denominator":100},
    "turn_weights":{"numerators":{"past":1,"present":1,"future":1},"denominator":3},
    "bounds":{"low":{"numerator":8,"denominator":2},"middle":{"numerator":11,"denominator":2},"high":{"numerator":7,"denominator":1}}
}"#;

pub fn id(value: &str) -> ReleaseId {
    value.parse().unwrap()
}

/// A small valid release. `name` is the display name of card `c01`; `score` is the score of
/// base row `c01/work`.
pub fn release(release_id: &str, name: &str, score: u8) -> Vec<u8> {
    format!(
        r#"{{"schema_version":1,"release_id":"{release_id}","cards":[{{"card_key":"c01","display_name":"{name}"}}],"base_rows":[{{"card_key":"c01","category":"work","score":{score},"texts":[{{"keyword":"K","meaning":"M"}}]}}],"rules":{RULES}}}"#
    )
    .into_bytes()
}

/// `release` padded with trailing whitespace to exactly `size` bytes.
pub fn padded_release(release_id: &str, size: usize) -> Vec<u8> {
    let mut bytes = release(release_id, "C01", 7);
    assert!(bytes.len() <= size);
    bytes.resize(size, b' ');
    bytes
}

pub fn digest(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

pub fn header(
    bytes: &[u8],
    state: ReleaseState,
    revision: u64,
    evidence_generation: u64,
) -> Header {
    Header {
        state,
        revision,
        evidence_generation,
        payload_bytes: bytes.len(),
        digest: digest(bytes),
    }
}

pub fn upper_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        write!(out, "{byte:02X}").unwrap();
    }
    out
}

pub fn parts(bytes: &[u8]) -> Vec<Vec<u8>> {
    bytes.chunks(CHUNK_BYTES).map(<[u8]>::to_vec).collect()
}

/// `row_json` rows as `chunks_stmt` returns them, starting at `from`, at most 64.
pub fn chunk_rows(bytes: &[u8], from: usize) -> Vec<String> {
    bytes
        .chunks(CHUNK_BYTES)
        .enumerate()
        .skip(from)
        .take(64)
        .map(|(part, payload)| format!(r#"{{"part":{part},"payload":"{}"}}"#, upper_hex(payload)))
        .collect()
}

pub fn field(record: &str, name: &str) -> FieldKey {
    FieldKey {
        record: record.into(),
        field: name.into(),
    }
}

pub fn evidence_for(snapshot: &ReleaseSnapshot, record: &str, name: &str, actor: &str) -> Evidence {
    let key = field(record, name);
    Evidence {
        value_digest: snapshot.field_digest(&key).unwrap(),
        field: key,
        actor_id: actor.into(),
        confirmed_at_unix_ms: 1_700_000_000_000,
        review_ref: format!("ref-{actor}"),
    }
}

/// Every statement binds exactly the parameters its SQL names.
pub fn assert_bound(stmts: &[Stmt]) {
    for stmt in stmts {
        assert_eq!(stmt.max_placeholder(), stmt.params.len(), "{}", stmt.sql);
    }
}

pub fn sqls(stmts: &[Stmt]) -> Vec<&'static str> {
    stmts.iter().map(|stmt| stmt.sql).collect()
}

/// A complete launch release (78 cards, 16 contexts) that passes the readiness check once
/// `confirm_all` evidence is supplied. Mirrors `engine-a/tests/readiness.rs`.
pub fn launch_release(release_id: &str) -> Vec<u8> {
    use serde_json::{json, Value};
    let catalog: Value = serde_json::from_str(include_str!("../../../seed/cards.json")).unwrap();
    let cards: Vec<Value> = catalog
        .as_array()
        .unwrap()
        .iter()
        .map(|card| json!({"card_key":card["id"], "display_name":"Synthetic card"}))
        .collect();
    assert_eq!(cards.len(), 78);
    let statuses = [
        "single",
        "crush",
        "talking",
        "complicated",
        "partnered",
        "ex_partner",
    ];
    let mut contexts = Vec::new();
    let mut verdicts = Vec::new();
    let mut base_rows = Vec::new();
    for (category, verdict_intents) in [
        (
            "love",
            ["commitment", "breakup", "reconcile", "contact", "feelings"].as_slice(),
        ),
        ("work", ["outcome"].as_slice()),
        ("money", ["outcome"].as_slice()),
        ("life", ["outcome"].as_slice()),
    ] {
        for intent in ["direction", "clarify"] {
            contexts.push(json!({"category":category, "intent":intent, "mode":"advice"}));
        }
        for intent in verdict_intents {
            contexts.push(json!({"category":category, "intent":intent, "mode":"verdict"}));
            for level in 1..=4 {
                verdicts.push(json!({"category":category, "intent":intent, "level":level, "text":"Synthetic verdict"}));
            }
        }
        for card in &cards {
            let texts: Vec<Value> = if category == "love" {
                statuses
                    .iter()
                    .map(|status| json!({"status_key":status, "keyword":"K", "meaning":"M", "advice":"A"}))
                    .collect()
            } else {
                vec![json!({"keyword":"K", "meaning":"M", "advice":"A"})]
            };
            base_rows.push(
                json!({"card_key":card["card_key"], "category":category, "score":7, "texts":texts}),
            );
        }
    }
    let templates: Vec<Value> = [
        "past",
        "present",
        "future",
        "amplify",
        "cap",
        "confirm",
        "turn_after",
    ]
    .iter()
    .map(|key| json!({"key":key, "text":"{card} — {meaning}"}))
    .collect();
    let rules: Value = serde_json::from_str(RULES).unwrap();
    serde_json::to_vec(&json!({
        "schema_version":1, "release_id":release_id,
        "cards":cards,
        "statuses":statuses.map(|status| json!({"status_key":status, "label":"Synthetic status"})),
        "contexts":contexts, "base_rows":base_rows, "templates":templates, "verdicts":verdicts,
        "rules":rules
    }))
    .unwrap()
}

/// Evidence for every field the readiness check reports as unconfirmed.
pub fn confirm_all(snapshot: &ReleaseSnapshot) -> Vec<Evidence> {
    use backend_engine_a::knowledge::{publication_report, DiagnosticCode};
    publication_report(snapshot, &[], true)
        .issues
        .into_iter()
        .filter(|issue| issue.code == DiagnosticCode::Unconfirmed)
        .map(|issue| evidence_for(snapshot, &issue.record, &issue.field, "staff-fixture"))
        .collect()
}
```

## 3. Tests

### File: `knowledge-store/tests/read.rs` 

```rust
mod support;

use backend_engine_a::knowledge::parse_release_json;
use backend_knowledge_store::read::{ACTIVE_SQL, CHUNKS_SQL, EVIDENCE_SQL, HEADER_SQL, LIST_SQL};
use backend_knowledge_store::{
    active_stmt, assemble_payload, chunks_stmt, decode_release, evidence_stmt, header_stmt,
    list_stmt, parse_active, parse_evidence, parse_header, parse_list, Active, ChunkReader, Param,
    ReleaseState, StoreError, MAX_RELEASE_BYTES,
};
use support::*;

#[test]
fn read_statements_bind_the_release_id_and_part() {
    let release = id("r1");
    assert_eq!(header_stmt(&release).sql, HEADER_SQL);
    assert_eq!(header_stmt(&release).params, [Param::Text("r1".into())]);
    assert_eq!(evidence_stmt(&release).sql, EVIDENCE_SQL);
    assert_eq!(
        chunks_stmt(&release, 64).params,
        [Param::Text("r1".into()), Param::Int(64)]
    );
    assert_eq!(chunks_stmt(&release, 0).sql, CHUNKS_SQL);
    assert_eq!(list_stmt().sql, LIST_SQL);
    assert_eq!(active_stmt().sql, ACTIVE_SQL);
    assert_bound(&[
        header_stmt(&release),
        chunks_stmt(&release, 3),
        evidence_stmt(&release),
        list_stmt(),
        active_stmt(),
    ]);
}

#[test]
fn header_rows_decode_and_reject_bad_values() {
    let digest = "AB".repeat(32);
    let good = format!(
        r#"{{"state":"in_review","revision":3,"evidence_generation":2,"payload_bytes":10,"digest":"{digest}"}}"#
    );
    let header = parse_header(std::slice::from_ref(&good)).unwrap();
    assert_eq!(header.state, ReleaseState::InReview);
    assert_eq!(header.revision, 3);
    assert_eq!(header.evidence_generation, 2);
    assert_eq!(header.payload_bytes, 10);
    assert_eq!(header.digest, [0xAB; 32]);

    assert_eq!(parse_header(&[]), Err(StoreError::MissingRelease));
    assert_eq!(
        parse_header(&[good.clone(), good]),
        Err(StoreError::Corrupt)
    );
    for bad in [
        r#"{"state":"gone","revision":3,"evidence_generation":2,"payload_bytes":10,"digest":"00"}"#.to_owned(),
        format!(r#"{{"state":"draft","revision":0,"evidence_generation":2,"payload_bytes":10,"digest":"{digest}"}}"#),
        format!(r#"{{"state":"draft","revision":1,"evidence_generation":2,"payload_bytes":0,"digest":"{digest}"}}"#),
        format!(r#"{{"state":"draft","revision":1,"evidence_generation":2,"payload_bytes":{},"digest":"{digest}"}}"#, MAX_RELEASE_BYTES + 1),
        r#"{"state":"draft","revision":1,"evidence_generation":2,"payload_bytes":10,"digest":"ABCD"}"#.to_owned(),
        format!(r#"{{"state":"draft","revision":1.5,"evidence_generation":2,"payload_bytes":10,"digest":"{digest}"}}"#),
        "not json".to_owned(),
    ] {
        assert_eq!(parse_header(std::slice::from_ref(&bad)), Err(StoreError::Corrupt), "{bad}");
    }
}

#[test]
fn a_one_and_a_half_megabyte_release_reads_back_across_pages() {
    let bytes = padded_release("big", 1_500_000);
    let release = id("big");
    let header = header(&bytes, ReleaseState::Draft, 1, 0);
    let mut reader = ChunkReader::new(&release, &header);
    let mut pages = 0;
    while let Some(stmt) = reader.next_stmt() {
        let Param::Int(from) = stmt.params[1] else {
            panic!("part parameter")
        };
        reader
            .push_page(&chunk_rows(&bytes, usize::try_from(from).unwrap()))
            .unwrap();
        pages += 1;
    }
    assert_eq!(pages, 1);
    assert_eq!(reader.parts().len(), 46);
    assert_eq!(assemble_payload(&header, reader.parts()).unwrap(), bytes);
    let snapshot = decode_release(&release, &header, reader.parts()).unwrap();
    assert_eq!(snapshot.id(), &release);
}

#[test]
fn a_release_larger_than_one_page_needs_a_second_page() {
    let bytes = padded_release("huge", 64 * 32 * 1024 + 1);
    let release = id("huge");
    let header = header(&bytes, ReleaseState::Draft, 1, 0);
    let mut reader = ChunkReader::new(&release, &header);
    let first = reader.next_stmt().unwrap();
    assert_eq!(first.params[1], Param::Int(0));
    reader.push_page(&chunk_rows(&bytes, 0)).unwrap();
    let second = reader.next_stmt().unwrap();
    assert_eq!(second.params[1], Param::Int(64));
    reader.push_page(&chunk_rows(&bytes, 64)).unwrap();
    assert!(reader.next_stmt().is_none());
    assert_eq!(
        decode_release(&release, &header, reader.parts())
            .unwrap()
            .id(),
        &release
    );
}

#[test]
fn chunk_pages_out_of_order_or_empty_are_corrupt() {
    let bytes = padded_release("big", 100_000);
    let release = id("big");
    let header = header(&bytes, ReleaseState::Draft, 1, 0);

    let mut skipped = ChunkReader::new(&release, &header);
    assert_eq!(
        skipped.push_page(&chunk_rows(&bytes, 1)),
        Err(StoreError::Corrupt)
    );

    let mut empty = ChunkReader::new(&release, &header);
    assert_eq!(empty.push_page(&[]), Err(StoreError::Corrupt));

    let mut extra = ChunkReader::new(&release, &header);
    let mut rows = chunk_rows(&bytes, 0);
    rows.push(r#"{"part":4,"payload":"00"}"#.into());
    assert_eq!(extra.push_page(&rows), Err(StoreError::Corrupt));

    let mut bad_hex = ChunkReader::new(&release, &header);
    assert_eq!(
        bad_hex.push_page(&[r#"{"part":0,"payload":"XYZ"}"#.into()]),
        Err(StoreError::Corrupt)
    );
}

#[test]
fn tampered_payload_size_digest_or_id_is_corrupt() {
    let bytes = release("r1", "C01", 7);
    let release_id = id("r1");
    let good = header(&bytes, ReleaseState::Published, 2, 1);
    assert!(decode_release(&release_id, &good, &parts(&bytes)).is_ok());

    let mut flipped = bytes.clone();
    flipped[20] ^= 1;
    let corrupt = |result: Result<_, StoreError>| matches!(result, Err(StoreError::Corrupt));
    assert!(corrupt(decode_release(
        &release_id,
        &good,
        &parts(&flipped)
    )));
    assert!(corrupt(decode_release(&release_id, &good, &[])));
    let mut short = good.clone();
    short.payload_bytes -= 1;
    assert!(corrupt(decode_release(&release_id, &short, &parts(&bytes))));
    assert!(corrupt(decode_release(&id("other"), &good, &parts(&bytes))));
}

#[test]
fn evidence_rows_decode_in_order() {
    let snapshot = parse_release_json(&release("r1", "C01", 7)).unwrap();
    let expected = evidence_for(&snapshot, "cards/c01", "display_name", "staff-1");
    let row = format!(
        r#"{{"record":"cards/c01","field":"display_name","digest":"{}","actor_id":"staff-1","confirmed_at_unix_ms":1700000000000,"review_ref":"ref-staff-1"}}"#,
        upper_hex(&expected.value_digest)
    );
    assert_eq!(parse_evidence(&[row]).unwrap(), [expected]);
    assert_eq!(parse_evidence(&[]).unwrap(), []);
    assert_eq!(
        parse_evidence(&[r#"{"record":"a","field":"b","digest":"00","actor_id":"x","confirmed_at_unix_ms":1,"review_ref":"y"}"#.into()]),
        Err(StoreError::Corrupt)
    );
}

#[test]
fn list_and_active_rows_decode() {
    let digest = "01".repeat(32);
    let rows = vec![
        format!(
            r#"{{"release_id":"a","state":"published","revision":4,"payload_bytes":99,"digest":"{digest}"}}"#
        ),
        format!(
            r#"{{"release_id":"b","state":"draft","revision":1,"payload_bytes":12,"digest":"{digest}"}}"#
        ),
    ];
    let list = parse_list(&rows).unwrap();
    assert_eq!(list.len(), 2);
    assert_eq!(list[0].release_id, id("a"));
    assert_eq!(list[0].state, ReleaseState::Published);
    assert_eq!(list[1].revision, 1);
    assert_eq!(list[1].payload_bytes, 12);
    assert_eq!(
        parse_list(&[format!(
            r#"{{"release_id":"Bad ID","state":"draft","revision":1,"payload_bytes":12,"digest":"{digest}"}}"#
        )]),
        Err(StoreError::Corrupt)
    );

    assert_eq!(parse_active(&[]).unwrap(), Active::NONE);
    assert_eq!(
        parse_active(&[r#"{"release_id":"a","generation":3,"state":"published"}"#.into()]).unwrap(),
        Active {
            release_id: Some(id("a")),
            generation: 3
        }
    );
    for bad in [
        r#"{"release_id":"a","generation":3,"state":"draft"}"#,
        r#"{"release_id":"a","generation":3,"state":null}"#,
        r#"{"release_id":"a","generation":0,"state":"published"}"#,
    ] {
        assert_eq!(
            parse_active(&[bad.into()]),
            Err(StoreError::Corrupt),
            "{bad}"
        );
    }
}
```

## 4. Red

```bash
cargo test -p backend-knowledge-store --test read
```
Expected: FAIL to compile with `error[E0432]: unresolved import` for `backend_knowledge_store::read` and for `active_stmt`, `assemble_payload`, `chunks_stmt`, `decode_release`, `evidence_stmt`, `header_stmt`, `list_stmt`, `parse_active`, `parse_evidence`, `parse_header`, `parse_list` and `ChunkReader`.

## 5. Implementation

### File: `knowledge-store/src/hex.rs` (replace the whole file)

```rust
//! Upper-case hex as SQLite's `hex()` prints it. Decoding accepts both cases.

pub(crate) fn encode(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(char::from(DIGITS[usize::from(byte >> 4)]));
        out.push(char::from(DIGITS[usize::from(byte & 0x0f)]));
    }
    out
}

pub(crate) fn decode(text: &str) -> Option<Vec<u8>> {
    fn digit(byte: u8) -> Option<u8> {
        match byte {
            b'0'..=b'9' => Some(byte - b'0'),
            b'A'..=b'F' => Some(byte - b'A' + 10),
            b'a'..=b'f' => Some(byte - b'a' + 10),
            _ => None,
        }
    }
    let bytes = text.as_bytes();
    if bytes.len() % 2 != 0 {
        return None;
    }
    bytes
        .chunks_exact(2)
        .map(|pair| Some((digit(pair[0])? << 4) | digit(pair[1])?))
        .collect()
}

pub(crate) fn decode_digest(text: &str) -> Option<[u8; 32]> {
    decode(text)?.try_into().ok()
}
```

### File: `knowledge-store/src/read.rs` 

```rust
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
```

### File: `knowledge-store/src/lib.rs` (replace the whole file)

```rust
//! Release-store rules shared by the admin Worker and `knowledge-local`: statement planning,
//! row decoding and the write guards. No I/O; callers execute the statements.

pub mod error;
mod hex;
pub mod read;
pub mod release;
pub mod stmt;
pub use error::StoreError;
pub use read::{
    active_stmt, assemble_payload, chunks_stmt, decode_release, evidence_stmt, header_stmt,
    list_stmt, parse_active, parse_evidence, parse_header, parse_list, ChunkReader,
};
pub use release::{
    Active, Header, ReleaseState, ReleaseSummary, CHUNK_BYTES, CHUNK_PAGE_PARTS, MAX_RELEASE_BYTES,
    MAX_SAFE_INTEGER,
};
pub use stmt::{Param, Stmt};
```

## 6. Green + Standards Check

```bash
cargo test -p backend-knowledge-store --test read
cargo test -p backend-knowledge-store --locked
cargo fmt --all --check
cargo clippy -p backend-knowledge-store --all-targets --locked -- -D warnings
cargo clippy -p backend-knowledge-store --target wasm32-unknown-unknown --locked -- -D warnings
```
Expected: `test result: ok. 8 passed` for `read` and `5 passed` for `stmt`; fmt and clippy report nothing.
