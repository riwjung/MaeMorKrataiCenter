---
model: sonnet
effort: medium
reason: "Adds guarded review evidence, publication and rollback writes."
---

# Enforce release revisions and active generation

Read [00_OVERVIEW.md](00_OVERVIEW.md). Commands run from `backend/` unless specified.

## Harness

Replace `tools/knowledge-local/src/lib.rs`.

````rust
mod activation;
mod d1;
mod review;
mod storage;

pub use activation::Publication;
pub use review::Confirmation;
pub use storage::{
    Active, ImportOutcome, ReleaseState, Store, StoreError, StoredRelease, MAX_INPUT_BYTES,
};
````


Write `tools/knowledge-local/src/review.rs`.

````rust
use crate::{Store, StoreError};
use backend_engine_a::knowledge::{Evidence, FieldKey, ReleaseId};

pub struct Confirmation {
    pub actor_id: String,
    pub confirmed_at_unix_ms: i64,
    pub review_ref: String,
}

impl Store {
    pub fn submit(&self, _id: &ReleaseId, _revision: u64) -> Result<u64, StoreError> { Err(StoreError::Database) }
    pub fn reopen(&self, _id: &ReleaseId, _revision: u64) -> Result<u64, StoreError> { Err(StoreError::Database) }
    pub fn edit(&self, _id: &ReleaseId, _revision: u64, _input: &[u8]) -> Result<u64, StoreError> { Err(StoreError::Database) }
    pub fn confirm(&self, _id: &ReleaseId, _revision: u64, _fields: &[FieldKey], _confirmation: &Confirmation) -> Result<(), StoreError> { Err(StoreError::Database) }
    pub fn copy_draft(&self, _source: &ReleaseId, _input: &[u8]) -> Result<(), StoreError> { Err(StoreError::Database) }
    pub fn evidence(&self, _id: &ReleaseId) -> Result<Vec<Evidence>, StoreError> { Err(StoreError::Database) }
}
````


Write `tools/knowledge-local/src/activation.rs`.

````rust
use crate::{Active, Store, StoreError, StoredRelease};
use backend_engine_a::knowledge::ReleaseId;

pub struct Publication<'a> {
    _store: &'a Store,
}

impl Store {
    pub fn active(&self) -> Result<Active, StoreError> { Err(StoreError::Database) }
    pub fn load_published(&self, _id: &ReleaseId) -> Result<StoredRelease, StoreError> { Err(StoreError::Database) }
    pub fn load_active(&self) -> Result<(Active, Option<StoredRelease>), StoreError> { Err(StoreError::Database) }
    pub fn prepare_publication(&self, _id: &ReleaseId, _revision: u64, _expected: &Active) -> Result<Publication<'_>, StoreError> { Err(StoreError::Database) }
    pub fn rollback(&self, _target: &ReleaseId, _expected: &Active) -> Result<Active, StoreError> { Err(StoreError::Database) }
}

impl Publication<'_> {
    pub fn commit(self) -> Result<Active, StoreError> { Err(StoreError::Database) }
}
````


## Tests

Replace `tools/knowledge-local/tests/d1/main.rs`.

````rust
mod fixtures;
mod import;
mod workflow;

use knowledge_local::{ImportOutcome, Store};
use serde_json::{json, Value};
use std::fs::{self, DirBuilder};
use std::os::unix::fs::DirBuilderExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static NEXT_PATH: AtomicUsize = AtomicUsize::new(0);

struct State(PathBuf);

impl State {
    fn new() -> Self {
        let serial = NEXT_PATH.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "mmk-knowledge-test-{}-{nanos}-{serial}",
            std::process::id()
        ));
        DirBuilder::new().mode(0o700).create(&path).unwrap();
        Self(path)
    }

    fn open(&self) -> Store {
        Store::open(&self.0).unwrap()
    }

    fn load(&self, release: &Value) -> Store {
        let store = self.open();
        assert_eq!(
            store.import(&release.to_string().into_bytes()).unwrap(),
            ImportOutcome::Loaded
        );
        store
    }
}

