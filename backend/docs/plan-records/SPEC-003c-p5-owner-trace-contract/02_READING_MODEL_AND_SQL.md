---
model: sonnet
effort: medium
reason: "Complete files and anchored one-line edits are supplied; the code was compiled, linted (host and wasm32) and unit-tested in a scratch copy with p3's port shape."
---

# Task 02: Reading model, list and trace SQL, D1 adapter

- **Executor / Coder Rule**:
  1. ALWAYS read [00_OVERVIEW.md](./00_OVERVIEW.md) first before starting execution.
  2. Execute ONLY this single task. When done and verified, terminate so a fresh Executor / Coder agent handles the next task.
  3. Apply exact code below without assumption or improvisation. Order: harness, tests, red, implementation, green, standards check.

Needs Task 01 and p3 (preflight in the overview). Battleground: [02_READING_ADMIN_SQL](../../battlegrounds/SPEC-003c-p5-owner-trace-contract/02_READING_ADMIN_SQL/debate.md): `needs_owner` is a SQL `EXISTS` over part 0 with a `CASE WHEN json_valid` guard, paging is keyset on the existing `reading_sessions_expiry` index, and there is **no migration 0006**.

## 1. Action Items
- [ ] Replace `admin/src/knowledge/reading_model.rs` (p3 created it; p5 owns its contents).
- [ ] Add `pub mod reading_sql;` to `admin/src/knowledge/mod.rs`; create `admin/src/knowledge/reading_sql.rs` with the tests only; run red.
- [ ] Complete `reading_sql.rs`; create `admin/src/adapters/d1_readings.rs`; edit `admin/src/adapters/mod.rs` and `admin/src/adapters/worker_env.rs`.
- [ ] Green and standards.

## 2. Harness

None. The unit tests build the D1 result sets in memory with `backend_engine_a::reading_records::split_stage`, the same split the client uses.

## 3. Tests

### Edit: `admin/src/knowledge/mod.rs`
Add this line directly after `pub mod reading_model;` (keep every other line):
```rust
pub mod reading_sql;
```

