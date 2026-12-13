//! In-memory `KnowledgeAdminStore` for host tests. Preconditions go through the shared
//! planners (statements discarded) and readiness through `publication_report`, exactly as
//! in `knowledge::sql_store`; this file applies the effects to maps. Parity with the SQL
//! store is checked on local D1 by `admin/tests/d1_knowledge/parity.rs`.

use crate::error::AppError;
use crate::knowledge::model::{
    ConfirmOutcome, KnowledgeError, ReleaseContent, ReleaseList, ReleaseRef, ReleaseSummary,
    ReleaseView, UploadOutcome,
};
use crate::knowledge::rules::{actor, audit_event, confirmation};
use crate::knowledge::store::KnowledgeAdminStore;
use crate::master_data::write::WriteCtx;
use crate::ports::AuditEventInput;
use async_trait::async_trait;
use backend_engine_a::knowledge::{
    parse_release_json, publication_report, ConfirmSelection, Evidence, FieldKey, ReleaseId,
    ReleaseSnapshot,
};
use backend_knowledge_store::audit::{
    EVENT_CONFIRM, EVENT_DELETE, EVENT_PUBLISH, EVENT_REOPEN, EVENT_ROLLBACK, EVENT_SUBMIT,
    EVENT_UPLOAD,
};
use backend_knowledge_store::{
    plan_confirm, plan_delete, plan_publish, plan_rollback, plan_transition, plan_upload,
    resolve_selection, switched_active, Active, Audit, Header, ReleaseState, StoreError,
};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

struct MemRelease {
    header: Header,
    bytes: Vec<u8>,
    snapshot: ReleaseSnapshot,
    evidence: BTreeMap<FieldKey, Evidence>,
}

impl MemRelease {
    fn evidence(&self) -> Vec<Evidence> {
        self.evidence.values().cloned().collect()
    }
}

struct State {
    releases: BTreeMap<ReleaseId, MemRelease>,
    active: Active,
}

impl Default for State {
    fn default() -> Self {
        Self {
            releases: BTreeMap::new(),
            active: Active::NONE,
        }
    }
}

pub struct MemoryKnowledge {
    state: Mutex<State>,
    audit_events: Arc<Mutex<Vec<AuditEventInput>>>,
    /// When set, the next write fails with 503 and changes nothing.
    pub fail_next_write: AtomicBool,
}

impl Default for MemoryKnowledge {
    fn default() -> Self {
        Self::new(Arc::default())
    }
}

/// Evidence whose recorded value still matches `snapshot`.
fn matching<'a>(
    evidence: impl Iterator<Item = &'a Evidence>,
    snapshot: &ReleaseSnapshot,
) -> BTreeMap<FieldKey, Evidence> {
    evidence
        .filter(|item| snapshot.field_digest(&item.field) == Some(item.value_digest))
        .map(|item| (item.field.clone(), item.clone()))
        .collect()
}

impl MemoryKnowledge {
    /// `audit_events` is shared with `MemoryStore`, so every admin audit row lands in one
    /// list.
    pub fn new(audit_events: Arc<Mutex<Vec<AuditEventInput>>>) -> Self {
        Self {
            state: Mutex::new(State::default()),
            audit_events,
            fail_next_write: AtomicBool::new(false),
        }
    }

    /// Stored evidence of a release, ordered by record and field (empty if missing).
    pub fn evidence_of(&self, id: &ReleaseId) -> Vec<Evidence> {
        self.state
            .lock()
            .map(|state| {
                state
                    .releases
                    .get(id)
                    .map(MemRelease::evidence)
                    .unwrap_or_default()
            })
            .unwrap_or_default()
    }

    fn lock(&self) -> Result<MutexGuard<'_, State>, KnowledgeError> {
        self.state
            .lock()
            .map_err(|_| AppError::internal("memory knowledge lock poisoned").into())
    }

    fn outage(&self) -> Result<(), KnowledgeError> {
        if self.fail_next_write.swap(false, Ordering::SeqCst) {
            Err(AppError::service_unavailable("simulated D1 outage").into())
        } else {
            Ok(())
        }
    }

    fn record(&self, audit: &Audit) -> Result<(), KnowledgeError> {
        self.audit_events
            .lock()
            .map_err(|_| KnowledgeError::from(AppError::internal("memory audit lock poisoned")))?
            .push(audit_event(audit));
        Ok(())
    }

    fn transition(
        &self,
        ctx: &WriteCtx,
        id: &ReleaseId,
        revision: u64,
        to: ReleaseState,
    ) -> Result<ReleaseRef, KnowledgeError> {
        let next = revision.saturating_add(1);
        let mut state = self.lock()?;
        let release = state
            .releases
            .get_mut(id)
            .ok_or(StoreError::MissingRelease)?;
        plan_transition(id, &release.header, revision, to, None)?;
        self.outage()?;
        release.header.state = to;
        release.header.revision = next;
        let event = if to == ReleaseState::InReview {
            EVENT_SUBMIT
        } else {
            EVENT_REOPEN
        };
        self.record(&Audit::new(&actor(ctx), event, id, Some(next)))?;
        Ok(ReleaseRef {
            release_id: id.clone(),
            state: to,
            revision: next,
        })
    }
}

