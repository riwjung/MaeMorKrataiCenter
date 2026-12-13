---
model: sonnet
effort: medium
reason: "Corrective task for p1's executed crate: one function, one constant, two tests and one doc paragraph, all written out. Then re-run task 03's green section."
---

# Task 03b: Keep every rendered evidence statement under the D1 statement limit (p1 corrective)

- **Executor / Coder Rule**:
  1. ALWAYS read [00_OVERVIEW.md](./00_OVERVIEW.md) first before starting execution.
  2. Execute ONLY this single task. When done and verified, terminate so a fresh Executor / Coder agent handles the next task.
  3. Apply exact code below without assumption or improvisation. Order: tests, red, implementation, green, standards check.
  4. Precondition: task 03 is applied (its code is in place) and its section 7 fails only on `local_audit_tests::every_local_write_appends_one_audit_row_and_rejected_writes_append_none` with `Err(Database)` at `confirm_all`.
  5. Do not touch `tools/knowledge-local/`: task 03's code stays as it is. Never revert, stash, clean or reformat other files.

## 1. Objective and diagnosis

This is a deviation fix (workflow 03, step 4) for a defect in p1's executed crate `knowledge-store/` (task p1 05).

Evidence, captured by the resolution agent on 2026-12-13 from the failing `confirm` script (local Wrangler 4.172.1):

```
{ "error": { "text": "statement too long: SQLITE_TOOBIG" } }
```

The rendered `plan_confirm` batch had three evidence upserts of 362,458, 361,044 and 196,630 bytes (2,647 fields of fixture `a`). `evidence_inserts` groups 1,000 rows per statement (`EVIDENCE_ROWS_PER_STMT`). On the Worker path that is fine: the SQL text is short and the JSON and digests are bound parameters. `knowledge-local` renders the same batch with `Stmt::to_literal_sql()`, which writes each value into the SQL text as hex (two characters per byte), so one statement grows to about 360 KB. Local D1 (workerd SQLite) enforces D1's documented SQL statement length limit of 100,000 bytes (p3 task 02 spike record) and rejects the script. p1's planning check ran the literal batches on plain SQLite 3.43.2, whose default limit is 1,000,000,000 bytes, so it did not see this.

No other shared statement comes near the limit: a chunk insert renders to about 65.7 KB (32,768 bytes as 65,536 hex digits).

Fix: `evidence_inserts` closes a statement when the next row would make its literal rendering exceed `MAX_STATEMENT_BYTES = 100_000`, and still at most `EVIDENCE_ROWS_PER_STMT` rows. Rows stay in order; all statements stay in the one guarded batch, so atomicity and batch shape (guard, changes, guard clear, audit) are unchanged. The Worker path gets more, smaller statements (about 11 instead of 3 for the 2,647 fields of the test fixture); a `db.batch()` still counts as one D1 query. Reasoning: [battleground record](../../battlegrounds/SPEC-003c-p2-knowledge-local-repoint/03_REPOINT_STORE/debate.md).

Files: `knowledge-store/src/write.rs`, `knowledge-store/tests/upload.rs`, `docs/knowledges/features/knowledge-store.md`.

## 2. Tests

### 2.1 `knowledge-store/tests/upload.rs`: import

Replace

```rust
use backend_knowledge_store::write::{
    evidence_inserts, CHUNKS_DELETE_SQL, CHUNK_INSERT_SQL, EVIDENCE_DELETE_SQL,
    EVIDENCE_INSERT_SQL, EVIDENCE_ROWS_PER_STMT, RELEASE_INSERT_SQL, RELEASE_REPLACE_SQL,
};
```

with

```rust
use backend_knowledge_store::write::{
    evidence_inserts, CHUNKS_DELETE_SQL, CHUNK_INSERT_SQL, EVIDENCE_DELETE_SQL,
    EVIDENCE_INSERT_SQL, EVIDENCE_ROWS_PER_STMT, MAX_STATEMENT_BYTES, RELEASE_INSERT_SQL,
    RELEASE_REPLACE_SQL,
};
```

### 2.2 `knowledge-store/tests/upload.rs`: replace the test `evidence_is_split_into_bounded_statements`

Replace the whole function `evidence_is_split_into_bounded_statements` (it asserted exactly 3 statements) with these two functions:

