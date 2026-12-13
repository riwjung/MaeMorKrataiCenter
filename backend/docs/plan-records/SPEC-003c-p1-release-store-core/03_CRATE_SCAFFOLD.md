---
model: sonnet
effort: medium
reason: "New crate with complete file contents; one workspace line."
---

# Task 03: Crate scaffold: statement model, release types and errors

- **Executor / Coder Rule**:
  1. ALWAYS read [00_OVERVIEW.md](./00_OVERVIEW.md) first before starting execution.
  2. Execute ONLY this single task. When done and verified, terminate so a fresh Executor / Coder agent handles the next task.
  3. Apply exact code below without assumption or improvisation. Order: harness, tests, red, implementation, green, standards check.
  4. Work in `backend/`. Run every command from `backend/` after `export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=4 PATH="$HOME/.cargo/bin:$PATH"`.
  5. The working tree holds uncommitted work of other plans. Never revert, stash, clean or reformat files this task does not list. Do not commit.

## 1. Action Items
- [ ] Add `knowledge-store` to the workspace in `Cargo.toml`
- [ ] Create `knowledge-store/Cargo.toml` and an empty `knowledge-store/src/lib.rs` (harness)
- [ ] Create `knowledge-store/tests/stmt.rs`
- [ ] Run red, then write `knowledge-store/src/{lib,stmt,hex,release,error}.rs`
- [ ] Update `Cargo.lock` (path package only) and run green and the standards check

The crate is pure: no `worker`, `axum`, `libc`, file or network access. It is built for the host and for `wasm32-unknown-unknown`, and `make check` covers it automatically because it is a workspace member that the command does not exclude.

## 2. Harness

### Edit: `Cargo.toml` (workspace root)

Replace the line

```toml
members = ["master-data", "engine-a", "client", "admin", "tools/create-user", "tools/seed-build", "tools/d1-local", "tools/knowledge-local"]
```

with

```toml
members = ["master-data", "engine-a", "knowledge-store", "client", "admin", "tools/create-user", "tools/seed-build", "tools/d1-local", "tools/knowledge-local"]
```

If other plans already changed this line, add `"knowledge-store"` after `"engine-a"` and keep their entries.

### File: `knowledge-store/Cargo.toml` 

```toml
[package]
name = "backend-knowledge-store"
version = "0.1.0"
edition = "2021"
rust-version = "1.85"
publish = false

[lib]
name = "backend_knowledge_store"

[dependencies]
backend-engine-a = { path = "../engine-a" }
serde = { version = "1", features = ["derive"] }
serde_json = "1"
sha2 = "0.10"
```

### File: `knowledge-store/src/lib.rs` (empty for the red run)

Create the file with no content.

## 3. Tests

### File: `knowledge-store/tests/stmt.rs` 

```rust
use backend_knowledge_store::{Active, Param, ReleaseState, Stmt, StoreError};

#[test]
fn literals_keep_values_as_data() {
    let stmt = Stmt::new(
        "SELECT ?1, CAST(?2 AS INTEGER), ?3, ?4",
        vec![
            Param::Text("a'\0;".into()),
            Param::Int(-5),
            Param::Blob(vec![0, 255]),
            Param::Null,
        ],
    );
    assert_eq!(
        stmt.to_literal_sql(),
        "SELECT CAST(X'6127003B' AS TEXT), CAST(-5 AS INTEGER), X'00FF', NULL"
    );
    assert_eq!(stmt.max_placeholder(), 4);
}

#[test]
fn markers_inside_string_literals_and_double_digits_are_handled() {
    let params = (1..=10).map(Param::Int).collect();
    let stmt = Stmt::new("SELECT '?1', ?10, ?1 WHERE x = 'a?2'", params);
    assert_eq!(stmt.to_literal_sql(), "SELECT '?1', 10, 1 WHERE x = 'a?2'");
    assert_eq!(stmt.max_placeholder(), 10);
}

#[test]
fn a_marker_without_a_parameter_renders_null_and_bare_question_marks_stay() {
    let stmt = Stmt::new("SELECT ?2, ?", vec![Param::Int(1)]);
    assert_eq!(stmt.to_literal_sql(), "SELECT NULL, ?");
    assert_eq!(stmt.max_placeholder(), 2);
}

#[test]
fn release_states_round_trip_their_column_values() {
    for state in [
        ReleaseState::Draft,
        ReleaseState::InReview,
        ReleaseState::Published,
    ] {
        assert_eq!(ReleaseState::parse(state.as_str()), Some(state));
    }
    assert_eq!(ReleaseState::parse("Draft"), None);
    assert_eq!(Active::NONE.generation, 0);
    assert!(Active::NONE.release_id.is_none());
}

#[test]
fn store_errors_display_no_content() {
    let error = StoreError::StaleRevision { current: 4 };
    assert_eq!(error.to_string(), "release revision is not current");
}
```