#[async_trait]
impl KnowledgeAdminStore for MemoryKnowledge {
    async fn list_releases(&self) -> Result<ReleaseList, KnowledgeError> {
        let state = self.lock()?;
        Ok(ReleaseList {
            releases: state
                .releases
                .iter()
                .map(|(id, release)| ReleaseSummary {
                    release_id: id.clone(),
                    state: release.header.state,
                    revision: release.header.revision,
                    payload_bytes: release.header.payload_bytes,
                    digest: release.header.digest,
                })
                .collect(),
            active: state.active.clone(),
        })
    }

    async fn read_release(&self, id: &ReleaseId) -> Result<ReleaseView, KnowledgeError> {
        let state = self.lock()?;
        let release = state.releases.get(id).ok_or(StoreError::MissingRelease)?;
        Ok(ReleaseView {
            release_id: id.clone(),
            state: release.header.state,
            revision: release.header.revision,
            readiness: publication_report(
                &release.snapshot,
                &release.evidence(),
                state.active.generation == 0,
            ),
        })
    }

    async fn read_content(&self, id: &ReleaseId) -> Result<ReleaseContent, KnowledgeError> {
        let state = self.lock()?;
        let release = state.releases.get(id).ok_or(StoreError::MissingRelease)?;
        Ok(ReleaseContent {
            release_id: id.clone(),
            state: release.header.state,
            revision: release.header.revision,
            bytes: release.bytes.clone(),
        })
    }

    async fn upload(
        &self,
        ctx: &WriteCtx,
        id: &ReleaseId,
        body: Vec<u8>,
        expected_revision: Option<u64>,
        source: Option<ReleaseId>,
    ) -> Result<UploadOutcome, KnowledgeError> {
        let mut state = self.lock()?;
        let target = state.releases.get(id);
        let origin = match &source {
            Some(source_id) => Some(
                state
                    .releases
                    .get(source_id)
                    .ok_or(StoreError::MissingSource)?,
            ),
            None => None,
        };
        let target_evidence = target.map(MemRelease::evidence);
        let origin_evidence = origin.map(MemRelease::evidence);
        plan_upload(
            id,
            &body,
            target
                .zip(target_evidence.as_deref())
                .map(|(release, evidence)| (&release.header, evidence)),
            origin
                .zip(origin_evidence.as_deref())
                .map(|(release, evidence)| (&release.header, &release.snapshot, evidence)),
            expected_revision,
            None,
        )?;
        self.outage()?;
        let snapshot = parse_release_json(&body).map_err(StoreError::InvalidKnowledge)?;
        let revision = target.map_or(1, |release| release.header.revision.saturating_add(1));
        let (evidence, evidence_generation) = match (target, origin) {
            (Some(release), _) => (
                matching(release.evidence.values(), &snapshot),
                release.header.evidence_generation.saturating_add(1),
            ),
            (None, Some(origin)) => {
                let carried = matching(
                    origin.evidence.values().filter(|item| {
                        origin.snapshot.field_digest(&item.field) == Some(item.value_digest)
                    }),
                    &snapshot,
                );
                let generation = u64::from(!carried.is_empty());
                (carried, generation)
            }
            (None, None) => (BTreeMap::new(), 0),
        };
        let created = target.is_none();
        let header = Header {
            state: ReleaseState::Draft,
            revision,
            evidence_generation,
            payload_bytes: body.len(),
            digest: Sha256::digest(&body).into(),
        };
        state.releases.insert(
            id.clone(),
            MemRelease {
                header,
                bytes: body,
                snapshot,
                evidence,
            },
        );
        self.record(&Audit::new(&actor(ctx), EVENT_UPLOAD, id, Some(revision)))?;
        Ok(UploadOutcome {
            created,
            release: ReleaseRef {
                release_id: id.clone(),
                state: ReleaseState::Draft,
                revision,
            },
        })
    }

