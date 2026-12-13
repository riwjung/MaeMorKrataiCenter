---
model: sonnet
effort: medium
reason: "Exact code for the generic store core and its three reads, with host and local-D1 tests."
---

# Task 03: `SqlKnowledgeStore` core and release reads

- **Executor / Coder Rule**:
  1. ALWAYS read [00_OVERVIEW.md](./00_OVERVIEW.md) first before starting execution.
  2. Execute ONLY this single task. When done and verified, terminate so a fresh Executor / Coder agent handles the next task.
  3. Apply exact code below without assumption or improvisation. Order: harness, tests, red, implementation, green, standards check.

Paths are relative to `backend/`; lean environment from task 01. Battleground: [03_SQL_STORE_READS/debate.md](../../battlegrounds/SPEC-003c-p3-admin-release-store/03_SQL_STORE_READS/debate.md) (one generic store over the `KnowledgeSql` port; the local-D1 tests run it).

## 1. Action Items
- [ ] Create `admin/src/knowledge/sql_store/mod.rs` (core, loaders, reads) and its host tests
- [ ] Edit `admin/src/knowledge/mod.rs`
- [ ] Create `admin/tests/d1_knowledge/fixtures.rs`, `reads.rs`; edit `main.rs`, `support.rs`
- [ ] Red, implement, green, standards check

## 2. Harness

### File: `admin/tests/d1_knowledge/fixtures.rs`

```rust
//! Synthetic releases. `launch` is a complete 78-card release (the shape of the
//! knowledge-local fixture) whose `meaning` texts are `meaning_len` bytes long, so tests
//! pick the payload size. `rules_release` has only the shared rules.

use serde_json::{json, Value};

const STATUSES: [&str; 6] = [
    "single",
    "crush",
    "talking",
    "complicated",
    "partnered",
    "ex_partner",
];

fn rules(bounds_low: u32) -> Value {
    json!({
        "four_weights":{"numerators":{"past":1,"present":2,"future":3,"expansion":4},"denominator":10},
        "turn_weights":{"numerators":{"past":2,"present":3,"future":5},"denominator":10},
        "bounds":{"low":{"numerator":bounds_low,"denominator":1},"middle":{"numerator":11,"denominator":2},"high":{"numerator":7,"denominator":1}}
    })
}

pub fn rules_release(id: &str, bounds_low: u32) -> Vec<u8> {
    json!({"schema_version":1, "release_id":id, "rules":rules(bounds_low)})
        .to_string()
        .into_bytes()
}

/// A complete release. `first_score` replaces the score of the first base row, so two
/// releases can differ in exactly one field.
pub fn launch(id: &str, meaning_len: usize, first_score: u8) -> Vec<u8> {
    assert!((1..=4096).contains(&meaning_len));
    let meaning = "M".repeat(meaning_len);
    let catalog: Value =
        serde_json::from_str(include_str!("../../../seed/cards.json")).expect("seed cards");
    let cards: Vec<Value> = catalog
        .as_array()
        .expect("card list")
        .iter()
        .map(|card| json!({"card_key":card["id"], "display_name":"Synthetic card"}))
        .collect();
    assert_eq!(cards.len(), 78);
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
                STATUSES
                    .iter()
                    .map(|status| json!({"status_key":status, "keyword":"K", "meaning":meaning, "advice":"A"}))
                    .collect()
            } else {
                vec![json!({"keyword":"K", "meaning":meaning, "advice":"A"})]
            };
            let score = if base_rows.is_empty() { first_score } else { 7 };
            base_rows.push(json!({"card_key":card["card_key"], "category":category, "score":score, "texts":texts}));
        }
    }
    let templates: Vec<Value> = ["past", "present", "future", "amplify", "cap", "confirm", "turn_after"]
        .iter()
        .map(|key| json!({"key":key, "text":"{card} - {meaning}[[ ({person_trait})]]"}))
        .collect();
    json!({
        "schema_version":1, "release_id":id,
        "cards":cards,
        "statuses":STATUSES.map(|status| json!({"status_key":status, "label":"Synthetic status"})),
        "contexts":contexts, "base_rows":base_rows, "templates":templates, "verdicts":verdicts,
        "rules":rules(4)
    })
    .to_string()
    .into_bytes()
}
```

