---
model: sonnet
effort: medium
reason: "Guard the first draw against proof, expiry, catalog and release changes."
---

# Issue screening authority and commit or replay the baseline

Read [00_OVERVIEW.md](00_OVERVIEW.md) first. Run from `backend/` after Task 03. Follow its [patch instructions](00_OVERVIEW.md#applying-patches).

## Harness

Add the injected test clock and deterministic entropy fixture before the test module. Local D1 holds the real guarded state. All test instants are UTC epoch seconds.

```diff
diff --git a/client/tests/d1_readings_store/support.rs b/client/tests/d1_readings_store/support.rs
index f191d76..3c0f37a 100644
--- a/client/tests/d1_readings_store/support.rs
+++ b/client/tests/d1_readings_store/support.rs
@@ -120,3 +120,34 @@ pub(super) fn seed_release(db: &D1Local, id: &str, state: &str, payload: &[u8])
     db.exec_file(&path).unwrap();
     std::fs::remove_file(path).unwrap();
 }
+
+pub(super) struct TestClock(pub(super) std::sync::atomic::AtomicU64);
+
+impl backend_client::ports::Clock for TestClock {
+    fn now_secs(&self) -> u64 {
+        self.0.load(Ordering::SeqCst)
+    }
+}
+
+impl TestClock {
+    pub(super) fn set(&self, value: u64) {
+        self.0.store(value, Ordering::SeqCst);
+    }
+}
+
+pub(super) struct TestEntropy(AtomicUsize);
+
+impl TestEntropy {
+    pub(super) fn new() -> Self {
+        Self(AtomicUsize::new(1))
+    }
+}
+
+impl backend_client::readings::store::ReadingEntropy for TestEntropy {
+    fn fill(&self, bytes: &mut [u8]) -> Result<(), StoreError> {
+        let nonce = self.0.fetch_add(1, Ordering::SeqCst).to_le_bytes();
+        bytes.fill(0);
+        bytes[..nonce.len()].copy_from_slice(&nonce);
+        Ok(())
+    }
+}
```

## Tests

```diff
diff --git a/client/tests/d1_readings_store.rs b/client/tests/d1_readings_store.rs
index 268a007..e99603c 100644
--- a/client/tests/d1_readings_store.rs
+++ b/client/tests/d1_readings_store.rs
@@ -30,5 +30,7 @@ fn upgrade_0004_preserves_0003_and_has_no_default_authority() {
 mod policy;
 #[path = "d1_readings_store/release.rs"]
 mod release;
+#[path = "d1_readings_store/screening.rs"]
+mod screening;
 #[path = "d1_readings_store/support.rs"]
 mod support;
diff --git a/client/tests/d1_readings_store/screening.rs b/client/tests/d1_readings_store/screening.rs
new file mode 100644
index 0000000..0f1aa4a
--- /dev/null
+++ b/client/tests/d1_readings_store/screening.rs
@@ -0,0 +1,330 @@
+use super::policy::{applied, suggestion, switch};
+use super::support::{run, seed_release, LocalSql, TestClock, TestEntropy};
+use backend_client::readings::store::*;
+use backend_engine_a::knowledge::{Category, ContextKey, Intent, Position};
+use d1_local::D1Local;
+use std::sync::Arc;
+
+pub(super) struct Fixture {
+    pub(super) db: Arc<LocalSql>,
+    pub(super) store: SqlReadingStore,
+    pub(super) clock: Arc<TestClock>,
+    pub(super) policy: PolicyIdentity,
+    pub(super) release: ReleaseIdentity,
+}
+
+impl Fixture {
+    pub(super) async fn new(name: &str) -> Self {
+        let db = Arc::new(LocalSql(D1Local::migrated(name)));
+        let clock = Arc::new(TestClock(1000.into()));
+        let store = SqlReadingStore::new(db.clone())
+            .with_test_inputs(clock.clone(), Arc::new(TestEntropy::new()));
+        seed_release(
+            &db.0,
+            "a",
+            "published",
+            br#"{"schema_version":1,"release_id":"a"}"#,
+        );
+        seed_release(
+            &db.0,
+            "b",
+            "published",
+            br#"{"schema_version":1,"release_id":"b"}"#,
+        );
+        db.0.exec("INSERT INTO knowledge_active VALUES (1,'a',1)")
+            .unwrap();
+        let release = store.load_active().await.unwrap().unwrap().identity();
+        let policy = applied(
+            store
+                .switch_policy(switch(None, "a", b"policy-a", vec![suggestion(1, Some(1))]))
+                .await
+                .unwrap(),
+        );
+        Self {
+            db,
+            store,
+            clock,
+            policy,
+            release,
+        }
+    }
+
+    pub(super) async fn issue(&self, source: ScreenedSource) -> IssuedScreening {
+        self.store
+            .issue_screening(NewScreening {
+                source,
+                policy: self.policy.clone(),
+                presented_release: self.release.clone(),
+                completed_at: 1000,
+            })
+            .await
+            .unwrap()
+    }
+
+    pub(super) fn start(&self, grant: &IssuedScreening, source: ScreenedSource) -> StartWrite {
+        StartWrite {
+            intake_id: grant.intake_id.clone(),
+            proof: grant.bearer.proof(),
+            selection: Selection {
+                category: Category::Life,
+                question_type: Intent::Direction,
+                relationship_status: None,
+            },
+            expected_release: self.release.clone(),
+            policy: self.policy.clone(),
+            source,
+            baseline: baseline(),
+            trace: trace(),
+        }
+    }
+}
+
+pub(super) fn baseline() -> BaselineRecord {
+    BaselineRecord {
+        cards: [
+            ("a", Position::Past),
+            ("b", Position::Present),
+            ("c", Position::Future),
+        ]
+        .map(|(key, position)| ReadingCard {
+            card_key: key.parse().unwrap(),
+            position,
+            display_name: "ชื่อไพ่".into(),
+        }),
+        result: StageText::Ready(vec!["อดีต".into(), "ปัจจุบัน".into(), "อนาคต".into()]),
+    }
+}
+
+pub(super) fn trace() -> TraceRecord {
+    TraceRecord {
+        scores: Vec::new(),
+        row_keys: Vec::new(),
+        role: None,
+        weights: None,
+        verdict: None,
+        diagnostics: Vec::new(),
+    }
+}
+
+fn predefined() -> ScreenedSource {
+    ScreenedSource::Predefined {
+        suggestion_id: "today".into(),
+        text_revision: 1,
+        text_digest: [1; 32],
+        configured_pair: ContextKey {
+            category: Category::Life,
+            intent: Intent::Direction,
+        },
+    }
+}
+
+#[test]
+#[ignore = "needs local Wrangler and D1; run with make test-d1"]
+fn only_server_refresh_authorizes_new_generation_and_replay_outlives_screening() {
+    run(async {
+        let f = Fixture::new("reading_store_start").await;
+        let grant = f.issue(ScreenedSource::Typed).await;
+        let proof = grant.bearer.proof();
+        let other = SessionBearer::generate(&TestEntropy::new())
+            .unwrap()
+            .proof();
+        assert!(matches!(
+            f.store
+                .load_confirmation(&grant.intake_id, &other)
+                .await
+                .unwrap(),
+            Confirmation::Inaccessible
+        ));
+        f.db.0.exec("UPDATE knowledge_active SET release_id='b',generation=2; UPDATE knowledge_active SET release_id='a',generation=3").unwrap();
+        let active = f.store.load_active().await.unwrap().unwrap();
+        let mut guess = f.start(&grant, ScreenedSource::Typed);
+        guess.expected_release = active.identity();
+        assert!(matches!(
+            f.store.commit_start(guess).await.unwrap(),
+            StartCommit::ReleaseStale
+        ));
+        assert_eq!(
+            f.store
+                .refresh_presentation(&grant.intake_id, &proof, &f.policy, 1, &active)
+                .await
+                .unwrap(),
+            RefreshResult::Refreshed
+        );
+        assert_eq!(
+            f.store
+                .refresh_presentation(&grant.intake_id, &proof, &f.policy, 3, &active)
+                .await
+                .unwrap(),
+            RefreshResult::Refreshed
+        );
+        let Confirmation::Pending(clearance) = f
+            .store
+            .load_confirmation(&grant.intake_id, &proof)
+            .await
+            .unwrap()
+        else {
+            panic!("clearance should remain pending")
+        };
+        assert_eq!(clearance.expires_at, 1600);
+        assert_eq!(clearance.presented_release.generation, 3);
+        let mut start = f.start(&grant, ScreenedSource::Typed);
+        start.expected_release = active.identity();
+        let StartCommit::Created(reading) = f.store.commit_start(start).await.unwrap() else {
+            panic!("reading did not commit")
+        };
+        assert_eq!(reading.baseline, baseline());
+        assert_eq!(f.db.0.count("reading_clearances"), 0);
+        assert_eq!(f.db.0.count("reading_sessions"), 1);
+        assert_eq!(f.db.0.count("reading_traces"), 1);
+        f.clock.set(1600);
+        let StartCommit::Existing(replay) = f
+            .store
+            .commit_start(f.start(&grant, ScreenedSource::Typed))
+            .await
+            .unwrap()
+        else {
+            panic!("reading did not replay")
+        };
+        assert_eq!(reading, replay);
+        let mut changed = f.start(&grant, ScreenedSource::Typed);
+        changed.selection.question_type = Intent::Clarify;
+        assert!(matches!(
+            f.store.commit_start(changed).await.unwrap(),
+            StartCommit::ChangedSelection
+        ));
+        assert_eq!(
+            f.store
+                .refresh_presentation(&grant.intake_id, &proof, &f.policy, 1, &active)
+                .await
+                .unwrap(),
+            RefreshResult::Committed(reading)
+        );
+    });
+}
+
+#[test]
+#[ignore = "needs local Wrangler and D1; run with make test-d1"]
+fn stale_policy_beats_release_staleness_and_expiry_is_inclusive() {
+    run(async {
+        let f = Fixture::new("reading_store_stale").await;
+        let mut unreviewed = predefined();
+        if let ScreenedSource::Predefined { text_digest, .. } = &mut unreviewed {
+            *text_digest = [2; 32];
+        }
+        assert_eq!(
+            f.store
+                .issue_screening(NewScreening {
+                    source: unreviewed,
+                    policy: f.policy.clone(),
+                    presented_release: f.release.clone(),
+                    completed_at: 1000,
+                })
+                .await
+                .unwrap_err(),
+            StoreError::ScreeningStale
+        );
+        let grant = f.issue(predefined()).await;
+        assert!(matches!(
+            f.store
+                .commit_start(f.start(&grant, ScreenedSource::Typed))
+                .await
+                .unwrap(),
+            StartCommit::ScreeningStale
+        ));
+        f.db.0
+            .exec("UPDATE knowledge_active SET release_id='b',generation=2")
+            .unwrap();
+        let policy_b = applied(
+            f.store
+                .switch_policy(switch(
+                    Some(f.policy.clone()),
+                    "b",
+                    b"policy-b",
+                    vec![suggestion(2, Some(2))],
+                ))
+                .await
+                .unwrap(),
+        );
+        let rollback = applied(
+            f.store
+                .switch_policy(switch(
+                    Some(policy_b),
+                    "a",
+                    b"policy-a",
+                    vec![suggestion(3, Some(1))],
+                ))
+                .await
+                .unwrap(),
+        );
+        assert_eq!(rollback.digest, f.policy.digest);
+        let active = f.store.load_active().await.unwrap().unwrap();
+        assert!(matches!(
+            f.store
+                .commit_start(f.start(&grant, predefined()))
+                .await
+                .unwrap(),
+            StartCommit::ScreeningStale
+        ));
+        assert_eq!(
+            f.store
+                .refresh_presentation(
+                    &grant.intake_id,
+                    &grant.bearer.proof(),
+                    &f.policy,
+                    1,
+                    &active
+                )
+                .await
+                .unwrap(),
+            RefreshResult::ScreeningStale
+        );
+        f.clock.set(1600);
+        assert!(matches!(
+            f.store
+                .load_confirmation(&grant.intake_id, &grant.bearer.proof())
+                .await
+                .unwrap(),
+            Confirmation::ExpiredPending
+        ));
+        assert!(matches!(
+            f.store
+                .commit_start(f.start(&grant, predefined()))
+                .await
+                .unwrap(),
+            StartCommit::ScreeningStale
+        ));
+        assert_eq!(f.db.0.count("reading_sessions"), 0);
+        assert_eq!(f.db.0.count("reading_traces"), 0);
+    });
+}
+
+#[test]
+#[ignore = "needs local Wrangler and D1; run with make test-d1"]
+fn large_utf8_baseline_round_trips_and_replays() {
+    run(async {
+        let fixture = Fixture::new("reading_store_large_baseline").await;
+        let grant = fixture.issue(ScreenedSource::Typed).await;
+        let proof = grant.bearer.proof();
+        let mut input = fixture.start(&grant, ScreenedSource::Typed);
+        let text = "ข้อความจำลอง\"\\\n".repeat(24_000);
+        assert!(text.len() * 3 > 2_000_000);
+        input.baseline.result = StageText::Ready(vec![text.clone(), text.clone(), text]);
+        let expected = input.baseline.clone();
+        let StartCommit::Created(committed) = fixture.store.commit_start(input).await.unwrap()
+        else {
+            panic!("large start did not commit")
+        };
+        assert_eq!(committed.baseline, expected);
+        assert!(fixture.db.0.count("reading_stage_parts") > 64);
+        let Confirmation::Committed(replayed) = fixture
+            .store
+            .load_confirmation(&grant.intake_id, &proof)
+            .await
+            .unwrap()
+        else {
+            panic!("large start did not replay")
+        };
+        assert_eq!(committed, replayed);
+        assert_eq!(fixture.db.0.count("reading_traces"), 1);
+    });
+}
```

## Red

```sh
cargo test --locked -p backend-client --test d1_readings_store screening:: -- --ignored --test-threads=1
```

The tests fail to compile because `with_test_inputs`, screening issuance, refresh and start methods are absent.

## Implementation

Keep authority proof in the clearance and existing session. Use the transaction to guard current policy, exact predefined source, release identity and the presented generation before inserting the manifest, ordered UTF-8 baseline parts and trace and removing pending state.

```diff
diff --git a/client/src/readings/store.rs b/client/src/readings/store.rs
index e612ec6..1bb6678 100644
--- a/client/src/readings/store.rs
+++ b/client/src/readings/store.rs
@@ -10,6 +10,8 @@ use std::sync::Arc;
 mod policy;
 mod proof;
 mod release;
+mod saved;
+mod screening;
 mod sql;
 pub use proof::{
     IntakeId, ReadingEntropy, ReadingId, SecureReadingEntropy, SessionBearer, SessionProof,
diff --git a/client/src/readings/store/release.rs b/client/src/readings/store/release.rs
index f2e5ed7..937b09a 100644
--- a/client/src/readings/store/release.rs
+++ b/client/src/readings/store/release.rs
@@ -40,6 +40,15 @@ struct Chunk {
     bytes: String,
 }
 
+pub(super) fn hex_digest(bytes: &[u8; 32]) -> String {
+    use std::fmt::Write;
+    let mut encoded = String::with_capacity(64);
+    for value in bytes {
+        write!(encoded, "{value:02X}").expect("String write");
+    }
+    encoded
+}
+
 fn from_hex(hex: &[u8], buffer: &mut Vec<u8>) -> Result<(), StoreError> {
     fn digit(byte: u8) -> Result<u8, StoreError> {
         match byte {
diff --git a/client/src/readings/store/saved.rs b/client/src/readings/store/saved.rs
new file mode 100644
index 0000000..9d7f435
--- /dev/null
+++ b/client/src/readings/store/saved.rs
@@ -0,0 +1,254 @@
+use super::{
+    policy::parse_digest, release::hex_digest, AuthorizedReading, BaselineRecord, IntakeId,
+    ReadingId, Selection, SessionProof, SqlStatement, StageText, StoreError, TraceRecord,
+    READING_TTL_SECS,
+};
+use backend_engine_a::knowledge::{Position, ReleaseId, RowKey};
+use serde::{Deserialize, Serialize};
+use sha2::{Digest, Sha256};
+
+const PART_BYTES: usize = 32 * 1024;
+
+macro_rules! saved_query {
+    ($key:literal) => {
+        concat!(
+            "WITH candidate AS (SELECT * FROM reading_sessions WHERE ", $key,
+            " = ?1 AND expires_at > COALESCE(CAST(?2 AS INTEGER), unixepoch()) AND verifier = ?3)
+             SELECT json_object('id', reading_id, 'intake_id', intake_id, 'verifier', verifier,
+                    'release_id', release_id, 'selection', selection_json, 'baseline', baseline_json,
+                    'expansion', expansion_json, 'started_at', started_at, 'expires_at', expires_at) AS row_json,
+                    0 AS stage, 0 AS part
+             FROM candidate
+             UNION ALL
+             SELECT json_object('stage', p.stage, 'part', p.part, 'text', p.text), p.stage, p.part
+             FROM candidate c JOIN reading_stage_parts p ON p.reading_id = c.reading_id
+             ORDER BY stage, part"
+        )
+    };
+}
+
+pub(super) const BY_INTAKE: &str = saved_query!("intake_id");
+
+#[derive(Deserialize)]
+pub(super) struct SavedRow {
+    id: String,
+    intake_id: String,
+    verifier: String,
+    release_id: ReleaseId,
+    selection: String,
+    baseline: String,
+    expansion: Option<String>,
+    started_at: u64,
+    expires_at: u64,
+}
+
+pub(super) struct AuthorizedRow {
+    pub reading: AuthorizedReading,
+}
+
+pub(super) fn saved(
+    set: Vec<String>,
+    proof: &SessionProof,
+) -> Result<Option<AuthorizedRow>, StoreError> {
+    let mut rows = set.into_iter();
+    let Some(header) = rows.next() else {
+        return Ok(None);
+    };
+    let row: SavedRow = parse_saved(&header)?;
+    let intake_id = row
+        .intake_id
+        .parse::<IntakeId>()
+        .map_err(|_| StoreError::Corrupt)?;
+    let verifier = parse_digest(&row.verifier)?;
+    if !proof.matches(&intake_id, &verifier) {
+        return Ok(None);
+    }
+    let selection: Selection = parse_saved(&row.selection)?;
+    let baseline = decode_stage(&row.baseline, 1, &mut rows)?;
+    if row.expansion.is_some() {
+        return Err(StoreError::Corrupt);
+    }
+    if rows.next().is_some()
+        || row.started_at.checked_add(READING_TTL_SECS) != Some(row.expires_at)
+        || !selection.is_normalized()
+        || !valid_baseline(&baseline)
+    {
+        return Err(StoreError::Corrupt);
+    }
+    Ok(Some(AuthorizedRow {
+        reading: AuthorizedReading {
+            id: row
+                .id
+                .parse::<ReadingId>()
+                .map_err(|_| StoreError::Corrupt)?,
+            release_id: row.release_id,
+            selection,
+            started_at: row.started_at,
+            expires_at: row.expires_at,
+            baseline,
+            expansion: None,
+        },
+    }))
+}
+
+pub(super) fn parse_saved<T: serde::de::DeserializeOwned>(input: &str) -> Result<T, StoreError> {
+    serde_json::from_str(input).map_err(|_| StoreError::Corrupt)
+}
+
+pub(super) fn encode<T: Serialize>(value: &T) -> Result<String, StoreError> {
+    serde_json::to_string(value).map_err(|_| StoreError::InvalidInput)
+}
+
+const INSERT_PART: &str = "
+    INSERT INTO reading_stage_parts (reading_id, stage, part, text)
+    SELECT ?1, CAST(?2 AS INTEGER), CAST(?3 AS INTEGER), ?4 WHERE changes() = 1";
+
+#[derive(Serialize, Deserialize)]
+struct StageManifest {
+    bytes: usize,
+    parts: usize,
+    digest: String,
+}
+
+#[derive(Deserialize)]
+struct SavedPart {
+    stage: u64,
+    part: usize,
+    text: String,
+}
+
+pub(super) fn encode_stage<T: Serialize>(
+    record: &T,
+    id: &ReadingId,
+    stage: u64,
+) -> Result<(String, Vec<SqlStatement>), StoreError> {
+    let text = encode(record)?;
+    let mut parts = Vec::new();
+    let mut start = 0;
+    while start < text.len() {
+        let mut end = text.len().min(start + PART_BYTES);
+        while !text.is_char_boundary(end) {
+            end -= 1;
+        }
+        parts.push(SqlStatement::new(
+            INSERT_PART,
+            [
+                id.as_str().into(),
+                stage.into(),
+                (parts.len() as u64).into(),
+                text[start..end].into(),
+            ],
+        ));
+        start = end;
+    }
+    let manifest = StageManifest {
+        bytes: text.len(),
+        parts: parts.len(),
+        digest: stage_digest(&text),
+    };
+    Ok((encode(&manifest)?, parts))
+}
+
+fn stage_digest(text: &str) -> String {
+    hex_digest(&Sha256::digest(text.as_bytes()).into())
+}
+
+fn decode_stage<T: serde::de::DeserializeOwned>(
+    manifest: &str,
+    stage: u64,
+    rows: &mut impl Iterator<Item = String>,
+) -> Result<T, StoreError> {
+    let expected: StageManifest = parse_saved(manifest)?;
+    let mut text = String::new();
+    for part in 0..expected.parts {
+        let part_json = rows.next().ok_or(StoreError::Corrupt)?;
+        let row: SavedPart = parse_saved(&part_json)?;
+        if row.stage != stage
+            || row.part != part
+            || row.text.is_empty()
+            || row.text.len() > PART_BYTES
+            || row.text.len() > expected.bytes.saturating_sub(text.len())
+        {
+            return Err(StoreError::Corrupt);
+        }
+        text.push_str(&row.text);
+    }
+    if text.len() != expected.bytes || stage_digest(&text) != expected.digest {
+        return Err(StoreError::Corrupt);
+    }
+    parse_saved(&text)
+}
+
+pub(super) fn valid_stage(stage: &StageText, min: usize, max: usize) -> bool {
+    match stage {
+        StageText::Ready(blocks) => {
+            (min..=max).contains(&blocks.len())
+                && blocks.iter().all(|block| !block.trim().is_empty())
+        }
+        StageText::NeedsOwner => true,
+    }
+}
+
+pub(super) fn valid_baseline(record: &BaselineRecord) -> bool {
+    let [a, b, c] = &record.cards;
+    a.card_key != b.card_key
+        && a.card_key != c.card_key
+        && b.card_key != c.card_key
+        && record
+            .cards
+            .iter()
+            .zip([Position::Past, Position::Present, Position::Future])
+            .all(|(card, position)| {
+                card.position == position && !card.display_name.trim().is_empty()
+            })
+        && valid_stage(&record.result, 3, 3)
+}
+
+pub(super) fn trace_json(
+    trace: &TraceRecord,
+    cards: &[super::ReadingCard],
+    selection: &Selection,
+) -> Result<String, StoreError> {
+    if trace.row_keys.len() != trace.scores.len()
+        || trace.row_keys.len() > cards.len()
+        || trace.row_keys.iter().zip(cards).any(|(key, card)| {
+            key != &RowKey::Base(card.card_key.clone(), selection.category).record()
+                && key != &RowKey::Override(card.card_key.clone(), selection.context_key()).record()
+        })
+        || trace.diagnostics.len() > 32
+        || trace.diagnostics.iter().any(|diagnostic| {
+            diagnostic.record.len() > 180
+                || !diagnostic.record.bytes().all(|byte| {
+                    byte.is_ascii_lowercase() || byte.is_ascii_digit() || b"_-/".contains(&byte)
+                })
+                || !matches!(
+                    diagnostic.record.split('/').next(),
+                    Some("cards" | "base_rows" | "overrides" | "templates" | "verdicts" | "rules")
+                )
+                || !matches!(
+                    diagnostic.field.as_str(),
+                    "score"
+                        | "display_name"
+                        | "keyword"
+                        | "meaning"
+                        | "advice"
+                        | "text"
+                        | "bounds"
+                        | "turn_weights"
+                        | "four_weights"
+                )
+        })
+        || trace.verdict.as_ref().is_some_and(|verdict| {
+            verdict.total_denominator == 0
+                || verdict.total_numerator < 0
+                || verdict.rounded_hundredths > 1000
+                || trace.weights.is_none()
+        })
+        || trace.weights.as_ref().is_some_and(|weights| {
+            !matches!(weights.numerators.len(), 3 | 4) || weights.denominator == 0
+        })
+    {
+        return Err(StoreError::InvalidInput);
+    }
+    encode(trace)
+}
diff --git a/client/src/readings/store/screening.rs b/client/src/readings/store/screening.rs
new file mode 100644
index 0000000..35cbe6b
--- /dev/null
+++ b/client/src/readings/store/screening.rs
@@ -0,0 +1,525 @@
+use super::{
+    policy::{parse_digest, protected_digest, valid_key},
+    release::{decode_hex_digest, hex_digest},
+    saved::{encode, encode_stage, parse_saved, saved, trace_json, valid_baseline, BY_INTAKE},
+    sql::{decode, one},
+    ActiveRelease, AuthorizedReading, Clearance, Confirmation, IntakeId, IssuedScreening,
+    NewScreening, PolicyIdentity, ReadingId, RefreshResult, ReleaseIdentity, ScreenedSource,
+    SessionBearer, SessionProof, SqlParameter, SqlReadingStore, SqlStatement, StartCommit,
+    StartWrite, StoreError, SCREENING_TTL_SECS,
+};
+use backend_engine_a::knowledge::{Category, ContextKey, Intent, ReleaseId};
+use serde::{Deserialize, Serialize};
+
+macro_rules! now {
+    () => {
+        "COALESCE(CAST(?10 AS INTEGER), unixepoch())"
+    };
+}
+
+macro_rules! current_policy {
+    () => {
+        "EXISTS (
+           SELECT 1 FROM reading_policy_activations a JOIN reading_policy_versions v USING(version)
+           WHERE a.generation = CAST(?4 AS INTEGER)
+             AND a.generation = (SELECT MAX(generation) FROM reading_policy_activations)
+             AND a.version = ?5 AND v.digest = ?6
+             AND (json_extract(?3, '$.kind') = 'typed' OR EXISTS (
+                 SELECT 1 FROM json_each(a.catalog_json) c
+                 WHERE c.key = json_extract(?3, '$.suggestion_id')
+                   AND json_extract(c.value, '$.revision') = json_extract(?3, '$.text_revision')
+                   AND json_extract(c.value, '$.text_digest') = json_extract(?3, '$.text_digest')
+                   AND json_extract(c.value, '$.category') = json_extract(?3, '$.category')
+                   AND json_extract(c.value, '$.intent') = json_extract(?3, '$.intent')
+             ))
+        )"
+    };
+}
+
+macro_rules! current_release {
+    () => {
+        "EXISTS (
+           SELECT 1 FROM knowledge_active a JOIN knowledge_releases r USING(release_id)
+           WHERE a.singleton = 1 AND a.release_id = ?7 AND a.generation = CAST(?8 AS INTEGER)
+             AND r.state = 'published' AND hex(r.payload_digest) = ?9
+        )"
+    };
+}
+
+macro_rules! same_clearance {
+    () => {
+        "c.policy_generation = CAST(?4 AS INTEGER) AND c.source_json = ?3"
+    };
+}
+
+const ISSUE: &str = concat!(
+    "INSERT INTO reading_clearances
+        (intake_id, verifier, source_json, policy_generation, release_id, release_generation,
+         release_digest, completed_at, expires_at)
+     SELECT ?1, ?2, ?3, CAST(?4 AS INTEGER), ?7, CAST(?8 AS INTEGER), ?9,
+            CAST(?11 AS INTEGER), CAST(?11 AS INTEGER) + 600
+     WHERE ",
+    current_policy!(),
+    " AND ",
+    current_release!(),
+    " AND CAST(?11 AS INTEGER) <= ",
+    now!(),
+    " AND CAST(?11 AS INTEGER) + 600 > ",
+    now!()
+);
+
+const ISSUE_PROBE: &str = concat!(
+    "SELECT json_object('applied', changes(), 'policy_current', ",
+    current_policy!(),
+    ", 'release_current', ",
+    current_release!(),
+    ", 'live', (CAST(?11 AS INTEGER) <= ",
+    now!(),
+    " AND CAST(?11 AS INTEGER) + 600 > ",
+    now!(),
+    ")) AS row_json WHERE ?1 IS NOT NULL AND ?2 IS NOT NULL",
+);
+
+const CLEARANCE: &str = "
+    SELECT json_object('verifier', c.verifier, 'source', c.source_json, 'policy_version', a.version,
+                       'policy_generation', c.policy_generation, 'policy_digest', v.digest,
+                       'release_id', c.release_id, 'release_generation', c.release_generation,
+                       'release_digest', c.release_digest, 'completed_at', c.completed_at,
+                       'expires_at', c.expires_at, 'now', COALESCE(CAST(?2 AS INTEGER), unixepoch())) AS row_json
+    FROM reading_clearances c JOIN reading_policy_activations a ON a.generation = c.policy_generation
+    JOIN reading_policy_versions v USING(version)
+    WHERE c.intake_id = ?1";
+
+const REFRESH: &str = concat!(
+    "UPDATE reading_clearances AS c
+     SET release_id = ?7, release_generation = CAST(?8 AS INTEGER), release_digest = ?9
+     WHERE c.intake_id = ?1 AND c.verifier = ?2 AND ",
+    same_clearance!(),
+    " AND c.expires_at > ",
+    now!(),
+    " AND c.release_generation = CAST(?11 AS INTEGER)
+     AND c.release_generation <= CAST(?8 AS INTEGER)
+     AND (c.release_generation < CAST(?8 AS INTEGER) OR (c.release_id = ?7 AND c.release_digest = ?9))
+     AND ",
+    current_policy!(),
+    " AND ",
+    current_release!()
+);
+
+const START: &str = concat!(
+    "INSERT INTO reading_sessions (reading_id, intake_id, verifier, release_id,
+        selection_json, baseline_json, started_at, expires_at)
+     SELECT ?12, c.intake_id, c.verifier, ?7, ?13, ?14, ",
+    now!(),
+    ", ",
+    now!(),
+    " + 2592000
+     FROM reading_clearances c
+     WHERE c.intake_id = ?1 AND c.verifier = ?2 AND ",
+    same_clearance!(),
+    " AND c.expires_at > ",
+    now!(),
+    "
+      AND c.release_generation = CAST(?11 AS INTEGER) AND c.release_generation = CAST(?8 AS INTEGER)
+      AND c.release_id = ?7 AND c.release_digest = ?9 AND ",
+    current_policy!(),
+    " AND ",
+    current_release!()
+);
+
+const START_TRACE: &str = "
+    INSERT INTO reading_traces (reading_id, stage, trace_json)
+    SELECT ?1, 1, ?2 WHERE changes() = 1";
+
+const CONSUME: &str = "DELETE FROM reading_clearances WHERE intake_id = ?1 AND changes() = 1";
+
+const APPLIED: &str = "SELECT CAST(changes() AS TEXT) AS row_json";
+
+const UNAPPLIED: &str = concat!(
+    "SELECT CASE
+       WHEN c.expires_at <= ",
+    now!(),
+    " OR NOT (",
+    same_clearance!(),
+    ") OR NOT (",
+    current_policy!(),
+    ") THEN '\"screening_stale\"'
+       WHEN c.release_generation <> CAST(?11 AS INTEGER) OR NOT (",
+    current_release!(),
+    ") THEN '\"release_stale\"'
+       ELSE '\"unapplied\"' END AS row_json
+     FROM reading_clearances c WHERE c.intake_id = ?1 AND c.verifier = ?2"
+);
+
+#[derive(Serialize, Deserialize)]
+#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
+enum WireSource {
+    Typed,
+    Predefined {
+        suggestion_id: String,
+        text_revision: u64,
+        text_digest: String,
+        category: Category,
+        intent: Intent,
+    },
+}
+
+fn source_json(source: &ScreenedSource) -> Result<String, StoreError> {
+    let wire = match source {
+        ScreenedSource::Typed => WireSource::Typed,
+        ScreenedSource::Predefined {
+            suggestion_id,
+            text_revision,
+            text_digest,
+            configured_pair,
+        } if valid_key(suggestion_id) && (1..=super::sql::MAX_INTEGER).contains(text_revision) => {
+            WireSource::Predefined {
+                suggestion_id: suggestion_id.clone(),
+                text_revision: *text_revision,
+                text_digest: protected_digest(text_digest),
+                category: configured_pair.category,
+                intent: configured_pair.intent,
+            }
+        }
+        ScreenedSource::Predefined { .. } => return Err(StoreError::InvalidInput),
+    };
+    encode(&wire)
+}
+
+fn parse_source(value: &str) -> Result<ScreenedSource, StoreError> {
+    match parse_saved::<WireSource>(value)? {
+        WireSource::Typed => Ok(ScreenedSource::Typed),
+        WireSource::Predefined {
+            suggestion_id,
+            text_revision,
+            text_digest,
+            category,
+            intent,
+        } => Ok(ScreenedSource::Predefined {
+            suggestion_id,
+            text_revision,
+            text_digest: parse_digest(&text_digest)?,
+            configured_pair: ContextKey { category, intent },
+        }),
+    }
+}
+
+#[derive(Deserialize)]
+struct ClearanceRow {
+    verifier: String,
+    source: String,
+    policy_version: String,
+    policy_generation: u64,
+    policy_digest: String,
+    release_id: ReleaseId,
+    release_generation: u64,
+    release_digest: String,
+    completed_at: u64,
+    expires_at: u64,
+    now: u64,
+}
+
+#[derive(Deserialize)]
+struct IssueProbe {
+    applied: u8,
+    policy_current: u8,
+    release_current: u8,
+    live: u8,
+}
+
+#[derive(Deserialize)]
+#[serde(rename_all = "snake_case")]
+enum Rejected {
+    ScreeningStale,
+    ReleaseStale,
+    Unapplied,
+}
+
+enum Authenticated {
+    Pending {
+        clearance: Box<Clearance>,
+        verifier: String,
+    },
+    ExpiredPending,
+    Committed(Box<AuthorizedReading>),
+    Inaccessible,
+}
+
+fn guarded_params(
+    id: &IntakeId,
+    verifier: &str,
+    source: String,
+    policy: &PolicyIdentity,
+    active: &ReleaseIdentity,
+    now: SqlParameter,
+    transition: u64,
+) -> Vec<SqlParameter> {
+    vec![
+        id.as_str().into(),
+        verifier.into(),
+        source.into(),
+        policy.generation.into(),
+        policy.version.as_str().into(),
+        protected_digest(&policy.digest).into(),
+        active.id.as_str().into(),
+        active.generation.into(),
+        hex_digest(&active.digest).into(),
+        now,
+        transition.into(),
+    ]
+}
+
+fn applied(rows: Vec<String>) -> Result<bool, StoreError> {
+    match rows.as_slice() {
+        [value] if value == "1" => Ok(true),
+        [value] if value == "0" => Ok(false),
+        _ => Err(StoreError::Corrupt),
+    }
+}
+
+fn replay(reading: AuthorizedReading, selection: &super::Selection) -> StartCommit {
+    if reading.selection == *selection {
+        StartCommit::Existing(Box::new(reading))
+    } else {
+        StartCommit::ChangedSelection
+    }
+}
+
+impl SqlReadingStore {
+    fn saved_by_intake(&self, id: &IntakeId, proof: &SessionProof) -> SqlStatement {
+        SqlStatement::new(
+            BY_INTAKE,
+            [
+                id.as_str().into(),
+                self.now(),
+                protected_digest(&proof.verifier(id)).into(),
+            ],
+        )
+    }
+
+    pub async fn issue_screening(
+        &self,
+        input: NewScreening,
+    ) -> Result<IssuedScreening, StoreError> {
+        let expires_at = input
+            .completed_at
+            .checked_add(SCREENING_TTL_SECS)
+            .ok_or(StoreError::InvalidInput)?;
+        let id = IntakeId::generate(self.entropy.as_ref())?;
+        let bearer = SessionBearer::generate(self.entropy.as_ref())?;
+        let verifier = protected_digest(&bearer.proof().verifier(&id));
+        let params = guarded_params(
+            &id,
+            &verifier,
+            source_json(&input.source)?,
+            &input.policy,
+            &input.presented_release,
+            self.now(),
+            input.completed_at,
+        );
+        let sets = self
+            .run(vec![
+                SqlStatement::new(ISSUE, params.clone()),
+                SqlStatement::new(ISSUE_PROBE, params),
+            ])
+            .await?;
+        let [_, probe]: [Vec<String>; 2] = sets.try_into().map_err(|_| StoreError::Corrupt)?;
+        let state = one(decode::<IssueProbe>(probe)?)?.ok_or(StoreError::Corrupt)?;
+        match (
+            state.applied,
+            state.policy_current,
+            state.release_current,
+            state.live,
+        ) {
+            (1, _, _, _) => Ok(IssuedScreening {
+                intake_id: id,
+                bearer,
+                expires_at,
+            }),
+            (0, 0, _, _) | (0, _, _, 0) => Err(StoreError::ScreeningStale),
+            (0, _, 0, _) => Err(StoreError::ReleaseChanged),
+            _ => Err(StoreError::Corrupt),
+        }
+    }
+
+    async fn authenticate_confirmation(
+        &self,
+        id: &IntakeId,
+        proof: &SessionProof,
+    ) -> Result<Authenticated, StoreError> {
+        let sets = self
+            .run(vec![
+                self.saved_by_intake(id, proof),
+                SqlStatement::new(CLEARANCE, [id.as_str().into(), self.now()]),
+            ])
+            .await?;
+        let [committed, clear]: [Vec<String>; 2] =
+            sets.try_into().map_err(|_| StoreError::Corrupt)?;
+        if let Some(reading) = saved(committed, proof)? {
+            return Ok(Authenticated::Committed(Box::new(reading.reading)));
+        }
+        let Some(row) = one(decode::<ClearanceRow>(clear)?)? else {
+            return Ok(Authenticated::Inaccessible);
+        };
+        if !proof.matches(id, &parse_digest(&row.verifier)?) {
+            return Ok(Authenticated::Inaccessible);
+        }
+        if row.expires_at <= row.now {
+            return Ok(Authenticated::ExpiredPending);
+        }
+        let clearance = Clearance {
+            intake_id: id.clone(),
+            source: parse_source(&row.source)?,
+            policy: PolicyIdentity {
+                version: row.policy_version,
+                generation: row.policy_generation,
+                digest: parse_digest(&row.policy_digest)?,
+            },
+            presented_release: ReleaseIdentity {
+                id: row.release_id,
+                generation: row.release_generation,
+                digest: decode_hex_digest(&row.release_digest)?,
+            },
+            completed_at: row.completed_at,
+            expires_at: row.expires_at,
+        };
+        Ok(Authenticated::Pending {
+            clearance: Box::new(clearance),
+            verifier: row.verifier,
+        })
+    }
+
+    pub async fn load_confirmation(
+        &self,
+        id: &IntakeId,
+        proof: &SessionProof,
+    ) -> Result<Confirmation, StoreError> {
+        Ok(match self.authenticate_confirmation(id, proof).await? {
+            Authenticated::Pending { clearance, .. } => Confirmation::Pending(clearance),
+            Authenticated::ExpiredPending => Confirmation::ExpiredPending,
+            Authenticated::Committed(reading) => Confirmation::Committed(reading),
+            Authenticated::Inaccessible => Confirmation::Inaccessible,
+        })
+    }
+
+    pub async fn refresh_presentation(
+        &self,
+        id: &IntakeId,
+        proof: &SessionProof,
+        policy: &PolicyIdentity,
+        from_generation: u64,
+        active_release: &ActiveRelease,
+    ) -> Result<RefreshResult, StoreError> {
+        let (clearance, verifier) = match self.authenticate_confirmation(id, proof).await? {
+            Authenticated::Pending {
+                clearance,
+                verifier,
+            } => (clearance, verifier),
+            Authenticated::Committed(reading) => return Ok(RefreshResult::Committed(reading)),
+            Authenticated::ExpiredPending => return Ok(RefreshResult::ScreeningStale),
+            Authenticated::Inaccessible => return Ok(RefreshResult::Inaccessible),
+        };
+        let params = guarded_params(
+            id,
+            &verifier,
+            source_json(&clearance.source)?,
+            policy,
+            &active_release.identity(),
+            self.now(),
+            from_generation,
+        );
+        let sets = self
+            .run(vec![
+                SqlStatement::new(REFRESH, params.clone()),
+                SqlStatement::new(APPLIED, []),
+                self.saved_by_intake(id, proof),
+                SqlStatement::new(UNAPPLIED, params),
+            ])
+            .await?;
+        let [_, changed, winner, denied]: [Vec<String>; 4] =
+            sets.try_into().map_err(|_| StoreError::Corrupt)?;
+        if let Some(reading) = saved(winner, proof)? {
+            return Ok(RefreshResult::Committed(Box::new(reading.reading)));
+        }
+        if applied(changed)? {
+            return Ok(RefreshResult::Refreshed);
+        }
+        Ok(match one(decode::<Rejected>(denied)?)? {
+            Some(Rejected::ScreeningStale) => RefreshResult::ScreeningStale,
+            Some(Rejected::ReleaseStale | Rejected::Unapplied) => RefreshResult::ReleaseStale,
+            None => RefreshResult::Inaccessible,
+        })
+    }
+
+    pub async fn commit_start(&self, input: StartWrite) -> Result<StartCommit, StoreError> {
+        let id = &input.intake_id;
+        let proof = &input.proof;
+        let (clearance, verifier) = match self.authenticate_confirmation(id, &input.proof).await? {
+            Authenticated::Pending {
+                clearance,
+                verifier,
+            } => (clearance, verifier),
+            Authenticated::Committed(reading) => return Ok(replay(*reading, &input.selection)),
+            Authenticated::ExpiredPending => return Ok(StartCommit::ScreeningStale),
+            Authenticated::Inaccessible => return Ok(StartCommit::Inaccessible),
+        };
+        if clearance.source != input.source || clearance.policy != input.policy {
+            return Ok(StartCommit::ScreeningStale);
+        }
+        if !input.selection.is_normalized()
+            || !valid_baseline(&input.baseline)
+            || matches!(&input.source, ScreenedSource::Predefined { configured_pair, .. }
+                    if *configured_pair != input.selection.context_key())
+        {
+            return Err(StoreError::InvalidInput);
+        }
+        let guard = guarded_params(
+            id,
+            &verifier,
+            source_json(&input.source)?,
+            &input.policy,
+            &input.expected_release,
+            self.now(),
+            clearance.presented_release.generation,
+        );
+        let reading_id = ReadingId::generate(self.entropy.as_ref())?;
+        let trace = trace_json(&input.trace, &input.baseline.cards, &input.selection)?;
+        let (manifest, parts) = encode_stage(&input.baseline, &reading_id, 1)?;
+        let mut params = guard.clone();
+        params.extend([
+            reading_id.as_str().into(),
+            encode(&input.selection)?.into(),
+            manifest.into(),
+        ]);
+        let mut statements = vec![SqlStatement::new(START, params)];
+        statements.extend(parts);
+        let tail = statements.len();
+        statements.extend([
+            SqlStatement::new(START_TRACE, [reading_id.as_str().into(), trace.into()]),
+            SqlStatement::new(CONSUME, [id.as_str().into()]),
+            SqlStatement::new(APPLIED, []),
+            self.saved_by_intake(id, proof),
+            SqlStatement::new(UNAPPLIED, guard),
+        ]);
+        let mut sets = self.run(statements).await?;
+        let [_, _, changed, winner, denied]: [Vec<String>; 5] = sets
+            .split_off(tail)
+            .try_into()
+            .map_err(|_| StoreError::Corrupt)?;
+        let committed = saved(winner, proof)?.map(|row| row.reading);
+        if applied(changed)? {
+            let reading = committed
+                .filter(|reading| reading.id == reading_id)
+                .ok_or(StoreError::Corrupt)?;
+            return Ok(StartCommit::Created(Box::new(reading)));
+        }
+        if let Some(reading) = committed {
+            return Ok(replay(reading, &input.selection));
+        }
+        Ok(match one(decode::<Rejected>(denied)?)? {
+            Some(Rejected::ScreeningStale) => StartCommit::ScreeningStale,
+            Some(Rejected::ReleaseStale | Rejected::Unapplied) => StartCommit::ReleaseStale,
+            None => StartCommit::Inaccessible,
+        })
+    }
+}
diff --git a/client/src/readings/store/sql.rs b/client/src/readings/store/sql.rs
index 2af78de..b530d1a 100644
--- a/client/src/readings/store/sql.rs
+++ b/client/src/readings/store/sql.rs
@@ -1,4 +1,5 @@
-use super::StoreError;
+use super::{ReadingEntropy, SecureReadingEntropy, StoreError};
+use crate::ports::Clock;
 use async_trait::async_trait;
 use serde::de::DeserializeOwned;
 use serde::Deserialize;
@@ -6,6 +7,7 @@ use std::sync::Arc;
 use worker::send::SendFuture;
 use worker::{D1Database, D1SessionConstraint, D1Type};
 
+#[derive(Clone)]
 pub enum SqlParameter {
     Text(String),
     Integer(u64),
@@ -51,18 +53,41 @@ pub trait ReadingSqlPort: Send + Sync {
 }
 
 pub struct SqlReadingStore {
-    pub(super) db: Arc<dyn ReadingSqlPort>,
+    db: Arc<dyn ReadingSqlPort>,
+    pub(super) entropy: Arc<dyn ReadingEntropy>,
+    test_clock: Option<Arc<dyn Clock>>,
 }
 
 impl SqlReadingStore {
     pub fn new(db: Arc<dyn ReadingSqlPort>) -> Self {
-        Self { db }
+        Self {
+            db,
+            entropy: Arc::new(SecureReadingEntropy),
+            test_clock: None,
+        }
     }
 
     pub fn from_d1(db: D1Database) -> Self {
         Self::new(Arc::new(WorkerReadingSql(db)))
     }
 
+    #[cfg(not(target_arch = "wasm32"))]
+    pub fn with_test_inputs(
+        mut self,
+        clock: Arc<dyn Clock>,
+        entropy: Arc<dyn ReadingEntropy>,
+    ) -> Self {
+        self.test_clock = Some(clock);
+        self.entropy = entropy;
+        self
+    }
+
+    pub(super) fn now(&self) -> SqlParameter {
+        self.test_clock
+            .as_ref()
+            .map_or(SqlParameter::Null, |clock| clock.now_secs().into())
+    }
+
     pub(super) async fn run(
         &self,
         statements: Vec<SqlStatement>,
```

## Green

```sh
cargo test --locked -p backend-client --test d1_readings_store screening:: -- --ignored --test-threads=1
```

All three screening cases pass, including byte-for-byte replay of a synthetic baseline above D1’s individual row limit. A numeric generation alone cannot authorize the first draw. Policy staleness wins over release staleness and authorized replay survives the pending expiry.

## Standards

```sh
cargo fmt --all --check
cargo clippy --locked -p backend-client -p backend-engine-a --all-targets -- -D warnings
cargo clippy --locked -p backend-client -p backend-engine-a --target wasm32-unknown-unknown -- -D warnings
```

Expect all commands to exit successfully.
