//! Write guards. Every write batch is: one guard statement, the changes, the guard clear and,
//! when audited, the audit insert last. The guard inserts the `knowledge_write_guard` singleton
//! with `passed` set to its predicate; a false predicate fails the `knowledge_guard_passed`
//! CHECK, and the D1 batch (or the local script) rolls back as a whole, audit row included.
//!
//! Predicates hold only what the state machine needs: release state, revision and payload
//! digest (compared as upper-case hex text) and, for switches, the active pointer. Evidence
//! changes only through confirmation of an `in_review` release, which only adds evidence for
//! current values, and every state change increments the revision.
//!
//! After a failed batch the caller re-reads the same facts and runs the same planner again.
//! A rule error it now returns is the answer. If it plans a batch again, the failure is not a
//! rule failure and the caller reports its own I/O error.

use crate::audit::Audit;
use crate::error::StoreError;
use crate::hex;
use crate::release::{Active, Header, ReleaseState};
use crate::stmt::{Param, Stmt};
use backend_engine_a::knowledge::ReleaseId;

pub const GUARD_ABSENT_SQL: &str = "INSERT INTO knowledge_write_guard (singleton, passed) VALUES (1, NOT EXISTS (SELECT 1 FROM knowledge_releases WHERE release_id = ?1))";
pub const GUARD_RELEASE_SQL: &str = "INSERT INTO knowledge_write_guard (singleton, passed) VALUES (1, EXISTS (SELECT 1 FROM knowledge_releases WHERE release_id = ?1 AND state = ?2 AND revision = CAST(?3 AS INTEGER) AND hex(payload_digest) = ?4))";
pub const GUARD_SOURCE_SQL: &str = "INSERT INTO knowledge_write_guard (singleton, passed) VALUES (1, NOT EXISTS (SELECT 1 FROM knowledge_releases WHERE release_id = ?5) AND EXISTS (SELECT 1 FROM knowledge_releases WHERE release_id = ?1 AND state = ?2 AND revision = CAST(?3 AS INTEGER) AND hex(payload_digest) = ?4))";
pub const GUARD_SWITCH_SQL: &str = "INSERT INTO knowledge_write_guard (singleton, passed) VALUES (1, EXISTS (SELECT 1 FROM knowledge_active WHERE singleton = 1 AND release_id = ?5 AND generation = CAST(?6 AS INTEGER)) AND EXISTS (SELECT 1 FROM knowledge_releases WHERE release_id = ?1 AND state = ?2 AND revision = CAST(?3 AS INTEGER) AND hex(payload_digest) = ?4))";
pub const GUARD_FIRST_SWITCH_SQL: &str = "INSERT INTO knowledge_write_guard (singleton, passed) VALUES (1, NOT EXISTS (SELECT 1 FROM knowledge_active WHERE singleton = 1) AND EXISTS (SELECT 1 FROM knowledge_releases WHERE release_id = ?1 AND state = ?2 AND revision = CAST(?3 AS INTEGER) AND hex(payload_digest) = ?4))";
pub const GUARD_CLEAR_SQL: &str = "DELETE FROM knowledge_write_guard WHERE singleton = 1";

/// The release must be at `revision` (checked first) and in `state`.
pub fn check(header: &Header, revision: u64, state: ReleaseState) -> Result<(), StoreError> {
    if header.revision != revision {
        return Err(StoreError::StaleRevision {
            current: header.revision,
        });
    }
    if header.state != state {
        return Err(StoreError::WrongState(header.state));
    }
    Ok(())
}

/// The active pointer must equal the one the owner reviewed. The rejection also reports the
/// current revision of the release being published or rolled back to.
pub fn check_active(
    current: &Active,
    expected: &Active,
    current_revision: u64,
) -> Result<(), StoreError> {
    if current == expected {
        Ok(())
    } else {
        Err(StoreError::StaleActive {
            active: current.clone(),
            current_revision,
        })
    }
}

fn release_params(id: &ReleaseId, header: &Header) -> Vec<Param> {
    vec![
        Param::Text(id.as_str().to_owned()),
        Param::Text(header.state.as_str().to_owned()),
        Param::Int(i64::try_from(header.revision).unwrap_or(i64::MAX)),
        Param::Text(hex::encode(&header.digest)),
    ]
}

/// Passes only while no release `id` exists.
pub(crate) fn absent(id: &ReleaseId) -> Stmt {
    Stmt::new(GUARD_ABSENT_SQL, vec![Param::Text(id.as_str().to_owned())])
}

/// Passes only while release `id` still has the state, revision and digest of `header`.
pub(crate) fn release(id: &ReleaseId, header: &Header) -> Stmt {
    Stmt::new(GUARD_RELEASE_SQL, release_params(id, header))
}

/// Passes only while `target` is absent and `source` still matches `header`.
pub(crate) fn source(target: &ReleaseId, source: &ReleaseId, header: &Header) -> Stmt {
    let mut params = release_params(source, header);
    params.push(Param::Text(target.as_str().to_owned()));
    Stmt::new(GUARD_SOURCE_SQL, params)
}

/// Passes only while the active pointer equals `expected` and `id` still matches `header`.
pub(crate) fn switch(id: &ReleaseId, header: &Header, expected: &Active) -> Stmt {
    let mut params = release_params(id, header);
    match &expected.release_id {
        Some(active) => {
            params.push(Param::Text(active.as_str().to_owned()));
            params.push(Param::Int(
                i64::try_from(expected.generation).unwrap_or(i64::MAX),
            ));
            Stmt::new(GUARD_SWITCH_SQL, params)
        }
        None => Stmt::new(GUARD_FIRST_SWITCH_SQL, params),
    }
}

/// Orders a batch: guard, changes, guard clear, then the audit insert when present.
pub(crate) fn guarded(guard: Stmt, changes: Vec<Stmt>, audit: Option<Audit>) -> Vec<Stmt> {
    let mut batch = Vec::with_capacity(changes.len() + 3);
    batch.push(guard);
    batch.extend(changes);
    batch.push(Stmt::new(GUARD_CLEAR_SQL, Vec::new()));
    if let Some(audit) = audit {
        batch.push(audit.stmt());
    }
    batch
}