### Edit: `admin/tests/d1_knowledge/support.rs`

Append at the end of the file:

```rust
use backend_admin::knowledge::sql_store::SqlKnowledgeStore;
use backend_admin::master_data::write::WriteCtx;
use backend_engine_a::knowledge::ReleaseId;

pub type Store = SqlKnowledgeStore<LocalSql>;

/// The production store over a fresh migrated local D1 named `name`.
pub fn store(name: &str) -> Store {
    SqlKnowledgeStore::new(LocalSql::migrated(name))
}

pub fn rid(id: &str) -> ReleaseId {
    id.parse().expect("valid release id")
}

pub fn staff() -> WriteCtx {
    WriteCtx::new("staff-1", "req-1", 1_700_000_000)
}
```

Move the three new `use` lines to the top of `support.rs` next to the existing ones, so the file has one import block.

### Edit: `admin/tests/d1_knowledge/main.rs`

Replace

```rust
mod spike;
mod support;
```

with

```rust
mod fixtures;
mod reads;
mod spike;
mod support;
```

## 3. Tests

### File: `admin/tests/d1_knowledge/reads.rs`

```rust
//! Release reads through the production store: list with active pointer, readiness from the
//! publication check, verified download, multi-page content, missing and corrupt releases.

use crate::fixtures::{launch, rules_release};
use crate::support::{block_on, rid, staff, store, Store};
use backend_admin::knowledge::model::KnowledgeError;
use backend_admin::knowledge::rules::actor;
use backend_admin::knowledge::sql::KnowledgeSql;
use backend_engine_a::knowledge::{parse_release_json, publication_report};
use backend_knowledge_store::{plan_upload, Active, ReleaseState, StoreError};
use sha2::{Digest, Sha256};

/// Writes a new draft with the shared planner directly (the store's upload is task 04).
fn seed_draft(store: &Store, id: &str, body: &[u8]) {
    let stmts = plan_upload(&rid(id), body, None, None, None, Some(&actor(&staff())))
        .expect("valid upload plan");
    block_on(store.sql().batch(stmts)).expect("seed batch commits");
}

fn store_error<T: std::fmt::Debug>(result: Result<T, KnowledgeError>) -> StoreError {
    match result {
        Err(KnowledgeError::Store(error)) => error,
        other => panic!("expected a store error, got {other:?}"),
    }
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-knowledge-admin"]
fn empty_store_lists_nothing_and_no_active_release() {
    let store = store("knowledge_admin_reads_empty");
    let list = block_on(store.list()).unwrap();
    assert!(list.releases.is_empty());
    assert_eq!(list.active, Active::NONE);
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-knowledge-admin"]
fn list_reports_state_revision_size_and_digest_in_id_order() {
    let store = store("knowledge_admin_reads_list");
    let b = rules_release("b", 4);
    let a = rules_release("a", 5);
    seed_draft(&store, "b", &b);
    seed_draft(&store, "a", &a);
    let list = block_on(store.list()).unwrap();
    let ids: Vec<&str> = list.releases.iter().map(|r| r.release_id.as_str()).collect();
    assert_eq!(ids, vec!["a", "b"]);
    let first = &list.releases[0];
    assert_eq!(first.state, ReleaseState::Draft);
    assert_eq!(first.revision, 1);
    assert_eq!(first.payload_bytes, a.len());
    assert_eq!(first.digest, <[u8; 32]>::from(Sha256::digest(&a)));
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-knowledge-admin"]
fn readiness_is_the_publication_check_of_the_stored_release() {
    let store = store("knowledge_admin_reads_readiness");
    let body = launch("r", 8, 7);
    seed_draft(&store, "r", &body);
    let view = block_on(store.view(&rid("r"))).unwrap();
    assert_eq!(view.state, ReleaseState::Draft);
    assert_eq!(view.revision, 1);
    let expected = publication_report(&parse_release_json(&body).unwrap(), &[], true);
    assert_eq!(view.readiness, expected);
    assert_eq!(view.readiness.complete, 0);
    assert!(view.readiness.unconfirmed > 300);
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-knowledge-admin"]
fn content_round_trips_a_release_larger_than_one_chunk_page() {
    let store = store("knowledge_admin_reads_paging");
    let body = launch("big", 4096, 7);
    assert!(body.len() > 64 * 32 * 1024, "fixture must need a second page");
    seed_draft(&store, "big", &body);
    let content = block_on(store.content(&rid("big"))).unwrap();
    assert_eq!(content.bytes, body);
    assert_eq!(content.revision, 1);
    assert_eq!(content.state, ReleaseState::Draft);
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-knowledge-admin"]
fn missing_release_is_missing_for_view_and_content() {
    let store = store("knowledge_admin_reads_missing");
    assert_eq!(store_error(block_on(store.view(&rid("nope")))), StoreError::MissingRelease);
    assert_eq!(store_error(block_on(store.content(&rid("nope")))), StoreError::MissingRelease);
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-knowledge-admin"]
fn a_damaged_chunk_is_corrupt_and_never_served() {
    let store = store("knowledge_admin_reads_corrupt");
    seed_draft(&store, "c", &rules_release("c", 4));
    store.sql().db.query(
        "UPDATE knowledge_chunks SET payload = zeroblob(length(payload)) WHERE release_id = 'c' AND part = 0",
    );
    assert_eq!(store_error(block_on(store.content(&rid("c")))), StoreError::Corrupt);
    assert_eq!(store_error(block_on(store.view(&rid("c")))), StoreError::Corrupt);
}
```

