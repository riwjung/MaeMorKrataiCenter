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
