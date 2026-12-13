# SPEC-003b p1. Release and session store

This plan implements the release reader, versioned policy persistence and authorized reading state. The [approved cut and Shared Contract](../SPEC-003b/SPEC-003b-ESTIMATE.md) and [SPEC-003b](../../specs/SPEC-003b-customer-reading-api.md) define its scope. Execution requires the cross-plan audit.

## Tasks

| Order | Task | Model / effort |
| --- | --- | --- |
| 01 | [x] [Domain, store ports and migration 0004](01_DOMAIN_AND_MIGRATION.md) | sonnet / medium |
| 02 | [x] [Published release validation and release-local projections](02_PUBLISHED_RELEASE_READS.md) | sonnet / medium |
| 03 | [x] [Durable policy identity and catalog revisions](03_POLICY_AUTHORITY.md) | sonnet / medium |
| 04 | [x] [Screening authority, refresh, commit and replay](04_SCREENING_AND_START.md) | sonnet / medium |
| 05 | [x] [Authorized reads and atomic expansion](05_RETRIEVAL_AND_EXPANSION.md) | sonnet / medium |
| 06 | [x] [Deletion, bounded expiry purge and persistence evidence](06_DELETE_PURGE_AND_ATOMICITY.md) | sonnet / medium |
| 07 | [x] [Documentation](07_DOCUMENTATION.md) | haiku / low |

## Applying patches

Each `diff` block is an exact patch with paths relative to `backend/`. Save one block including its final newline and omit the fence. From `backend/`, run `git -C .. apply --directory=backend --check /path/to/task.patch` followed by `git -C .. apply --directory=backend /path/to/task.patch`. Apply Harness and Tests blocks in document order, then run each Red command independently. Apply the Implementation block only after the expected red result. Run the Green and Standards commands before marking the task complete.

Use the installed local Wrangler for D1 cases. The D1 test binary creates isolated state under `target/tmp/d1` and uses synthetic data. The existing Rust commands and check settings are listed in [code standards](../../knowledges/code-standards.md).

## Interface Ledger

Public types and the object-safe ports live in `backend_client::readings::store`. All port methods are async and the ports are `Send + Sync`.

| Task | Production paths relative to backend | Exports or consumed interfaces |
| --- | --- | --- |
| 01 | `Cargo.lock`, `client/Cargo.toml`, `client/src/lib.rs`, `client/src/readings.rs`, `client/src/readings/store.rs`, `client/src/readings/store/proof.rs`, `migrations/0004_customer_readings.sql` | Declares `readings::store`. Exports the types and object-safe traits below. Adds `backend-engine-a` and `subtle` to the existing lock graph, and `tokio` as a client dev dependency. The DDL adds `reading_policy_versions`, `reading_policy_activations`, `reading_clearances`, `reading_sessions`, `reading_stage_parts`, `reading_traces` and two expiry indexes. |
| 02 | `engine-a/src/knowledge/snapshot.rs`, `client/src/readings/store.rs`, `client/src/readings/store/{release,sql}.rs` | Adds `ReleaseSnapshot::card_keys(&self) -> impl Iterator<Item = &CardKey>`, `contexts(&self) -> impl Iterator<Item = (ContextKey, AnswerMode)> + '_`, `status_options(&self) -> impl Iterator<Item = (&StatusKey, &str)>`. Exports `ReadingSqlPort`, `SqlStatement`, `SqlParameter` and `SqlReadingStore`. Reads the 0003 manifest and at most 64 chunks per ordered page. Uses the Engine A decoder and release-local name, mode and status lookups. |
| 03 | `client/src/readings/store.rs`, `client/src/readings/store/policy.rs` | Implements `PolicyAuthority` on `SqlReadingStore`, plus policy and catalog reads. Consumes the 0004 policy tables and exact p2 material/catalog. |
| 04 | `client/src/readings/store.rs`, `client/src/readings/store/{release,saved,screening,sql}.rs` | Implements screening, confirmation loading, refresh and start methods. Saves a stage manifest, ordered UTF-8 result parts and its trace in the same primary batch. Consumes the 0004 state tables, authoritative release and policy, proof and p3 projections. |
| 05 | `client/src/readings/store.rs`, `client/src/readings/store/{expansion,saved}.rs` | Implements authorized lookup and expansion. Consumes a saveable stage and trace from p3 and the original stored baseline. |
| 06 | `client/src/readings/store.rs`, `client/src/readings/store/{cleanup,port}.rs` | Implements delete, purge and `ReadingStore for SqlReadingStore`, with no default trait methods. |
| 07 | `docs/knowledges/features/reading-session-store.md`, `docs/architectures/reading-session-store.md`, `docs/knowledges/code-standards.md` | Documents usage, authority, version and retention invariants, local evidence and runtime limits. |

