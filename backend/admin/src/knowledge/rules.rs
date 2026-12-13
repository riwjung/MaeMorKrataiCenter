//! Helpers shared by the SQL release store and the memory adapter: the audit actor and the
//! confirmation provenance come from the verified `WriteCtx`, and the memory adapter's audit
//! row has the same shape as the shared crate's audit insert. Selection resolution, state,
//! revision and active checks live in `backend_knowledge_store`.

use crate::master_data::write::{new_audit_id, WriteCtx};
use crate::ports::AuditEventInput;
use backend_knowledge_store::{Audit, AuditActor, Confirmation};

/// The audit actor of one write, with a fresh UUID audit ID.
pub fn actor(ctx: &WriteCtx) -> AuditActor {
    AuditActor {
        id: new_audit_id(),
        actor_user_id: ctx.actor_user_id.clone(),
        created_at: ctx.now_secs,
    }
}

/// Provenance of a confirmation: the verified actor and the request time in milliseconds.
pub fn confirmation(ctx: &WriteCtx, review_ref: String) -> Confirmation {
    Confirmation {
        actor_id: ctx.actor_user_id.clone(),
        confirmed_at_unix_ms: i64::try_from(ctx.now_secs.saturating_mul(1000)).unwrap_or(i64::MAX),
        review_ref,
    }
}

/// The `audit_events` row of a release audit; the memory adapter pushes it.
pub fn audit_event(audit: &Audit) -> AuditEventInput {
    AuditEventInput {
        id: audit.id.clone(),
        actor_user_id: Some(audit.actor_user_id.clone()),
        event_type: audit.event_type.to_string(),
        target_id: Some(audit.release_id.clone()),
        metadata_json: audit.metadata_json(),
        created_at: audit.created_at,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::AppError;
    use crate::knowledge::model::KnowledgeError;
    use crate::knowledge::test_support::{ctx, NOW_SECS};
    use backend_engine_a::knowledge::ReleaseId;
    use backend_knowledge_store::audit::EVENT_UPLOAD;
    use backend_knowledge_store::StoreError;

    #[test]
    fn actor_takes_user_and_time_from_the_context_with_a_fresh_id() {
        let first = actor(&ctx());
        let second = actor(&ctx());
        assert_eq!(first.actor_user_id, "staff-1");
        assert_eq!(first.created_at, NOW_SECS);
        assert_eq!(first.id.len(), 36);
        assert_ne!(first.id, second.id);
    }

    #[test]
    fn confirmation_takes_actor_and_time_from_the_context() {
        let made = confirmation(&ctx(), "session-3".to_string());
        assert_eq!(made.actor_id, "staff-1");
        assert_eq!(
            made.confirmed_at_unix_ms,
            i64::try_from(NOW_SECS).unwrap() * 1000
        );
        assert_eq!(made.review_ref, "session-3");
    }

    #[test]
    fn audit_event_row_carries_ids_and_never_content() {
        let id: ReleaseId = "a".parse().unwrap();
        let audit = Audit::new(&actor(&ctx()), EVENT_UPLOAD, &id, Some(1));
        let row = audit_event(&audit);
        assert_eq!(row.id, audit.id);
        assert_eq!(row.actor_user_id.as_deref(), Some("staff-1"));
        assert_eq!(row.event_type, "knowledge.release.upload");
        assert_eq!(row.target_id.as_deref(), Some("a"));
        assert_eq!(row.created_at, NOW_SECS);
        let metadata: serde_json::Value = serde_json::from_str(&row.metadata_json).unwrap();
        assert_eq!(metadata["release_id"], "a");
        assert_eq!(metadata["revision"], 1);
    }

    #[test]
    fn busy_is_a_conflict_and_infra_keeps_its_status() {
        let KnowledgeError::Infra(busy) = KnowledgeError::busy() else {
            panic!("busy must be Infra");
        };
        assert_eq!(busy.code, "CONFLICT");
        let wrapped = KnowledgeError::from(AppError::service_unavailable("down"));
        assert!(matches!(wrapped, KnowledgeError::Infra(ref e) if e.code == "SERVICE_UNAVAILABLE"));
        assert!(matches!(
            KnowledgeError::from(StoreError::MissingRelease),
            KnowledgeError::Store(StoreError::MissingRelease)
        ));
    }
}