### File: `admin/src/knowledge/reading_sql.rs` (red version: only this block)
```rust
#[cfg(test)]
mod tests {
    use super::*;
    use backend_engine_a::reading_records::split_stage;
    use serde_json::json;

    const ID: &str = "AAAAAAAAAAAAAAAAAAAAAA";
    const SELECTION: &str =
        r#"{"category":"work","question_type":"outcome","relationship_status":null}"#;
    const BASELINE: &str = r#"{"cards":[{"card_key":"fool","position":"past","display_name":"The Fool"},{"card_key":"magician","position":"present","display_name":"The Magician"},{"card_key":"star","position":"future","display_name":"The Star"}],"result":{"state":"ready","blocks":["one","two","three"]}}"#;
    const EXPANSION: &str = r#"{"card":{"card_key":"moon","position":"expansion","display_name":"The Moon"},"result":{"state":"needs_owner"},"advice_target":null}"#;
    const TRACE: &str = r#"{"scores":[3],"row_keys":["base_rows/fool/work"],"role":null,"weights":null,"verdict":null,"diagnostics":[]}"#;

    fn ctx() -> WriteCtx {
        WriteCtx::new("u-owner", "req-1", 1_700_000_500)
    }

    fn parts(stage: u8, record: &str) -> (String, Vec<String>) {
        let (manifest, texts) = split_stage(record);
        let rows = texts
            .iter()
            .enumerate()
            .map(|(part, text)| json!({"stage": stage, "part": part, "text": text}).to_string())
            .collect();
        (serde_json::to_string(&manifest).unwrap(), rows)
    }

    fn sets(expansion: bool) -> Vec<Vec<String>> {
        let (baseline, mut part_rows) = parts(1, BASELINE);
        let mut traces = vec![json!({"stage": 1, "trace": TRACE}).to_string()];
        let mut expansion_manifest = None;
        if expansion {
            let (manifest, rows) = parts(2, EXPANSION);
            part_rows.extend(rows);
            traces.push(json!({"stage": 2, "trace": TRACE}).to_string());
            expansion_manifest = Some(manifest);
        }
        let session = json!({
            "reading_id": ID, "release_id": "rel-a", "selection": SELECTION,
            "baseline": baseline, "expansion": expansion_manifest,
            "started_at": 1_700_000_000u64, "expires_at": 1_700_000_000u64 + READING_TTL_SECS,
        })
        .to_string();
        vec![Vec::new(), vec![session], part_rows, traces]
    }

    fn summary(n: u64) -> ReadingSummary {
        serde_json::from_value(json!({
            "reading_id": format!("{n:0>21}A"), "started_at": 1_000 + n, "release_id": "rel-a",
            "category": "work", "question_type": "outcome",
            "fourth_card_drawn": false, "needs_owner": false,
        }))
        .unwrap()
    }

    #[test]
    fn statements_pick_the_variant_and_bind_cursor_expiry() {
        let first = list_stmt(ReadingFilter::default(), None, Some(10));
        assert_eq!(first.sql, LIST_FIRST_ALL);
        assert_eq!(first.params, vec![SqlParam::Int(10)]);
        let worker = list_stmt(ReadingFilter::default(), None, None);
        assert_eq!(worker.params, vec![SqlParam::Null]);
        assert!(!LIST_FIRST_ALL.contains("?2"));
        assert!(LIST_FIRST_NEEDS_OWNER.contains("AND EXISTS"));
        let cursor = Cursor {
            started_at: 100,
            reading_id: ID.to_string(),
        };
        let filter = ReadingFilter {
            needs_owner_only: true,
        };
        let after = list_stmt(filter, Some(&cursor), Some(10));
        assert_eq!(after.sql, LIST_AFTER_NEEDS_OWNER);
        assert_eq!(
            after.params,
            vec![
                SqlParam::Int(10),
                SqlParam::Int(100 + READING_TTL_SECS as i64),
                SqlParam::Text(ID.to_string()),
            ]
        );
        for sql in [
            LIST_FIRST_ALL,
            LIST_AFTER_ALL,
            TRACE_SESSION,
            TRACE_PARTS,
            TRACE_RECORDS,
        ] {
            assert!(!sql.contains("intake_id") && !sql.contains("verifier"));
        }
    }

    #[test]
    fn page_from_cuts_at_fifty_and_points_after_the_last_entry() {
        let page = page_from((0..51).rev().map(summary).collect());
        assert_eq!(page.readings.len(), 50);
        let next = page.next.unwrap();
        assert_eq!(next.started_at, page.readings[49].started_at);
        assert_eq!(next.reading_id, page.readings[49].reading_id);
        let short = page_from((0..50).map(summary).collect());
        assert_eq!(short.readings.len(), 50);
        assert!(short.next.is_none());
    }

    #[test]
    fn list_rows_must_have_exactly_the_seven_fields() {
        let good = serde_json::to_string(&summary(1)).unwrap();
        assert_eq!(
            parse_list(std::slice::from_ref(&good))
                .unwrap()
                .readings
                .len(),
            1
        );
        let extra = good.replacen('{', r#"{"intake_id":"x","#, 1);
        assert_eq!(parse_list(&[extra]).unwrap_err().code, "INTERNAL_ERROR");
        let bad_id = good.replace("000000000000000000001A", "short");
        assert_eq!(parse_list(&[bad_id]).unwrap_err().code, "INTERNAL_ERROR");
    }

    #[test]
    fn trace_batch_audits_first_and_reads_only_after_the_audit_row() {
        let stmts = trace_stmts(&ctx(), ID, "aud-1");
        assert_eq!(stmts.len(), 4);
        assert_eq!(stmts[0].sql, TRACE_AUDIT);
        assert_eq!(
            stmts[0].params[4],
            SqlParam::Text(format!(r#"{{"reading_id":"{ID}"}}"#))
        );
        assert_eq!(
            stmts[0].params[2],
            SqlParam::Text("knowledge.reading.trace_read".to_string())
        );
        for stmt in &stmts[1..] {
            assert!(stmt
                .sql
                .contains("EXISTS (SELECT 1 FROM audit_events WHERE id = ?3)"));
        }
    }

    #[test]
    fn the_trace_event_name_is_the_shared_crate_constant() {
        assert_eq!(TRACE_READ_EVENT, backend_knowledge_store::audit::EVENT_TRACE_READ);
    }

    #[test]
    fn trace_decodes_both_stages() {
        let trace = parse_trace(&sets(true)).unwrap().unwrap();
        assert_eq!(trace.cards.len(), 4);
        assert_eq!(trace.stages.len(), 2);
        let body = serde_json::to_value(&trace).unwrap();
        assert_eq!(body["stages"][1]["result"], json!({"state": "needs_owner"}));
        assert_eq!(body["selection"]["category"], "work");
        assert!(body["stages"][0].get("advice_target").is_none());
        let one = parse_trace(&sets(false)).unwrap().unwrap();
        assert_eq!(one.stages.len(), 1);
    }

    #[test]
    fn missing_session_is_none_and_corrupt_rows_are_errors() {
        let mut empty = sets(true);
        empty[1].clear();
        assert!(parse_trace(&empty).unwrap().is_none());

        let mut tampered = sets(true);
        tampered[2][0] = tampered[2][0].replace("one", "ONE");
        assert_eq!(parse_trace(&tampered).unwrap_err().code, "INTERNAL_ERROR");

        let mut no_trace = sets(true);
        no_trace[3].pop();
        assert_eq!(parse_trace(&no_trace).unwrap_err().code, "INTERNAL_ERROR");

        let mut leaked = sets(false);
        leaked[1][0] = leaked[1][0].replacen('{', r#"{"verifier":"x","#, 1);
        assert_eq!(parse_trace(&leaked).unwrap_err().code, "INTERNAL_ERROR");

        assert_eq!(parse_trace(&[]).unwrap_err().code, "INTERNAL_ERROR");
    }
}
```