    async fn delete_draft(
        &self,
        ctx: &WriteCtx,
        id: &ReleaseId,
        revision: u64,
    ) -> Result<(), KnowledgeError> {
        let mut state = self.lock()?;
        let release = state.releases.get(id).ok_or(StoreError::MissingRelease)?;
        plan_delete(id, &release.header, revision, None)?;
        self.outage()?;
        state.releases.remove(id);
        self.record(&Audit::new(&actor(ctx), EVENT_DELETE, id, None))
    }

    async fn submit(
        &self,
        ctx: &WriteCtx,
        id: &ReleaseId,
        revision: u64,
    ) -> Result<ReleaseRef, KnowledgeError> {
        self.transition(ctx, id, revision, ReleaseState::InReview)
    }

    async fn reopen(
        &self,
        ctx: &WriteCtx,
        id: &ReleaseId,
        revision: u64,
    ) -> Result<ReleaseRef, KnowledgeError> {
        self.transition(ctx, id, revision, ReleaseState::Draft)
    }

    async fn confirm(
        &self,
        ctx: &WriteCtx,
        id: &ReleaseId,
        revision: u64,
        selections: Vec<ConfirmSelection>,
        review_ref: String,
    ) -> Result<ConfirmOutcome, KnowledgeError> {
        let made = confirmation(ctx, review_ref);
        let mut state = self.lock()?;
        let release = state
            .releases
            .get_mut(id)
            .ok_or(StoreError::MissingRelease)?;
        let fields = resolve_selection(&release.snapshot, &selections)?;
        plan_confirm(
            id,
            &release.header,
            &release.snapshot,
            revision,
            &fields,
            &made,
            None,
        )?;
        let mut added = Vec::with_capacity(fields.len());
        for field in &fields {
            let value_digest = release
                .snapshot
                .field_digest(field)
                .ok_or(StoreError::UnconfirmableField)?;
            added.push(Evidence {
                field: field.clone(),
                value_digest,
                actor_id: made.actor_id.clone(),
                confirmed_at_unix_ms: made.confirmed_at_unix_ms,
                review_ref: made.review_ref.clone(),
            });
        }
        self.outage()?;
        for item in added {
            release.evidence.insert(item.field.clone(), item);
        }
        release.header.evidence_generation = release.header.evidence_generation.saturating_add(1);
        self.record(&Audit::new(&actor(ctx), EVENT_CONFIRM, id, Some(revision)))?;
        Ok(ConfirmOutcome {
            release_id: id.clone(),
            revision,
            confirmed: u32::try_from(fields.len()).unwrap_or(u32::MAX),
        })
    }

    async fn publish(
        &self,
        ctx: &WriteCtx,
        id: &ReleaseId,
        revision: u64,
        expected: Active,
    ) -> Result<Active, KnowledgeError> {
        let mut state = self.lock()?;
        let current = state.active.clone();
        let release = state
            .releases
            .get_mut(id)
            .ok_or(StoreError::MissingRelease)?;
        plan_publish(
            id,
            (&release.header, &release.snapshot, &release.evidence()),
            revision,
            &current,
            &expected,
            None,
        )?;
        self.outage()?;
        release.header.state = ReleaseState::Published;
        let next = switched_active(id, &current);
        state.active = next.clone();
        self.record(&Audit::new(&actor(ctx), EVENT_PUBLISH, id, Some(revision)))?;
        Ok(next)
    }