impl Drop for State {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

fn minimal(id: &str) -> Value {
    json!({
        "schema_version": 1,
        "release_id": id,
        "cards": [{"card_key":"fixture","display_name":"Synthetic card"}],
        "base_rows": [{"card_key":"fixture","category":"work","score":5}]
    })
}
````


Write `tools/knowledge-local/tests/d1/fixtures.rs`.

````rust
use serde_json::{json, Value};

pub(super) fn launch(id: &str) -> Value {
    let catalog: Value = serde_json::from_str(include_str!("../../../../seed/cards.json")).unwrap();
    let cards: Vec<_> = catalog
        .as_array()
        .unwrap()
        .iter()
        .map(|card| json!({"card_key":card["id"], "display_name":"Synthetic card"}))
        .collect();
    assert_eq!(cards.len(), 78);
    let statuses = [
        "single",
        "crush",
        "talking",
        "complicated",
        "partnered",
        "ex_partner",
    ];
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
            let mut texts = vec![json!({"keyword":"K", "meaning":"M", "advice":"A"})];
            if category == "love" {
                texts = statuses
                    .iter()
                    .map(|status| json!({"status_key":status, "keyword":"K", "meaning":"M", "advice":"A"}))
                    .collect();
            }
            base_rows.push(
                json!({"card_key":card["card_key"], "category":category, "score":7, "texts":texts}),
            );
        }
    }
    let templates: Vec<_> = [
        "past",
        "present",
        "future",
        "amplify",
        "cap",
        "confirm",
        "turn_after",
    ]
    .iter()
    .map(|key| json!({"key":key, "text":"{card} — {meaning}[[ ({person_trait})]]"}))
    .collect();
    json!({
        "schema_version":1, "release_id":id,
        "cards":cards,
        "statuses":statuses.map(|status| json!({"status_key":status, "label":"Synthetic status"})),
        "contexts":contexts, "base_rows":base_rows, "templates":templates, "verdicts":verdicts,
        "rules":{
            "four_weights":{"numerators":{"past":1,"present":2,"future":3,"expansion":4},"denominator":10},
            "turn_weights":{"numerators":{"past":2,"present":3,"future":5},"denominator":10},
            "bounds":{"low":{"numerator":4,"denominator":1},"middle":{"numerator":11,"denominator":2},"high":{"numerator":7,"denominator":1}}
        }
    })
}
````


Write `tools/knowledge-local/tests/d1/workflow.rs`.

````rust
use super::{fixtures::launch, minimal, State};
use backend_engine_a::evaluation::{baseline, expand, Baseline, BaselineOutcome, FollowUpOutcome};
use backend_engine_a::knowledge::{publication_issues, DiagnosticCode, FieldKey, ReleaseId};
use backend_engine_a::knowledge::{ContextKey, ReadingContext};
use knowledge_local::{Active, Confirmation, ReleaseState, Store, StoreError};
use serde_json::{json, Value};

fn id(text: &str) -> ReleaseId {
    text.parse().unwrap()
}

fn confirm_as(at: i64) -> Confirmation {
    Confirmation {
        actor_id: "staff".into(),
        confirmed_at_unix_ms: at,
        review_ref: "synthetic-review".into(),
    }
}

fn submit_and_confirm(store: &Store, release: &ReleaseId, revision: u64) -> u64 {
    let review = store.submit(release, revision).unwrap();
    let snapshot = store.load(release).unwrap().snapshot;
    let needed = publication_issues(&snapshot, &[], false);
    assert!(needed
        .iter()
        .all(|issue| issue.code == DiagnosticCode::Unconfirmed));
    let keys: Vec<FieldKey> = needed
        .into_iter()
        .map(|issue| FieldKey {
            record: issue.record,
            field: issue.field,
        })
        .collect();
    store
        .confirm(release, review, &keys, &confirm_as(1))
        .unwrap();
    review
}

fn save(store: &Store, document: &Value) {
    assert_eq!(
        store.import(document.to_string().as_bytes()).unwrap(),
        knowledge_local::ImportOutcome::Loaded
    );
}

#[test]
#[ignore = "needs pinned wrangler and local D1; run with make test-d1-knowledge"]
fn review_lock_rejects_stale_confirmation_and_preserves_matching_evidence() {
    let state = State::new();
    let mut v = minimal("a");
    v["rules"] = json!({"four_weights":{"numerators":{"past":1,"present":2,"future":3,"expansion":4},"denominator":10}});
    let store = state.load(&v);
    let a = id("a");
    let score = FieldKey {
        record: "base_rows/fixture/work".into(),
        field: "score".into(),
    };
    let rule = FieldKey {
        record: "rules".into(),
        field: "four_weights".into(),
    };
    let review = store.submit(&a, 1).unwrap();
    assert!(matches!(
        store.edit(&a, review, v.to_string().as_bytes()),
        Err(StoreError::WrongState(ReleaseState::InReview))
    ));
    store
        .confirm(&a, review, &[score.clone(), rule.clone()], &confirm_as(10))
        .unwrap();
    let draft = store.reopen(&a, review).unwrap();
    v["rules"]["four_weights"]["numerators"] =
        json!({"past":2,"present":2,"future":2,"expansion":4});
    let edited = store.edit(&a, draft, v.to_string().as_bytes()).unwrap();
    let latest = store.submit(&a, edited).unwrap();
    assert!(
        matches!(store.confirm(&a, review, &[score.clone(), rule], &confirm_as(99)), Err(StoreError::StaleRevision { current }) if current == latest)
    );
    let evidence = store.evidence(&a).unwrap();
    assert_eq!(evidence.len(), 1);
    assert_eq!(evidence[0].field, score);
    assert_eq!(evidence[0].actor_id, "staff");
    assert_eq!(evidence[0].confirmed_at_unix_ms, 10);
    assert_eq!(evidence[0].review_ref, "synthetic-review");

    v["release_id"] = json!("copy");
    store.copy_draft(&a, v.to_string().as_bytes()).unwrap();
    let copy = store.load(&id("copy")).unwrap();
    assert_eq!(copy.state, ReleaseState::Draft);
    assert_eq!(store.evidence(&id("copy")).unwrap().len(), 1);
}

