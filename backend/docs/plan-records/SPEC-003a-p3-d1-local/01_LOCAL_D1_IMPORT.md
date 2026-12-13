---
model: sonnet
effort: medium
reason: "Adds the migration, Wrangler local adapter and atomic import/replay."
---

# Store validated drafts in isolated local D1

Read [00_OVERVIEW.md](00_OVERVIEW.md). Commands run from `backend/` unless specified.

## Harness

Install the repository's pinned local test tool if absent. From `backend/admin/` run `npm install --no-save wrangler@4.168.0`. The local adapter accepts this exact version and uses a private config and state directory with `--local`.

Replace `Cargo.toml`.

````toml
[workspace]
resolver = "2"
members = ["master-data", "engine-a", "client", "admin", "tools/create-user", "tools/seed-build", "tools/d1-local", "tools/knowledge-local"]

[profile.release]
opt-level = "s"
lto = true
strip = true
codegen-units = 1
````


Insert this exact package stanza into `Cargo.lock` before the next package in alphabetical order. Keep p1's `backend-engine-a` registration and every existing resolution.


````toml
[[package]]
name = "knowledge-local"
version = "0.1.0"
dependencies = [
 "backend-engine-a",
 "libc",
 "serde_json",
 "sha2",
]
````


Write `tools/knowledge-local/Cargo.toml`.

````toml
[package]
name = "knowledge-local"
version = "0.1.0"
edition = "2021"
rust-version = "1.85"
publish = false

[dependencies]
backend-engine-a = { path = "../../engine-a" }
libc = "0.2"
serde_json = "1"
sha2 = "0.10"

[[test]]
name = "d1"
path = "tests/d1/main.rs"
````


Write `tools/knowledge-local/src/lib.rs`.

````rust
mod d1;
mod storage;

pub use storage::{
    Active, ImportOutcome, ReleaseState, Store, StoreError, StoredRelease, MAX_INPUT_BYTES,
};
````


Write `tools/knowledge-local/src/storage.rs`.

````rust
use crate::d1::{Db, DbError};
use backend_engine_a::knowledge::{Diagnostic, ReleaseId, ReleaseSnapshot};
use std::path::Path;

pub const MAX_INPUT_BYTES: usize = 16 * 1024 * 1024;

#[derive(Debug)]
pub enum StoreError {
    UnsafePath,
    MissingTool,
    Database,
    Corrupt,
    MissingRelease,
    ReleaseIdMismatch,
    InvalidKnowledge(Vec<Diagnostic>),
    StaleRevision { current: u64 },
    WrongState(ReleaseState),
    InvalidConfirmation,
    UnconfirmableField,
    NotReady(Vec<Diagnostic>),
    StaleEvidence,
    StaleActive(Active),
}

