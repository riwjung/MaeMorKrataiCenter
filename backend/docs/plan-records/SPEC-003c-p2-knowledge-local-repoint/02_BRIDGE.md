---
model: sonnet
effort: medium
reason: "Exact code supplied: an additive bridge module, a batch runner in d1.rs and two type re-exports. No design choice left."
---

# Task 02: Statement-batch bridge to local D1

- **Executor / Coder Rule**:
  1. ALWAYS read [00_OVERVIEW.md](./00_OVERVIEW.md) first before starting execution.
  2. Execute ONLY this single task. When done and verified, terminate so a fresh Executor / Coder agent handles the next task.
  3. Apply exact code below without assumption or improvisation. Order: harness, tests, red, implementation, green, standards check.
  4. Precondition: plan `SPEC-003c-p1-release-store-core` is executed (crate `knowledge-store/` exists and is a workspace member) and exports the items listed in the Consumes column of 00_OVERVIEW section 3 (p1's final Interface Ledger: `row_json` decoders, `ChunkReader`, `Option<&AuditActor>` planners). If a name differs, stop and report the difference. Do not edit `knowledge-store/`.
  5. Never revert, stash, clean or reformat files outside `tools/knowledge-local/` and `Cargo.lock`. The working tree has unrelated uncommitted work.

## 1. Objective

Add the code that lets `knowledge-local` run `backend-knowledge-store` statement batches through its existing Wrangler runner: a literal script renderer and `Db::run_batch`, readers that hand the `row_json` column of each Wrangler row to p1's `parse_header`, `parse_evidence`, `parse_active` and `ChunkReader` (release header, chunk pages, evidence and the active pointer), the local `AuditActor` builder (Battleground winner Option A: the CLI always passes `Some(&actor)`), and the mapping from the shared `StoreError` to the CLI's `StoreError`. `ReleaseState` and `Active` become re-exports of the shared types. `storage.rs`, `review.rs` and `activation.rs` keep their current SQL in this task. Task 03 switches them over and removes the temporary `#[allow(dead_code)]` attributes added here.

## 2. Action items
- [ ] `tools/knowledge-local/Cargo.toml`: add the `backend-knowledge-store` dependency.
- [ ] `tools/knowledge-local/src/lib.rs`: register `mod bridge;` (temporary `#[allow(dead_code)]`).
- [ ] `tools/knowledge-local/src/d1.rs`: make `Scratch` crate-visible, add `script` and `Db::run_batch`.
- [ ] `tools/knowledge-local/src/storage.rs`: replace the local `ReleaseState` and `Active` definitions with re-exports.
- [ ] Create `tools/knowledge-local/src/bridge.rs` and `tools/knowledge-local/src/bridge/tests.rs`.
- [ ] Red, implementation, green, standards check.

## 3. Harness

### 3.1 `tools/knowledge-local/Cargo.toml` (replace the whole file)

```toml
[package]
name = "knowledge-local"
version = "0.1.0"
edition = "2021"
rust-version = "1.85"
publish = false

[dependencies]
backend-engine-a = { path = "../../engine-a" }
backend-knowledge-store = { path = "../../knowledge-store" }
libc = "0.2"
serde_json = "1"
sha2 = "0.10"

[[test]]
name = "d1"
path = "tests/d1/main.rs"
```

`sha2` stays: `review.rs` and `storage.rs` still use it until task 03, which removes it.

Update the lock entry once, from `backend/`. It adds `backend-knowledge-store` to the `knowledge-local` dependency list in `Cargo.lock` and changes nothing else:

`Cargo.lock` already carries uncommitted changes from other plans, so compare against a snapshot, not against git:

```bash
cd backend
cp Cargo.lock /private/tmp/mmk-p2-lock-before
CARGO_TARGET_DIR=/private/tmp/mmk-p2-target CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 \
  cargo metadata --format-version 1 >/dev/null
diff /private/tmp/mmk-p2-lock-before Cargo.lock
```

Expected: the diff adds one line, `+ "backend-knowledge-store",`, inside the `name = "knowledge-local"` package block. If any other package entry changes, stop and report. Run this step only while no other plan's lock refresh is in progress (global order in `docs/plan-records/SPEC-003c/SPEC-003c-PLAN-AUDIT.md`).

### 3.2 `tools/knowledge-local/src/d1.rs`: crate-visible scratch directory

Replace these lines:

```rust
struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Result<Self, DbError> {
```

with:

```rust
pub(crate) struct Scratch(pub(crate) PathBuf);

impl Scratch {
    pub(crate) fn new() -> Result<Self, DbError> {
```

### 3.3 Register the test module (red stage)

Create `tools/knowledge-local/src/bridge.rs` with only:

```rust
#[cfg(test)]
mod tests;
```

In `tools/knowledge-local/src/lib.rs`, replace:

```rust
mod activation;
mod d1;
```

with:

```rust
mod activation;
// Task 03 of SPEC-003c-p2 calls these helpers from storage, review and activation and removes this attribute.
#[allow(dead_code)]
mod bridge;
mod d1;
```

## 4. Tests

### File: `tools/knowledge-local/src/bridge/tests.rs` (new)

```rust
use super::*;
use crate::d1::{Db, Scratch};
use crate::{ReleaseState, Store};
use backend_engine_a::knowledge::{Diagnostic, DiagnosticCode, PublicationReport};
use backend_knowledge_store::stmt::Stmt;

fn diagnostic() -> Diagnostic {
    Diagnostic {
        code: DiagnosticCode::Unconfirmed,
        record: "rules".into(),
        field: "four_weights".into(),
    }
}

fn release_id(text: &str) -> ReleaseId {
    text.parse().unwrap()
}

#[test]
fn script_terminates_every_statement_once() {
    let batch = [
        Stmt {
            sql: "SELECT 1",
            params: Vec::new(),
        },
        Stmt {
            sql: "SELECT 2;",
            params: Vec::new(),
        },
    ];
    assert_eq!(crate::d1::script(&batch), "SELECT 1;\nSELECT 2;\n");
    assert_eq!(crate::d1::script(&[]), "");
}

#[test]
fn shared_errors_map_to_cli_errors() {
    let active = Active {
        release_id: Some(release_id("a")),
        generation: 3,
    };
    let stale_active = SharedError::StaleActive {
        active: active.clone(),
        current_revision: 4,
    };
    let report = PublicationReport {
        complete: 0,
        missing: 0,
        unconfirmed: 1,
        issues: vec![diagnostic()],
    };
    type Case = (SharedError, fn(&StoreError) -> bool);
    let cases: Vec<Case> = vec![
        (SharedError::MissingRelease, |e| {
            matches!(e, StoreError::MissingRelease)
        }),
        (SharedError::MissingSource, |e| {
            matches!(e, StoreError::MissingRelease)
        }),
        (SharedError::ReleaseIdMismatch, |e| {
            matches!(e, StoreError::ReleaseIdMismatch)
        }),
        (SharedError::InvalidKnowledge(vec![diagnostic()]), |e| {
            matches!(e, StoreError::InvalidKnowledge(issues) if issues.len() == 1)
        }),
        (SharedError::StaleRevision { current: 7 }, |e| {
            matches!(e, StoreError::StaleRevision { current: 7 })
        }),
        (SharedError::WrongState(ReleaseState::Published), |e| {
            matches!(e, StoreError::WrongState(ReleaseState::Published))
        }),
        (SharedError::InvalidConfirmation, |e| {
            matches!(e, StoreError::InvalidConfirmation)
        }),
        (SharedError::UnconfirmableField, |e| {
            matches!(e, StoreError::UnconfirmableField)
        }),
        (SharedError::NotReady(report), |e| {
            matches!(e, StoreError::NotReady(issues) if issues.len() == 1 && issues[0].field == "four_weights")
        }),
        (SharedError::NeverPublished, |e| {
            matches!(e, StoreError::Database)
        }),
        (SharedError::Corrupt, |e| matches!(e, StoreError::Corrupt)),
    ];
    for (shared, expected) in cases {
        let label = format!("{shared:?}");
        assert!(expected(&StoreError::from(shared)), "{label}");
    }
    assert!(matches!(
        StoreError::from(stale_active),
        StoreError::StaleActive(value) if value == active
    ));
}

#[test]
fn local_actor_has_constant_user_and_unique_ids() {
    let first = local_actor().unwrap();
    let second = local_actor().unwrap();
    assert_ne!(first.id, second.id);
    assert!(first.id.starts_with("knowledge-local-"));
    assert_eq!(first.actor_user_id, LOCAL_ACTOR);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    assert!(first.created_at <= now && now - first.created_at < 60);
}

fn padded(id: &str, bytes: usize) -> Vec<u8> {
    let mut input = format!(
        r#"{{"schema_version":1,"release_id":"{id}","cards":[{{"card_key":"fixture","display_name":"Synthetic card"}}]}}"#
    )
    .into_bytes();
    input.resize(bytes, b' ');
    input
}

#[test]
#[ignore = "needs pinned wrangler and local D1; run with make test-d1-knowledge"]
fn shared_read_statements_decode_releases_written_by_the_cli() {
    let scratch = Scratch::new().unwrap();
    let store = Store::open(&scratch.0).unwrap();
    // 97 parts of 32 KiB: two pages, because p1 reads at most 64 parts per page (`CHUNK_PAGE_PARTS`).
    let input = padded("paged", 96 * 32 * 1024 + 1);
    store.import(&input).unwrap();
    let id = release_id("paged");
    let db = Db::open(&scratch.0).unwrap();

    let (header, snapshot) = read_release(&db, &id).unwrap();
    assert_eq!(header.state, ReleaseState::Draft);
    assert_eq!(header.revision, 1);
    assert_eq!(header.evidence_generation, 0);
    assert_eq!(header.payload_bytes, input.len());
    assert_eq!(
        snapshot.canonical_json(),
        store.load(&id).unwrap().snapshot.canonical_json()
    );
    assert_eq!(read_header(&db, &id).unwrap().revision, 1);

    let (review_header, review_snapshot, evidence) = read_review(&db, &id).unwrap();
    assert_eq!(review_header.payload_bytes, input.len());
    assert_eq!(review_snapshot.id(), &id);
    assert!(evidence.is_empty());

    assert!(matches!(
        read_release(&db, &release_id("absent")),
        Err(StoreError::MissingRelease)
    ));
    assert!(matches!(
        read_header(&db, &release_id("absent")),
        Err(StoreError::MissingRelease)
    ));
    assert_eq!(
        read_active(&db).unwrap(),
        Active {
            release_id: None,
            generation: 0
        }
    );
}

#[test]
#[ignore = "needs pinned wrangler and local D1; run with make test-d1-knowledge"]
fn a_missing_chunk_page_is_corrupt() {
    let scratch = Scratch::new().unwrap();
    let store = Store::open(&scratch.0).unwrap();
    store.import(&padded("short", 3 * 32 * 1024)).unwrap();
    let db = Db::open(&scratch.0).unwrap();
    db.run("DELETE FROM knowledge_chunks WHERE release_id = 'short' AND part = 2;")
        .unwrap();
    assert!(matches!(
        read_release(&db, &release_id("short")),
        Err(StoreError::Corrupt)
    ));
    db.run("DELETE FROM knowledge_chunks WHERE release_id = 'short' AND part = 0;")
        .unwrap();
    assert!(matches!(
        read_release(&db, &release_id("short")),
        Err(StoreError::Corrupt)
    ));
}
```

## 5. Red

```bash
cd backend
CARGO_TARGET_DIR=/private/tmp/mmk-p2-target CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 \
  cargo test -p knowledge-local --lib bridge
```

Expected: FAIL to compile, with errors such as `cannot find function \`local_actor\` in this scope`, `cannot find function \`script\` in module \`crate::d1\``, `cannot find type \`SharedError\``, `cannot find function \`read_release\``.

## 6. Implementation

### 6.1 `tools/knowledge-local/src/d1.rs`: batch runner

Add this import below `use serde_json::{Map, Value};`:

```rust
use backend_knowledge_store::stmt::Stmt;
```

Insert this function directly above `pub(crate) fn hex(bytes: &[u8]) -> String {`:

```rust
/// Renders one shared statement batch as a Wrangler script: one statement per line, each ending in `;`.
#[allow(dead_code)] // Task 03 of SPEC-003c-p2 removes this attribute.
pub(crate) fn script(batch: &[Stmt]) -> String {
    let mut sql = String::new();
    for stmt in batch {
        let rendered = stmt.to_literal_sql();
        sql.push_str(rendered.trim_end().trim_end_matches(';'));
        sql.push_str(";\n");
    }
    sql
}
```

Insert this method inside `impl Db`, directly after the closing brace of `pub(crate) fn run(&self, sql: &str) -> Result<Vec<Vec<Row>>, DbError> { ... }`:

```rust

    /// Runs one shared batch as a single Wrangler script. Wrangler executes a script atomically,
    /// so a failing guard or statement commits nothing. Returns one row set per statement.
    #[allow(dead_code)] // Task 03 of SPEC-003c-p2 removes this attribute.
    pub(crate) fn run_batch(&self, batch: &[Stmt]) -> Result<Vec<Vec<Row>>, DbError> {
        if batch.is_empty() {
            return Ok(Vec::new());
        }
        self.run(&script(batch))
    }
```

### 6.2 `tools/knowledge-local/src/storage.rs`: shared release types

Replace this block:

```rust
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReleaseState {
    Draft,
    InReview,
    Published,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Active {
    pub release_id: Option<ReleaseId>,
    pub generation: u64,
}
```

with:

```rust
pub use backend_knowledge_store::release::{Active, ReleaseState};
```

No other line of `storage.rs` changes in this task. `ReleaseId` stays imported because `StoredRelease`, `load` and `read_release` still use it.

### 6.3 `tools/knowledge-local/src/bridge.rs` (replace the red-stage file)

```rust
//! Runs `backend-knowledge-store` statements against local D1 and maps the results to CLI types.

use crate::d1::{Db, Row};
use crate::storage::{Active, StoreError};
use backend_engine_a::knowledge::{Evidence, ReleaseId, ReleaseSnapshot};
use backend_knowledge_store::audit::AuditActor;
use backend_knowledge_store::error::StoreError as SharedError;
use backend_knowledge_store::read::{
    active_stmt, chunks_stmt, decode_release, evidence_stmt, header_stmt, parse_active,
    parse_evidence, parse_header, ChunkReader,
};
use backend_knowledge_store::release::Header;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// Actor recorded in local `audit_events` rows. Local rows are not authoritative and never leave local D1.
pub(crate) const LOCAL_ACTOR: &str = "knowledge-local";
static NEXT_AUDIT: AtomicU64 = AtomicU64::new(0);

#[cfg(test)]
mod tests;

/// The actor every local write passes as `Some(&actor)`. The planner builds the audit row
/// (event type, release ID, resulting revision) from it, so the CLI never names an event.
pub(crate) fn local_actor() -> Result<AuditActor, StoreError> {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| StoreError::Database)?;
    let serial = NEXT_AUDIT.fetch_add(1, Ordering::Relaxed);
    Ok(AuditActor {
        id: format!(
            "knowledge-local-{}-{}-{serial}",
            std::process::id(),
            now.as_nanos()
        ),
        actor_user_id: LOCAL_ACTOR.to_owned(),
        created_at: now.as_secs(),
    })
}

impl From<SharedError> for StoreError {
    fn from(error: SharedError) -> Self {
        match error {
            SharedError::MissingRelease | SharedError::MissingSource => Self::MissingRelease,
            SharedError::ReleaseIdMismatch => Self::ReleaseIdMismatch,
            SharedError::InvalidKnowledge(issues) => Self::InvalidKnowledge(issues),
            SharedError::StaleRevision { current } => Self::StaleRevision { current },
            SharedError::StaleActive { active, .. } => Self::StaleActive(active),
            SharedError::WrongState(state) => Self::WrongState(state),
            SharedError::InvalidConfirmation => Self::InvalidConfirmation,
            SharedError::UnconfirmableField => Self::UnconfirmableField,
            SharedError::NotReady(report) => Self::NotReady(report.issues),
            // The CLI checks the target state before planning a rollback, so this is not reached.
            SharedError::NeverPublished => Self::Database,
            SharedError::Corrupt => Self::Corrupt,
        }
    }
}

fn rows(sets: &[Vec<Row>], index: usize) -> Result<&[Row], StoreError> {
    sets.get(index)
        .map(Vec::as_slice)
        .ok_or(StoreError::Corrupt)
}

/// The `row_json` column of each row, which is what p1's decoders take.
fn row_json(rows: &[Row]) -> Result<Vec<String>, StoreError> {
    rows.iter()
        .map(|row| {
            row.get("row_json")
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned)
                .ok_or(StoreError::Corrupt)
        })
        .collect()
}

/// Collects every chunk part: the first page came with the combined read script, later pages
/// are one script each. A concurrent change between pages fails the digest check later.
fn collect_chunks(
    db: &Db,
    id: &ReleaseId,
    header: &Header,
    first_page: &[Row],
) -> Result<Vec<Vec<u8>>, StoreError> {
    let mut reader = ChunkReader::new(id, header);
    if reader.next_stmt().is_some() {
        reader.push_page(&row_json(first_page)?)?;
    }
    while let Some(stmt) = reader.next_stmt() {
        let sets = db.run_batch(&[stmt])?;
        reader.push_page(&row_json(rows(&sets, 0)?)?)?;
    }
    Ok(reader.parts().to_vec())
}

pub(crate) fn read_header(db: &Db, id: &ReleaseId) -> Result<Header, StoreError> {
    let sets = db.run_batch(&[header_stmt(id)])?;
    Ok(parse_header(&row_json(rows(&sets, 0)?)?)?)
}

pub(crate) fn read_release(
    db: &Db,
    id: &ReleaseId,
) -> Result<(Header, ReleaseSnapshot), StoreError> {
    let sets = db.run_batch(&[header_stmt(id), chunks_stmt(id, 0)])?;
    let header = parse_header(&row_json(rows(&sets, 0)?)?)?;
    let parts = collect_chunks(db, id, &header, rows(&sets, 1)?)?;
    let snapshot = decode_release(id, &header, &parts)?;
    Ok((header, snapshot))
}

pub(crate) fn read_review(
    db: &Db,
    id: &ReleaseId,
) -> Result<(Header, ReleaseSnapshot, Vec<Evidence>), StoreError> {
    let sets = db.run_batch(&[header_stmt(id), chunks_stmt(id, 0), evidence_stmt(id)])?;
    let header = parse_header(&row_json(rows(&sets, 0)?)?)?;
    let evidence = parse_evidence(&row_json(rows(&sets, 2)?)?)?;
    let parts = collect_chunks(db, id, &header, rows(&sets, 1)?)?;
    let snapshot = decode_release(id, &header, &parts)?;
    Ok((header, snapshot, evidence))
}

pub(crate) fn read_active(db: &Db) -> Result<Active, StoreError> {
    let sets = db.run_batch(&[active_stmt()])?;
    Ok(parse_active(&row_json(rows(&sets, 0)?)?)?)
}
```

Notes for the executor:
- `db.run_batch(..)?` converts `DbError` to `StoreError` through the existing `impl From<DbError> for StoreError` in `storage.rs`; `?` on a shared `StoreError` uses the `From<SharedError>` impl above.
- `parse_header` returns the shared `MissingRelease` when the release has no row, which maps to the CLI `MissingRelease`.
- Evidence is read in the same script as the header and first chunk page. Later chunk pages are separate scripts; a concurrent change between them fails the digest check in `decode_release` (`Corrupt`), never returns mixed content.

## 7. Green + standards check

```bash
cd backend
export CARGO_TARGET_DIR=/private/tmp/mmk-p2-target CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0
cargo test -p knowledge-local --lib bridge
cargo test -p knowledge-local --lib bridge -- --ignored --test-threads=1
cargo test -p knowledge-local
cargo fmt --all --check
cargo clippy -p knowledge-local --all-targets --locked -- -D warnings
```

Expected:
- First command: `test result: ok. 3 passed; 0 failed; 2 ignored` for the `bridge::tests` filter (`script_terminates_every_statement_once`, `shared_errors_map_to_cli_errors`, `local_actor_has_constant_user_and_unique_ids`).
- Second command (needs `npm ci` in `backend/admin` for the pinned Wrangler): `2 passed` (`shared_read_statements_decode_releases_written_by_the_cli`, `a_missing_chunk_page_is_corrupt`). This proves the p1 read statements and row decoders work on Wrangler JSON output.
- Third command: all non-ignored tests pass, including the existing ones.
- `cargo fmt --all --check` prints nothing. If it reports a diff only in the files of this task, run `cargo fmt -p knowledge-local` (twice if needed, see code-standards) and re-check. Do not format other packages.
- Clippy reports no warnings.

Do not run `make test-d1-knowledge` in this task; task 03 runs the full regression.
