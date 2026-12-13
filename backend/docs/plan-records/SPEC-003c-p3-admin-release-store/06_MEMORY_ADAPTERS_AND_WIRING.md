---
model: sonnet
effort: medium
reason: "Exact code for the in-memory knowledge adapter, the readings placeholder and the AppPorts wiring; host tests supplied."
---

# Task 06: Memory adapter, readings placeholder and `AppPorts` wiring

- **Executor / Coder Rule**:
  1. ALWAYS read [00_OVERVIEW.md](./00_OVERVIEW.md) first before starting execution.
  2. Execute ONLY this single task. When done and verified, terminate so a fresh Executor / Coder agent handles the next task.
  3. Apply exact code below without assumption or improvisation. Order: harness, tests, red, implementation, green, standards check.

Paths are relative to `backend/`; lean environment from task 01.

The memory adapter serves the host route tests of plan p4. Every precondition goes through the same shared planners the SQL store uses (their statements are discarded) and readiness through the same `publication_report`; this adapter only applies the effects to maps. Task 07 checks it against the SQL store on local D1.

## 1. Action Items
- [ ] Create `admin/src/adapters/memory_knowledge.rs`, `admin/src/adapters/readings_stub.rs`; edit `admin/src/adapters/mod.rs`
- [ ] Edit `admin/src/ports.rs`, `admin/src/adapters/memory.rs`, `admin/src/adapters/worker_env.rs`
- [ ] Edit `admin/src/knowledge/test_support.rs` (complete release fixture)
- [ ] Red, implement, green, standards check

## 2. Harness

### Edit: `admin/src/knowledge/test_support.rs`

Append:

```rust
/// A complete synthetic release (78 cards, every category, rules and templates), the shape
/// of the knowledge-local fixture. `first_score` is the score of the first base row.
pub fn launch(id: &str, first_score: u8) -> Vec<u8> {
    use serde_json::{json, Value};
    const STATUSES: [&str; 6] = [
        "single",
        "crush",
        "talking",
        "complicated",
        "partnered",
        "ex_partner",
    ];
    let catalog: Value =
        serde_json::from_str(include_str!("../../../seed/cards.json")).expect("seed cards");
    let cards: Vec<Value> = catalog
        .as_array()
        .expect("card list")
        .iter()
        .map(|card| json!({"card_key":card["id"], "display_name":"Synthetic card"}))
        .collect();
    let mut contexts = Vec::new();
    let mut verdicts = Vec::new();
    let mut base_rows = Vec::new();
    for (category, intents) in [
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
        for intent in intents {
            contexts.push(json!({"category":category, "intent":intent, "mode":"verdict"}));
            for level in 1..=4 {
                verdicts.push(json!({"category":category, "intent":intent, "level":level, "text":"Synthetic verdict"}));
            }
        }
        for card in &cards {
            let texts: Vec<Value> = if category == "love" {
                STATUSES
                    .iter()
                    .map(|status| json!({"status_key":status, "keyword":"K", "meaning":"M", "advice":"A"}))
                    .collect()
            } else {
                vec![json!({"keyword":"K", "meaning":"M", "advice":"A"})]
            };
            let score = if base_rows.is_empty() { first_score } else { 7 };
            base_rows.push(json!({"card_key":card["card_key"], "category":category, "score":score, "texts":texts}));
        }
    }
    let templates: Vec<Value> = ["past", "present", "future", "amplify", "cap", "confirm", "turn_after"]
        .iter()
        .map(|key| json!({"key":key, "text":"{card} - {meaning}[[ ({person_trait})]]"}))
        .collect();
    let rules: Value = serde_json::from_str(RULES).expect("rules");
    json!({
        "schema_version":1, "release_id":id, "cards":cards,
        "statuses":STATUSES.map(|status| json!({"status_key":status, "label":"Synthetic status"})),
        "contexts":contexts, "base_rows":base_rows, "templates":templates, "verdicts":verdicts,
        "rules":rules
    })
    .to_string()
    .into_bytes()
}
```