## 4. Red

`Cargo.lock` already carries uncommitted changes from earlier work, so `git diff -- Cargo.lock` cannot show this task's change. Snapshot it first and compare afterwards:

```bash
cp Cargo.lock /private/tmp/mmk-p1-lock-before
cargo test -p backend-knowledge-store --test stmt
```
Expected: FAIL to compile with `error[E0432]: unresolved imports` for `backend_knowledge_store::Active`, `Param`, `ReleaseState`, `Stmt` and `StoreError`. Cargo adds the `backend-knowledge-store` entry to `Cargo.lock` during this run; that is expected (no registry package is added).

## 5. Implementation

### File: `knowledge-store/src/lib.rs` (replace the empty file)

```rust
//! Release-store rules shared by the admin Worker and `knowledge-local`: statement planning,
//! row decoding and the write guards. No I/O; callers execute the statements.

pub mod error;
mod hex;
pub mod release;
pub mod stmt;

pub use error::StoreError;
pub use release::{
    Active, Header, ReleaseState, ReleaseSummary, CHUNK_BYTES, CHUNK_PAGE_PARTS, MAX_RELEASE_BYTES,
    MAX_SAFE_INTEGER,
};
pub use stmt::{Param, Stmt};
```

### File: `knowledge-store/src/stmt.rs` 

```rust
//! Statement model. Every SQL text is a `&'static str` with numbered `?N` parameters, so values
//! never become SQL text on the Worker path. Integer parameters appear in SQL only inside
//! `CAST(?N AS INTEGER)`, because the admin adapter binds integers as reals.

use crate::hex;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Param {
    Text(String),
    Int(i64),
    Blob(Vec<u8>),
    Null,
}

impl Param {
    /// SQL literal of the value for host harnesses that run a script. Text becomes a cast hex
    /// blob, so quotes, semicolons and NUL bytes stay data.
    pub fn to_sql_literal(&self) -> String {
        match self {
            Self::Text(text) => format!("CAST(X'{}' AS TEXT)", hex::encode(text.as_bytes())),
            Self::Int(number) => number.to_string(),
            Self::Blob(bytes) => format!("X'{}'", hex::encode(bytes)),
            Self::Null => "NULL".to_owned(),
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Stmt {
    pub sql: &'static str,
    pub params: Vec<Param>,
}

impl Stmt {
    pub fn new(sql: &'static str, params: Vec<Param>) -> Self {
        Self { sql, params }
    }

    /// Highest `?N` marker outside SQL string literals, or 0 when there is none.
    pub fn max_placeholder(&self) -> usize {
        let mut highest = 0;
        scan(self.sql, |token| {
            if let Token::Marker(index) = token {
                highest = highest.max(index);
            }
        });
        highest
    }

    /// The statement with each `?N` outside string literals replaced by the literal of
    /// parameter N. A marker without a parameter renders as `NULL`; planner tests assert
    /// `max_placeholder() == params.len()` for every statement they build.
    pub fn to_literal_sql(&self) -> String {
        let mut out = String::with_capacity(self.sql.len() + 64);
        scan(self.sql, |token| match token {
            Token::Text(text) => out.push_str(text),
            Token::Marker(index) => match index.checked_sub(1).and_then(|i| self.params.get(i)) {
                Some(param) => out.push_str(&param.to_sql_literal()),
                None => out.push_str("NULL"),
            },
        });
        out
    }
}

enum Token<'a> {
    Text(&'a str),
    Marker(usize),
}

fn scan<'a>(sql: &'a str, mut emit: impl FnMut(Token<'a>)) {
    let bytes = sql.as_bytes();
    let mut start = 0;
    let mut pos = 0;
    let mut quoted = false;
    while pos < bytes.len() {
        match bytes[pos] {
            b'\'' => {
                quoted = !quoted;
                pos += 1;
            }
            b'?' if !quoted => {
                let digits = bytes[pos + 1..]
                    .iter()
                    .take_while(|byte| byte.is_ascii_digit())
                    .count();
                let number = sql[pos + 1..pos + 1 + digits].parse::<usize>();
                match number {
                    Ok(index) if index > 0 => {
                        emit(Token::Text(&sql[start..pos]));
                        emit(Token::Marker(index));
                        pos += 1 + digits;
                        start = pos;
                    }
                    _ => pos += 1 + digits,
                }
            }
            _ => pos += 1,
        }
    }
    emit(Token::Text(&sql[start..]));
}
```

### File: `knowledge-store/src/hex.rs` 

```rust
//! Upper-case hex as SQLite's `hex()` prints it.

pub(crate) fn encode(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(char::from(DIGITS[usize::from(byte >> 4)]));
        out.push(char::from(DIGITS[usize::from(byte & 0x0f)]));
    }
    out
}
```

### File: `knowledge-store/src/release.rs` 

```rust
//! Release row types shared by the admin Worker and `knowledge-local`.

use backend_engine_a::knowledge::ReleaseId;

/// Stored payload part size (`knowledge_chunks.payload`, migration 0003).
pub const CHUNK_BYTES: usize = 32 * 1024;
/// Largest stored release (`knowledge_releases.payload_bytes`, 512 parts).
pub const MAX_RELEASE_BYTES: usize = 16 * 1024 * 1024;
/// Parts read per chunk page.
pub const CHUNK_PAGE_PARTS: u32 = 64;
/// Largest integer the schema stores (`9007199254740991`).
pub const MAX_SAFE_INTEGER: u64 = 9_007_199_254_740_991;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ReleaseState {
    Draft,
    InReview,
    Published,
}

impl ReleaseState {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::InReview => "in_review",
            Self::Published => "published",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "draft" => Some(Self::Draft),
            "in_review" => Some(Self::InReview),
            "published" => Some(Self::Published),
            _ => None,
        }
    }
}