Tests introduced by task. Task 01 adds `client/tests/reading_store_types.rs` and `client/tests/d1_readings_store.rs`. Task 02 adds `client/tests/reading_release_bounds.rs` and the `release.rs` and `support.rs` modules under `client/tests/d1_readings_store/`. Tasks 03 through 06 append the `policy.rs`, `screening.rs`, `expansion.rs` and `atomic.rs` modules there, respectively. Task 04 extends `support.rs` with deterministic time and entropy.

### Store and transport signatures

```rust
// Methods of ReadingStore. All methods take &self.
async fn load_active(&self) -> Result<Option<ActiveRelease>, StoreError>;
async fn load_published(&self, id: &ReleaseId) -> Result<PublishedRelease, StoreError>;
async fn load_policy(&self) -> Result<Option<PolicyRecord>, StoreError>;
async fn load_catalog(&self, policy: &PolicyIdentity) -> Result<Option<Vec<CatalogRevision>>, StoreError>;
async fn issue_screening(&self, input: NewScreening) -> Result<IssuedScreening, StoreError>;
async fn load_confirmation(&self, id: &IntakeId, proof: &SessionProof) -> Result<Confirmation, StoreError>;
async fn refresh_presentation(&self, id: &IntakeId, proof: &SessionProof, policy: &PolicyIdentity,
                               from_generation: u64, active_release: &ActiveRelease) -> Result<RefreshResult, StoreError>;
async fn commit_start(&self, input: StartWrite) -> Result<StartCommit, StoreError>;
async fn load_reading(&self, id: &ReadingId, proof: &SessionProof) -> Result<Option<AuthorizedReading>, StoreError>;
async fn commit_expansion(&self, input: ExpansionWrite) -> Result<ExpansionCommit, StoreError>;
async fn delete_reading(&self, id: &ReadingId, proof: &SessionProof) -> Result<bool, StoreError>;
async fn purge_expired(&self) -> Result<PurgeResult, StoreError>;

// Method of ReadingSqlPort.
async fn batch(&self, statements: Vec<SqlStatement>) -> Result<Vec<Vec<String>>, StoreError>;

pub struct SqlStatement { pub sql: &'static str, pub parameters: Vec<SqlParameter> }
pub enum SqlParameter { Text(String), Integer(u64), Null }
pub enum StoreError { Unavailable, Corrupt, InvalidInput, MissingRelease, ReleaseChanged, ScreeningStale }
```

`SqlStatement::new(sql: &'static str, parameters: impl Into<Vec<SqlParameter>>) -> Self` takes static SQL. The SQL adapter returns one set per statement and one `row_json` text value per row. The batch uses the primary and is atomic. The ignored Wrangler test adapter lives in the p1 test binary. A host installer can implement the SQL port and reuse the same production policy CAS.

All timestamps in the store are unsigned UTC epoch seconds. Production binds the database clock and uses `unixepoch()` inside each authority check. Host tests call `SqlReadingStore::new(Arc<dyn ReadingSqlPort>).with_test_inputs(Arc<dyn crate::ports::Clock>, Arc<dyn ReadingEntropy>)`. The Worker calls `SqlReadingStore::from_d1(worker::D1Database)`. Implementors can put the store behind `Arc<dyn ReadingStore>` and independently behind `Arc<dyn PolicyAuthority>`.