## 4. Red
```bash
cd backend
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=4 PATH="$HOME/.cargo/bin:$PATH"
cargo test --locked -p backend-admin --lib knowledge::reading_sql
```
Expected: FAIL to compile, `error[E0425]: cannot find function `list_stmt` in this scope` (and the other missing items: `parse_list`, `page_from`, `trace_stmts`, `parse_trace`, `READING_TTL_SECS`, `LIST_FIRST_ALL`, ...).

## 5. Implementation

### File: `admin/src/knowledge/reading_model.rs` (replace the whole file)
The names `ReadingId`, `ReadingFilter { needs_owner_only }`, `Cursor`, `ReadingPage` (with `Default`) and `ReadingTrace` stay, so p3's `store.rs`, its `EmptyReadings` placeholder and its memory test keep compiling. `StageTrace` changes from `serde_json::Value` fields to the typed Engine A records (D58).
```rust
//! Values of the owner reading port (SPEC-003c p5). The trace types are the Engine A records
//! the client Worker stores (D58), so stored rows are decoded with the client's own types.
//! The cursor here is the decoded keyset position; `knowledge::cursor` signs and encodes it.

use backend_engine_a::knowledge::{Category, Intent, Position, ReleaseId};
use backend_engine_a::reading_records::{ReadingCard, Selection, StageText, TraceRecord};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use serde::{Deserialize, Serialize};

/// A customer reading ID as the client Worker issues it: 22 URL-safe base64 characters that
/// decode to 16 bytes. Check one from outside with [`valid_reading_id`].
pub type ReadingId = String;

/// Owner reading list page size (D55).
pub const READING_PAGE_SIZE: usize = 50;

pub fn valid_reading_id(value: &str) -> bool {
    value.len() == 22
        && URL_SAFE_NO_PAD
            .decode(value)
            .is_ok_and(|bytes| bytes.len() == 16)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ReadingFilter {
    pub needs_owner_only: bool,
}

/// Keyset position after the last entry of a page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cursor {
    pub started_at: u64,
    pub reading_id: ReadingId,
}

/// One list entry: exactly the seven fields of D54.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReadingSummary {
    pub reading_id: ReadingId,
    pub started_at: u64,
    pub release_id: ReleaseId,
    pub category: Category,
    pub question_type: Intent,
    pub fourth_card_drawn: bool,
    pub needs_owner: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ReadingPage {
    pub readings: Vec<ReadingSummary>,
    pub next: Option<Cursor>,
}

/// One stage of the trace view: stage `1` (three cards) or `2` (the fourth card).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StageTrace {
    pub stage: u8,
    pub result: StageText,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub advice_target: Option<Position>,
    pub trace: TraceRecord,
}

/// The owner trace view of one reading (D39). Holds no intake ID, verifier or question.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ReadingTrace {
    pub reading_id: ReadingId,
    pub release_id: ReleaseId,
    pub selection: Selection,
    pub cards: Vec<ReadingCard>,
    pub stages: Vec<StageTrace>,
}
```

