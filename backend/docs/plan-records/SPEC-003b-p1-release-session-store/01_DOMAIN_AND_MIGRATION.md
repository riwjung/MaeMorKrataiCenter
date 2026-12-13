---
model: sonnet
effort: medium
reason: "Introduce the shared port, schema and protected credential types."
---

# Define reading authority and migrate customer storage

Read [00_OVERVIEW.md](00_OVERVIEW.md) first. Run from `backend/`. Follow its [patch instructions](00_OVERVIEW.md#applying-patches).

## Harness

Use the existing Rust test runner and the local Wrangler from backend/admin. The migration case starts from an isolated database with migrations 0001 through 0003 applied.

## Tests

```diff
diff --git a/client/tests/d1_readings_store.rs b/client/tests/d1_readings_store.rs
new file mode 100644
index 0000000..52473f9
--- /dev/null
+++ b/client/tests/d1_readings_store.rs
@@ -0,0 +1,27 @@
+use d1_local::{backend_dir, D1Local};
+
+#[test]
+#[ignore = "needs local Wrangler and D1; run with make test-d1"]
+fn upgrade_0004_preserves_0003_and_has_no_default_authority() {
+    let db = D1Local::fresh("reading_store_upgrade");
+    for file in [
+        "0001_init_auth.sql",
+        "0002_master_data.sql",
+        "0003_reading_knowledge.sql",
+    ] {
+        db.exec_file(&backend_dir().join("migrations").join(file))
+            .unwrap();
+    }
+    db.exec("INSERT INTO knowledge_releases VALUES ('existing','published',2,3,1,zeroblob(32)); INSERT INTO knowledge_chunks VALUES ('existing',0,x'00'); INSERT INTO knowledge_active VALUES (1,'existing',9);").unwrap();
+    let tables = ["knowledge_releases", "knowledge_chunks", "knowledge_active"];
+    let before = db.snapshot(&tables);
+    db.exec_file(&backend_dir().join("migrations/0004_customer_readings.sql"))
+        .unwrap();
+    assert_eq!(db.snapshot(&tables), before);
+    assert_eq!(db.count("reading_policy_versions"), 0);
+    assert_eq!(db.count("reading_policy_activations"), 0);
+    assert_eq!(db.count("reading_clearances"), 0);
+    assert_eq!(db.count("reading_sessions"), 0);
+    assert_eq!(db.count("reading_traces"), 0);
+    assert_eq!(db.count("reading_stage_parts"), 0);
+}
diff --git a/client/tests/reading_store_types.rs b/client/tests/reading_store_types.rs
new file mode 100644
index 0000000..d5cfd66
--- /dev/null
+++ b/client/tests/reading_store_types.rs
@@ -0,0 +1,32 @@
+use backend_client::readings::store::{
+    IntakeId, ReadingEntropy, ReadingId, SessionBearer, StoreError,
+};
+
+struct Fixed(u8);
+
+impl ReadingEntropy for Fixed {
+    fn fill(&self, dest: &mut [u8]) -> Result<(), StoreError> {
+        dest.fill(self.0);
+        Ok(())
+    }
+}
+
+#[test]
+fn proof_is_bound_to_intake_and_redacted() {
+    let id = IntakeId::generate(&Fixed(1)).unwrap();
+    let other = IntakeId::generate(&Fixed(2)).unwrap();
+    let bearer = SessionBearer::generate(&Fixed(3)).unwrap();
+    assert_eq!(format!("{bearer:?}"), "SessionBearer([redacted])");
+    let secret = bearer.into_response_secret();
+    let proof = SessionBearer::parse(&secret).unwrap().proof();
+    let verifier = proof.verifier(&id);
+    assert_eq!(format!("{proof:?}"), "SessionProof([redacted])");
+    assert!(proof.matches(&id, &verifier));
+    assert!(!proof.matches(&other, &verifier));
+    assert!(!SessionBearer::generate(&Fixed(4))
+        .unwrap()
+        .proof()
+        .matches(&id, &verifier));
+    assert!(SessionBearer::parse(&(secret + "=")).is_none());
+    assert!("someone-else".parse::<ReadingId>().is_err());
+}
```

## Red

```sh
cargo test --locked -p backend-client --test reading_store_types
cargo test --locked -p backend-client --test d1_readings_store upgrade_0004_preserves_0003_and_has_no_default_authority -- --ignored --exact
```

The proof test fails to compile because `backend_client::readings` is missing. The D1-only test fails opening `0004_customer_readings.sql`.

## Implementation

Add the crate dependency and module declaration, the object-safe types and sealed credential representation, and the DDL-only migration. No seed row is introduced.

```diff
diff --git a/Cargo.lock b/Cargo.lock
index 36b1bc5..f7498b7 100644
--- a/Cargo.lock
+++ b/Cargo.lock
@@ -152,6 +152,7 @@ version = "0.1.0"
 dependencies = [
  "async-trait",
  "axum",
+ "backend-engine-a",
  "backend-master-data",
  "base64",
  "bytes",
@@ -165,6 +166,8 @@ dependencies = [
  "serde_json",
  "sha2",
  "signature",
+ "subtle",
+ "tokio",
  "tower",
  "tower-service",
  "uuid",
diff --git a/client/Cargo.toml b/client/Cargo.toml
index df0fdbe..66ba9b5 100644
--- a/client/Cargo.toml
+++ b/client/Cargo.toml
@@ -9,6 +9,7 @@ crate-type = ["cdylib", "rlib"]
 
 [dependencies]
 async-trait = "0.1.88"
+backend-engine-a = { path = "../engine-a" }
 backend-master-data = { path = "../master-data" }
 axum = { version = "0.8", default-features = false, features = ["json", "macros", "query"] }
 base64 = "0.22"
@@ -20,6 +21,7 @@ rsa = { version = "0.9.10", features = ["sha2"] }
 serde = { version = "1", features = ["derive"] }
 serde_json = "1"
 sha2 = "0.10"
+subtle = "2.6"
 tower-service = "0.3"
 uuid = { version = "1", features = ["v4", "js", "serde"] }
 worker = { version = "0.8.5", features = ["http", "d1", "axum"] }
@@ -31,4 +33,5 @@ wasm-bindgen = "0.2"
 d1-local = { path = "../tools/d1-local" }
 rand_core = { version = "0.6", features = ["getrandom"] }
 signature = "2.2"
+tokio = { version = "1", features = ["rt"] }
 tower = { version = "0.5", features = ["util"] }
diff --git a/client/src/lib.rs b/client/src/lib.rs
index aad32dc..3e0f009 100644
--- a/client/src/lib.rs
+++ b/client/src/lib.rs
@@ -4,6 +4,7 @@ pub mod error;
 pub mod master_data;
 pub mod middleware;
 pub mod ports;
+pub mod readings;
 pub mod routes;
 pub mod security;
 
diff --git a/client/src/readings.rs b/client/src/readings.rs
new file mode 100644
index 0000000..55c88cb
--- /dev/null
+++ b/client/src/readings.rs
@@ -0,0 +1 @@
+pub mod store;
diff --git a/client/src/readings/store.rs b/client/src/readings/store.rs
new file mode 100644
index 0000000..ef538dc
--- /dev/null
+++ b/client/src/readings/store.rs
@@ -0,0 +1,348 @@
+use async_trait::async_trait;
+use backend_engine_a::evaluation::UNAVAILABLE_ANSWER;
+use backend_engine_a::knowledge::{
+    CardKey, Category, ContextKey, ExpansionRole, Intent, Level, Position, ReadingContext,
+    ReleaseId, ReleaseSnapshot, Score, StatusKey,
+};
+use serde::{Deserialize, Serialize};
+use std::sync::Arc;
+
+mod proof;
+pub use proof::{
+    IntakeId, ReadingEntropy, ReadingId, SecureReadingEntropy, SessionBearer, SessionProof,
+};
+
+pub const SCREENING_TTL_SECS: u64 = 600;
+pub const READING_TTL_SECS: u64 = 30 * 24 * 60 * 60;
+
+#[derive(Debug, Clone, Copy, PartialEq, Eq)]
+pub enum StoreError {
+    Unavailable,
+    Corrupt,
+    InvalidInput,
+    MissingRelease,
+    ReleaseChanged,
+    ScreeningStale,
+}
+
+#[derive(Debug, Clone)]
+pub struct PublishedRelease {
+    pub snapshot: Arc<ReleaseSnapshot>,
+    pub digest: [u8; 32],
+}
+
+#[derive(Debug, Clone)]
+pub struct ActiveRelease {
+    pub generation: u64,
+    pub release: PublishedRelease,
+}
+
+#[derive(Debug, Clone, PartialEq, Eq)]
+pub struct ReleaseIdentity {
+    pub id: ReleaseId,
+    pub generation: u64,
+    pub digest: [u8; 32],
+}
+
+impl ActiveRelease {
+    pub fn identity(&self) -> ReleaseIdentity {
+        ReleaseIdentity {
+            id: self.release.snapshot.id().clone(),
+            generation: self.generation,
+            digest: self.release.digest,
+        }
+    }
+}
+
+#[derive(Debug, Clone, PartialEq, Eq)]
+pub struct PolicyIdentity {
+    pub version: String,
+    pub generation: u64,
+    pub digest: [u8; 32],
+}
+
+#[derive(Clone)]
+pub struct PolicyRecord {
+    pub identity: PolicyIdentity,
+    pub material: Vec<u8>,
+}
+
+#[derive(Debug, Clone, PartialEq, Eq)]
+pub struct CatalogText {
+    pub text_digest: [u8; 32],
+    pub configured_pair: ContextKey,
+}
+
+#[derive(Debug, Clone, PartialEq, Eq)]
+pub struct CatalogRevision {
+    pub suggestion_id: String,
+    pub text_revision: u64,
+    pub current: Option<CatalogText>,
+}
+
+pub struct PolicySwitch {
+    pub expected: Option<PolicyIdentity>,
+    pub version: String,
+    pub material: Vec<u8>,
+    pub catalog: Vec<CatalogRevision>,
+}
+
+#[derive(Debug, Clone, PartialEq, Eq)]
+pub enum PolicySwitchResult {
+    Applied(PolicyIdentity),
+    Conflict,
+}
+
+#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
+#[serde(deny_unknown_fields)]
+pub struct Selection {
+    pub category: Category,
+    pub question_type: Intent,
+    pub relationship_status: Option<StatusKey>,
+}
+
+impl Selection {
+    pub fn context_key(&self) -> ContextKey {
+        ContextKey {
+            category: self.category,
+            intent: self.question_type,
+        }
+    }
+
+    pub fn context(&self) -> ReadingContext {
+        ReadingContext {
+            key: self.context_key(),
+            status: self.relationship_status.clone(),
+        }
+    }
+
+    pub fn is_normalized(&self) -> bool {
+        (self.category == Category::Love) == self.relationship_status.is_some()
+    }
+}
+
+#[derive(Debug, Clone, PartialEq, Eq)]
+pub enum ScreenedSource {
+    Typed,
+    Predefined {
+        suggestion_id: String,
+        text_revision: u64,
+        text_digest: [u8; 32],
+        configured_pair: ContextKey,
+    },
+}
+
+#[derive(Debug, Clone)]
+pub struct NewScreening {
+    pub source: ScreenedSource,
+    pub policy: PolicyIdentity,
+    pub presented_release: ReleaseIdentity,
+    pub completed_at: u64,
+}
+
+#[derive(Debug)]
+pub struct IssuedScreening {
+    pub intake_id: IntakeId,
+    pub bearer: SessionBearer,
+    pub expires_at: u64,
+}
+
+#[derive(Debug, Clone)]
+pub struct Clearance {
+    pub intake_id: IntakeId,
+    pub source: ScreenedSource,
+    pub policy: PolicyIdentity,
+    pub presented_release: ReleaseIdentity,
+    pub completed_at: u64,
+    pub expires_at: u64,
+}
+
+#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
+#[serde(deny_unknown_fields)]
+pub struct ReadingCard {
+    pub card_key: CardKey,
+    pub position: Position,
+    pub display_name: String,
+}
+
+#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
+#[serde(
+    tag = "state",
+    content = "blocks",
+    rename_all = "snake_case",
+    deny_unknown_fields
+)]
+pub enum StageText {
+    Ready(Vec<String>),
+    NeedsOwner,
+}
+
+impl StageText {
+    pub fn unavailable_message(&self) -> Option<&'static str> {
+        matches!(self, Self::NeedsOwner).then_some(UNAVAILABLE_ANSWER)
+    }
+}
+
+#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
+#[serde(deny_unknown_fields)]
+pub struct BaselineRecord {
+    pub cards: [ReadingCard; 3],
+    pub result: StageText,
+}
+
+#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
+#[serde(deny_unknown_fields)]
+pub struct ExpansionRecord {
+    pub card: ReadingCard,
+    pub result: StageText,
+    pub advice_target: Option<Position>,
+}
+
+#[derive(Debug, Clone, PartialEq, Eq)]
+pub struct AuthorizedReading {
+    pub id: ReadingId,
+    pub release_id: ReleaseId,
+    pub selection: Selection,
+    pub started_at: u64,
+    pub expires_at: u64,
+    pub baseline: BaselineRecord,
+    pub expansion: Option<ExpansionRecord>,
+}
+
+#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
+#[serde(deny_unknown_fields)]
+pub struct TraceWeights {
+    pub numerators: Vec<u32>,
+    pub denominator: u32,
+}
+
+#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
+#[serde(deny_unknown_fields)]
+pub struct TraceVerdict {
+    pub total_numerator: i64,
+    pub total_denominator: u64,
+    pub rounded_hundredths: u16,
+    pub level: Level,
+    pub level_before_turn: Option<Level>,
+}
+
+#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
+#[serde(deny_unknown_fields)]
+pub struct TraceDiagnostic {
+    pub record: String,
+    pub field: String,
+}
+
+#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
+#[serde(deny_unknown_fields)]
+pub struct TraceRecord {
+    pub scores: Vec<Score>,
+    pub row_keys: Vec<String>,
+    pub role: Option<ExpansionRole>,
+    pub weights: Option<TraceWeights>,
+    pub verdict: Option<TraceVerdict>,
+    pub diagnostics: Vec<TraceDiagnostic>,
+}
+
+#[derive(Debug, Clone)]
+pub enum Confirmation {
+    Pending(Box<Clearance>),
+    ExpiredPending,
+    Committed(Box<AuthorizedReading>),
+    Inaccessible,
+}
+
+pub struct StartWrite {
+    pub intake_id: IntakeId,
+    pub proof: SessionProof,
+    pub selection: Selection,
+    pub expected_release: ReleaseIdentity,
+    pub policy: PolicyIdentity,
+    pub source: ScreenedSource,
+    pub baseline: BaselineRecord,
+    pub trace: TraceRecord,
+}
+
+#[derive(Debug, Clone)]
+pub enum StartCommit {
+    Created(Box<AuthorizedReading>),
+    Existing(Box<AuthorizedReading>),
+    ChangedSelection,
+    ReleaseStale,
+    ScreeningStale,
+    Inaccessible,
+}
+
+#[derive(Debug, Clone, PartialEq, Eq)]
+pub enum RefreshResult {
+    Refreshed,
+    Committed(Box<AuthorizedReading>),
+    ReleaseStale,
+    ScreeningStale,
+    Inaccessible,
+}
+
+pub struct ExpansionWrite {
+    pub id: ReadingId,
+    pub proof: SessionProof,
+    pub expected_baseline: BaselineRecord,
+    pub expansion: ExpansionRecord,
+    pub trace: TraceRecord,
+}
+
+#[derive(Debug, Clone)]
+pub enum ExpansionCommit {
+    Created(Box<AuthorizedReading>),
+    Existing(Box<AuthorizedReading>),
+    BaselineIneligible,
+    Inaccessible,
+}
+
+#[derive(Debug, Clone, Copy, PartialEq, Eq)]
+pub struct PurgeResult {
+    pub pending: u32,
+    pub readings: u32,
+}
+
+#[async_trait]
+pub trait ReadingStore: Send + Sync {
+    async fn load_active(&self) -> Result<Option<ActiveRelease>, StoreError>;
+    async fn load_published(&self, id: &ReleaseId) -> Result<PublishedRelease, StoreError>;
+    async fn load_policy(&self) -> Result<Option<PolicyRecord>, StoreError>;
+    async fn load_catalog(
+        &self,
+        policy: &PolicyIdentity,
+    ) -> Result<Option<Vec<CatalogRevision>>, StoreError>;
+    async fn issue_screening(&self, input: NewScreening) -> Result<IssuedScreening, StoreError>;
+    async fn load_confirmation(
+        &self,
+        id: &IntakeId,
+        proof: &SessionProof,
+    ) -> Result<Confirmation, StoreError>;
+    async fn refresh_presentation(
+        &self,
+        id: &IntakeId,
+        proof: &SessionProof,
+        policy: &PolicyIdentity,
+        from_generation: u64,
+        active_release: &ActiveRelease,
+    ) -> Result<RefreshResult, StoreError>;
+    async fn commit_start(&self, input: StartWrite) -> Result<StartCommit, StoreError>;
+    async fn load_reading(
+        &self,
+        id: &ReadingId,
+        proof: &SessionProof,
+    ) -> Result<Option<AuthorizedReading>, StoreError>;
+    async fn commit_expansion(&self, input: ExpansionWrite) -> Result<ExpansionCommit, StoreError>;
+    async fn delete_reading(
+        &self,
+        id: &ReadingId,
+        proof: &SessionProof,
+    ) -> Result<bool, StoreError>;
+    async fn purge_expired(&self) -> Result<PurgeResult, StoreError>;
+}
+
+#[async_trait]
+pub trait PolicyAuthority: Send + Sync {
+    async fn switch_policy(&self, input: PolicySwitch) -> Result<PolicySwitchResult, StoreError>;
+}
diff --git a/client/src/readings/store/proof.rs b/client/src/readings/store/proof.rs
new file mode 100644
index 0000000..9949a59
--- /dev/null
+++ b/client/src/readings/store/proof.rs
@@ -0,0 +1,110 @@
+use super::StoreError;
+use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
+use sha2::{Digest, Sha256};
+use std::{fmt, str::FromStr};
+use subtle::ConstantTimeEq;
+
+pub trait ReadingEntropy: Send + Sync {
+    fn fill(&self, dest: &mut [u8]) -> Result<(), StoreError>;
+}
+
+pub struct SecureReadingEntropy;
+
+impl ReadingEntropy for SecureReadingEntropy {
+    fn fill(&self, dest: &mut [u8]) -> Result<(), StoreError> {
+        getrandom::getrandom(dest).map_err(|_| StoreError::Unavailable)
+    }
+}
+
+macro_rules! opaque_id {
+    ($name:ident) => {
+        #[derive(Debug, Clone, PartialEq, Eq, Hash)]
+        pub struct $name(String);
+
+        impl $name {
+            pub fn generate(entropy: &dyn ReadingEntropy) -> Result<Self, StoreError> {
+                let mut bytes = [0; 16];
+                entropy.fill(&mut bytes)?;
+                Ok(Self(URL_SAFE_NO_PAD.encode(bytes)))
+            }
+
+            pub fn as_str(&self) -> &str {
+                &self.0
+            }
+        }
+
+        impl FromStr for $name {
+            type Err = StoreError;
+
+            fn from_str(value: &str) -> Result<Self, Self::Err> {
+                if value.len() == 22
+                    && URL_SAFE_NO_PAD
+                        .decode(value)
+                        .is_ok_and(|bytes| bytes.len() == 16)
+                {
+                    Ok(Self(value.into()))
+                } else {
+                    Err(StoreError::InvalidInput)
+                }
+            }
+        }
+    };
+}
+
+opaque_id!(IntakeId);
+opaque_id!(ReadingId);
+
+pub struct SessionBearer([u8; 32]);
+
+impl fmt::Debug for SessionBearer {
+    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
+        out.write_str("SessionBearer([redacted])")
+    }
+}
+
+impl SessionBearer {
+    pub fn generate(entropy: &dyn ReadingEntropy) -> Result<Self, StoreError> {
+        let mut bytes = [0; 32];
+        entropy.fill(&mut bytes)?;
+        Ok(Self(bytes))
+    }
+
+    pub fn parse(value: &str) -> Option<Self> {
+        if value.len() != 43 {
+            return None;
+        }
+        Some(Self(URL_SAFE_NO_PAD.decode(value).ok()?.try_into().ok()?))
+    }
+
+    pub fn into_response_secret(self) -> String {
+        URL_SAFE_NO_PAD.encode(self.0)
+    }
+
+    pub fn proof(&self) -> SessionProof {
+        SessionProof(Sha256::digest(self.0).into())
+    }
+}
+
+#[derive(Clone)]
+pub struct SessionProof([u8; 32]);
+
+impl fmt::Debug for SessionProof {
+    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
+        out.write_str("SessionProof([redacted])")
+    }
+}
+
+impl SessionProof {
+    pub fn verifier(&self, id: &IntakeId) -> [u8; 32] {
+        Sha256::new()
+            .chain_update(b"mmk:reading-session:v1\0")
+            .chain_update(id.as_str().as_bytes())
+            .chain_update(self.0)
+            .finalize()
+            .into()
+    }
+
+    pub fn matches(&self, id: &IntakeId, verifier: &[u8; 32]) -> bool {
+        bool::from(self.verifier(id).ct_eq(verifier))
+    }
+}
diff --git a/migrations/0004_customer_readings.sql b/migrations/0004_customer_readings.sql
new file mode 100644
index 0000000..85c7a47
--- /dev/null
+++ b/migrations/0004_customer_readings.sql
@@ -0,0 +1,54 @@
+CREATE TABLE IF NOT EXISTS reading_policy_versions (
+    version TEXT PRIMARY KEY NOT NULL CHECK (length(version) BETWEEN 1 AND 64),
+    digest TEXT NOT NULL CHECK (length(digest) = 43),
+    material TEXT NOT NULL CHECK (length(material) BETWEEN 1 AND 87382)
+);
+
+CREATE TABLE IF NOT EXISTS reading_policy_activations (
+    generation INTEGER PRIMARY KEY NOT NULL CHECK (generation BETWEEN 1 AND 9007199254740991),
+    version TEXT NOT NULL REFERENCES reading_policy_versions (version),
+    catalog_json TEXT NOT NULL CHECK (json_valid(catalog_json) AND length(catalog_json) <= 131072)
+);
+
+CREATE TABLE IF NOT EXISTS reading_clearances (
+    intake_id TEXT PRIMARY KEY NOT NULL CHECK (length(intake_id) = 22),
+    verifier TEXT NOT NULL CHECK (length(verifier) = 43),
+    source_json TEXT NOT NULL CHECK (json_valid(source_json) AND length(source_json) <= 512),
+    policy_generation INTEGER NOT NULL REFERENCES reading_policy_activations (generation),
+    release_id TEXT NOT NULL REFERENCES knowledge_releases (release_id),
+    release_generation INTEGER NOT NULL CHECK (release_generation BETWEEN 1 AND 9007199254740991),
+    release_digest TEXT NOT NULL CHECK (length(release_digest) = 64),
+    completed_at INTEGER NOT NULL CHECK (completed_at BETWEEN 1 AND 9007199254740991),
+    expires_at INTEGER NOT NULL CHECK (expires_at = completed_at + 600)
+);
+
+CREATE INDEX IF NOT EXISTS reading_clearances_expiry ON reading_clearances (expires_at, intake_id);
+
+CREATE TABLE IF NOT EXISTS reading_sessions (
+    reading_id TEXT PRIMARY KEY NOT NULL CHECK (length(reading_id) = 22),
+    intake_id TEXT UNIQUE NOT NULL CHECK (length(intake_id) = 22),
+    verifier TEXT NOT NULL CHECK (length(verifier) = 43),
+    release_id TEXT NOT NULL REFERENCES knowledge_releases (release_id),
+    selection_json TEXT NOT NULL CHECK (json_valid(selection_json)),
+    baseline_json TEXT NOT NULL CHECK (json_valid(baseline_json) AND length(baseline_json) <= 128),
+    expansion_json TEXT CHECK (json_valid(expansion_json) AND length(expansion_json) <= 128),
+    started_at INTEGER NOT NULL CHECK (started_at BETWEEN 1 AND 9007199254740991),
+    expires_at INTEGER NOT NULL CHECK (expires_at = started_at + 2592000)
+);
+
+CREATE INDEX IF NOT EXISTS reading_sessions_expiry ON reading_sessions (expires_at, reading_id);
+
+CREATE TABLE IF NOT EXISTS reading_stage_parts (
+    reading_id TEXT NOT NULL REFERENCES reading_sessions (reading_id) ON DELETE CASCADE,
+    stage INTEGER NOT NULL CHECK (stage IN (1, 2)),
+    part INTEGER NOT NULL CHECK (part >= 0),
+    text TEXT NOT NULL CHECK (length(CAST(text AS BLOB)) BETWEEN 1 AND 32768),
+    PRIMARY KEY (reading_id, stage, part)
+);
+
+CREATE TABLE IF NOT EXISTS reading_traces (
+    reading_id TEXT NOT NULL REFERENCES reading_sessions (reading_id) ON DELETE CASCADE,
+    stage INTEGER NOT NULL CHECK (stage IN (1, 2)),
+    trace_json TEXT NOT NULL CHECK (json_valid(trace_json) AND length(trace_json) BETWEEN 1 AND 8192),
+    PRIMARY KEY (reading_id, stage)
+);
```

## Green

```sh
cargo test --locked -p backend-client --test reading_store_types
cargo test --locked -p backend-client --test d1_readings_store upgrade_0004_preserves_0003_and_has_no_default_authority -- --ignored --exact
cargo test --locked -p seed-build --test migrations_ddl_only
```

The proof and upgrade tests each pass. The migration DDL check passes with both master-data checks.

## Standards

```sh
cargo fmt --all --check
cargo clippy --locked -p backend-client -p backend-engine-a --all-targets -- -D warnings
cargo clippy --locked -p backend-client -p backend-engine-a --target wasm32-unknown-unknown -- -D warnings
```

Expect all commands to exit successfully.