`sha2` is already a normal dependency of `backend-admin`, so the test binary can use it.

### Host tests: test module of `admin/src/knowledge/sql_store/mod.rs` (full file in section 5)

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use crate::knowledge::test_support::block_on;
    use std::sync::Mutex;

    /// Answers every batch with the same scripted result and records the batch sizes.
    struct FakeSql {
        answer: Result<Vec<Vec<String>>, SqlFailure>,
        seen: Mutex<Vec<usize>>,
    }

    impl FakeSql {
        fn new(answer: Result<Vec<Vec<String>>, SqlFailure>) -> Self {
            Self {
                answer,
                seen: Mutex::new(Vec::new()),
            }
        }
    }

    #[async_trait::async_trait]
    impl KnowledgeSql for FakeSql {
        async fn batch(&self, stmts: Vec<Stmt>) -> Result<Vec<Vec<String>>, SqlFailure> {
            self.seen.lock().unwrap().push(stmts.len());
            self.answer.clone()
        }
    }

    fn id() -> ReleaseId {
        "a".parse().unwrap()
    }

    fn infra_code<T: std::fmt::Debug>(result: Result<T, KnowledgeError>) -> &'static str {
        match result {
            Err(KnowledgeError::Infra(error)) => error.code,
            other => panic!("expected an infra error, got {other:?}"),
        }
    }

    #[test]
    fn unavailable_database_is_503_and_reads_are_one_batch() {
        let store = SqlKnowledgeStore::new(FakeSql::new(Err(SqlFailure::Unavailable(
            "down".to_string(),
        ))));
        assert_eq!(infra_code(block_on(store.list())), "SERVICE_UNAVAILABLE");
        assert_eq!(infra_code(block_on(store.view(&id()))), "SERVICE_UNAVAILABLE");
        assert_eq!(*store.sql().seen.lock().unwrap(), vec![2, 4]);
    }

    #[test]
    fn bind_failure_and_a_wrong_number_of_result_sets_are_500() {
        let store =
            SqlKnowledgeStore::new(FakeSql::new(Err(SqlFailure::Bind("bad".to_string()))));
        assert_eq!(infra_code(block_on(store.content(&id()))), "INTERNAL_ERROR");
        let store = SqlKnowledgeStore::new(FakeSql::new(Ok(vec![Vec::new()])));
        assert_eq!(infra_code(block_on(store.list())), "INTERNAL_ERROR");
    }

    #[test]
    fn no_header_row_is_a_missing_release_and_an_absent_target() {
        let store = SqlKnowledgeStore::new(FakeSql::new(Ok(vec![Vec::new(); 4])));
        assert!(matches!(
            block_on(store.view(&id())),
            Err(KnowledgeError::Store(StoreError::MissingRelease))
        ));
        let store = SqlKnowledgeStore::new(FakeSql::new(Ok(vec![Vec::new(); 2])));
        assert!(block_on(store.target(&id())).unwrap().is_none());
        assert!(matches!(
            block_on(store.header_and_active(&id())),
            Err(KnowledgeError::Store(StoreError::MissingRelease))
        ));
    }

    #[test]
    fn a_rejected_batch_is_a_conflict() {
        assert!(matches!(
            KnowledgeError::from(SqlFailure::Rejected),
            KnowledgeError::Infra(ref error) if error.code == "CONFLICT"
        ));
    }
}
```

## 4. Red

```bash
cargo test -p backend-admin --lib knowledge::sql_store
cargo test -p backend-admin --test d1_knowledge --no-run
```

Expected: both FAIL to compile (`could not find `sql_store` in `knowledge``).

## 5. Implementation

### Edit: `admin/src/knowledge/mod.rs`

Replace

```rust
pub mod sql;
pub mod store;
```

with

```rust
pub mod sql;
pub mod sql_store;
pub mod store;
```

### File: `admin/src/knowledge/sql_store/mod.rs`

```rust
//! `SqlKnowledgeStore`: the release store over any `KnowledgeSql` batch port. Production
//! wraps `adapters::d1_knowledge::D1KnowledgeSql`; the local-D1 tests wrap `LocalSql`, so
//! they run this code.
//!
//! Reads put header, evidence, the active pointer and the first chunk page in one batch,
//! which D1 runs as one transaction. A release over one chunk page (only possible for
//! releases imported locally; uploads are capped at 2 MiB) reads its remaining pages in
//! further batches through the shared `ChunkReader`, and `decode_release` rejects any mix
//! through the header size and digest.
//!
//! Writes (`write.rs`, `activation.rs`): read, plan with the shared crate, one guarded
//! batch whose audit insert is the last statement. A rejected batch means the stored state
//! changed after the read; the store reads again and re-plans, so the shared planner
//! reports the specific error (stale revision, wrong state, stale active release). At most
//! `WRITE_ATTEMPTS` batches are sent; then the write is `KnowledgeError::busy()` (409).