### File: `admin/src/knowledge/reading_sql.rs` (final: this block, one blank line, then the test block from section 3 unchanged)
```rust
//! Owner reading list and trace view over the SPEC-003b reading tables (SPEC-003c p5).
//!
//! Pure statement builders and row decoders used by the D1 adapter (`adapters::d1_readings`)
//! and the local-D1 tests, plus the page and trace builders the memory adapter also uses.
//!
//! - Newest first is `ORDER BY expires_at DESC, reading_id DESC` on the existing
//!   `reading_sessions_expiry (expires_at, reading_id)` index. Migration 0004 fixes
//!   `expires_at = started_at + 2592000`, so this is the `started_at` order and no new index
//!   is needed (battleground `02_READING_ADMIN_SQL`).
//! - `needs_owner` is read from part 0 of a stage record. A `needs_owner` record is always
//!   whole in part 0; the `CASE WHEN json_valid` guard keeps a truncated part 0 of a long
//!   ready record from failing the query.
//! - The trace batch inserts the audit row first, guarded on the reading being unexpired, and
//!   every read is anchored on that audit row, so rows come back only when the audit row
//!   committed in the same batch. `intake_id` and `verifier` are never selected (D39).

use crate::adapters::d1_master_data::stmt::{SqlParam, SqlStmt};
use crate::error::AppError;
use crate::knowledge::reading_model::{
    valid_reading_id, Cursor, ReadingFilter, ReadingId, ReadingPage, ReadingSummary, ReadingTrace,
    StageTrace, READING_PAGE_SIZE,
};
use crate::master_data::write::WriteCtx;
use crate::ports::AuditEventInput;
use backend_engine_a::knowledge::ReleaseId;
use backend_engine_a::reading_records::{
    reassemble_stage, valid_baseline, valid_expansion, BaselineRecord, ExpansionRecord, Selection,
    TraceRecord,
};
use serde::Deserialize;

/// Reading retention of migration 0004 (`expires_at = started_at + 2592000`).
pub const READING_TTL_SECS: u64 = 30 * 24 * 60 * 60;

/// Audit event of one owner trace read. Equal to `backend_knowledge_store::audit::EVENT_TRACE_READ`
/// (Shared Contract 3.1); the test `the_trace_event_name_is_the_shared_crate_constant` pins it. The
/// shared crate has no trace-read statement builder (Plan Audit): this plan's insert is guarded by the
/// reading's existence, which an unconditional builder could not be.
pub const TRACE_READ_EVENT: &str = "knowledge.reading.trace_read";

/// The one message of every missing, expired, deleted or malformed reading ID (D56).
pub const READING_NOT_FOUND: &str = "Reading not found.";

/// `EXISTS (...)` body: part 0 of any stage of reading `s` is a `needs_owner` record.
macro_rules! needs_owner_part {
    () => {
        "SELECT 1 FROM reading_stage_parts p
                 WHERE p.reading_id = s.reading_id AND p.part = 0
                   AND CASE WHEN json_valid(p.text)
                       THEN json_extract(p.text, '$.result.state') END = 'needs_owner'"
    };
}

macro_rules! list_query {
    ($after:expr, $filter:expr) => {
        concat!(
            "SELECT json_object(
                    'reading_id', s.reading_id,
                    'started_at', s.started_at,
                    'release_id', s.release_id,
                    'category', json_extract(s.selection_json, '$.category'),
                    'question_type', json_extract(s.selection_json, '$.question_type'),
                    'fourth_card_drawn',
                        CASE WHEN s.expansion_json IS NULL THEN json('false') ELSE json('true') END,
                    'needs_owner',
                        CASE WHEN EXISTS (",
            needs_owner_part!(),
            ") THEN json('true') ELSE json('false') END
                ) AS row_json
             FROM reading_sessions s
             WHERE s.expires_at > COALESCE(CAST(?1 AS INTEGER), unixepoch())",
            $after,
            $filter,
            "
             ORDER BY s.expires_at DESC, s.reading_id DESC
             LIMIT 51"
        )
    };
}

macro_rules! after_cursor {
    () => {
        "
               AND (s.expires_at, s.reading_id) < (CAST(?2 AS INTEGER), ?3)"
    };
}

macro_rules! only_needs_owner {
    () => {
        concat!(
            "
               AND EXISTS (",
            needs_owner_part!(),
            ")"
        )
    };
}

/// First page. `?1` now in seconds, or NULL for the database clock.
pub const LIST_FIRST_ALL: &str = list_query!("", "");
/// First page, `needs_owner` only. `?1` as `LIST_FIRST_ALL`.
pub const LIST_FIRST_NEEDS_OWNER: &str = list_query!("", only_needs_owner!());
/// Later page. `?1` as `LIST_FIRST_ALL`, `?2` cursor `expires_at`, `?3` cursor reading ID.
pub const LIST_AFTER_ALL: &str = list_query!(after_cursor!(), "");
/// Later page, `needs_owner` only. Parameters as `LIST_AFTER_ALL`.
pub const LIST_AFTER_NEEDS_OWNER: &str = list_query!(after_cursor!(), only_needs_owner!());

/// `?1` audit id, `?2` actor, `?3` event type, `?4` reading id, `?5` metadata, `?6` now.
pub const TRACE_AUDIT: &str = "
    INSERT INTO audit_events (id, actor_user_id, event_type, target_id, metadata_json, created_at)
    SELECT ?1, ?2, ?3, ?4, ?5, CAST(?6 AS INTEGER)
    WHERE EXISTS (SELECT 1 FROM reading_sessions
                  WHERE reading_id = ?4 AND expires_at > CAST(?6 AS INTEGER))";

/// `?1` reading id, `?2` now, `?3` audit id.
pub const TRACE_SESSION: &str = "
    SELECT json_object('reading_id', reading_id, 'release_id', release_id,
                       'selection', selection_json, 'baseline', baseline_json,
                       'expansion', expansion_json, 'started_at', started_at,
                       'expires_at', expires_at) AS row_json
    FROM reading_sessions
    WHERE reading_id = ?1 AND expires_at > CAST(?2 AS INTEGER)
      AND EXISTS (SELECT 1 FROM audit_events WHERE id = ?3)";

/// `?1` reading id, `?2` now, `?3` audit id.
pub const TRACE_PARTS: &str = "
    SELECT json_object('stage', p.stage, 'part', p.part, 'text', p.text) AS row_json
    FROM reading_stage_parts p JOIN reading_sessions s ON s.reading_id = p.reading_id
    WHERE p.reading_id = ?1 AND s.expires_at > CAST(?2 AS INTEGER)
      AND EXISTS (SELECT 1 FROM audit_events WHERE id = ?3)
    ORDER BY p.stage, p.part";

/// `?1` reading id, `?2` now, `?3` audit id.
pub const TRACE_RECORDS: &str = "
    SELECT json_object('stage', t.stage, 'trace', t.trace_json) AS row_json
    FROM reading_traces t JOIN reading_sessions s ON s.reading_id = t.reading_id
    WHERE t.reading_id = ?1 AND s.expires_at > CAST(?2 AS INTEGER)
      AND EXISTS (SELECT 1 FROM audit_events WHERE id = ?3)
    ORDER BY t.stage";

/// The one list statement for `filter` and `cursor`. `now_secs: None` uses the database
/// clock (the Worker); tests pass a fixed time.
pub fn list_stmt(filter: ReadingFilter, cursor: Option<&Cursor>, now_secs: Option<u64>) -> SqlStmt {
    let now = now_secs.map_or(SqlParam::Null, |now| SqlParam::Int(to_i64(now)));
    match cursor {
        None => {
            let sql = if filter.needs_owner_only {
                LIST_FIRST_NEEDS_OWNER
            } else {
                LIST_FIRST_ALL
            };
            SqlStmt::new(sql, vec![now])
        }
        Some(cursor) => {
            let sql = if filter.needs_owner_only {
                LIST_AFTER_NEEDS_OWNER
            } else {
                LIST_AFTER_ALL
            };
            let expires_at = cursor.started_at.saturating_add(READING_TTL_SECS);
            SqlStmt::new(
                sql,
                vec![
                    now,
                    SqlParam::Int(to_i64(expires_at)),
                    SqlParam::Text(cursor.reading_id.clone()),
                ],
            )
        }
    }
}

fn to_i64(value: u64) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}

/// Decodes the `row_json` rows of the list statement (newest first, at most 51) into a page.
pub fn parse_list(rows: &[String]) -> Result<ReadingPage, AppError> {
    let summaries = rows
        .iter()
        .map(|row| {
            let summary: ReadingSummary = serde_json::from_str(row)
                .map_err(|_| AppError::internal("reading list row is corrupt"))?;
            if !valid_reading_id(&summary.reading_id) {
                return Err(AppError::internal("reading list row is corrupt"));
            }
            Ok(summary)
        })
        .collect::<Result<Vec<_>, AppError>>()?;
    Ok(page_from(summaries))
}

/// Cuts newest-first entries (at most `READING_PAGE_SIZE + 1`) into a page. The extra entry
/// only signals that a next page exists; the cursor points after the last returned entry.
pub fn page_from(mut summaries: Vec<ReadingSummary>) -> ReadingPage {
    if summaries.len() <= READING_PAGE_SIZE {
        return ReadingPage {
            readings: summaries,
            next: None,
        };
    }
    summaries.truncate(READING_PAGE_SIZE);
    let next = summaries.last().map(|last| Cursor {
        started_at: last.started_at,
        reading_id: last.reading_id.clone(),
    });
    ReadingPage {
        readings: summaries,
        next,
    }
}

/// `{"reading_id":".."}`, the whole metadata of a trace-read audit row (D54).
pub fn trace_audit_metadata(id: &str) -> String {
    serde_json::json!({ "reading_id": id }).to_string()
}

/// The audit row of one trace read, as the memory adapter stores it and `TRACE_AUDIT` inserts it.
pub fn trace_audit_event(ctx: &WriteCtx, id: &str, audit_id: &str) -> AuditEventInput {
    AuditEventInput {
        id: audit_id.to_string(),
        actor_user_id: Some(ctx.actor_user_id.clone()),
        event_type: TRACE_READ_EVENT.to_string(),
        target_id: Some(id.to_string()),
        metadata_json: trace_audit_metadata(id),
        created_at: ctx.now_secs,
    }
}

/// The trace batch: audit insert, then the session, its stage parts and its traces.
pub fn trace_stmts(ctx: &WriteCtx, id: &str, audit_id: &str) -> Vec<SqlStmt> {
    let event = trace_audit_event(ctx, id, audit_id);
    let reads = |sql: &'static str| {
        SqlStmt::new(
            sql,
            vec![
                SqlParam::Text(id.to_string()),
                SqlParam::Int(to_i64(ctx.now_secs)),
                SqlParam::Text(audit_id.to_string()),
            ],
        )
    };
    vec![
        SqlStmt::new(
            TRACE_AUDIT,
            vec![
                SqlParam::Text(event.id),
                SqlParam::opt_text(event.actor_user_id.as_deref()),
                SqlParam::Text(event.event_type),
                SqlParam::Text(id.to_string()),
                SqlParam::Text(event.metadata_json),
                SqlParam::Int(to_i64(ctx.now_secs)),
            ],
        ),
        reads(TRACE_SESSION),
        reads(TRACE_PARTS),
        reads(TRACE_RECORDS),
    ]
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SessionRow {
    reading_id: String,
    release_id: ReleaseId,
    selection: String,
    baseline: String,
    expansion: Option<String>,
    started_at: u64,
    expires_at: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PartRow {
    stage: u8,
    part: usize,
    text: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TraceRow {
    stage: u8,
    trace: String,
}

fn corrupt() -> AppError {
    AppError::internal("saved reading is corrupt")
}

fn stage_text(manifest: &str, parts: &[PartRow], stage: u8) -> Result<String, AppError> {
    let texts: Vec<String> = parts
        .iter()
        .filter(|part| part.stage == stage)
        .enumerate()
        .map(|(index, part)| {
            if part.part == index {
                Ok(part.text.clone())
            } else {
                Err(corrupt())
            }
        })
        .collect::<Result<_, _>>()?;
    reassemble_stage(manifest, &texts).map_err(|_| corrupt())
}

/// Decodes the four result sets of `trace_stmts`. `Ok(None)`: no unexpired reading, so no
/// audit row was written. Any stored value that does not decode or verify is `500`.
pub fn parse_trace(sets: &[Vec<String>]) -> Result<Option<ReadingTrace>, AppError> {
    let [_, session, parts, traces] = sets else {
        return Err(AppError::internal(
            "trace batch returned an unexpected result count",
        ));
    };
    let Some(session) = session.first() else {
        return Ok(None);
    };
    let row: SessionRow = serde_json::from_str(session).map_err(|_| corrupt())?;
    let parts: Vec<PartRow> = parts
        .iter()
        .map(|part| serde_json::from_str(part).map_err(|_| corrupt()))
        .collect::<Result<_, _>>()?;
    let traces: Vec<TraceRow> = traces
        .iter()
        .map(|trace| serde_json::from_str(trace).map_err(|_| corrupt()))
        .collect::<Result<_, _>>()?;
    let selection: Selection = serde_json::from_str(&row.selection).map_err(|_| corrupt())?;
    let baseline: BaselineRecord =
        serde_json::from_str(&stage_text(&row.baseline, &parts, 1)?).map_err(|_| corrupt())?;
    let expansion: Option<ExpansionRecord> = row
        .expansion
        .as_deref()
        .map(|manifest| {
            serde_json::from_str(&stage_text(manifest, &parts, 2)?).map_err(|_| corrupt())
        })
        .transpose()?;
    let expected_stages: &[u8] = if expansion.is_some() { &[1, 2] } else { &[1] };
    let stage_numbers: Vec<u8> = traces.iter().map(|trace| trace.stage).collect();
    if !valid_reading_id(&row.reading_id)
        || row.started_at.checked_add(READING_TTL_SECS) != Some(row.expires_at)
        || !selection.is_normalized()
        || !valid_baseline(&baseline)
        || expansion
            .as_ref()
            .is_some_and(|record| !valid_expansion(record, &baseline))
        || parts
            .iter()
            .any(|part| !expected_stages.contains(&part.stage))
        || stage_numbers != expected_stages
    {
        return Err(corrupt());
    }
    let mut records = traces
        .iter()
        .map(|trace| serde_json::from_str::<TraceRecord>(&trace.trace).map_err(|_| corrupt()))
        .collect::<Result<Vec<_>, _>>()?
        .into_iter();
    let baseline_trace = records.next().ok_or_else(corrupt)?;
    let expansion = match expansion {
        Some(record) => Some((record, records.next().ok_or_else(corrupt)?)),
        None => None,
    };
    Ok(Some(build_trace(
        row.reading_id,
        row.release_id,
        selection,
        baseline,
        baseline_trace,
        expansion,
    )))
}

/// The response shape of one reading, shared by the D1 and memory adapters.
pub fn build_trace(
    reading_id: ReadingId,
    release_id: ReleaseId,
    selection: Selection,
    baseline: BaselineRecord,
    baseline_trace: TraceRecord,
    expansion: Option<(ExpansionRecord, TraceRecord)>,
) -> ReadingTrace {
    let mut cards = baseline.cards.to_vec();
    let mut stages = vec![StageTrace {
        stage: 1,
        result: baseline.result,
        advice_target: None,
        trace: baseline_trace,
    }];
    if let Some((record, trace)) = expansion {
        cards.push(record.card);
        stages.push(StageTrace {
            stage: 2,
            result: record.result,
            advice_target: record.advice_target,
            trace,
        });
    }
    ReadingTrace {
        reading_id,
        release_id,
        selection,
        cards,
        stages,
    }
}
```