impl From<DbError> for StoreError {
    fn from(error: DbError) -> Self {
        match error {
            DbError::UnsafePath => Self::UnsafePath,
            DbError::MissingTool => Self::MissingTool,
            DbError::Failed => Self::Database,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReleaseState {
    Draft,
    InReview,
    Published,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Active {
    pub release_id: Option<ReleaseId>,
    pub generation: u64,
}

pub struct StoredRelease {
    pub state: ReleaseState,
    pub revision: u64,
    pub evidence_generation: u64,
    pub snapshot: ReleaseSnapshot,
}

pub struct Store {
    _db: Db,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImportOutcome {
    Loaded,
    AlreadyLoaded,
    Conflict,
}

impl Store {
    pub fn open(state: &Path) -> Result<Self, StoreError> {
        Ok(Self { _db: Db::open(state)? })
    }

    pub fn initialize(&self) -> Result<(), StoreError> {
        Err(StoreError::Database)
    }

    pub fn import(&self, _input: &[u8]) -> Result<ImportOutcome, StoreError> {
        Err(StoreError::Database)
    }

    pub fn load(&self, _id: &ReleaseId) -> Result<StoredRelease, StoreError> {
        Err(StoreError::MissingRelease)
    }
}
````


Write `migrations/0003_reading_knowledge.sql`.

````sql
-- Release data is self-contained. The store supplies the transaction guards.
CREATE TABLE IF NOT EXISTS knowledge_releases (
    release_id TEXT PRIMARY KEY NOT NULL,
    state TEXT NOT NULL CHECK (state IN ('draft', 'in_review', 'published')),
    revision INTEGER NOT NULL CHECK (revision BETWEEN 1 AND 9007199254740991),
    evidence_generation INTEGER NOT NULL CHECK (evidence_generation BETWEEN 0 AND 9007199254740991),
    payload_bytes INTEGER NOT NULL CHECK (payload_bytes BETWEEN 1 AND 16777216),
    payload_digest BLOB NOT NULL CHECK (length(payload_digest) = 32)
);

CREATE TABLE IF NOT EXISTS knowledge_chunks (
    release_id TEXT NOT NULL REFERENCES knowledge_releases (release_id),
    part INTEGER NOT NULL CHECK (part BETWEEN 0 AND 511),
    payload BLOB NOT NULL CHECK (length(payload) BETWEEN 1 AND 32768),
    PRIMARY KEY (release_id, part)
);

CREATE TABLE IF NOT EXISTS knowledge_evidence (
    release_id TEXT NOT NULL REFERENCES knowledge_releases (release_id),
    record TEXT NOT NULL,
    field TEXT NOT NULL,
    value_digest BLOB NOT NULL CHECK (length(value_digest) = 32),
    actor_id TEXT NOT NULL CHECK (length(CAST(actor_id AS BLOB)) BETWEEN 1 AND 128),
    confirmed_at_unix_ms INTEGER NOT NULL CHECK (confirmed_at_unix_ms BETWEEN 1 AND 9007199254740991),
    review_ref TEXT NOT NULL CHECK (length(CAST(review_ref AS BLOB)) BETWEEN 1 AND 128),
    PRIMARY KEY (release_id, record, field)
);

CREATE TABLE IF NOT EXISTS knowledge_active (
    singleton INTEGER PRIMARY KEY NOT NULL CHECK (singleton = 1),
    release_id TEXT NOT NULL REFERENCES knowledge_releases (release_id),
    generation INTEGER NOT NULL CHECK (generation BETWEEN 1 AND 9007199254740991)
);

CREATE TABLE IF NOT EXISTS knowledge_write_guard (
    singleton INTEGER PRIMARY KEY NOT NULL CHECK (singleton = 1),
    passed INTEGER NOT NULL CONSTRAINT knowledge_guard_passed CHECK (passed = 1)
);
````


Write `tools/knowledge-local/src/d1.rs`.

````rust
use serde_json::{Map, Value};
use std::env;
use std::fmt::Write as _;
use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::{ErrorKind, Write as _};
use std::os::fd::AsRawFd;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

const CONFIG: &str = r#"{"name":"knowledge-local","compatibility_date":"2026-01-01","d1_databases":[{"binding":"DB","database_name":"knowledge-local","database_id":"00000000-0000-0000-0000-000000000001"}]}"#;
const VERSION: &str = "4.168.0";
const MIGRATION: &str = include_str!("../../../migrations/0003_reading_knowledge.sql");
static NEXT_SCRATCH: AtomicU64 = AtomicU64::new(0);

pub(crate) type Row = Map<String, Value>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum DbError {
    UnsafePath,
    MissingTool,
    Failed,
}

pub(crate) struct Db {
    state: PathBuf,
}

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Result<Self, DbError> {
        let base = env::temp_dir()
            .canonicalize()
            .map_err(|_| DbError::UnsafePath)?;
        check_outside_checkout(&base)?;
        let time = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| DbError::Failed)?
            .as_nanos();
        let serial = NEXT_SCRATCH.fetch_add(1, Ordering::Relaxed);
        let path = base.join(format!(
            "mmk-knowledge-{}-{time}-{serial}",
            std::process::id()
        ));
        DirBuilder::new()
            .mode(0o700)
            .create(&path)
            .map_err(|_| DbError::Failed)?;
        Ok(Self(path))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn backend_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn check_outside_checkout(path: &Path) -> Result<(), DbError> {
    let checkout = backend_dir()
        .join("..")
        .canonicalize()
        .map_err(|_| DbError::UnsafePath)?;
    if path.starts_with(checkout) || path.parent().is_none() {
        return Err(DbError::UnsafePath);
    }
    Ok(())
}

impl Db {
    pub(crate) fn open(state: &Path) -> Result<Self, DbError> {
        let state = state.canonicalize().map_err(|_| DbError::UnsafePath)?;
        check_outside_checkout(&state)?;
        let metadata = state.metadata().map_err(|_| DbError::UnsafePath)?;
        if !metadata.is_dir() || metadata.permissions().mode() & 0o077 != 0 {
            return Err(DbError::UnsafePath);
        }
        // Miniflare stores D1 under these child directories. Reject a substituted path.
        for relative in [
            "v3",
            "v3/d1",
            "v3/d1/miniflare-D1DatabaseObject",
            "v3/cache",
            "v3/cache/miniflare-CacheObject",
        ] {
            let child = state.join(relative);
            match child.symlink_metadata() {
                Ok(info) if !info.is_dir() || info.file_type().is_symlink() => {
                    return Err(DbError::UnsafePath);
                }
                Ok(_) => {
                    let contents = fs::read_dir(&child).map_err(|_| DbError::UnsafePath)?;
                    for entry in contents {
                        let entry = entry.map_err(|_| DbError::UnsafePath)?;
                        if entry
                            .file_type()
                            .map_err(|_| DbError::UnsafePath)?
                            .is_symlink()
                        {
                            return Err(DbError::UnsafePath);
                        }
                    }
                }
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
                Err(_) => return Err(DbError::UnsafePath),
            }
        }
        Ok(Self { state })
    }

    pub(crate) fn migrate(&self) -> Result<(), DbError> {
        self.run(MIGRATION).map(|_| ())
    }

    fn lock_state(&self) -> Result<File, DbError> {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(self.state.join(".knowledge-lock"))
            .map_err(|_| DbError::UnsafePath)?;
        let info = file.metadata().map_err(|_| DbError::UnsafePath)?;
        if !info.is_file() || info.permissions().mode() & 0o077 != 0 {
            return Err(DbError::UnsafePath);
        }
        loop {
            // SAFETY: The live File owns this descriptor for the duration of flock.
            let code = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX) };
            if code == 0 {
                return Ok(file);
            }
            if std::io::Error::last_os_error().kind() != ErrorKind::Interrupted {
                return Err(DbError::Failed);
            }
        }
    }

    pub(crate) fn run(&self, sql: &str) -> Result<Vec<Vec<Row>>, DbError> {
        // Two Wrangler processes can contend on the Miniflare state even before SQL runs.
        let _lock = self.lock_state()?;
        let scratch = Scratch::new()?;
        let config = scratch.0.join("wrangler.json");
        let file = scratch.0.join("batch.sql");
        fs::write(&config, CONFIG).map_err(|_| DbError::Failed)?;
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&file)
            .and_then(|mut file| file.write_all(sql.as_bytes()))
            .map_err(|_| DbError::Failed)?;

        let admin_modules = backend_dir().join("admin/node_modules");
        let local_manifest = admin_modules.join("wrangler/package.json");
        let installed = fs::read(local_manifest)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
            .is_some_and(|manifest| manifest["version"] == VERSION);
        if !installed {
            return Err(DbError::MissingTool);
        }
        let mut cmd = Command::new(admin_modules.join(".bin/wrangler"));
        cmd.current_dir(&scratch.0).env_clear();
        for key in ["PATH", "HOME"] {
            if let Some(value) = env::var_os(key) {
                cmd.env(key, value);
            }
        }
        let output = cmd
            .args(["d1", "execute", "DB", "--local", "--json", "--config"])
            .arg(config)
            .arg("--persist-to")
            .arg(&self.state)
            .arg("--file")
            .arg(file)
            .env("WRANGLER_SEND_METRICS", "false")
            .env("WRANGLER_WRITE_LOGS", "false")
            .env("npm_config_logs_max", "0")
            .stdin(Stdio::null())
            .output()
            .map_err(|_| DbError::Failed)?;
        if !output.status.success() {
            return Err(DbError::Failed);
        }
        let sets: Value = serde_json::from_slice(&output.stdout).map_err(|_| DbError::Failed)?;
        sets.as_array()
            .ok_or(DbError::Failed)?
            .iter()
            .map(|set| {
                let rows = set["results"].as_array().ok_or(DbError::Failed)?;
                rows.iter()
                    .map(|row| row.as_object().cloned().ok_or(DbError::Failed))
                    .collect()
            })
            .collect()
    }
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    let mut encoded = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        write!(&mut encoded, "{byte:02x}").expect("write to String");
    }
    encoded
}

pub(crate) fn unhex(text: &str) -> Result<Vec<u8>, DbError> {
    if !text.is_ascii() || text.len() % 2 != 0 {
        return Err(DbError::Failed);
    }
    (0..text.len())
        .step_by(2)
        .map(|offset| {
            u8::from_str_radix(&text[offset..offset + 2], 16).map_err(|_| DbError::Failed)
        })
        .collect()
}

pub(crate) fn blob(bytes: &[u8]) -> String {
    format!("X'{}'", hex(bytes))
}

pub(crate) fn text(value: &str) -> String {
    format!("CAST({} AS TEXT)", blob(value.as_bytes()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sql_values_are_data() {
        assert_eq!(text("a'\0;"), "CAST(X'6127003b' AS TEXT)");
        assert_eq!(unhex("00FF").unwrap(), [0, 255]);
        assert!(unhex("é").is_err());
        assert!(unhex("f").is_err());
    }

    #[test]
    fn state_inside_checkout_or_public_directory_is_rejected() {
        assert!(matches!(Db::open(&backend_dir()), Err(DbError::UnsafePath)));
        let scratch = Scratch::new().unwrap();
        let outside = scratch.0.join("public");
        DirBuilder::new().mode(0o755).create(&outside).unwrap();
        assert!(matches!(Db::open(&outside), Err(DbError::UnsafePath)));
    }

    #[test]
    #[ignore = "needs pinned wrangler and local D1; run with make test-d1-knowledge"]
    fn upgrade_preserves_populated_0002_and_batch_failure_rolls_back() {
        let scratch = Scratch::new().unwrap();
        let db = Db::open(&scratch.0).unwrap();
        db.run(include_str!("../../../migrations/0002_master_data.sql"))
            .unwrap();
        db.run("INSERT INTO love_statuses VALUES ('fixture', 'daily', 'reading', 1, 1);")
            .unwrap();
        let before = db.run("SELECT * FROM love_statuses;").unwrap();
        db.migrate().unwrap();
        db.migrate().unwrap();
        assert_eq!(db.run("SELECT * FROM love_statuses;").unwrap(), before);
        let read = "SELECT * FROM knowledge_releases;";
        assert!(db.run(read).unwrap()[0].is_empty());
        assert!(db.run("INSERT INTO knowledge_write_guard VALUES (1,1); INSERT INTO knowledge_write_guard VALUES (1,0);").is_err());
        assert!(db.run("SELECT * FROM knowledge_write_guard;").unwrap()[0].is_empty());
    }

    #[test]
    #[ignore = "needs pinned wrangler and local D1; run with make test-d1-knowledge"]
    fn valid_import_rolls_back_after_second_chunk_write_fails() {
        let scratch = Scratch::new().unwrap();
        let store = crate::Store::open(&scratch.0).unwrap();
        store.db.migrate().unwrap();
        store.db.run("CREATE TRIGGER fail_chunk BEFORE INSERT ON knowledge_chunks WHEN NEW.part = 1 BEGIN SELECT RAISE(ABORT, 'synthetic'); END;").unwrap();
        let mut input = br#"{"schema_version":1,"release_id":"interrupted"}"#.to_vec();
        input.resize(32769, b' ');
        assert!(matches!(
            store.import(&input),
            Err(crate::StoreError::Database)
        ));
        let rows = store.db.run("SELECT release_id FROM knowledge_releases; SELECT release_id FROM knowledge_chunks;").unwrap();
        assert!(rows.iter().all(Vec::is_empty));
    }
}
````


In `Makefile`, replace the exact wasm command line as follows.


````diff
-	cargo check --workspace --exclude create-user --exclude seed-build --exclude d1-local --target wasm32-unknown-unknown
+	cargo check --workspace --exclude create-user --exclude seed-build --exclude d1-local --exclude knowledge-local --target wasm32-unknown-unknown --locked
````


In `../.github/workflows/backend-ci.yml`, add the reference-file filter after each of the two `"backend/**"` filter lines. Replace the wasm commands and host clippy step label using the exact changes below.


````diff
       - "backend/**"
+      - "docs/reference/engine-a/**"
-        run: cargo check --workspace --exclude create-user --exclude seed-build --exclude d1-local --target wasm32-unknown-unknown --locked
+        run: cargo check --workspace --exclude create-user --exclude seed-build --exclude d1-local --exclude knowledge-local --target wasm32-unknown-unknown --locked
-      - name: Clippy (host, all targets incl. tests, create-user, seed-build and d1-local)
+      - name: Clippy (host workspace, all targets)
-        run: cargo clippy --workspace --exclude create-user --exclude seed-build --exclude d1-local --target wasm32-unknown-unknown --locked -- -D warnings
+        run: cargo clippy --workspace --exclude create-user --exclude seed-build --exclude d1-local --exclude knowledge-local --target wasm32-unknown-unknown --locked -- -D warnings
````


## Tests

Write `tools/knowledge-local/tests/d1/main.rs`.

````rust
mod import;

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


Write `tools/knowledge-local/tests/d1/import.rs`.

````rust
use super::{minimal, State};
use backend_engine_a::knowledge::{parse_release_json, DiagnosticCode};
use knowledge_local::{ImportOutcome, ReleaseState, StoreError, MAX_INPUT_BYTES};
use serde_json::json;
use std::sync::Barrier;

#[test]
#[ignore = "needs pinned wrangler and local D1; run with make test-d1-knowledge"]
fn invalid_import_has_no_write_and_replay_is_canonical() {
    let state = State::new();
    let store = state.open();
    for invalid in [
        br#"{"schema_version":1,"release_id":"duplicate","cards":[{"card_key":"k"},{"card_key":"k"}]}"#.as_slice(),
        br#"{"schema_version":1,"release_id":"weight","rules":{"four_weights":{"numerators":{"past":1,"present":1,"future":1,"expansion":1},"denominator":3}}}"#.as_slice(),
        br#"{"schema_version":1,"release_id":"template","templates":[{"key":"past","text":"{unknown}"}]}"#.as_slice(),
    ] {
        assert!(matches!(store.import(invalid), Err(StoreError::InvalidKnowledge(_))));
    }
    let mut bad = minimal("canonical");
    bad["base_rows"][0]["score"] = json!(11);
    assert!(matches!(
        store.import(bad.to_string().as_bytes()),
        Err(StoreError::InvalidKnowledge(issues))
            if issues.iter().any(|issue| issue.code == DiagnosticCode::InvalidValue
                && issue.field == "score")
    ));
    assert_eq!(std::fs::read_dir(&state.0).unwrap().count(), 0);

    let initial = minimal("canonical");
    assert_eq!(
        store.import(initial.to_string().as_bytes()).unwrap(),
        ImportOutcome::Loaded
    );
    let equivalent = b"{ \"release_id\": \"canonical\", \"schema_version\": 1, \"base_rows\":[{\"score\":5,\"category\":\"work\",\"card_key\":\"fixture\",\"texts\":[]}], \"cards\":[{\"display_name\":\"Synthetic card\",\"card_key\":\"fixture\"}] }";
    assert_eq!(
        store.import(equivalent).unwrap(),
        ImportOutcome::AlreadyLoaded
    );
    bad["base_rows"][0]["score"] = json!(6);
    assert_eq!(
        store.import(bad.to_string().as_bytes()).unwrap(),
        ImportOutcome::Conflict
    );
    bad["base_rows"][0]["score"] = json!(5);
    bad["cards"][0]["display_name"] = json!("Different");
    assert_eq!(
        store.import(bad.to_string().as_bytes()).unwrap(),
        ImportOutcome::Conflict
    );
    let stored = state.open().load(&"canonical".parse().unwrap()).unwrap();
    assert_eq!(stored.state, ReleaseState::Draft);
    assert_eq!(stored.revision, 1);
    assert_eq!(
        stored.snapshot.canonical_json(),
        parse_release_json(equivalent).unwrap().canonical_json()
    );
}

#[test]
#[ignore = "needs pinned wrangler and local D1; run with make test-d1-knowledge"]
fn same_id_concurrent_writes_are_whole_and_reopen_reads_the_winner() {
    let state = State::new();
    let seed = state.load(&minimal("seed"));
    drop(seed);
    let mut b = minimal("raced");
    b["base_rows"][0]["score"] = json!(9);
    let a = minimal("raced").to_string().into_bytes();
    let b = b.to_string().into_bytes();
    let gate = Barrier::new(2);
    let (a_result, b_result) = std::thread::scope(|threads| {
        let a_task = threads.spawn(|| {
            gate.wait();
            state.open().import(&a).unwrap()
        });
        let b_task = threads.spawn(|| {
            gate.wait();
            state.open().import(&b).unwrap()
        });
        (a_task.join().unwrap(), b_task.join().unwrap())
    });
    let winner = match (a_result, b_result) {
        (ImportOutcome::Loaded, ImportOutcome::Conflict) => a,
        (ImportOutcome::Conflict, ImportOutcome::Loaded) => b,
        other => panic!("unexpected outcomes: {other:?}"),
    };
    let store = state.open();
    let snapshot = store.load(&"raced".parse().unwrap()).unwrap().snapshot;
    assert_eq!(
        snapshot.canonical_json(),
        parse_release_json(&winner).unwrap().canonical_json()
    );
    assert_eq!(store.import(&winner).unwrap(), ImportOutcome::AlreadyLoaded);
}

#[test]
#[ignore = "needs pinned wrangler and local D1; run with make test-d1-knowledge"]
fn maximum_valid_input_round_trips_after_restart() {
    let state = State::new();
    let mut document = minimal("max");
    let cards = document["cards"].as_array_mut().unwrap();
    for ix in 0..4_000 {
        let name = format!("{ix:04}{}", "a".repeat(4092));
        cards.push(json!({"card_key": format!("synthetic-{ix}"), "display_name":name}));
    }
    let mut input = document.to_string().into_bytes();
    assert!(input.len() > 16_000_000 && input.len() < MAX_INPUT_BYTES);
    let canonical = parse_release_json(&input).unwrap().canonical_json();
    assert!(canonical.len() > 16_000_000);
    input.resize(MAX_INPUT_BYTES, b' ');
    {
        let store = state.open();
        assert_eq!(store.import(&input).unwrap(), ImportOutcome::Loaded);
    }
    let store = state.open();
    let snapshot = store.load(&"max".parse().unwrap()).unwrap().snapshot;
    assert_eq!(snapshot.canonical_json(), canonical);
    input.push(b' ');
    assert!(matches!(
        store.import(&input),
        Err(StoreError::InvalidKnowledge(_))
    ));
}
````


## Red

Run `cargo test --locked -p knowledge-local --test d1 -- --ignored --test-threads=1`. The three import tests fail because the storage stub always returns a database error.

## Implementation

Replace `tools/knowledge-local/src/storage.rs`.

````rust
use crate::d1::{blob, text, unhex, Db, DbError, Row};
use backend_engine_a::knowledge::{parse_release_json, Diagnostic, ReleaseId, ReleaseSnapshot};
use sha2::{Digest, Sha256};
use std::fmt::Write as _;
use std::path::Path;

pub const MAX_INPUT_BYTES: usize = 16 * 1024 * 1024;
const CHUNK_BYTES: usize = 32 * 1024;

#[derive(Debug)]
pub enum StoreError {
    UnsafePath,
    MissingTool,
    Database,
    Corrupt,
    MissingRelease,
    ReleaseIdMismatch,
    InvalidKnowledge(Vec<Diagnostic>),
    StaleRevision { current: u64 },
    WrongState(ReleaseState),
    InvalidConfirmation,
    UnconfirmableField,
    NotReady(Vec<Diagnostic>),
    StaleEvidence,
    StaleActive(Active),
}

impl From<DbError> for StoreError {
    fn from(error: DbError) -> Self {
        match error {
            DbError::UnsafePath => Self::UnsafePath,
            DbError::MissingTool => Self::MissingTool,
            DbError::Failed => Self::Database,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReleaseState {
    Draft,
    InReview,
    Published,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Active {
    pub release_id: Option<ReleaseId>,
    pub generation: u64,
}

pub struct StoredRelease {
    pub state: ReleaseState,
    pub revision: u64,
    pub evidence_generation: u64,
    pub snapshot: ReleaseSnapshot,
}

pub struct Store {
    pub(crate) db: Db,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImportOutcome {
    Loaded,
    AlreadyLoaded,
    Conflict,
}

pub(crate) struct Header {
    pub state: ReleaseState,
    pub revision: u64,
    pub evidence_generation: u64,
    pub bytes: usize,
    pub digest: [u8; 32],
}

impl Store {
    pub fn open(state: &Path) -> Result<Self, StoreError> {
        Ok(Self {
            db: Db::open(state)?,
        })
    }

    pub fn initialize(&self) -> Result<(), StoreError> {
        self.db.migrate()?;
        Ok(())
    }

    pub fn import(&self, input: &[u8]) -> Result<ImportOutcome, StoreError> {
        let snapshot = validate(input)?;
        self.initialize()?;
        if self.insert(input, &snapshot, "").is_ok() {
            return Ok(ImportOutcome::Loaded);
        }
        match self.load(snapshot.id()) {
            Ok(existing) if existing.snapshot.canonical_json() == snapshot.canonical_json() => {
                Ok(ImportOutcome::AlreadyLoaded)
            }
            Ok(_) => Ok(ImportOutcome::Conflict),
            Err(StoreError::MissingRelease) => Err(StoreError::Database),
            Err(error) => Err(error),
        }
    }

    pub fn load(&self, id: &ReleaseId) -> Result<StoredRelease, StoreError> {
        let sql = format!("{} {}", header_query(id), chunk_query(id));
        let sets = self.db.run(&sql)?;
        let (header, snapshot) = decode_release(id, &sets)?;
        Ok(StoredRelease {
            state: header.state,
            revision: header.revision,
            evidence_generation: header.evidence_generation,
            snapshot,
        })
    }

    pub(crate) fn insert(
        &self,
        input: &[u8],
        snapshot: &ReleaseSnapshot,
        extra_sql: &str,
    ) -> Result<(), StoreError> {
        let id = text(snapshot.id().as_str());
        let digest = blob(&Sha256::digest(input));
        let bytes = input.len();
        let mut sql = format!(
            "INSERT INTO knowledge_releases VALUES ({id}, 'draft', 1, 0, {bytes}, {digest});\n"
        );
        append_chunks(&mut sql, &id, input);
        sql.push_str(extra_sql);
        self.db.run(&sql)?;
        Ok(())
    }
}

pub(crate) fn validate(input: &[u8]) -> Result<ReleaseSnapshot, StoreError> {
    use backend_engine_a::knowledge::DiagnosticCode;
    if input.len() > MAX_INPUT_BYTES {
        return Err(StoreError::InvalidKnowledge(vec![Diagnostic {
            code: DiagnosticCode::InvalidValue,
            record: "$".into(),
            field: "input_size".into(),
        }]));
    }
    parse_release_json(input).map_err(StoreError::InvalidKnowledge)
}

pub(crate) fn append_chunks(sql: &mut String, id: &str, input: &[u8]) {
    for (part, bytes) in input.chunks(CHUNK_BYTES).enumerate() {
        let payload = blob(bytes);
        writeln!(
            sql,
            "INSERT INTO knowledge_chunks VALUES ({id}, {part}, {payload});"
        )
        .expect("write to String");
    }
}

pub(crate) fn header_query(id: &ReleaseId) -> String {
    let id = text(id.as_str());
    format!("SELECT state, revision, evidence_generation, payload_bytes, hex(payload_digest) AS digest FROM knowledge_releases WHERE release_id = {id};")
}

pub(crate) fn chunk_query(id: &ReleaseId) -> String {
    let id = text(id.as_str());
    format!("SELECT part, hex(payload) AS payload FROM knowledge_chunks WHERE release_id = {id} ORDER BY part;")
}

pub(crate) fn get_text<'a>(row: &'a Row, column: &str) -> Result<&'a str, StoreError> {
    row.get(column)
        .and_then(serde_json::Value::as_str)
        .ok_or(StoreError::Corrupt)
}

pub(crate) fn get_num(row: &Row, column: &str) -> Result<u64, StoreError> {
    row.get(column)
        .and_then(serde_json::Value::as_u64)
        .ok_or(StoreError::Corrupt)
}

pub(crate) fn digest_column(row: &Row, column: &str) -> Result<[u8; 32], StoreError> {
    unhex(get_text(row, column)?)
        .map_err(|_| StoreError::Corrupt)?
        .try_into()
        .map_err(|_| StoreError::Corrupt)
}

pub(crate) fn get_header(sets: &[Vec<Row>]) -> Result<Header, StoreError> {
    let row = sets
        .first()
        .ok_or(StoreError::Corrupt)?
        .first()
        .ok_or(StoreError::MissingRelease)?;
    let state = match get_text(row, "state")? {
        "draft" => ReleaseState::Draft,
        "in_review" => ReleaseState::InReview,
        "published" => ReleaseState::Published,
        _ => return Err(StoreError::Corrupt),
    };
    let bytes = usize::try_from(get_num(row, "payload_bytes")?).map_err(|_| StoreError::Corrupt)?;
    if !(1..=MAX_INPUT_BYTES).contains(&bytes) {
        return Err(StoreError::Corrupt);
    }
    Ok(Header {
        state,
        revision: get_num(row, "revision")?,
        evidence_generation: get_num(row, "evidence_generation")?,
        bytes,
        digest: digest_column(row, "digest")?,
    })
}

pub(crate) fn decode_release(
    id: &ReleaseId,
    sets: &[Vec<Row>],
) -> Result<(Header, ReleaseSnapshot), StoreError> {
    let header = get_header(sets)?;
    let rows = sets.get(1).ok_or(StoreError::Corrupt)?;
    let mut bytes = Vec::with_capacity(header.bytes);
    if rows.len() != header.bytes.div_ceil(CHUNK_BYTES) {
        return Err(StoreError::Corrupt);
    }
    for (index, row) in rows.iter().enumerate() {
        let part = unhex(get_text(row, "payload")?).map_err(|_| StoreError::Corrupt)?;
        if get_num(row, "part")? != index as u64
            || part.len() != (header.bytes - bytes.len()).min(CHUNK_BYTES)
        {
            return Err(StoreError::Corrupt);
        }
        bytes.extend(part);
    }
    let digest: [u8; 32] = Sha256::digest(&bytes).into();
    if digest != header.digest {
        return Err(StoreError::Corrupt);
    }
    let snapshot = parse_release_json(&bytes).map_err(|_| StoreError::Corrupt)?;
    if snapshot.id() != id {
        return Err(StoreError::Corrupt);
    }
    Ok((header, snapshot))
}
````


## Green

Run `cargo test --locked -p knowledge-local --test d1 -- --ignored --test-threads=1`. Three tests pass. They cover invalid data without a draft write, canonical replay/conflict, a concurrent same-ID race and the 16 MiB read after reopening.

Run `cargo test --locked -p knowledge-local --lib upgrade_preserves_populated_0002_and_batch_failure_rolls_back -- --ignored --test-threads=1`. One test passes. Run `cargo test --locked -p knowledge-local --lib valid_import_rolls_back_after_second_chunk_write_fails -- --ignored --test-threads=1`. One test passes. Run `cargo test --locked -p seed-build --test migrations_ddl_only` to check all migration statements.

Run `cargo fmt --all -- --check`, `cargo clippy --locked -p knowledge-local --all-targets -- -D warnings` and `cargo test --locked -p knowledge-local`. All exit 0.