fn reading_base(snapshot: &backend_engine_a::knowledge::ReleaseSnapshot) -> Box<Baseline> {
    let context = ReadingContext {
        key: ContextKey {
            category: "love".parse().unwrap(),
            intent: "commitment".parse().unwrap(),
        },
        status: Some("single".parse().unwrap()),
    };
    let cards =
        ["the-fool", "the-magician", "the-high-priestess"].map(|card| card.parse().unwrap());
    let BaselineOutcome::Ready(result) = baseline(snapshot, &context, cards).unwrap() else {
        panic!("synthetic release is ready");
    };
    result
}

fn reading_follow(
    snapshot: &backend_engine_a::knowledge::ReleaseSnapshot,
    base: &Baseline,
) -> String {
    let FollowUpOutcome::Ready(result) =
        expand(snapshot, base, "the-emperor".parse().unwrap()).unwrap()
    else {
        panic!("synthetic release is ready");
    };
    assert_eq!(
        result.baseline.readings.each_ref().map(|row| &row.text),
        base.readings.each_ref().map(|row| &row.text)
    );
    result.expansion.text
}

#[test]
#[ignore = "needs pinned wrangler and local D1; run with make test-d1-knowledge"]
fn activation_guards_reviewed_content_and_generation_through_rollback() {
    let state = State::new();
    let a = id("a");
    let b = id("b");
    let store = state.load(&launch("a"));
    let empty = Active {
        release_id: None,
        generation: 0,
    };
    assert_eq!(store.load_active().unwrap().0, empty);
    let review = store.submit(&a, 1).unwrap();
    assert!(matches!(
        store.prepare_publication(&a, review, &empty),
        Err(StoreError::NotReady(_))
    ));
    assert_eq!(store.active().unwrap(), empty);
    let draft = store.reopen(&a, review).unwrap();
    let rev_a = submit_and_confirm(&store, &a, draft);
    let a_active = store
        .prepare_publication(&a, rev_a, &empty)
        .unwrap()
        .commit()
        .unwrap();
    assert_eq!(a_active.generation, 1);
    let card = "the-fool".parse().unwrap();
    assert_eq!(
        store.load_published(&a).unwrap().snapshot.card_name(&card),
        Some("Synthetic card")
    );
    assert!(matches!(
        store.edit(&a, rev_a, launch("a").to_string().as_bytes()),
        Err(StoreError::WrongState(ReleaseState::Published))
    ));

    let original = store.load_published(&a).unwrap().snapshot;
    let original_base = reading_base(&original);

    let mut second = launch("b");
    for row in second["cards"].as_array_mut().unwrap() {
        row["display_name"] = json!("Renamed card");
    }
    for row in second["statuses"].as_array_mut().unwrap() {
        row["label"] = json!("Renamed status");
    }
    second["statuses"]
        .as_array_mut()
        .unwrap()
        .push(json!({"status_key":"new","label":"New status"}));
    for row in second["base_rows"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .filter(|row| row["category"] == "love")
    {
        row["texts"]
            .as_array_mut()
            .unwrap()
            .push(json!({"status_key":"new","keyword":"K","meaning":"M","advice":"A"}));
    }
    assert_eq!(
        store
            .load_active()
            .unwrap()
            .1
            .unwrap()
            .snapshot
            .status_label(&"new".parse().unwrap()),
        None
    );
    save(&store, &second);
    let review = submit_and_confirm(&store, &b, 1);
    let ready = store.prepare_publication(&b, review, &a_active).unwrap();
    let draft_b = store.reopen(&b, review).unwrap();
    second["cards"][0]["display_name"] = json!("Changed again");
    let edited = store
        .edit(&b, draft_b, second.to_string().as_bytes())
        .unwrap();
    assert!(
        matches!(ready.commit(), Err(StoreError::StaleRevision { current }) if current == edited)
    );
    assert_eq!(store.active().unwrap(), a_active);
    let rev_b = submit_and_confirm(&store, &b, edited);
    let ready = store.prepare_publication(&b, rev_b, &a_active).unwrap();
    let field = FieldKey {
        record: "rules".into(),
        field: "four_weights".into(),
    };
    store.confirm(&b, rev_b, &[field], &confirm_as(11)).unwrap();
    assert!(matches!(ready.commit(), Err(StoreError::StaleEvidence)));
    assert_eq!(store.active().unwrap(), a_active);
    let b_active = store
        .prepare_publication(&b, rev_b, &a_active)
        .unwrap()
        .commit()
        .unwrap();
    let current = store.load_active().unwrap().1.unwrap();
    assert_eq!(
        current.snapshot.status_label(&"single".parse().unwrap()),
        Some("Renamed status")
    );
    assert_eq!(
        current.snapshot.status_label(&"new".parse().unwrap()),
        Some("New status")
    );
    assert!(
        matches!(store.rollback(&a, &a_active), Err(StoreError::StaleActive(value)) if value == b_active)
    );
    let current_base = reading_base(&current.snapshot);
    assert_ne!(
        current_base.readings[0].text,
        original_base.readings[0].text
    );
    let old = store.load_published(&a).unwrap().snapshot;
    assert_eq!(reading_follow(&old, &original_base), "Synthetic card — M");
    assert_eq!(old.status_label(&"new".parse().unwrap()), None);
    assert_eq!(
        old.status_label(&"single".parse().unwrap()),
        Some("Synthetic status")
    );
    assert_eq!(old.card_name(&card), Some("Synthetic card"));

    let again = store.rollback(&a, &b_active).unwrap();
    assert_eq!(again.release_id, a_active.release_id);
    assert_eq!(again.generation, 3);
    assert!(
        matches!(store.rollback(&b, &a_active), Err(StoreError::StaleActive(value)) if value == again)
    );
    assert_eq!(store.load_active().unwrap().0, again);
    let still_pinned = store.load_published(&b).unwrap().snapshot;
    assert_eq!(
        reading_follow(&still_pinned, &current_base),
        "Renamed card — M"
    );
}

#[test]
#[ignore = "needs pinned wrangler and local D1; run with make test-d1-knowledge"]
fn one_missing_score_confirmation_cannot_replace_the_active_release() {
    let state = State::new();
    let store = state.load(&launch("a"));
    let a = id("a");
    let revision = submit_and_confirm(&store, &a, 1);
    let previous = store.active().unwrap();
    let active_a = store
        .prepare_publication(&a, revision, &previous)
        .unwrap()
        .commit()
        .unwrap();
    let b = id("b");
    save(&store, &launch("b"));
    let review = store.submit(&b, 1).unwrap();
    let snapshot = store.load(&b).unwrap().snapshot;
    let mut unconfirmed = publication_issues(&snapshot, &[], true);
    let omit = unconfirmed
        .iter()
        .position(|item| item.record.starts_with("base_rows/") && item.field == "score")
        .unwrap();
    let missing = unconfirmed.remove(omit);
    let fields: Vec<_> = unconfirmed
        .into_iter()
        .map(|item| FieldKey {
            record: item.record,
            field: item.field,
        })
        .collect();
    store.confirm(&b, review, &fields, &confirm_as(1)).unwrap();
    assert!(
        matches!(store.prepare_publication(&b, review, &active_a), Err(StoreError::NotReady(issues)) if issues == vec![missing])
    );
    assert_eq!(store.active().unwrap(), active_a);
}

#[test]
#[ignore = "needs pinned wrangler and local D1; run with make test-d1-knowledge"]
fn initialized_storage_with_no_import_has_no_active_release() {
    let state = State::new();
    let store = state.open();
    store.initialize().unwrap();
    assert_eq!(
        store.active().unwrap(),
        Active {
            release_id: None,
            generation: 0
        }
    );
    assert!(store.load_active().unwrap().1.is_none());
}
````


## Red

Run `cargo test --locked -p knowledge-local --test d1 -- workflow --ignored --test-threads=1`. All four workflow tests fail when the stubs return a database error after import.

## Implementation

Replace `tools/knowledge-local/src/review.rs`.

````rust
use crate::d1::{blob, text, Row};
use crate::storage::{
    append_chunks, chunk_query, decode_release, digest_column, get_header, get_text, header_query,
    validate, Header,
};
use crate::{ReleaseState, Store, StoreError};
use backend_engine_a::knowledge::{Evidence, FieldKey, ReleaseId, ReleaseSnapshot};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::fmt::Write as _;

const MAX_SAFE_INTEGER: i64 = 9_007_199_254_740_991;

pub struct Confirmation {
    pub actor_id: String,
    pub confirmed_at_unix_ms: i64,
    pub review_ref: String,
}

pub(crate) struct ReviewData {
    pub header: Header,
    pub snapshot: ReleaseSnapshot,
    pub evidence: Vec<Evidence>,
}

impl Store {
    pub fn submit(&self, id: &ReleaseId, revision: u64) -> Result<u64, StoreError> {
        self.transition(id, revision, ReleaseState::Draft, "in_review")
    }

    pub fn reopen(&self, id: &ReleaseId, revision: u64) -> Result<u64, StoreError> {
        self.transition(id, revision, ReleaseState::InReview, "draft")
    }

    fn transition(
        &self,
        id: &ReleaseId,
        revision: u64,
        old_state: ReleaseState,
        new_state: &str,
    ) -> Result<u64, StoreError> {
        let staged = self.header(id)?;
        check(&staged, revision, old_state)?;
        let id_sql = text(id.as_str());
        let changes = format!(
            "UPDATE knowledge_releases SET state = '{new_state}', revision = revision + 1 WHERE release_id = {id_sql};"
        );
        self.apply_release(id, &staged, &changes)?;
        Ok(revision + 1)
    }

    pub fn edit(&self, id: &ReleaseId, revision: u64, input: &[u8]) -> Result<u64, StoreError> {
        let new_snapshot = validate(input)?;
        if new_snapshot.id() != id {
            return Err(StoreError::ReleaseIdMismatch);
        }
        let staged = self.review_data(id)?;
        check(&staged.header, revision, ReleaseState::Draft)?;
        let id_sql = text(id.as_str());
        let mut changes = format!("DELETE FROM knowledge_chunks WHERE release_id = {id_sql};\n");
        append_chunks(&mut changes, &id_sql, input);
        for item in &staged.evidence {
            if new_snapshot.field_digest(&item.field) != Some(item.value_digest) {
                let record = text(&item.field.record);
                let field = text(&item.field.field);
                writeln!(changes,
                    "DELETE FROM knowledge_evidence WHERE release_id = {id_sql} AND record = {record} AND field = {field};"
                ).expect("write to String");
            }
        }
        let size = input.len();
        let digest = blob(&Sha256::digest(input));
        writeln!(changes,
            "UPDATE knowledge_releases SET revision = revision + 1, evidence_generation = evidence_generation + 1, payload_bytes = {size}, payload_digest = {digest} WHERE release_id = {id_sql};"
        ).expect("write to String");
        self.apply_release(id, &staged.header, &changes)?;
        Ok(revision + 1)
    }

    pub fn confirm(
        &self,
        id: &ReleaseId,
        revision: u64,
        fields: &[FieldKey],
        confirmation: &Confirmation,
    ) -> Result<(), StoreError> {
        if fields.is_empty() || !valid_provenance(confirmation) {
            return Err(StoreError::InvalidConfirmation);
        }
        let sets = self
            .db
            .run(&format!("{} {}", header_query(id), chunk_query(id)))?;
        let (header, snapshot) = decode_release(id, &sets)?;
        check(&header, revision, ReleaseState::InReview)?;
        let id_sql = text(id.as_str());
        let mut seen = BTreeSet::new();
        let mut sql = String::new();
        for field in fields {
            if !seen.insert((&field.record, &field.field)) {
                return Err(StoreError::InvalidConfirmation);
            }
            let value_digest = snapshot
                .field_digest(field)
                .ok_or(StoreError::UnconfirmableField)?;
            append_evidence(
                &mut sql,
                &id_sql,
                &Evidence {
                    field: field.clone(),
                    value_digest,
                    actor_id: confirmation.actor_id.clone(),
                    confirmed_at_unix_ms: confirmation.confirmed_at_unix_ms,
                    review_ref: confirmation.review_ref.clone(),
                },
            );
        }
        writeln!(sql,
            "UPDATE knowledge_releases SET evidence_generation = evidence_generation + 1 WHERE release_id = {id_sql};"
        ).expect("write to String");
        let digest = blob(&header.digest);
        let condition = format!("EXISTS (SELECT 1 FROM knowledge_releases WHERE release_id = {id_sql} AND revision = {revision} AND state = 'in_review' AND payload_digest = {digest})");
        if self.db.run(&guarded(&condition, &sql)).is_err() {
            check(&self.header(id)?, revision, ReleaseState::InReview)?;
            return Err(StoreError::Database);
        }
        Ok(())
    }

    pub fn copy_draft(&self, source: &ReleaseId, input: &[u8]) -> Result<(), StoreError> {
        let target = validate(input)?;
        let staged = self.review_data(source)?;
        let target_id = text(target.id().as_str());
        let mut copied = String::new();
        for evidence in staged.evidence {
            if staged.snapshot.field_digest(&evidence.field) == Some(evidence.value_digest)
                && target.field_digest(&evidence.field) == Some(evidence.value_digest)
            {
                append_evidence(&mut copied, &target_id, &evidence);
            }
        }
        if !copied.is_empty() {
            writeln!(copied, "UPDATE knowledge_releases SET evidence_generation = 1 WHERE release_id = {target_id};")
                .expect("write to String");
        }
        let predicate = release_matches(source, &staged.header);
        self.insert(input, &target, &guarded(&predicate, &copied))
    }

    pub fn evidence(&self, id: &ReleaseId) -> Result<Vec<Evidence>, StoreError> {
        Ok(self.review_data(id)?.evidence)
    }

    pub(crate) fn header(&self, id: &ReleaseId) -> Result<Header, StoreError> {
        get_header(&self.db.run(&header_query(id))?)
    }

    pub(crate) fn review_data(&self, id: &ReleaseId) -> Result<ReviewData, StoreError> {
        let id_sql = text(id.as_str());
        let sql = format!(
            "{} {} SELECT record, field, hex(value_digest) AS digest, actor_id, confirmed_at_unix_ms, review_ref FROM knowledge_evidence WHERE release_id = {id_sql} ORDER BY record, field;",
            header_query(id), chunk_query(id)
        );
        let sets = self.db.run(&sql)?;
        let (header, snapshot) = decode_release(id, &sets)?;
        let evidence = sets
            .get(2)
            .ok_or(StoreError::Corrupt)?
            .iter()
            .map(parse_evidence)
            .collect::<Result<Vec<_>, _>>()?;
        Ok(ReviewData {
            header,
            snapshot,
            evidence,
        })
    }

    fn apply_release(
        &self,
        id: &ReleaseId,
        header: &Header,
        changes: &str,
    ) -> Result<(), StoreError> {
        if self
            .db
            .run(&guarded(&release_matches(id, header), changes))
            .is_err()
        {
            let current = self.header(id)?;
            check(&current, header.revision, header.state)?;
            if current.evidence_generation != header.evidence_generation {
                return Err(StoreError::StaleEvidence);
            }
            return Err(StoreError::Database);
        }
        Ok(())
    }
}

pub(crate) fn check(header: &Header, revision: u64, state: ReleaseState) -> Result<(), StoreError> {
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

pub(crate) fn release_matches(id: &ReleaseId, header: &Header) -> String {
    let id = text(id.as_str());
    let state = match header.state {
        ReleaseState::Draft => "draft",
        ReleaseState::InReview => "in_review",
        ReleaseState::Published => "published",
    };
    let revision = header.revision;
    let evidence = header.evidence_generation;
    let digest = blob(&header.digest);
    format!("EXISTS (SELECT 1 FROM knowledge_releases WHERE release_id = {id} AND state = '{state}' AND revision = {revision} AND evidence_generation = {evidence} AND payload_digest = {digest})")
}

pub(crate) fn guarded(predicate: &str, changes: &str) -> String {
    format!("INSERT INTO knowledge_write_guard VALUES (1, ({predicate}));\n{changes}\nDELETE FROM knowledge_write_guard WHERE singleton = 1;")
}

fn valid_provenance(staff: &Confirmation) -> bool {
    [staff.actor_id.as_str(), staff.review_ref.as_str()]
        .into_iter()
        .all(|value| {
            !value.trim().is_empty() && value.len() <= 128 && !value.chars().any(char::is_control)
        })
        && (1..=MAX_SAFE_INTEGER).contains(&staff.confirmed_at_unix_ms)
}

fn append_evidence(sql: &mut String, id: &str, evidence: &Evidence) {
    let record = text(&evidence.field.record);
    let field = text(&evidence.field.field);
    let digest = blob(&evidence.value_digest);
    let actor = text(&evidence.actor_id);
    let at = evidence.confirmed_at_unix_ms;
    let reference = text(&evidence.review_ref);
    writeln!(sql,
        "INSERT INTO knowledge_evidence VALUES ({id}, {record}, {field}, {digest}, {actor}, {at}, {reference}) ON CONFLICT(release_id, record, field) DO UPDATE SET value_digest = excluded.value_digest, actor_id = excluded.actor_id, confirmed_at_unix_ms = excluded.confirmed_at_unix_ms, review_ref = excluded.review_ref;"
    ).expect("write to String");
}

fn parse_evidence(row: &Row) -> Result<Evidence, StoreError> {
    Ok(Evidence {
        field: FieldKey {
            record: get_text(row, "record")?.to_owned(),
            field: get_text(row, "field")?.to_owned(),
        },
        value_digest: digest_column(row, "digest")?,
        actor_id: get_text(row, "actor_id")?.to_owned(),
        confirmed_at_unix_ms: row
            .get("confirmed_at_unix_ms")
            .and_then(serde_json::Value::as_i64)
            .ok_or(StoreError::Corrupt)?,
        review_ref: get_text(row, "review_ref")?.to_owned(),
    })
}
````


Replace `tools/knowledge-local/src/activation.rs`.

````rust
use crate::d1::{text, Row};
use crate::review::{check, guarded, release_matches};
use crate::storage::{get_num, get_text, Header};
use crate::{Active, ReleaseState, Store, StoreError, StoredRelease};
use backend_engine_a::knowledge::{publication_issues, ReleaseId};

const ACTIVE_QUERY: &str = "SELECT a.release_id, a.generation, r.state FROM knowledge_active a JOIN knowledge_releases r ON r.release_id = a.release_id WHERE a.singleton = 1;";

pub struct Publication<'db> {
    store: &'db Store,
    id: ReleaseId,
    active: Active,
    header: Header,
}

impl Store {
    pub fn active(&self) -> Result<Active, StoreError> {
        let sets = self.db.run(ACTIVE_QUERY)?;
        active_from_rows(sets.first().ok_or(StoreError::Corrupt)?)
    }

    pub fn load_published(&self, id: &ReleaseId) -> Result<StoredRelease, StoreError> {
        let stored = self.load(id)?;
        if stored.state != ReleaseState::Published {
            return Err(StoreError::WrongState(stored.state));
        }
        Ok(stored)
    }

    pub fn load_active(&self) -> Result<(Active, Option<StoredRelease>), StoreError> {
        let active = self.active()?;
        let release = active
            .release_id
            .as_ref()
            .map(|id| self.load_published(id))
            .transpose()?;
        Ok((active, release))
    }

    pub fn prepare_publication(
        &self,
        id: &ReleaseId,
        revision: u64,
        expected: &Active,
    ) -> Result<Publication<'_>, StoreError> {
        self.check_active(expected)?;
        let staged = self.review_data(id)?;
        check(&staged.header, revision, ReleaseState::InReview)?;
        let issues =
            publication_issues(&staged.snapshot, &staged.evidence, expected.generation == 0);
        if !issues.is_empty() {
            return Err(StoreError::NotReady(issues));
        }
        Ok(Publication {
            store: self,
            id: id.clone(),
            active: expected.clone(),
            header: staged.header,
        })
    }

    pub fn rollback(&self, target: &ReleaseId, expected: &Active) -> Result<Active, StoreError> {
        self.check_active(expected)?;
        let header = self.header(target)?;
        check(&header, header.revision, ReleaseState::Published)?;
        self.switch(target, &header, expected, "")
    }

    fn check_active(&self, expected: &Active) -> Result<(), StoreError> {
        let current = self.active()?;
        if &current != expected {
            return Err(StoreError::StaleActive(current));
        }
        Ok(())
    }

    fn switch(
        &self,
        id: &ReleaseId,
        header: &Header,
        expected: &Active,
        before_switch: &str,
    ) -> Result<Active, StoreError> {
        let target = text(id.as_str());
        let generation = expected.generation + 1;
        let current = match &expected.release_id {
            Some(id) => {
                let id = text(id.as_str());
                let generation = expected.generation;
                format!("EXISTS (SELECT 1 FROM knowledge_active WHERE singleton = 1 AND release_id = {id} AND generation = {generation})")
            }
            None => "NOT EXISTS (SELECT 1 FROM knowledge_active WHERE singleton = 1)".to_owned(),
        };
        let predicate = format!("({current}) AND {}", release_matches(id, header));
        let changes = format!(
            "{before_switch}\nINSERT INTO knowledge_active VALUES (1, {target}, {generation}) ON CONFLICT(singleton) DO UPDATE SET release_id = excluded.release_id, generation = excluded.generation;"
        );
        if self.db.run(&guarded(&predicate, &changes)).is_err() {
            self.check_active(expected)?;
            let current = self.header(id)?;
            check(&current, header.revision, header.state)?;
            if current.evidence_generation != header.evidence_generation {
                return Err(StoreError::StaleEvidence);
            }
            return Err(StoreError::Database);
        }
        Ok(Active {
            release_id: Some(id.clone()),
            generation,
        })
    }
}