### File: `admin/src/adapters/d1_readings.rs` (new)
```rust
//! D1 adapter of the owner reading port (SPEC-003c p5). Statements and decoding live in
//! `knowledge::reading_sql`; this file only runs them, one D1 batch per call. The list uses
//! the database clock; the trace uses the request time in `WriteCtx`, the audit row's time.

use crate::adapters::d1_master_data::D1MasterData;
use crate::error::AppError;
use crate::knowledge::reading_model::{
    Cursor, ReadingFilter, ReadingId, ReadingPage, ReadingTrace,
};
use crate::knowledge::reading_sql::{
    list_stmt, parse_list, parse_trace, trace_stmts, READING_NOT_FOUND,
};
use crate::knowledge::store::ReadingAdminStore;
use crate::master_data::write::{new_audit_id, WriteCtx};
use async_trait::async_trait;
use worker::D1Database;

pub struct D1Readings {
    db: D1MasterData,
}

impl D1Readings {
    pub fn new(db: D1Database) -> Self {
        Self {
            db: D1MasterData::new(db),
        }
    }
}

#[async_trait]
impl ReadingAdminStore for D1Readings {
    async fn list_readings(
        &self,
        filter: ReadingFilter,
        cursor: Option<Cursor>,
    ) -> Result<ReadingPage, AppError> {
        let sets = self
            .db
            .query_rows(vec![list_stmt(filter, cursor.as_ref(), None)])
            .await?;
        let rows = sets
            .first()
            .ok_or_else(|| AppError::internal("reading list returned no result set"))?;
        parse_list(rows)
    }

    async fn open_reading_trace(
        &self,
        ctx: &WriteCtx,
        id: &ReadingId,
    ) -> Result<ReadingTrace, AppError> {
        let audit_id = new_audit_id();
        let sets = self.db.query_rows(trace_stmts(ctx, id, &audit_id)).await?;
        parse_trace(&sets)?.ok_or_else(|| AppError::not_found(READING_NOT_FOUND))
    }
}
```

