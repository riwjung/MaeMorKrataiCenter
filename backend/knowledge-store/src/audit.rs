//! Audit rows for release writes (`audit_events`, migration 0001). Metadata holds the release ID
//! and the revision only, never release content. `EVENT_TRACE_READ` names the owner trace-read
//! event; the admin Worker (SPEC-003c p5) writes that row itself, guarded by the reading's
//! existence, so this crate has no unguarded builder for it.

use crate::stmt::{Param, Stmt};
use backend_engine_a::knowledge::ReleaseId;
use serde::Serialize;

pub const EVENT_UPLOAD: &str = "knowledge.release.upload";
pub const EVENT_DELETE: &str = "knowledge.release.delete";
pub const EVENT_SUBMIT: &str = "knowledge.release.submit";
pub const EVENT_REOPEN: &str = "knowledge.release.reopen";
pub const EVENT_CONFIRM: &str = "knowledge.release.confirm";
pub const EVENT_PUBLISH: &str = "knowledge.release.publish";
pub const EVENT_ROLLBACK: &str = "knowledge.release.rollback";
pub const EVENT_TRACE_READ: &str = "knowledge.reading.trace_read";

pub const AUDIT_SQL: &str = "INSERT INTO audit_events (id, actor_user_id, event_type, target_id, metadata_json, created_at) VALUES (?1, ?2, ?3, ?4, ?5, CAST(?6 AS INTEGER))";

/// Who writes and when: the audit row ID, the verified staff user and the time in seconds.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AuditActor {
    pub id: String,
    pub actor_user_id: String,
    pub created_at: u64,
}

/// One release audit row. The planners build it from an `AuditActor`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Audit {
    pub id: String,
    pub actor_user_id: String,
    pub event_type: &'static str,
    pub release_id: String,
    pub resulting_revision: Option<u64>,
    pub created_at: u64,
}

#[derive(Serialize)]
struct ReleaseMetadata<'a> {
    release_id: &'a str,
    revision: Option<u64>,
}

fn created_at(seconds: u64) -> Param {
    Param::Int(i64::try_from(seconds).unwrap_or(i64::MAX))
}

impl Audit {
    pub fn new(
        actor: &AuditActor,
        event_type: &'static str,
        release_id: &ReleaseId,
        resulting_revision: Option<u64>,
    ) -> Self {
        Self {
            id: actor.id.clone(),
            actor_user_id: actor.actor_user_id.clone(),
            event_type,
            release_id: release_id.as_str().to_owned(),
            resulting_revision,
            created_at: actor.created_at,
        }
    }

    /// `{"release_id":"<id>","revision":<n or null>}`.
    pub fn metadata_json(&self) -> String {
        serde_json::to_string(&ReleaseMetadata {
            release_id: &self.release_id,
            revision: self.resulting_revision,
        })
        .unwrap_or_else(|_| "{}".to_owned())
    }

    pub fn stmt(&self) -> Stmt {
        Stmt::new(
            AUDIT_SQL,
            vec![
                Param::Text(self.id.clone()),
                Param::Text(self.actor_user_id.clone()),
                Param::Text(self.event_type.to_owned()),
                Param::Text(self.release_id.clone()),
                Param::Text(self.metadata_json()),
                created_at(self.created_at),
            ],
        )
    }
}