impl Publication<'_> {
    pub fn commit(self) -> Result<Active, StoreError> {
        let id = text(self.id.as_str());
        let mark_published =
            format!("UPDATE knowledge_releases SET state = 'published' WHERE release_id = {id};");
        self.store
            .switch(&self.id, &self.header, &self.active, &mark_published)
    }
}

fn active_from_rows(rows: &[Row]) -> Result<Active, StoreError> {
    let Some(row) = rows.first() else {
        return Ok(Active {
            release_id: None,
            generation: 0,
        });
    };
    if get_text(row, "state")? != "published" {
        return Err(StoreError::Corrupt);
    }
    let release_id = get_text(row, "release_id")?
        .parse()
        .map_err(|_| StoreError::Corrupt)?;
    Ok(Active {
        release_id: Some(release_id),
        generation: get_num(row, "generation")?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::{self, DirBuilder};
    use std::os::unix::fs::DirBuilderExt;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    #[ignore = "needs pinned wrangler and local D1; run with make test-d1-knowledge"]
    fn activation_failure_rolls_back_publication_state_and_pointer() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "knowledge-activation-{}-{stamp}",
            std::process::id()
        ));
        DirBuilder::new().mode(0o700).create(&path).unwrap();
        struct Cleanup(std::path::PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }
        let scratch = Cleanup(path);
        let store = Store::open(&scratch.0).unwrap();
        store
            .import(br#"{"schema_version":1,"release_id":"a"}"#)
            .unwrap();
        store
            .import(br#"{"schema_version":1,"release_id":"b"}"#)
            .unwrap();
        store.db.run("UPDATE knowledge_releases SET state = 'published' WHERE release_id = 'a'; INSERT INTO knowledge_active VALUES (1, 'a', 1); UPDATE knowledge_releases SET state = 'in_review' WHERE release_id = 'b'; CREATE TRIGGER fail_switch BEFORE UPDATE ON knowledge_active BEGIN SELECT RAISE(ABORT, 'synthetic'); END;").unwrap();
        let active = store.active().unwrap();
        let target: ReleaseId = "b".parse().unwrap();
        let pending = Publication {
            store: &store,
            id: target.clone(),
            active: active.clone(),
            header: store.header(&target).unwrap(),
        };
        assert!(matches!(pending.commit(), Err(StoreError::Database)));
        assert_eq!(store.active().unwrap(), active);
        assert_eq!(store.load(&target).unwrap().state, ReleaseState::InReview);
    }

    #[test]
    #[ignore = "needs pinned wrangler and local D1; run with make test-d1-knowledge"]
    fn release_metadata_survives_live_rename_delete_and_rollback() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path =
            std::env::temp_dir().join(format!("knowledge-snapshot-{}-{stamp}", std::process::id()));
        DirBuilder::new().mode(0o700).create(&path).unwrap();
        struct Cleanup(std::path::PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }
        let scratch = Cleanup(path);
        let store = Store::open(&scratch.0).unwrap();
        store
            .db
            .run(include_str!("../../../migrations/0002_master_data.sql"))
            .unwrap();
        store.db.run("INSERT INTO cards VALUES ('fixture','Old card','K',NULL,1); INSERT INTO love_statuses VALUES ('fixture','Daily','Old status',1,1);").unwrap();
        store.import(br#"{"schema_version":1,"release_id":"a","cards":[{"card_key":"fixture","display_name":"Old card"}],"statuses":[{"status_key":"fixture","label":"Old status"}]}"#).unwrap();
        store.db.run("UPDATE cards SET name='New card' WHERE id='fixture'; UPDATE love_statuses SET reading_label='New status' WHERE key='fixture';").unwrap();
        store.import(br#"{"schema_version":1,"release_id":"b","cards":[{"card_key":"fixture","display_name":"New card"}],"statuses":[{"status_key":"fixture","label":"New status"}]}"#).unwrap();
        // Fixture publication metadata lets this test isolate the physical FK and rollback behavior.
        // The workflow integration tests exercise the real readiness check.
        store.db.run("UPDATE knowledge_releases SET state = 'published'; INSERT INTO knowledge_active VALUES (1,'b',1); DELETE FROM cards WHERE id='fixture'; DELETE FROM love_statuses WHERE key='fixture';").unwrap();
        let active = store.active().unwrap();
        let a: ReleaseId = "a".parse().unwrap();
        let b: ReleaseId = "b".parse().unwrap();
        let card = "fixture".parse().unwrap();
        let status = "fixture".parse().unwrap();
        let newer = store.load_published(&b).unwrap().snapshot;
        assert_eq!(newer.card_name(&card), Some("New card"));
        assert_eq!(newer.status_label(&status), Some("New status"));
        store.rollback(&a, &active).unwrap();
        let older = store.load_active().unwrap().1.unwrap().snapshot;
        assert_eq!(older.id(), &a);
        assert_eq!(older.card_name(&card), Some("Old card"));
        assert_eq!(older.status_label(&status), Some("Old status"));
    }
}
````


## Green

Run `cargo test --locked -p knowledge-local --test d1 -- workflow --ignored --test-threads=1`. All four workflow tests pass. Run `cargo test --locked -p knowledge-local --lib -- --ignored --test-threads=1`. Four tests pass, covering the migration, interrupted import, failed activation and pinned snapshots.

Confirmation and publication compare the reviewed data at write time. The active-generation check detects an old request after A to B to A.


## Checks

Run `cargo fmt --all -- --check`, `cargo clippy --locked -p knowledge-local --all-targets -- -D warnings` and `cargo test --locked -p knowledge-local`. All exit 0.

