---
model: sonnet
effort: medium
reason: "Exact code for the batch port, the D1 binding, the local-D1 harness and the spike tests; limits already measured by the planner."
---

# Task 02: SQL batch port, D1 binding and the D1-limits spike

- **Executor / Coder Rule**:
  1. ALWAYS read [00_OVERVIEW.md](./00_OVERVIEW.md) first before starting execution.
  2. Execute ONLY this single task. When done and verified, terminate so a fresh Executor / Coder agent handles the next task.
  3. Apply exact code below without assumption or improvisation. Order: harness, tests, red, implementation, green, standards check.

Paths are relative to `backend/`. Use the lean environment from task 01. The D1 commands need the installed local Wrangler (`admin/node_modules/.bin/wrangler`, 4.172.x) and never touch a remote database.

## 0. Spike record (done during planning, 2026-12-12; do not re-run)

Documented limits ([D1 limits](https://developers.cloudflare.com/d1/platform/limits/), fetched 2026-12-12): SQL statement length 100,000 bytes, 100 bound parameters per statement, 2,000,000 bytes per string, BLOB or row, 30 s per query and per whole batch, 50 queries per invocation on Free with one `db.batch()` counting as one query. Per-statement limits apply to every statement inside a batch. The [Worker API type table](https://developers.cloudflare.com/d1/worker-api/) lists `ArrayBuffer` and `ArrayBuffer` views as the JS inputs for BLOB, and BLOB results come back as JS arrays.

Measured on local D1 (wrangler 4.172.1, `getPlatformProxy`, migration 0003, throwaway state under the planner's scratch directory):

| Check | Result |
| --- | --- |
| 64 chunk inserts of 32,768 bytes each, blobs bound as `Uint8Array`, one `batch()` | committed, 64 rows, 2,097,152 bytes, `typeof(payload) = 'blob'` |
| Blob bound as a plain JS array of numbers (what `worker::D1Type::Blob` produces through `serde_wasm_bindgen`) | stored as BLOB locally, but undocumented. Not used |
| Guard predicate with an integer bound as a JS number (`3.0`) and a digest bound as `Uint8Array` | compares equal (`EXISTS = 1`) |
| Failing guard inside a batch | error `D1_ERROR: CHECK constraint failed: knowledge_guard_passed: SQLITE_CONSTRAINT (extended: SQLITE_CONSTRAINT_CHECK)`, `cause` without the `D1_ERROR: ` prefix; the earlier `UPDATE` of the batch was rolled back |
| 101 bound parameters | rejected: `variable number must be between ?1 and ?100` (local enforces the 100 limit) |
| One 3,000,000-byte blob bind | accepted locally (local does not enforce the 2 MB value limit; production does) |
| `json_object('r', ?1)` with `3.0` bound | prints `3.0` (known trap; SQL must `CAST(?N AS INTEGER)` before printing) |
| `unhex()` | available locally (not used) |

Decisions for this plan: bind `Param::Blob` as `js_sys::Uint8Array`; bind `Param::Int` as a JS number after a `|n| <= 2^53 - 1` check; one chunk per statement (3 parameters, 32 KiB bound value, well under every per-statement limit; the literal form used by local tests is about 65.6 KB, also under 100 KB); classify a failure whose cause contains the guard constraint name as `Rejected`. The 2 MB value limit is never approached because a bound value is at most one 32 KiB chunk or one 32-byte digest.

## 1. Action Items
- [ ] Create `admin/src/knowledge/sql.rs`; edit `admin/src/knowledge/mod.rs`
- [ ] Create `admin/src/adapters/d1_knowledge.rs`; edit `admin/src/adapters/mod.rs`
- [ ] Create `admin/tests/d1_knowledge/main.rs`, `support.rs`, `spike.rs`
- [ ] Edit `Makefile` (target `test-d1-knowledge-admin`)
- [ ] Red, implement, green, standards check

## 2. Harness

### File: `admin/tests/d1_knowledge/main.rs`

```rust
//! The admin knowledge release store on a real local D1 (SQLite through `npx wrangler`,
//! `tools/d1-local`). Every test is ignored in `cargo test`; run them with
//! `make test-d1-knowledge-admin`. Statements are the shared crate's bound statements,
//! rendered to literals by `Stmt::to_literal_sql` and run as one script per batch, which
//! rolls back on the first failing statement like a D1 batch. The bound path (blobs as
//! `Uint8Array`) is covered by the task 02 spike record and the local smoke run of p4.

mod spike;
mod support;
```

### File: `admin/tests/d1_knowledge/support.rs`

```rust
//! Helpers of the `d1_knowledge` binary.

use async_trait::async_trait;
use backend_admin::knowledge::sql::{classify_failure, KnowledgeSql, SqlFailure};
use backend_knowledge_store::Stmt;
use d1_local::D1Local;
use std::future::Future;
use std::pin::pin;
use std::task::{Context, Poll, Waker};

pub fn block_on<F: Future>(fut: F) -> F::Output {
    let mut cx = Context::from_waker(Waker::noop());
    let mut fut = pin!(fut);
    loop {
        if let Poll::Ready(value) = fut.as_mut().poll(&mut cx) {
            return value;
        }
    }
}

/// `KnowledgeSql` over an isolated local D1. Each batch is written to `batch.sql` in the
/// database's state directory and run with `wrangler d1 execute --file`, so large blob
/// literals never pass through the command line.
pub struct LocalSql {
    pub db: D1Local,
}

impl LocalSql {
    /// A fresh database under `target/tmp/d1/<name>` with every migration applied.
    pub fn migrated(name: &str) -> Self {
        Self {
            db: D1Local::migrated(name),
        }
    }
}

#[async_trait]
impl KnowledgeSql for LocalSql {
    async fn batch(&self, stmts: Vec<Stmt>) -> Result<Vec<Vec<String>>, SqlFailure> {
        let script: String = stmts
            .iter()
            .map(|stmt| format!("{};\n", stmt.to_literal_sql()))
            .collect();
        let path = self.db.state_dir().join("batch.sql");
        std::fs::write(&path, script).expect("write the batch script");
        match self.db.exec_file(&path) {
            Ok(sets) => Ok(sets
                .iter()
                .map(|rows| {
                    rows.iter()
                        .filter_map(|row| row.get("row_json"))
                        .filter_map(|value| value.as_str().map(str::to_string))
                        .collect()
                })
                .collect()),
            Err(cause) => Err(classify_failure(&cause)),
        }
    }
}
```

## 3. Tests

### File: `admin/src/knowledge/sql.rs` (test module; the full file is in section 5)

```rust
#[cfg(test)]
mod tests {
    use super::*;

    const GUARD: &str = "CHECK constraint failed: knowledge_guard_passed: SQLITE_CONSTRAINT (extended: SQLITE_CONSTRAINT_CHECK)";
    const DUPLICATE_RELEASE: &str = "UNIQUE constraint failed: knowledge_releases.release_id: SQLITE_CONSTRAINT (extended: SQLITE_CONSTRAINT_PRIMARYKEY)";
    const DUPLICATE_AUDIT: &str = "UNIQUE constraint failed: audit_events.id: SQLITE_CONSTRAINT (extended: SQLITE_CONSTRAINT_PRIMARYKEY)";

    #[test]
    fn guard_and_concurrent_create_are_rejections() {
        assert_eq!(classify_failure(GUARD), SqlFailure::Rejected);
        assert_eq!(
            classify_failure(&format!("D1_ERROR: {GUARD}")),
            SqlFailure::Rejected
        );
        assert_eq!(classify_failure(DUPLICATE_RELEASE), SqlFailure::Rejected);
    }

    #[test]
    fn every_other_failure_is_unavailable_with_its_cause() {
        for cause in [
            DUPLICATE_AUDIT,
            "D1_ERROR: Network connection lost.",
            "forced audit failure: SQLITE_CONSTRAINT (extended: SQLITE_CONSTRAINT_TRIGGER)",
            "",
        ] {
            assert_eq!(
                classify_failure(cause),
                SqlFailure::Unavailable(cause.to_string())
            );
        }
    }

    #[test]
    fn integers_bind_only_inside_the_safe_javascript_range() {
        assert_eq!(safe_number(0), Ok(0.0));
        assert_eq!(safe_number(MAX_SAFE_INTEGER), Ok(9_007_199_254_740_991.0));
        assert_eq!(safe_number(-MAX_SAFE_INTEGER), Ok(-9_007_199_254_740_991.0));
        assert!(matches!(
            safe_number(MAX_SAFE_INTEGER + 1),
            Err(SqlFailure::Bind(_))
        ));
        assert!(matches!(safe_number(i64::MIN), Err(SqlFailure::Bind(_))));
    }
}
```

### File: `admin/tests/d1_knowledge/spike.rs`

```rust
//! Spike evidence kept as regression tests: guard rejection text and rollback, a full
//! 2 MiB chunk batch, and integer and blob comparison in a guard predicate.

use crate::support::{block_on, LocalSql};
use backend_admin::knowledge::sql::{KnowledgeSql, SqlFailure};
use backend_knowledge_store::{Param, Stmt};

const INSERT_RELEASE: &str = "INSERT INTO knowledge_releases (release_id, state, revision, evidence_generation, payload_bytes, payload_digest) VALUES (?1, 'draft', 1, 0, CAST(?2 AS INTEGER), ?3)";
const INSERT_CHUNK: &str =
    "INSERT INTO knowledge_chunks (release_id, part, payload) VALUES (?1, CAST(?2 AS INTEGER), ?3)";
const GUARD_REVISION: &str = "INSERT INTO knowledge_write_guard (singleton, passed) VALUES (1, EXISTS (SELECT 1 FROM knowledge_releases WHERE release_id = ?1 AND revision = CAST(?2 AS INTEGER) AND payload_digest = ?3))";
const GUARD_CLEAR: &str = "DELETE FROM knowledge_write_guard WHERE singleton = 1";
const CHUNK_TOTALS: &str = "SELECT json_object('parts', COUNT(*), 'bytes', SUM(length(payload)), 'blob', MIN(typeof(payload) = 'blob')) AS row_json FROM knowledge_chunks WHERE release_id = ?1";
const RELEASE_COUNT: &str = "SELECT json_object('n', COUNT(*)) AS row_json FROM knowledge_releases";

fn text(value: &str) -> Param {
    Param::Text(value.to_string())
}

fn release(id: &str, bytes: i64) -> Stmt {
    Stmt {
        sql: INSERT_RELEASE,
        params: vec![text(id), Param::Int(bytes), Param::Blob(vec![7; 32])],
    }
}

fn guard(id: &str, revision: i64) -> Stmt {
    Stmt {
        sql: GUARD_REVISION,
        params: vec![text(id), Param::Int(revision), Param::Blob(vec![7; 32])],
    }
}

fn clear() -> Stmt {
    Stmt {
        sql: GUARD_CLEAR,
        params: Vec::new(),
    }
}

fn read(sql: &'static str, params: Vec<Param>) -> Stmt {
    Stmt { sql, params }
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-knowledge-admin"]
fn failed_guard_rolls_back_the_whole_batch_and_is_a_rejection() {
    let sql = LocalSql::migrated("knowledge_admin_spike_guard");
    let outcome = block_on(sql.batch(vec![release("s", 1), guard("s", 42), clear()]));
    assert_eq!(outcome, Err(SqlFailure::Rejected));
    let rows = block_on(sql.batch(vec![read(RELEASE_COUNT, Vec::new())])).unwrap();
    assert_eq!(rows, vec![vec![r#"{"n":0}"#.to_string()]]);
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-knowledge-admin"]
fn a_two_mebibyte_chunk_batch_commits_with_every_statement_under_the_length_limit() {
    let sql = LocalSql::migrated("knowledge_admin_spike_chunks");
    let mut batch = vec![release("big", 64 * 32_768)];
    for part in 0..64 {
        let payload: Vec<u8> = (0..32_768u32).map(|i| (i % 251) as u8).collect();
        batch.push(Stmt {
            sql: INSERT_CHUNK,
            params: vec![text("big"), Param::Int(part), Param::Blob(payload)],
        });
    }
    batch.push(guard("big", 1));
    batch.push(clear());
    assert!(batch
        .iter()
        .all(|stmt| stmt.to_literal_sql().len() < 100_000));
    block_on(sql.batch(batch)).unwrap();
    let rows = block_on(sql.batch(vec![read(CHUNK_TOTALS, vec![text("big")])])).unwrap();
    assert_eq!(
        rows,
        vec![vec![r#"{"parts":64,"bytes":2097152,"blob":1}"#.to_string()]]
    );
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-knowledge-admin"]
fn a_failing_last_statement_leaves_no_chunk_of_the_batch() {
    let sql = LocalSql::migrated("knowledge_admin_spike_partial");
    let mut batch = vec![release("p", 2 * 32_768)];
    for part in 0..2 {
        batch.push(Stmt {
            sql: INSERT_CHUNK,
            params: vec![text("p"), Param::Int(part), Param::Blob(vec![1; 32_768])],
        });
    }
    batch.push(guard("p", 2));
    batch.push(clear());
    assert_eq!(block_on(sql.batch(batch)), Err(SqlFailure::Rejected));
    let rows = block_on(sql.batch(vec![
        read(RELEASE_COUNT, Vec::new()),
        read(CHUNK_TOTALS, vec![text("p")]),
    ]))
    .unwrap();
    assert_eq!(rows[0], vec![r#"{"n":0}"#.to_string()]);
    assert_eq!(
        rows[1],
        vec![r#"{"parts":0,"bytes":null,"blob":null}"#.to_string()]
    );
}
```

## 4. Red

```bash
cargo test -p backend-admin --lib knowledge::sql
cargo test -p backend-admin --test d1_knowledge --no-run
```

Expected: both FAIL to compile with `unresolved import` / `cannot find function `classify_failure`` because `knowledge::sql` does not exist yet.

## 5. Implementation

### Edit: `admin/src/knowledge/mod.rs`

Replace

```rust
pub mod rules;
pub mod store;
```

with

```rust
pub mod rules;
pub mod sql;
pub mod store;
```

### File: `admin/src/knowledge/sql.rs`

```rust
//! The batch port of the release store. The production binding is
//! `adapters::d1_knowledge::D1KnowledgeSql`; the local-D1 tests implement the same trait,
//! so they run the production orchestration of `knowledge::sql_store`.
//!
//! Failure classes: the shared crate's guard (`knowledge_write_guard` CHECK) or a duplicate
//! release key means the stored state no longer matches what the store read, and the store
//! re-reads. Anything else, including a failed audit insert, is `Unavailable` (503).

use async_trait::async_trait;
use backend_knowledge_store::Stmt;

/// Name of the shared guard's CHECK constraint (`migrations/0003_reading_knowledge.sql`).
pub const GUARD_CONSTRAINT: &str = "knowledge_guard_passed";

pub const MAX_SAFE_INTEGER: i64 = 9_007_199_254_740_991;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SqlFailure {
    /// The guard predicate was false or a concurrent create won; nothing was written.
    Rejected,
    /// D1 failed; the text is for the Worker log only.
    Unavailable(String),
    /// A parameter could not be bound; nothing was sent.
    Bind(String),
}

#[async_trait]
pub trait KnowledgeSql: Send + Sync {
    /// Runs `stmts` as one atomic batch. `Ok` holds, per statement, the `row_json` strings
    /// of its rows (empty for writes).
    async fn batch(&self, stmts: Vec<Stmt>) -> Result<Vec<Vec<String>>, SqlFailure>;
}

/// Classifies the cause text of a failed batch (`D1Error::cause()` or the local Wrangler
/// error text).
pub fn classify_failure(cause: &str) -> SqlFailure {
    if cause.contains(GUARD_CONSTRAINT) || cause.contains("UNIQUE constraint failed: knowledge_")
    {
        SqlFailure::Rejected
    } else {
        SqlFailure::Unavailable(cause.to_string())
    }
}

/// An integer as the JS number D1 binds. Values beyond 2^53 - 1 would lose precision.
pub fn safe_number(value: i64) -> Result<f64, SqlFailure> {
    if (-MAX_SAFE_INTEGER..=MAX_SAFE_INTEGER).contains(&value) {
        // Exact: every integer of magnitude at most 2^53 - 1 is representable.
        Ok(value as f64)
    } else {
        Err(SqlFailure::Bind(format!(
            "integer parameter {value} is outside the safe range"
        )))
    }
}

// The test module from section 3 follows here, unchanged.
```

Append the `#[cfg(test)] mod tests { ... }` block from section 3 at the end, replacing the comment line.

If clippy reports `cast_precision_loss` (it is pedantic and not enabled in this workspace), do not add an `#[allow]`; it will not fire with the default lint set.

### File: `admin/src/adapters/d1_knowledge.rs`

```rust
//! D1 binding of the `KnowledgeSql` port. Text and null bind like the master-data adapter;
//! integers bind as JS numbers after the 2^53 check; blobs bind as `Uint8Array`, the
//! documented D1 BLOB input (spike record in plan SPEC-003c-p3 task 02). Results are read
//! from the `row_json` column only. Errors are formatted through `D1Error::cause()`.

use crate::knowledge::sql::{classify_failure, safe_number, KnowledgeSql, SqlFailure};
use async_trait::async_trait;
use backend_knowledge_store::{Param, Stmt};
use serde::Deserialize;
use worker::d1::{D1PreparedStatement, D1Result};
use worker::js_sys::Uint8Array;
use worker::send::{SendFuture, SendWrapper};
use worker::wasm_bindgen::JsValue;
use worker::D1Database;

pub struct D1KnowledgeSql {
    db: SendWrapper<D1Database>,
}

impl D1KnowledgeSql {
    pub fn new(db: D1Database) -> Self {
        Self {
            db: SendWrapper::new(db),
        }
    }
}

#[derive(Deserialize)]
struct RowJson {
    #[serde(default)]
    row_json: Option<String>,
}

fn js_param(param: &Param) -> Result<JsValue, SqlFailure> {
    Ok(match param {
        Param::Text(text) => JsValue::from_str(text),
        Param::Int(value) => JsValue::from_f64(safe_number(*value)?),
        Param::Blob(bytes) => Uint8Array::from(bytes.as_slice()).into(),
        Param::Null => JsValue::NULL,
    })
}

fn prepare(db: &D1Database, stmt: &Stmt) -> Result<D1PreparedStatement, SqlFailure> {
    let values = stmt
        .params
        .iter()
        .map(js_param)
        .collect::<Result<Vec<_>, _>>()?;
    db.prepare(stmt.sql)
        .bind(&values)
        .map_err(|e| SqlFailure::Bind(format!("D1 bind error: {e}")))
}

fn d1_cause(err: &worker::Error) -> String {
    match err {
        worker::Error::D1(d1) => d1.cause(),
        other => other.to_string(),
    }
}

fn rows(result: &D1Result) -> Result<Vec<String>, SqlFailure> {
    result
        .results::<RowJson>()
        .map(|rows| rows.into_iter().filter_map(|row| row.row_json).collect())
        .map_err(|e| SqlFailure::Unavailable(format!("D1 result decode error: {e}")))
}

#[async_trait]
impl KnowledgeSql for D1KnowledgeSql {
    async fn batch(&self, stmts: Vec<Stmt>) -> Result<Vec<Vec<String>>, SqlFailure> {
        let db: &D1Database = &self.db;
        SendFuture::new(async move {
            let prepared = stmts
                .iter()
                .map(|stmt| prepare(db, stmt))
                .collect::<Result<Vec<_>, _>>()?;
            let results = db
                .batch(prepared)
                .await
                .map_err(|e| classify_failure(&d1_cause(&e)))?;
            results.iter().map(rows).collect()
        })
        .await
    }
}
```

### Edit: `admin/src/adapters/mod.rs`

Replace the whole file with:

```rust
pub mod d1_knowledge;
pub mod d1_master_data;
pub mod memory;
pub mod memory_master_data;
pub mod worker_env;
```

### Edit: `Makefile`

Directly after the line `test-d1: test-d1-knowledge` (the line after the `test-d1-knowledge` recipe), insert:

```make

# Admin knowledge release store (SPEC-003c p3) on isolated local D1: the production
# SqlKnowledgeStore over LocalSql (literal SQL through the d1-local crate).
.PHONY: test-d1-knowledge-admin
test-d1-knowledge-admin: ## Run the admin knowledge release store against a real local D1 (SQLite)
	cargo test --locked -p backend-admin --test d1_knowledge -- --ignored --test-threads=1

test-d1: test-d1-knowledge-admin
```

The recipe line starts with a tab. No `[CLOUD]` target is added or changed.

## 6. Green + Standards Check

```bash
cargo test -p backend-admin --lib knowledge::sql
make test-d1-knowledge-admin
cargo fmt --all --check
cargo clippy -p backend-admin --all-targets --locked -- -D warnings
cargo clippy -p backend-admin --target wasm32-unknown-unknown --locked -- -D warnings
make check
```

Expected: `3 passed` for the unit tests; `make test-d1-knowledge-admin` reports `3 passed; 0 failed` (spike module); fmt, clippy and `make check` clean.

If `a_two_mebibyte_chunk_batch_commits...` fails because the shared crate renders blobs in a form other than an `X'..'` literal whose statement exceeds 100,000 bytes, stop and report it to the Plan Auditor as an Interface Ledger mismatch with p1 (assumption A3 in `00_OVERVIEW.md`); do not change the assertion.