```rust
pub struct ReleaseIdentity {
    pub id: ReleaseId,
    pub generation: u64,
    pub digest: [u8; 32],
}

pub struct NewScreening {
    pub source: ScreenedSource,
    pub policy: PolicyIdentity,
    pub presented_release: ReleaseIdentity,
    pub completed_at: u64,
}

pub struct IssuedScreening {
    pub intake_id: IntakeId,
    pub bearer: SessionBearer,
    pub expires_at: u64,
}

pub struct CatalogText {
    pub text_digest: [u8; 32],
    pub configured_pair: ContextKey,
}

pub struct CatalogRevision {
    pub suggestion_id: String,
    pub text_revision: u64,
    pub current: Option<CatalogText>,
}

pub struct PolicySwitch {
    pub expected: Option<PolicyIdentity>,
    pub version: String,
    pub material: Vec<u8>,
    pub catalog: Vec<CatalogRevision>,
}

pub enum PolicySwitchResult {
    Applied(PolicyIdentity),
    Conflict,
}

pub enum Confirmation {
    Pending(Box<Clearance>),
    ExpiredPending,
    Committed(Box<AuthorizedReading>),
    Inaccessible,
}

pub enum RefreshResult {
    Refreshed,
    Committed(Box<AuthorizedReading>),
    ReleaseStale,
    ScreeningStale,
    Inaccessible,
}
```

Use `ActiveRelease::identity(&self) -> ReleaseIdentity` to prepare a grant. The active policy read returns `PolicyRecord { identity: PolicyIdentity { version: String, generation: u64, digest: [u8; 32] }, material: Vec<u8> }`. Read revisions with `ReadingStore::load_catalog(&self, policy: &PolicyIdentity) -> Result<Option<Vec<CatalogRevision>>, StoreError>` before building a switch. An identity that stopped being current yields `None`. The switch takes the complete catalog, including tombstones. Unchanged text keeps its revision. Edit, removal and recreation each advance a revision. The `PolicyAuthority::switch_policy(&self, input: PolicySwitch) -> Result<PolicySwitchResult, StoreError>` compare-and-swap checks `expected` and publishes immutable material with the next activation generation. A previous version can be selected again with identical material bytes and current revision history.

`ReadingStore::issue_screening(&self, input: NewScreening) -> Result<IssuedScreening, StoreError>` distinguishes a stale policy or source via `ScreeningStale` and a stale activation via `ReleaseChanged`. `SessionBearer::parse(&str) -> Option<SessionBearer>`, `SessionBearer::proof(&self) -> SessionProof`, and `SessionBearer::into_response_secret(self) -> String` are the input, verification and grant seams. `IntakeId` and `ReadingId` implement `FromStr<Err = StoreError>` and expose `as_str(&self) -> &str`.

### Lifecycle records

```rust
pub struct PublishedRelease { pub snapshot: Arc<ReleaseSnapshot>, pub digest: [u8; 32] }
pub struct ActiveRelease { pub generation: u64, pub release: PublishedRelease }
pub struct Selection { pub category: Category, pub question_type: Intent, pub relationship_status: Option<StatusKey> }
pub enum ScreenedSource {
    Typed,
    Predefined { suggestion_id: String, text_revision: u64, text_digest: [u8; 32], configured_pair: ContextKey },
}
pub struct Clearance {
    pub intake_id: IntakeId, pub source: ScreenedSource, pub policy: PolicyIdentity,
    pub presented_release: ReleaseIdentity, pub completed_at: u64, pub expires_at: u64,
}
pub struct ReadingCard { pub card_key: CardKey, pub position: Position, pub display_name: String }
pub enum StageText { Ready(Vec<String>), NeedsOwner }
pub struct BaselineRecord { pub cards: [ReadingCard; 3], pub result: StageText }
pub struct ExpansionRecord { pub card: ReadingCard, pub result: StageText, pub advice_target: Option<Position> }
pub struct AuthorizedReading {
    pub id: ReadingId, pub release_id: ReleaseId, pub selection: Selection,
    pub started_at: u64, pub expires_at: u64, pub baseline: BaselineRecord,
    pub expansion: Option<ExpansionRecord>,
}
pub struct StartWrite {
    pub intake_id: IntakeId, pub proof: SessionProof, pub selection: Selection,
    pub expected_release: ReleaseIdentity, pub policy: PolicyIdentity, pub source: ScreenedSource,
    pub baseline: BaselineRecord, pub trace: TraceRecord,
}
pub enum StartCommit {
    Created(Box<AuthorizedReading>), Existing(Box<AuthorizedReading>), ChangedSelection,
    ReleaseStale, ScreeningStale, Inaccessible,
}
pub struct ExpansionWrite {
    pub id: ReadingId, pub proof: SessionProof, pub expected_baseline: BaselineRecord,
    pub expansion: ExpansionRecord, pub trace: TraceRecord,
}
pub enum ExpansionCommit {
    Created(Box<AuthorizedReading>), Existing(Box<AuthorizedReading>), BaselineIneligible, Inaccessible,
}
pub struct PurgeResult { pub pending: u32, pub readings: u32 }

pub struct TraceWeights { pub numerators: Vec<u32>, pub denominator: u32 }
pub struct TraceVerdict {
    pub total_numerator: i64, pub total_denominator: u64, pub rounded_hundredths: u16,
    pub level: Level, pub level_before_turn: Option<Level>,
}
pub struct TraceDiagnostic { pub record: String, pub field: String }
pub struct TraceRecord {
    pub scores: Vec<Score>, pub row_keys: Vec<String>, pub role: Option<ExpansionRole>,
    pub weights: Option<TraceWeights>, pub verdict: Option<TraceVerdict>, pub diagnostics: Vec<TraceDiagnostic>,
}
```