    async fn rollback(
        &self,
        ctx: &WriteCtx,
        id: &ReleaseId,
        expected: Active,
    ) -> Result<Active, KnowledgeError> {
        let mut state = self.lock()?;
        let current = state.active.clone();
        let release = state.releases.get(id).ok_or(StoreError::MissingRelease)?;
        let resulting = release.header.revision;
        plan_rollback(id, &release.header, &current, &expected, None)?;
        self.outage()?;
        let next = switched_active(id, &current);
        state.active = next.clone();
        self.record(&Audit::new(
            &actor(ctx),
            EVENT_ROLLBACK,
            id,
            Some(resulting),
        ))?;
        Ok(next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapters::memory::MemoryStore;
    use crate::config::Environment;
    use crate::knowledge::test_support::{block_on, ctx, launch, owner_ctx, rules_release};
    use backend_engine_a::knowledge::ConfirmGroup;
    use std::collections::BTreeSet;

    fn rid(id: &str) -> ReleaseId {
        id.parse().unwrap()
    }

    fn store_error<T: std::fmt::Debug>(result: Result<T, KnowledgeError>) -> StoreError {
        match result {
            Err(KnowledgeError::Store(error)) => error,
            other => panic!("expected a store error, got {other:?}"),
        }
    }

    fn confirm_everything(store: &MemoryKnowledge, id: &str, revision: u64) {
        let view = block_on(store.read_release(&rid(id))).unwrap();
        let records: BTreeSet<String> = view
            .readiness
            .issues
            .into_iter()
            .map(|issue| issue.record)
            .collect();
        let selections = records.into_iter().map(ConfirmSelection::Record).collect();
        block_on(store.confirm(
            &ctx(),
            &rid(id),
            revision,
            selections,
            "session-3".to_string(),
        ))
        .unwrap();
    }

    fn ready(store: &MemoryKnowledge, id: &str) {
        block_on(store.upload(&ctx(), &rid(id), launch(id, 7), None, None)).unwrap();
        block_on(store.submit(&ctx(), &rid(id), 1)).unwrap();
        confirm_everything(store, id, 2);
    }

    #[test]
    fn upload_creates_then_replaces_with_revision_checks() {
        let store = MemoryKnowledge::default();
        let created =
            block_on(store.upload(&ctx(), &rid("r"), rules_release("r", 4), None, None)).unwrap();
        assert_eq!((created.release.revision, created.created), (1, true));
        assert_eq!(
            store_error(block_on(store.upload(
                &ctx(),
                &rid("r"),
                rules_release("r", 5),
                Some(7),
                None
            ))),
            StoreError::StaleRevision { current: 1 }
        );
        let replaced =
            block_on(store.upload(&ctx(), &rid("r"), rules_release("r", 5), Some(1), None))
                .unwrap();
        assert_eq!((replaced.release.revision, replaced.created), (2, false));
        assert_eq!(
            block_on(store.read_content(&rid("r"))).unwrap().bytes,
            rules_release("r", 5)
        );
        assert_eq!(store.audit_events.lock().unwrap().len(), 2);
    }

    #[test]
    fn upload_rejects_invalid_mismatched_and_unknown_source_without_changes() {
        let store = MemoryKnowledge::default();
        assert!(matches!(
            store_error(block_on(store.upload(
                &ctx(),
                &rid("r"),
                b"{\"schema_version\":1}".to_vec(),
                None,
                None
            ))),
            StoreError::InvalidKnowledge(_)
        ));
        assert_eq!(
            store_error(block_on(store.upload(
                &ctx(),
                &rid("r"),
                rules_release("x", 4),
                None,
                None
            ))),
            StoreError::ReleaseIdMismatch
        );
        assert_eq!(
            store_error(block_on(store.upload(
                &ctx(),
                &rid("r"),
                rules_release("r", 4),
                None,
                Some(rid("nope"))
            ))),
            StoreError::MissingSource
        );
        assert!(block_on(store.list_releases()).unwrap().releases.is_empty());
        assert!(store.audit_events.lock().unwrap().is_empty());
    }

    #[test]
    fn replacement_drops_evidence_of_changed_fields_and_source_copy_carries_the_rest() {
        let store = MemoryKnowledge::default();
        block_on(store.upload(&ctx(), &rid("r"), rules_release("r", 4), None, None)).unwrap();
        block_on(store.submit(&ctx(), &rid("r"), 1)).unwrap();
        let confirmed = block_on(store.confirm(
            &ctx(),
            &rid("r"),
            2,
            vec![ConfirmSelection::Group(ConfirmGroup::Rules)],
            "session-3".to_string(),
        ))
        .unwrap();
        assert_eq!(confirmed.confirmed, 3);
        block_on(store.upload(
            &ctx(),
            &rid("t"),
            rules_release("t", 5),
            None,
            Some(rid("r")),
        ))
        .unwrap();
        let copied: Vec<String> = store
            .evidence_of(&rid("t"))
            .into_iter()
            .map(|e| e.field.field)
            .collect();
        assert_eq!(copied, vec!["four_weights", "turn_weights"]);
        let carried = &store.evidence_of(&rid("t"))[0];
        assert_eq!(carried.actor_id, "staff-1");
        assert_eq!(carried.review_ref, "session-3");
        block_on(store.reopen(&ctx(), &rid("r"), 2)).unwrap();
        block_on(store.upload(&ctx(), &rid("r"), rules_release("r", 3), Some(3), None)).unwrap();
        let kept: Vec<String> = store
            .evidence_of(&rid("r"))
            .into_iter()
            .map(|e| e.field.field)
            .collect();
        assert_eq!(kept, vec!["four_weights", "turn_weights"]);
    }

    #[test]
    fn review_states_and_deletion_follow_the_shared_planner() {
        let store = MemoryKnowledge::default();
        block_on(store.upload(&ctx(), &rid("r"), rules_release("r", 4), None, None)).unwrap();
        let submitted = block_on(store.submit(&ctx(), &rid("r"), 1)).unwrap();
        assert_eq!(
            (submitted.state, submitted.revision),
            (ReleaseState::InReview, 2)
        );
        assert_eq!(
            store_error(block_on(store.delete_draft(&ctx(), &rid("r"), 2))),
            StoreError::WrongState(ReleaseState::InReview)
        );
        block_on(store.reopen(&ctx(), &rid("r"), 2)).unwrap();
        block_on(store.delete_draft(&ctx(), &rid("r"), 3)).unwrap();
        assert_eq!(
            store_error(block_on(store.read_release(&rid("r")))),
            StoreError::MissingRelease
        );
        let events: Vec<String> = store
            .audit_events
            .lock()
            .unwrap()
            .iter()
            .map(|event| event.event_type.clone())
            .collect();
        assert_eq!(
            events,
            vec![
                "knowledge.release.upload",
                "knowledge.release.submit",
                "knowledge.release.reopen",
                "knowledge.release.delete"
            ]
        );
    }

    #[test]
    fn publish_needs_readiness_and_the_reviewed_active_pointer() {
        let store = MemoryKnowledge::default();
        block_on(store.upload(&ctx(), &rid("r"), launch("r", 7), None, None)).unwrap();
        block_on(store.submit(&ctx(), &rid("r"), 1)).unwrap();
        assert!(matches!(
            store_error(block_on(store.publish(
                &owner_ctx(),
                &rid("r"),
                2,
                Active::NONE
            ))),
            StoreError::NotReady(_)
        ));
        confirm_everything(&store, "r", 2);
        let first = block_on(store.publish(&owner_ctx(), &rid("r"), 2, Active::NONE)).unwrap();
        assert_eq!(first.generation, 1);
        ready(&store, "q");
        assert_eq!(
            store_error(block_on(store.publish(
                &owner_ctx(),
                &rid("q"),
                2,
                Active::NONE
            ))),
            StoreError::StaleActive {
                active: first.clone(),
                current_revision: 2
            }
        );
        let second = block_on(store.publish(&owner_ctx(), &rid("q"), 2, first.clone())).unwrap();
        assert_eq!(second.release_id, Some(rid("q")));
        let back = block_on(store.rollback(&owner_ctx(), &rid("r"), second.clone())).unwrap();
        assert_eq!(back.release_id, Some(rid("r")));
        assert_eq!(back.generation, 3);
        assert_eq!(block_on(store.list_releases()).unwrap().active, back);
    }

    #[test]
    fn a_simulated_outage_fails_one_write_and_changes_nothing() {
        let store = MemoryKnowledge::default();
        store.fail_next_write.store(true, Ordering::SeqCst);
        assert!(matches!(
            block_on(store.upload(&ctx(), &rid("r"), rules_release("r", 4), None, None)),
            Err(KnowledgeError::Infra(ref error)) if error.code == "SERVICE_UNAVAILABLE"
        ));
        assert!(block_on(store.list_releases()).unwrap().releases.is_empty());
        assert!(store.audit_events.lock().unwrap().is_empty());
        block_on(store.upload(&ctx(), &rid("r"), rules_release("r", 4), None, None)).unwrap();
    }

    #[test]
    fn memory_ports_share_one_audit_list_and_start_empty() {
        let memory = MemoryStore::new("pepper", "a2V5");
        let ports = memory.into_ports(Environment::Staging);
        assert_eq!(
            block_on(ports.knowledge.list_releases()).unwrap().active,
            Active::NONE
        );
        block_on(
            ports
                .knowledge
                .upload(&ctx(), &rid("r"), rules_release("r", 4), None, None),
        )
        .unwrap();
        assert_eq!(memory.audit_events.lock().unwrap().len(), 1);
        let page = block_on(ports.readings.list_readings(Default::default(), None)).unwrap();
        assert!(page.readings.is_empty());
        let missing = block_on(ports.readings.open_reading_trace(&ctx(), &"x".to_string()));
        assert_eq!(
            missing.unwrap_err().status,
            axum::http::StatusCode::NOT_FOUND
        );
    }
}