```rust
#[test]
fn evidence_is_split_into_bounded_statements() {
    let snapshot = parse_release_json(&release("r1", "C01", 7)).unwrap();
    let one = evidence_for(&snapshot, "rules", "bounds", "staff-a");
    let items = vec![one; EVIDENCE_ROWS_PER_STMT * 2 + 500];
    let stmts = evidence_inserts(&id("r1"), &items);
    assert!(stmts.len() >= 3);
    assert_bound(&stmts);
    for stmt in &stmts {
        let rows = evidence_items(std::slice::from_ref(stmt)).len();
        assert!((1..=EVIDENCE_ROWS_PER_STMT).contains(&rows), "{rows}");
    }
    assert_eq!(evidence_items(&stmts).len(), items.len());
    assert!(evidence_inserts(&id("r1"), &[]).is_empty());
}

#[test]
fn evidence_statements_fit_the_d1_statement_limit_when_rendered() {
    let snapshot = parse_release_json(&release("r1", "C01", 7)).unwrap();
    let plain = evidence_for(&snapshot, "rules", "bounds", "staff-a");
    let mut widest = evidence_for(&snapshot, "rules", "bounds", "staff-b");
    // JSON escapes each quote and backslash to two bytes: the widest 128-byte labels.
    widest.actor_id = "\"".repeat(128);
    widest.review_ref = "\\".repeat(128);
    for items in [
        vec![plain.clone(); 3000],
        vec![widest.clone(); 3000],
        (0..1500)
            .flat_map(|_| [plain.clone(), widest.clone()])
            .collect(),
    ] {
        let stmts = evidence_inserts(&id("r1"), &items);
        assert_bound(&stmts);
        assert!(stmts.len() > 1 && stmts.len() < items.len() / 50, "{}", stmts.len());
        for stmt in &stmts {
            let length = stmt.to_literal_sql().len();
            assert!(length <= MAX_STATEMENT_BYTES, "{length}");
        }
        let rows = evidence_items(&stmts);
        assert_eq!(rows.len(), items.len());
        for (row, item) in rows.iter().zip(&items) {
            assert_eq!(row["actor_id"], item.actor_id.as_str());
            assert_eq!(row["review_ref"], item.review_ref.as_str());
        }
    }
}
```

## 3. Red

First add only the constant, so the tests compile. In `knowledge-store/src/write.rs`, directly after the line `pub const EVIDENCE_ROWS_PER_STMT: usize = 1000;`, insert:

```rust
/// D1's SQL statement length limit, in bytes. Local D1 applies it to each statement of a
/// rendered script (`statement too long: SQLITE_TOOBIG`), so every evidence upsert also fits it
/// when rendered with `Stmt::to_literal_sql()`.
pub const MAX_STATEMENT_BYTES: usize = 100_000;
```

```bash
cd backend
export CARGO_TARGET_DIR=/private/tmp/mmk-p2-target CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0
cargo test -p backend-knowledge-store --test upload evidence_
```

Expected: `evidence_statements_fit_the_d1_statement_limit_when_rendered` FAILS on `assert!(length <= MAX_STATEMENT_BYTES, "{length}")` (a length above 100,000). `evidence_is_split_into_bounded_statements` passes.

## 4. Implementation: `knowledge-store/src/write.rs`

### 4.1 Constant doc

Replace

```rust
/// Evidence rows per bulk statement. Keeps each bound JSON text and digest blob far below the
/// D1 limit of 2,000,000 bytes per value.
pub const EVIDENCE_ROWS_PER_STMT: usize = 1000;
```

with

```rust
/// Evidence rows per bulk statement, at most. Keeps each bound JSON text and digest blob far
/// below the D1 limit of 2,000,000 bytes per value.
pub const EVIDENCE_ROWS_PER_STMT: usize = 1000;
```

(`MAX_STATEMENT_BYTES` from section 3 stays directly below it.)

### 4.2 `evidence_inserts`

Replace the whole function `evidence_inserts` together with its doc comment (`/// Upserts \`items\` in statements of at most \`EVIDENCE_ROWS_PER_STMT\` rows.`) with:

```rust
/// Upserts `items` in order, in statements of at most `EVIDENCE_ROWS_PER_STMT` rows that each
/// render with `Stmt::to_literal_sql()` to at most `MAX_STATEMENT_BYTES` bytes.
pub fn evidence_inserts(id: &ReleaseId, items: &[Evidence]) -> Vec<Stmt> {
    let empty = evidence_stmt(id, Vec::new(), &[]).to_literal_sql().len();
    let mut stmts = Vec::new();
    let mut digests = Vec::new();
    let mut rows: Vec<String> = Vec::new();
    let mut size = empty;
    for item in items {
        let row = serde_json::to_string(&EvidenceItem {
            record: &item.field.record,
            field: &item.field.field,
            actor_id: &item.actor_id,
            confirmed_at_unix_ms: item.confirmed_at_unix_ms,
            review_ref: &item.review_ref,
        })
        .unwrap_or_else(|_| "{}".to_owned());
        // A row adds its digest (64 hex digits), its JSON (two hex digits per byte) and, after
        // the first row of a statement, a comma (two hex digits).
        let added = 64 + 2 * row.len();
        if !rows.is_empty()
            && (rows.len() == EVIDENCE_ROWS_PER_STMT || size + 2 + added > MAX_STATEMENT_BYTES)
        {
            stmts.push(evidence_stmt(id, std::mem::take(&mut digests), &rows));
            rows.clear();
            size = empty;
        }
        if !rows.is_empty() {
            size += 2;
        }
        size += added;
        digests.extend_from_slice(&item.value_digest);
        rows.push(row);
    }
    if !rows.is_empty() {
        stmts.push(evidence_stmt(id, digests, &rows));
    }
    stmts
}

fn evidence_stmt(id: &ReleaseId, digests: Vec<u8>, rows: &[String]) -> Stmt {
    Stmt::new(
        EVIDENCE_INSERT_SQL,
        vec![
            text(id),
            Param::Blob(digests),
            Param::Text(format!("[{}]", rows.join(","))),
        ],
    )
}
```

Nothing else in the crate changes. `serde_json::to_string` of a `Vec` is the compact `[a,b]` form, so the JSON array equals the one the old code built for the same rows.

### 4.3 `docs/knowledges/features/knowledge-store.md`, section `## 6. Evidence statements`

Replace the first sentence

```
`evidence_inserts` emits one `json_each` upsert (`EVIDENCE_INSERT_SQL`) per at most 1,000 rows (`EVIDENCE_ROWS_PER_STMT`).
```

with

```
`evidence_inserts` emits `json_each` upserts (`EVIDENCE_INSERT_SQL`) in item order. A statement closes when the next row would make its `Stmt::to_literal_sql()` rendering exceed 100,000 bytes (`MAX_STATEMENT_BYTES`, D1's SQL statement length limit, which local D1 enforces on rendered scripts as `SQLITE_TOOBIG`), and at the latest after 1,000 rows (`EVIDENCE_ROWS_PER_STMT`). A full-release confirmation of about 2,650 fields is about 11 statements, all in the one batch.
```

Leave the rest of the paragraph as it is.

## 5. Green + standards check

```bash
cd backend
export CARGO_TARGET_DIR=/private/tmp/mmk-p2-target CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0
cargo test -p backend-knowledge-store
cargo clippy -p backend-knowledge-store --all-targets --locked -- -D warnings
cargo fmt --all --check
cargo test -p knowledge-local --lib every_local_write -- --ignored --test-threads=1
```

Expected: every `backend-knowledge-store` test passes (including both evidence tests); clippy clean; `every_local_write_appends_one_audit_row_and_rejected_writes_append_none` passes. If `cargo fmt --all --check` reports a diff only in `knowledge-store/`, run `cargo fmt -p backend-knowledge-store` and re-check.

Then run task 03's section 7 in full ([03_REPOINT_STORE.md](./03_REPOINT_STORE.md#7-green--standards-check)). All of it must pass with no change to task 03's code. On success mark both `03_REPOINT_STORE.md` and `03b_EVIDENCE_STATEMENT_SIZE.md` complete in `00_OVERVIEW.md`.

The resolution agent ran this exact change (sections 2 to 4) on 2026-12-13: the red failed as stated, `cargo test -p backend-knowledge-store` and its clippy passed, and all 7 ignored `knowledge-local` lib tests passed against local D1. The change was then removed so that this task applies it.