### Edit: `admin/src/adapters/mod.rs`
Add directly after `pub mod d1_master_data;`:
```rust
pub mod d1_readings;
```

### Edit: `admin/src/adapters/worker_env.rs`
1. Replace the line `use crate::adapters::readings_stub::EmptyReadings;` with
```rust
use crate::adapters::d1_readings::D1Readings;
```
2. Replace `let readings: Arc<dyn ReadingAdminStore> = Arc::new(EmptyReadings);` with
```rust
        let readings: Arc<dyn ReadingAdminStore> = Arc::new(D1Readings::new(self.db()?));
```
`readings_stub.rs` stays until Task 04 (the memory adapter still uses it).

### Edit: `admin/Cargo.toml`
Only if `grep -n '^backend-engine-a' admin/Cargo.toml` prints nothing (p3 is expected to add it, overview A1), add after the `backend-master-data` line:
```toml
backend-engine-a = { path = "../engine-a" }
```
and run `cargo update -w --offline` once so `Cargo.lock` records it.

## 6. Green + Standards Check
```bash
cd backend
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=4 PATH="$HOME/.cargo/bin:$PATH"
cargo test --locked -p backend-admin --lib knowledge::
cargo test --locked -p backend-admin
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo clippy --workspace --exclude create-user --exclude seed-build --exclude d1-local --exclude knowledge-local --target wasm32-unknown-unknown --locked -- -D warnings
```
Expected: the 7 `reading_sql` tests pass with every earlier `knowledge::` test; the whole admin suite stays green (p3's `memory_ports_share_one_audit_list_and_start_empty` still passes through `EmptyReadings`); fmt and both clippy runs are clean. If `cargo fmt --all --check` reports a diff, run `cargo fmt --all` (twice if needed) and re-check.