`Selection::context_key(&self) -> ContextKey`, `context(&self) -> ReadingContext` and `is_normalized(&self) -> bool` supply Engine A input and enforce presence of a status only for love. `StageText::unavailable_message(&self) -> Option<&'static str>` returns the D22 message for `NeedsOwner`. `ReadingEntropy::fill(&self, dest: &mut [u8]) -> Result<(), StoreError>` is used by ID and bearer generators. Production `SecureReadingEntropy` uses the OS or Worker cryptographic source.

The 0003 writer leaves published headers and chunks intact. The refresh permits idempotent presentation of the exact current release after a lost refresh response. The client never consults live master data when validating published snapshots or enumerating their keys. Pinning survives release activation ABA. Only the first-draw commit and pending presentation refresh depend on the current activation. A valid saved replay precedes pending safety and release decisions. A committed session has no pending clearance row. Deletion removes the committed session, saved output parts and trace. A deleted session cannot restore pending authority.

## Battleground decisions

- [Guard authority and lifecycle writes on the primary](../../battlegrounds/SPEC-003b-p1-release-session-store/atomic-authority/debate.md).
- [Read and validate bounded published chunks](../../battlegrounds/SPEC-003b-p1-release-session-store/published-release-loader/debate.md).
- [Persist immutable policy material and catalog revisions](../../battlegrounds/SPEC-003b-p1-release-session-store/policy-history/debate.md).

## Cross-Plan Assumptions

- p2 validates launch and fallback evidence, derives catalog revisions from the current durable state, and supplies the exact approved material and effective source binding. p1 verifies policy generation, monotonic catalog revisions and current source membership when applying state transitions.
- p3 validates effective source and selection against the loaded release and policy, reconstructs Engine A's pinned baseline for expansion, and supplies saved stages and private traces. p1 closes release/policy races at writes and returns the committed winner.
- p4 composes the Worker adapter, owns router and scheduler wiring, and adds the p1 local D1 binary to `make test-d1`. It measures release loading in the runtime and owns customer DTOs and error mapping.

## Proto-Spec Candidates

- p1-candidate-01. Cache verified immutable snapshot bytes or bounded projections across requests after representative runtime measurements. The current plan keeps cold reads verifiable and the activation guard fresh.


## Planning evidence

The isolated host run loaded a 5,655,629-byte dense fixture in three chunk pages and the 16,777,216-byte boundary fixture in eight chunk pages. Debug elapsed time was 3.34 s and 6.15 s respectively. The host test generates hex rows in a synthetic transport and runs production validation and decoding. A full release load uses at most nine D1 calls including its manifest. Each 64-part page returns up to 4 MiB of hexadecimal text before decoding. Measure Worker CPU, peak memory, and query result and batch sizes on representative approved releases before enabling customer traffic.

All 16 isolated Wrangler D1 cases passed. They exercise a full 64-part release page, a baseline larger than 2 MB, a large expansion with a persisted advice target, constrained rollback, a release and policy switch after preflight, and both delete/expand commit orders. The Worker D1 sessions and binding marshaling are exercised by the assembled loopback. Host and wasm32 Clippy and the workspace wasm32 type check passed on the p1 draft.

The Plan Auditor should check policy installer material-to-catalog alignment, loss-of-refresh retry across p1 and p3, and combined D1 calls across release, policy and session work.