## 3. Tests

### Host tests: test module of `admin/src/adapters/memory_knowledge.rs` (full file in section 5)

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapters::memory::MemoryStore;
    use crate::config::Environment;
    use crate::knowledge::store::ReadingAdminStore;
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
        block_on(store.confirm(&ctx(), &rid(id), revision, selections, "session-3".to_string()))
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
        block_on(store.upload(&ctx(), &rid("t"), rules_release("t", 5), None, Some(rid("r"))))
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
        assert_eq!((submitted.state, submitted.revision), (ReleaseState::InReview, 2));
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
            store_error(block_on(store.publish(&owner_ctx(), &rid("r"), 2, Active::NONE))),
            StoreError::NotReady(_)
        ));
        confirm_everything(&store, "r", 2);
        let first = block_on(store.publish(&owner_ctx(), &rid("r"), 2, Active::NONE)).unwrap();
        assert_eq!(first.generation, 1);
        ready(&store, "q");
        assert_eq!(
            store_error(block_on(store.publish(&owner_ctx(), &rid("q"), 2, Active::NONE))),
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
        assert_eq!(block_on(ports.knowledge.list_releases()).unwrap().active, Active::NONE);
        block_on(ports.knowledge.upload(&ctx(), &rid("r"), rules_release("r", 4), None, None))
            .unwrap();
        assert_eq!(memory.audit_events.lock().unwrap().len(), 1);
        let page = block_on(ports.readings.list_readings(Default::default(), None)).unwrap();
        assert!(page.readings.is_empty());
        let missing = block_on(ports.readings.open_reading_trace(&ctx(), &"x".to_string()));
        assert_eq!(missing.unwrap_err().status, axum::http::StatusCode::NOT_FOUND);
    }
}
```

## 4. Red

```bash
cargo test -p backend-admin --lib adapters::memory_knowledge
```

Expected: FAIL to compile (`file not found for module `memory_knowledge``, then missing `MemoryKnowledge`, `knowledge` and `readings` fields of `AppPorts`).

## 5. Implementation

### Edit: `admin/src/adapters/mod.rs`

Replace the whole file with:

```rust
pub mod d1_knowledge;
pub mod d1_master_data;
pub mod memory;
pub mod memory_knowledge;
pub mod memory_master_data;
pub mod readings_stub;
pub mod worker_env;
```

### File: `admin/src/adapters/readings_stub.rs`

```rust
//! Placeholder `ReadingAdminStore` until plan SPEC-003c-p5 adds the reading adapters: no
//! readings, every trace is the uniform `404`, nothing is audited. p5 replaces both
//! wirings (`memory.rs`, `worker_env.rs`) and deletes this file.

use crate::error::AppError;
use crate::knowledge::reading_model::{Cursor, ReadingFilter, ReadingId, ReadingPage, ReadingTrace};
use crate::knowledge::store::ReadingAdminStore;
use crate::master_data::write::WriteCtx;
use async_trait::async_trait;

#[derive(Debug, Default)]
pub struct EmptyReadings;

#[async_trait]
impl ReadingAdminStore for EmptyReadings {
    async fn list_readings(
        &self,
        _filter: ReadingFilter,
        _cursor: Option<Cursor>,
    ) -> Result<ReadingPage, AppError> {
        Ok(ReadingPage::default())
    }

    async fn open_reading_trace(
        &self,
        _ctx: &WriteCtx,
        _id: &ReadingId,
    ) -> Result<ReadingTrace, AppError> {
        Err(AppError::not_found("Reading not found."))
    }
}
```

### File: `admin/src/adapters/memory_knowledge.rs`

```rust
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
        self.record(&Audit::new(&actor(ctx), EVENT_ROLLBACK, id, Some(resulting)))?;
        Ok(next)
    }
}