use crate::error::AppError;
use crate::knowledge::model::{KnowledgeError, ReleaseContent, ReleaseList, ReleaseView};
use crate::knowledge::sql::{KnowledgeSql, SqlFailure};
use backend_engine_a::knowledge::{publication_report, Evidence, ReleaseId, ReleaseSnapshot};
use backend_knowledge_store::{
    active_stmt, chunks_stmt, decode_release, evidence_stmt, header_stmt, list_stmt,
    parse_active, parse_evidence, parse_header, parse_list, Active, ChunkReader, Header, Stmt,
    StoreError,
};

/// Batches sent per write before it is reported busy.
pub const WRITE_ATTEMPTS: usize = 2;

pub struct SqlKnowledgeStore<P> {
    sql: P,
}

/// A stored release, verified against its header.
pub struct Loaded {
    pub header: Header,
    pub snapshot: ReleaseSnapshot,
    pub bytes: Vec<u8>,
    pub evidence: Vec<Evidence>,
}

impl From<SqlFailure> for KnowledgeError {
    fn from(failure: SqlFailure) -> Self {
        match failure {
            SqlFailure::Rejected => Self::busy(),
            SqlFailure::Unavailable(detail) => Self::Infra(AppError::service_unavailable(detail)),
            SqlFailure::Bind(detail) => Self::Infra(AppError::internal(detail)),
        }
    }
}

fn result_sets<const N: usize>(
    sets: Vec<Vec<String>>,
) -> Result<[Vec<String>; N], KnowledgeError> {
    let count = sets.len();
    sets.try_into().map_err(|_| {
        KnowledgeError::Infra(AppError::internal(format!(
            "read batch returned {count} result sets, expected {N}"
        )))
    })
}

impl<P: KnowledgeSql> SqlKnowledgeStore<P> {
    pub fn new(sql: P) -> Self {
        Self { sql }
    }

    /// The batch port (tests reach the local database through it).
    pub fn sql(&self) -> &P {
        &self.sql
    }

