//! Helpers of the `d1_knowledge` binary.

use async_trait::async_trait;
use backend_admin::knowledge::sql::{classify_failure, KnowledgeSql, SqlFailure};
use backend_admin::knowledge::sql_store::SqlKnowledgeStore;
use backend_admin::master_data::write::WriteCtx;
use backend_engine_a::knowledge::ConfirmSelection;
use backend_engine_a::knowledge::ReleaseId;
use backend_knowledge_store::Stmt;
use d1_local::{D1Local, Row};
use std::collections::{BTreeSet, VecDeque};
use std::future::Future;
use std::pin::pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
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
/// literals never pass through the command line. `races` holds SQL scripts; before each
/// guarded batch (one that writes `knowledge_write_guard`) the first queued script runs as
/// its own statement, simulating a concurrent writer between the store's read and write.
pub struct LocalSql {
    pub db: D1Local,
    pub batches: AtomicUsize,
    pub races: Mutex<VecDeque<String>>,
}

impl LocalSql {
    /// A fresh database under `target/tmp/d1/<name>` with every migration applied.
    pub fn migrated(name: &str) -> Self {
        Self {
            db: D1Local::migrated(name),
            batches: AtomicUsize::new(0),
            races: Mutex::new(VecDeque::new()),
        }
    }
}

#[async_trait]
impl KnowledgeSql for LocalSql {
    async fn batch(&self, stmts: Vec<Stmt>) -> Result<Vec<Vec<String>>, SqlFailure> {
        self.batches.fetch_add(1, Ordering::Relaxed);
        if stmts
            .iter()
            .any(|stmt| stmt.sql.contains("knowledge_write_guard"))
        {
            let race = self.races.lock().expect("race queue").pop_front();
            if let Some(race) = race {
                self.db.query(&race);
            }
        }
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

/// Every knowledge table plus `audit_events`, for "nothing changed" comparisons.
pub const KNOWLEDGE_TABLES: [&str; 5] = [
    "knowledge_releases",
    "knowledge_chunks",
    "knowledge_evidence",
    "knowledge_active",
    "audit_events",
];

pub fn tables(store: &Store) -> Vec<Vec<Row>> {
    store.sql().db.snapshot(&KNOWLEDGE_TABLES)
}

/// `(event_type, actor_user_id, target_id, metadata_json)` of every audit row in order.
pub fn audits(store: &Store) -> Vec<(String, String, String, String)> {
    store
        .sql()
        .db
        .query("SELECT event_type, actor_user_id, target_id, metadata_json FROM audit_events ORDER BY rowid")
        .iter()
        .map(|row| {
            let text = |key: &str| row[key].as_str().expect("text column").to_string();
            (
                text("event_type"),
                text("actor_user_id"),
                text("target_id"),
                text("metadata_json"),
            )
        })
        .collect()
}

/// `(record, field, actor_id, confirmed_at_unix_ms, review_ref)` of a release's evidence,
/// ordered by record and field.
pub fn evidence_rows(store: &Store, id: &str) -> Vec<(String, String, String, i64, String)> {
    store
        .sql()
        .db
        .query(&format!(
            "SELECT record, field, actor_id, confirmed_at_unix_ms, review_ref FROM knowledge_evidence WHERE release_id = '{id}' ORDER BY record, field"
        ))
        .iter()
        .map(|row| {
            let text = |key: &str| row[key].as_str().expect("text column").to_string();
            (
                text("record"),
                text("field"),
                text("actor_id"),
                row["confirmed_at_unix_ms"].as_i64().expect("integer"),
                text("review_ref"),
            )
        })
        .collect()
}

pub fn count(store: &Store, table: &str) -> i64 {
    store.sql().db.count(table)
}

pub fn owner() -> WriteCtx {
    WriteCtx::new("owner-1", "req-9", 1_700_000_600)
}

/// Confirms every record the readiness report lists, except `skip`. Returns the number of
/// fields confirmed.
pub fn confirm_all_except(store: &Store, id: &str, revision: u64, skip: Option<&str>) -> u32 {
    let view = block_on(store.view(&rid(id))).expect("release view");
    let records: BTreeSet<String> = view
        .readiness
        .issues
        .into_iter()
        .map(|issue| issue.record)
        .filter(|record| Some(record.as_str()) != skip)
        .collect();
    let selections = records.into_iter().map(ConfirmSelection::Record).collect();
    block_on(store.confirm(
        &staff(),
        &rid(id),
        revision,
        selections,
        "session-3".to_string(),
    ))
    .expect("confirm all")
    .confirmed
}

/// Uploads `body` as a new draft, submits it and confirms everything: `in_review` at
/// revision 2 and ready.
pub fn ready_in_review(store: &Store, id: &str, body: &[u8]) {
    block_on(store.upload(&staff(), &rid(id), body.to_vec(), None, None)).expect("upload");
    block_on(store.submit(&staff(), &rid(id), 1)).expect("submit");
    confirm_all_except(store, id, 2, None);
}