// The test module from section 3 follows here, unchanged.
```

Append the test module from section 3 at the end, replacing the comment line. The tests reach `store.audit_events` directly (same module).

### Edit: `admin/src/ports.rs`

1. Replace

```rust
use crate::error::AppError;
use crate::master_data::store::MasterDataStore;
```

with

```rust
use crate::error::AppError;
use crate::knowledge::store::{KnowledgeAdminStore, ReadingAdminStore};
use crate::master_data::store::MasterDataStore;
```

2. Replace

```rust
    pub master_data: Arc<dyn MasterDataStore>,
}
```

with

```rust
    pub master_data: Arc<dyn MasterDataStore>,
    pub knowledge: Arc<dyn KnowledgeAdminStore>,
    pub readings: Arc<dyn ReadingAdminStore>,
}
```

### Edit: `admin/src/adapters/memory.rs`

1. Replace `use crate::adapters::memory_master_data::MemoryMasterData;` with:

```rust
use crate::adapters::memory_knowledge::MemoryKnowledge;
use crate::adapters::memory_master_data::MemoryMasterData;
use crate::adapters::readings_stub::EmptyReadings;
```

2. In `pub struct MemoryStore`, replace

```rust
    pub master_data: Arc<MemoryMasterData>,
```

with

```rust
    pub master_data: Arc<MemoryMasterData>,
    /// Shares `audit_events`, like `master_data`.
    pub knowledge: Arc<MemoryKnowledge>,
    pub readings: Arc<EmptyReadings>,
```

3. In `MemoryStore::new`, replace

```rust
            master_data: Arc::new(MemoryMasterData::seeded_with_audit(Arc::clone(
                &audit_events,
            ))),
```

with

```rust
            master_data: Arc::new(MemoryMasterData::seeded_with_audit(Arc::clone(
                &audit_events,
            ))),
            knowledge: Arc::new(MemoryKnowledge::new(Arc::clone(&audit_events))),
```

(`readings` takes its `Default` through `..Default::default()`.)

4. In `into_ports`, replace

```rust
            master_data: self.master_data.clone(),
        }
```

with

```rust
            master_data: self.master_data.clone(),
            knowledge: self.knowledge.clone(),
            readings: self.readings.clone(),
        }
```

### Edit: `admin/src/adapters/worker_env.rs`

1. Replace `use crate::adapters::d1_master_data::D1MasterData;` with:

```rust
use crate::adapters::d1_knowledge::D1KnowledgeSql;
use crate::adapters::d1_master_data::D1MasterData;
use crate::adapters::readings_stub::EmptyReadings;
use crate::knowledge::sql_store::SqlKnowledgeStore;
use crate::knowledge::store::{KnowledgeAdminStore, ReadingAdminStore};
```

2. In `into_ports`, replace

```rust
        let master_data: Arc<dyn MasterDataStore> = Arc::new(D1MasterData::new(self.db()?));
```

with

```rust
        let master_data: Arc<dyn MasterDataStore> = Arc::new(D1MasterData::new(self.db()?));
        let knowledge: Arc<dyn KnowledgeAdminStore> =
            Arc::new(SqlKnowledgeStore::new(D1KnowledgeSql::new(self.db()?)));
        let readings: Arc<dyn ReadingAdminStore> = Arc::new(EmptyReadings);
```

and replace

```rust
            master_data,
        })
```

with

```rust
            master_data,
            knowledge,
            readings,
        })
```

## 6. Green + Standards Check

```bash
cargo test -p backend-admin --lib adapters::memory_knowledge
cargo test -p backend-admin --locked
cargo fmt --all --check
cargo clippy -p backend-admin --all-targets --locked -- -D warnings
cargo clippy -p backend-admin --target wasm32-unknown-unknown --locked -- -D warnings
make check
```

Expected: `7 passed` for the module; the whole `backend-admin` test suite stays green (no existing test constructs `AppPorts` by struct literal); fmt, clippy and `make check` clean.