    async fn query<const N: usize>(
        &self,
        stmts: Vec<Stmt>,
    ) -> Result<[Vec<String>; N], KnowledgeError> {
        result_sets(self.sql.batch(stmts).await?)
    }

    /// Header and active pointer; `MissingRelease` when no release has this ID.
    pub async fn header_and_active(
        &self,
        id: &ReleaseId,
    ) -> Result<(Header, Active), KnowledgeError> {
        let [header, active] = self.query(vec![header_stmt(id), active_stmt()]).await?;
        Ok((parse_header(&header)?, parse_active(&active)?))
    }

    /// Header and evidence of an upload target, or `None` when no release has this ID.
    pub async fn target(
        &self,
        id: &ReleaseId,
    ) -> Result<Option<(Header, Vec<Evidence>)>, KnowledgeError> {
        let [header, evidence] = self.query(vec![header_stmt(id), evidence_stmt(id)]).await?;
        match parse_header(&header) {
            Ok(header) => Ok(Some((header, parse_evidence(&evidence)?))),
            Err(StoreError::MissingRelease) => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    /// The verified release, its evidence and the active pointer; `MissingRelease` when no
    /// release has this ID.
    pub async fn load(&self, id: &ReleaseId) -> Result<(Loaded, Active), KnowledgeError> {
        let [header, evidence, active, first_page] = self
            .query(vec![
                header_stmt(id),
                evidence_stmt(id),
                active_stmt(),
                chunks_stmt(id, 0),
            ])
            .await?;
        let header = parse_header(&header)?;
        let evidence = parse_evidence(&evidence)?;
        let active = parse_active(&active)?;
        let mut reader = ChunkReader::new(id, &header);
        reader.push_page(&first_page)?;
        while let Some(stmt) = reader.next_stmt() {
            let [page] = self.query(vec![stmt]).await?;
            reader.push_page(&page)?;
        }
        let snapshot = decode_release(id, &header, reader.parts())?;
        let bytes = reader.parts().concat();
        Ok((
            Loaded {
                header,
                snapshot,
                bytes,
                evidence,
            },
            active,
        ))
    }

    pub async fn list(&self) -> Result<ReleaseList, KnowledgeError> {
        let [list, active] = self.query(vec![list_stmt(), active_stmt()]).await?;
        let mut releases = parse_list(&list)?;
        releases.sort_by(|a, b| a.release_id.cmp(&b.release_id));
        Ok(ReleaseList {
            releases,
            active: parse_active(&active)?,
        })
    }

    /// Readiness uses `first_publication = (active.generation == 0)`, the flag
    /// `plan_publish` uses, so a read and a publish report the same items.
    pub async fn view(&self, id: &ReleaseId) -> Result<ReleaseView, KnowledgeError> {
        let (loaded, active) = self.load(id).await?;
        let readiness =
            publication_report(&loaded.snapshot, &loaded.evidence, active.generation == 0);
        Ok(ReleaseView {
            release_id: id.clone(),
            state: loaded.header.state,
            revision: loaded.header.revision,
            readiness,
        })
    }

    pub async fn content(&self, id: &ReleaseId) -> Result<ReleaseContent, KnowledgeError> {
        let (loaded, _) = self.load(id).await?;
        Ok(ReleaseContent {
            release_id: id.clone(),
            state: loaded.header.state,
            revision: loaded.header.revision,
            bytes: loaded.bytes,
        })
    }
}

// The test module from section 3 follows here, unchanged.
```

Append the host test module from section 3 at the end, replacing the comment line. The loaders and `Loaded` are `pub` (used by tasks 04 and 05 and by the test binary), so no dead-code warning arises.

## 6. Green + Standards Check

```bash
cargo test -p backend-admin --lib knowledge::sql_store
make test-d1-knowledge-admin
cargo fmt --all --check
cargo clippy -p backend-admin --all-targets --locked -- -D warnings
cargo clippy -p backend-admin --target wasm32-unknown-unknown --locked -- -D warnings
```

Expected: `4 passed` host tests; `make test-d1-knowledge-admin` reports `9 passed; 0 failed` (3 spike + 6 reads); fmt clean.