/// One `knowledge_releases` row without its ID.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Header {
    pub state: ReleaseState,
    pub revision: u64,
    pub evidence_generation: u64,
    pub payload_bytes: usize,
    pub digest: [u8; 32],
}

/// The `knowledge_active` pointer. No row is `{ release_id: None, generation: 0 }`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Active {
    pub release_id: Option<ReleaseId>,
    pub generation: u64,
}

impl Active {
    pub const NONE: Self = Self {
        release_id: None,
        generation: 0,
    };
}

/// One entry of the release list.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReleaseSummary {
    pub release_id: ReleaseId,
    pub state: ReleaseState,
    pub revision: u64,
    pub payload_bytes: usize,
    pub digest: [u8; 32],
}
```

### File: `knowledge-store/src/error.rs` 

```rust
use crate::release::{Active, ReleaseState};
use backend_engine_a::knowledge::{Diagnostic, PublicationReport};
use std::fmt;

/// Rule failures of the release store. Adapters map their own I/O failures; this type has no
/// database variant.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum StoreError {
    MissingRelease,
    ReleaseIdMismatch,
    MissingSource,
    InvalidKnowledge(Vec<Diagnostic>),
    StaleRevision {
        current: u64,
    },
    StaleActive {
        active: Active,
        current_revision: u64,
    },
    WrongState(ReleaseState),
    InvalidConfirmation,
    UnconfirmableField,
    NotReady(PublicationReport),
    NeverPublished,
    Corrupt,
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Self::MissingRelease => "release not found",
            Self::ReleaseIdMismatch => "release ID does not match the target",
            Self::MissingSource => "source release not found",
            Self::InvalidKnowledge(_) => "release JSON is invalid",
            Self::StaleRevision { .. } => "release revision is not current",
            Self::StaleActive { .. } => "active release changed",
            Self::WrongState(_) => "release state does not allow this change",
            Self::InvalidConfirmation => "confirmation is invalid",
            Self::UnconfirmableField => "confirmation names an unknown record or group",
            Self::NotReady(_) => "release is not ready for publication",
            Self::NeverPublished => "rollback target was never published",
            Self::Corrupt => "stored release data is corrupt",
        };
        f.write_str(text)
    }
}

impl std::error::Error for StoreError {}
```

## 6. Green + Standards Check

```bash
cargo test -p backend-knowledge-store --test stmt
cargo test -p backend-knowledge-store --locked
cargo fmt --all --check
cargo clippy -p backend-knowledge-store --all-targets --locked -- -D warnings
cargo clippy -p backend-knowledge-store --target wasm32-unknown-unknown --locked -- -D warnings
make check
```
Expected: `test result: ok. 5 passed`; fmt and clippy report nothing; `make check` finishes. `diff /private/tmp/mmk-p1-lock-before Cargo.lock` shows only the new `backend-knowledge-store` package entry (and nothing else changed). If `make check` fails in a crate this task does not touch (uncommitted work of another plan), record the error in your report and do not fix it.
