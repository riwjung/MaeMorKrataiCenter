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
    if cause.contains(GUARD_CONSTRAINT) || cause.contains("UNIQUE constraint failed: knowledge_") {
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
