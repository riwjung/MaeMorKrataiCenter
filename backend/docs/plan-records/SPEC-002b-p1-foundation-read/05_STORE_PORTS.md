---
model: sonnet
effort: medium
reason: "Complete code for the store trait, the extractor, both adapter skeletons with per-entity stubs, and the AppPorts wiring; the stub files are repetitive but fully written out."
---

# Task 05: `MasterDataStore`, `MasterJson`, adapter skeletons with per-entity stubs, `AppPorts` wiring

- **Executor / Coder Rule**:
  1. ALWAYS read [00_OVERVIEW.md](./00_OVERVIEW.md) first before starting execution.
  2. Execute ONLY this single task. When done and verified, terminate so a fresh Executor / Coder agent handles the next task.
  3. Apply exact code below without assumption or improvisation. Order: harness, tests, red, implementation, green, standards check.
  4. A compile, clippy or rustfmt error in the supplied code is a plan defect: stop and report it. Never add `#[allow]`, never improvise a fix.

Design source: [store-impl-split debate](../../battlegrounds/SPEC-002b-p1-foundation-read/05_STORE_store-impl-split/debate.md). The trait has no default bodies. Each adapter has one trait impl in its `mod.rs` that delegates to a free function in the entity file. The entity plans (p2, p3, p4) replace the stub bodies in their own entity files and keep the signatures.

Lean environment for every command (from `backend/`):
```bash
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=4 PATH="$HOME/.cargo/bin:$PATH"
```

## 1. Action Items
- [ ] `admin/src/master_data/mod.rs`: final module list except `read` and `routes` (task 06 adds them)
- [ ] Create `admin/src/master_data/store.rs`, `admin/src/master_data/extract.rs`
- [ ] Replace `admin/src/adapters/d1_master_data/mod.rs`; append the daily stubs to `daily.rs`; create `read.rs`, `cards.rs`, `card_art.rs`, `categories.rs`, `situations.rs`, `suggestions.rs`, `positions.rs`, `love_statuses.rs` in that directory
- [ ] Create `admin/src/adapters/memory_master_data/{mod,fixture,read,cards,card_art,daily,categories,situations,suggestions,positions,love_statuses}.rs`; add `pub mod memory_master_data;` to `admin/src/adapters/mod.rs`
- [ ] Edit `admin/src/ports.rs`, `admin/src/adapters/memory.rs`, `admin/src/adapters/worker_env.rs`
- [ ] `admin/Cargo.toml`: in `[dependencies]`, after the `async-trait` line, add `backend-master-data = { path = "../master-data" }`
- [ ] Red, implementation, green, standards check

## 2. Harness
`MemoryMasterData` (fault hooks `fail_audit`, `db_down`; atomic `apply_write`; `snapshot`) and the fixed fixture in `memory_master_data/fixture.rs` are the harness of this plan and of p2, p3, p4.

## 3. Tests
Test modules are inside the full files below: `extract.rs` 4 tests, `memory_master_data/mod.rs` 5 tests (9 in total).

## 4. Red
Write `extract.rs` and `memory_master_data/mod.rs` with only their test modules and `use` lines, add the module declarations, then:
```bash
cargo test -p backend-admin --lib master_data::extract adapters::memory_master_data
```
Expected: FAIL to compile, `cannot find type `MasterJson`` and `cannot find type `MemoryMasterData`` (E0412/E0433).

## 5. Implementation

### File: `admin/src/master_data/mod.rs`
```rust
//! Admin master-data management (SPEC-002b): write shapes, validation, the write engine,
//! the store port and the routes.

pub mod daily_version;
pub mod extract;
pub mod model;
pub mod store;
pub mod validate;
pub mod write;
```

### File: `admin/src/master_data/store.rs`
```rust
//! The master-data port. The store, not the handler, decides `INVALID_REFERENCE`,
//! `CONFLICT` and `NOT_FOUND`, inside the same atomic write (Shared Contract 3.3). Handlers
//! only check that the path key equals the body key (`extract::ensure_path_key`).

use crate::error::AppError;
use crate::master_data::model::{
    AdminDailyDocument, AdminReadingConfig, CardArtWrite, CardWrite, CategoryWrite,
    DailyCardWrite, DailyMetadata, DailyMetadataWrite, LoveStatusWrite, PositionWrite,
    SituationWrite, SuggestionCreate, SuggestionRecord,
};
use crate::master_data::write::WriteCtx;
use async_trait::async_trait;

#[async_trait]
pub trait MasterDataStore: Send + Sync {
    async fn admin_cards(&self) -> Result<Vec<CardWrite>, AppError>;
    async fn admin_daily(&self) -> Result<AdminDailyDocument, AppError>;
    async fn admin_card_art(&self) -> Result<Vec<CardArtWrite>, AppError>;
    async fn admin_reading_config(&self) -> Result<AdminReadingConfig, AppError>;

    async fn create_card(&self, ctx: &WriteCtx, card: CardWrite) -> Result<CardWrite, AppError>;
    async fn update_card(&self, ctx: &WriteCtx, id: &str, card: CardWrite) -> Result<CardWrite, AppError>;
    async fn delete_card(&self, ctx: &WriteCtx, id: &str) -> Result<(), AppError>;

    async fn create_daily_card(&self, ctx: &WriteCtx, entry: DailyCardWrite) -> Result<DailyCardWrite, AppError>;
    async fn update_daily_card(&self, ctx: &WriteCtx, card_id: &str, entry: DailyCardWrite) -> Result<DailyCardWrite, AppError>;
    async fn delete_daily_card(&self, ctx: &WriteCtx, card_id: &str) -> Result<(), AppError>;
    async fn update_daily_metadata(&self, ctx: &WriteCtx, metadata: DailyMetadataWrite) -> Result<DailyMetadata, AppError>;

    async fn create_card_art(&self, ctx: &WriteCtx, art: CardArtWrite) -> Result<CardArtWrite, AppError>;
    async fn update_card_art(&self, ctx: &WriteCtx, card_id: &str, art: CardArtWrite) -> Result<CardArtWrite, AppError>;
    async fn delete_card_art(&self, ctx: &WriteCtx, card_id: &str) -> Result<(), AppError>;

    async fn create_category(&self, ctx: &WriteCtx, category: CategoryWrite) -> Result<CategoryWrite, AppError>;
    async fn update_category(&self, ctx: &WriteCtx, key: &str, category: CategoryWrite) -> Result<CategoryWrite, AppError>;
    async fn delete_category(&self, ctx: &WriteCtx, key: &str) -> Result<(), AppError>;

    async fn create_situation(&self, ctx: &WriteCtx, situation: SituationWrite) -> Result<SituationWrite, AppError>;
    async fn update_situation(&self, ctx: &WriteCtx, key: &str, situation: SituationWrite) -> Result<SituationWrite, AppError>;
    async fn delete_situation(&self, ctx: &WriteCtx, key: &str) -> Result<(), AppError>;

    async fn create_suggestion(&self, ctx: &WriteCtx, suggestion: SuggestionCreate) -> Result<SuggestionRecord, AppError>;
    async fn update_suggestion(&self, ctx: &WriteCtx, id: &str, suggestion: SuggestionRecord) -> Result<SuggestionRecord, AppError>;
    async fn delete_suggestion(&self, ctx: &WriteCtx, id: &str) -> Result<(), AppError>;

    async fn create_position(&self, ctx: &WriteCtx, position: PositionWrite) -> Result<PositionWrite, AppError>;
    async fn update_position(&self, ctx: &WriteCtx, key: &str, position: PositionWrite) -> Result<PositionWrite, AppError>;
    async fn delete_position(&self, ctx: &WriteCtx, key: &str) -> Result<(), AppError>;

    async fn create_love_status(&self, ctx: &WriteCtx, status: LoveStatusWrite) -> Result<LoveStatusWrite, AppError>;
    async fn update_love_status(&self, ctx: &WriteCtx, key: &str, status: LoveStatusWrite) -> Result<LoveStatusWrite, AppError>;
    async fn delete_love_status(&self, ctx: &WriteCtx, key: &str) -> Result<(), AppError>;
}

/// Body of an entity stub until its owner plan implements it. SPEC-002b-p5 checks with
/// `grep -rn "not_implemented(" admin/src/adapters` that no stub remains.
pub fn not_implemented(op: &str) -> AppError {
    AppError::internal(format!("{op} not implemented"))
}
```

### File: `admin/src/master_data/extract.rs`
```rust
//! `MasterJson<T>`: the body extractor of every master-data write. Any parse failure
//! (malformed JSON, wrong content type, unknown field, wrong type, missing field) and any
//! `Validate` violation is 400 `VALIDATION_FAILED`, so a handler only sees a valid body.
//! The body cap (413) runs earlier, in the security middleware.

use crate::error::AppError;
use crate::master_data::validate::Validate;
use crate::middleware::security::extract_request_id;
use axum::extract::{FromRequest, Request};
use axum::response::Response;
use axum::Json;
use serde::de::DeserializeOwned;

pub struct MasterJson<T>(pub T);

impl<S, T> FromRequest<S> for MasterJson<T>
where
    T: DeserializeOwned + Validate,
    S: Send + Sync,
{
    type Rejection = Response;

    async fn from_request(req: Request, state: &S) -> Result<Self, Self::Rejection> {
        let req_id = extract_request_id(&req);
        let value = match Json::<T>::from_request(req, state).await {
            Ok(Json(value)) => value,
            Err(_) => {
                return Err(AppError::validation_failed(
                    "Request body is not valid JSON for this resource.",
                )
                .into_response_with_request_id(&req_id))
            }
        };
        if let Err(violation) = value.validate() {
            return Err(AppError::validation_failed(violation.message())
                .into_response_with_request_id(&req_id));
        }
        Ok(Self(value))
    }
}

/// Keys are immutable: a PUT body's `id`, `card_id` or `key` must equal the path key.
pub fn ensure_path_key(path_key: &str, body_key: &str, field: &'static str) -> Result<(), AppError> {
    if path_key == body_key {
        Ok(())
    } else {
        Err(AppError::validation_failed(format!(
            "Field `{field}` must equal the key in the path."
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::master_data::validate::text::short_text;
    use crate::master_data::validate::Violation;
    use axum::body::Body;
    use axum::http::{header, StatusCode};
    use axum::routing::post;
    use axum::Router;
    use serde::Deserialize;
    use std::future::Future;
    use std::pin::pin;
    use std::task::{Context, Poll, RawWaker, RawWakerVTable, Waker};
    use tower::ServiceExt;

    fn block_on<F: Future>(fut: F) -> F::Output {
        fn noop(_: *const ()) {}
        fn clone(ptr: *const ()) -> RawWaker {
            RawWaker::new(ptr, &VTABLE)
        }
        static VTABLE: RawWakerVTable = RawWakerVTable::new(clone, noop, noop, noop);
        let waker = unsafe { Waker::from_raw(RawWaker::new(std::ptr::null(), &VTABLE)) };
        let mut cx = Context::from_waker(&waker);
        let mut pinned = pin!(fut);
        loop {
            match pinned.as_mut().poll(&mut cx) {
                Poll::Ready(val) => return val,
                Poll::Pending => std::thread::yield_now(),
            }
        }
    }

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Probe {
        name: String,
    }

    impl Validate for Probe {
        fn validate(&self) -> Result<(), Violation> {
            short_text("name", &self.name)
        }
    }

    async fn handler(MasterJson(probe): MasterJson<Probe>) -> String {
        probe.name
    }

    fn send(content_type: Option<&str>, body: &str) -> (StatusCode, serde_json::Value, String) {
        block_on(async {
            let mut req = axum::http::Request::post("/probe");
            if let Some(content_type) = content_type {
                req = req.header(header::CONTENT_TYPE, content_type);
            }
            let res = Router::new()
                .route("/probe", post(handler))
                .oneshot(req.body(Body::from(body.to_string())).unwrap())
                .await
                .unwrap();
            let status = res.status();
            let bytes = axum::body::to_bytes(res.into_body(), 1 << 16).await.unwrap();
            let text = String::from_utf8(bytes.to_vec()).unwrap();
            let json = serde_json::from_str(&text).unwrap_or(serde_json::Value::Null);
            (status, json, text)
        })
    }

    #[test]
    fn valid_body_reaches_the_handler() {
        let (status, _, text) = send(Some("application/json"), r#"{"name":"The Fool"}"#);
        assert_eq!(status, StatusCode::OK);
        assert_eq!(text, "The Fool");
    }

    #[test]
    fn every_parse_failure_is_validation_failed() {
        let cases = [
            (Some("application/json"), "{not json"),
            (Some("application/json"), r#"{"name":"a","extra":1}"#),
            (Some("application/json"), r#"{"name":5}"#),
            (Some("application/json"), "{}"),
            (Some("text/plain"), r#"{"name":"a"}"#),
            (None, r#"{"name":"a"}"#),
        ];
        for (content_type, body) in cases {
            let (status, json, _) = send(content_type, body);
            assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
            assert_eq!(json["code"], "VALIDATION_FAILED", "{body}");
        }
    }

    #[test]
    fn validation_message_names_field_and_rule_but_not_the_value() {
        let (status, json, _) = send(Some("application/json"), "{\"name\":\"bad\\u0007value\"}");
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(json["code"], "VALIDATION_FAILED");
        let message = json["message"].as_str().unwrap();
        assert!(message.contains("name") && message.contains("control_character"));
        assert!(!message.contains("bad") && !message.contains("value\u{7}"));
    }

    #[test]
    fn path_key_must_equal_body_key() {
        assert!(ensure_path_key("work", "work", "key").is_ok());
        let err = ensure_path_key("work", "career", "key").unwrap_err();
        assert_eq!(err.status, StatusCode::BAD_REQUEST);
        assert_eq!(err.code, "VALIDATION_FAILED");
        assert!(!err.public_message.contains("career"));
    }
}
```

### File: `admin/src/adapters/d1_master_data/mod.rs` (replaces the temporary file)
```rust
//! D1 adapter for admin master data (SPEC-002b). One trait impl delegates every method to a
//! free function in the entity file that owns it (battleground `05_STORE_store-impl-split`).
//! Writes follow the anchored-batch rule documented in `master_data::write`.

pub mod card_art;
pub mod cards;
pub mod categories;
pub mod daily;
pub mod error_map;
pub mod love_statuses;
pub mod positions;
pub mod read;
pub mod situations;
pub mod stmt;
pub mod suggestions;

use crate::adapters::d1_master_data::error_map::{classify_d1_error, WriteKind};
use crate::adapters::d1_master_data::stmt::{applied_probe_stmt, parse_applied, SqlParam, SqlStmt};
use crate::error::AppError;
use crate::master_data::model::{
    AdminDailyDocument, AdminReadingConfig, CardArtWrite, CardWrite, CategoryWrite,
    DailyCardWrite, DailyMetadata, DailyMetadataWrite, LoveStatusWrite, PositionWrite,
    SituationWrite, SuggestionCreate, SuggestionRecord,
};
use crate::master_data::store::MasterDataStore;
use crate::master_data::write::WriteCtx;
use async_trait::async_trait;
use serde::Deserialize;
use worker::d1::{D1PreparedStatement, D1Result, D1Type};
use worker::send::{SendFuture, SendWrapper};
use worker::D1Database;

pub struct D1MasterData {
    db: SendWrapper<D1Database>,
}

/// Per statement of a batch: rows changed (`meta.changes`) and the `row_json` strings of a
/// `SELECT ... AS row_json` statement (empty for writes).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WriteResultMeta {
    pub changes: u64,
    pub rows: Vec<String>,
}

#[derive(Deserialize)]
struct RowJson {
    #[serde(default)]
    row_json: Option<String>,
}

fn bind(db: &D1Database, stmt: &SqlStmt) -> Result<D1PreparedStatement, AppError> {
    let args: Vec<D1Type<'_>> = stmt
        .params
        .iter()
        .map(|param| match param {
            SqlParam::Text(text) => D1Type::Text(text),
            SqlParam::Int(n) => D1Type::Real(*n as f64),
            SqlParam::Null => D1Type::Null,
        })
        .collect();
    db.prepare(stmt.sql)
        .bind_refs(&args)
        .map_err(|e| AppError::internal(format!("D1 bind error: {e}")))
}

/// The SQLite message of a D1 error. `D1Error::cause()` is safe; formatting a bare
/// `D1Error` with `{}` throws in wasm (see the error-mapping debate).
fn d1_cause(err: &worker::Error) -> String {
    match err {
        worker::Error::D1(d1) => d1.cause(),
        other => other.to_string(),
    }
}

fn result_meta(result: &D1Result) -> Result<WriteResultMeta, AppError> {
    let changes = result
        .meta()
        .map_err(|e| AppError::internal(format!("D1 meta decode error: {e}")))?
        .and_then(|meta| meta.changes)
        .unwrap_or(0);
    let rows = result
        .results::<RowJson>()
        .map_err(|e| AppError::internal(format!("D1 result decode error: {e}")))?
        .into_iter()
        .filter_map(|row| row.row_json)
        .collect();
    Ok(WriteResultMeta {
        changes: u64::try_from(changes).unwrap_or(u64::MAX),
        rows,
    })
}

impl D1MasterData {
    pub fn new(db: D1Database) -> Self {
        Self {
            db: SendWrapper::new(db),
        }
    }

    /// Runs `stmts` as one `D1Database::batch` (atomic). A failed batch is classified by
    /// `classify_d1_error`; unclassified failures are 503.
    pub async fn run_write(
        &self,
        kind: WriteKind,
        stmts: Vec<SqlStmt>,
    ) -> Result<Vec<WriteResultMeta>, AppError> {
        let db: &D1Database = &self.db;
        SendFuture::new(async move {
            let prepared = stmts
                .iter()
                .map(|stmt| bind(db, stmt))
                .collect::<Result<Vec<_>, AppError>>()?;
            let results = db.batch(prepared).await.map_err(|e| {
                let cause = d1_cause(&e);
                classify_d1_error(&cause, kind).into_app_error(&cause)
            })?;
            results.iter().map(result_meta).collect()
        })
        .await
    }

    /// Runs an anchored batch and appends the applied probe. `Ok(true)`: data, audit row and
    /// any daily bump were written. `Ok(false)`: the main statement's precondition failed and
    /// nothing was written; the caller runs its diagnostic read to pick 404, 409 or 400.
    pub async fn run_guarded(
        &self,
        kind: WriteKind,
        audit_id: &str,
        mut stmts: Vec<SqlStmt>,
    ) -> Result<bool, AppError> {
        stmts.push(applied_probe_stmt(audit_id));
        let metas = self.run_write(kind, stmts).await?;
        let probe = metas
            .last()
            .ok_or_else(|| AppError::internal("D1 batch returned no results"))?;
        parse_applied(&probe.rows)
    }

    /// Runs read statements (with bound parameters) as one batch and returns the
    /// `row_json` strings of each statement. The pre-read primitive of p2, p3 and p4: each
    /// statement is a `SELECT json_object(...) AS row_json ...`.
    pub async fn query_rows(&self, stmts: Vec<SqlStmt>) -> Result<Vec<Vec<String>>, AppError> {
        let metas = self.run_write(WriteKind::Upsert, stmts).await?;
        Ok(metas.into_iter().map(|meta| meta.rows).collect())
    }

    /// `query_rows` for the parameterless read batches of `backend_master_data::sql`.
    pub async fn run_static_read(
        &self,
        statements: &'static [&'static str],
    ) -> Result<Vec<Vec<String>>, AppError> {
        self.query_rows(
            statements
                .iter()
                .map(|&sql| SqlStmt::new(sql, Vec::new()))
                .collect(),
        )
        .await
    }
}

#[async_trait]
impl MasterDataStore for D1MasterData {
    async fn admin_cards(&self) -> Result<Vec<CardWrite>, AppError> {
        read::admin_cards(self).await
    }
    async fn admin_daily(&self) -> Result<AdminDailyDocument, AppError> {
        read::admin_daily(self).await
    }
    async fn admin_card_art(&self) -> Result<Vec<CardArtWrite>, AppError> {
        read::admin_card_art(self).await
    }
    async fn admin_reading_config(&self) -> Result<AdminReadingConfig, AppError> {
        read::admin_reading_config(self).await
    }

    async fn create_card(&self, ctx: &WriteCtx, card: CardWrite) -> Result<CardWrite, AppError> {
        cards::create_card(self, ctx, card).await
    }
    async fn update_card(&self, ctx: &WriteCtx, id: &str, card: CardWrite) -> Result<CardWrite, AppError> {
        cards::update_card(self, ctx, id, card).await
    }
    async fn delete_card(&self, ctx: &WriteCtx, id: &str) -> Result<(), AppError> {
        cards::delete_card(self, ctx, id).await
    }

    async fn create_daily_card(&self, ctx: &WriteCtx, entry: DailyCardWrite) -> Result<DailyCardWrite, AppError> {
        daily::create_daily_card(self, ctx, entry).await
    }
    async fn update_daily_card(&self, ctx: &WriteCtx, card_id: &str, entry: DailyCardWrite) -> Result<DailyCardWrite, AppError> {
        daily::update_daily_card(self, ctx, card_id, entry).await
    }
    async fn delete_daily_card(&self, ctx: &WriteCtx, card_id: &str) -> Result<(), AppError> {
        daily::delete_daily_card(self, ctx, card_id).await
    }
    async fn update_daily_metadata(&self, ctx: &WriteCtx, metadata: DailyMetadataWrite) -> Result<DailyMetadata, AppError> {
        daily::update_daily_metadata(self, ctx, metadata).await
    }

    async fn create_card_art(&self, ctx: &WriteCtx, art: CardArtWrite) -> Result<CardArtWrite, AppError> {
        card_art::create_card_art(self, ctx, art).await
    }
    async fn update_card_art(&self, ctx: &WriteCtx, card_id: &str, art: CardArtWrite) -> Result<CardArtWrite, AppError> {
        card_art::update_card_art(self, ctx, card_id, art).await
    }
    async fn delete_card_art(&self, ctx: &WriteCtx, card_id: &str) -> Result<(), AppError> {
        card_art::delete_card_art(self, ctx, card_id).await
    }

    async fn create_category(&self, ctx: &WriteCtx, category: CategoryWrite) -> Result<CategoryWrite, AppError> {
        categories::create_category(self, ctx, category).await
    }
    async fn update_category(&self, ctx: &WriteCtx, key: &str, category: CategoryWrite) -> Result<CategoryWrite, AppError> {
        categories::update_category(self, ctx, key, category).await
    }
    async fn delete_category(&self, ctx: &WriteCtx, key: &str) -> Result<(), AppError> {
        categories::delete_category(self, ctx, key).await
    }

    async fn create_situation(&self, ctx: &WriteCtx, situation: SituationWrite) -> Result<SituationWrite, AppError> {
        situations::create_situation(self, ctx, situation).await
    }
    async fn update_situation(&self, ctx: &WriteCtx, key: &str, situation: SituationWrite) -> Result<SituationWrite, AppError> {
        situations::update_situation(self, ctx, key, situation).await
    }
    async fn delete_situation(&self, ctx: &WriteCtx, key: &str) -> Result<(), AppError> {
        situations::delete_situation(self, ctx, key).await
    }

    async fn create_suggestion(&self, ctx: &WriteCtx, suggestion: SuggestionCreate) -> Result<SuggestionRecord, AppError> {
        suggestions::create_suggestion(self, ctx, suggestion).await
    }
    async fn update_suggestion(&self, ctx: &WriteCtx, id: &str, suggestion: SuggestionRecord) -> Result<SuggestionRecord, AppError> {
        suggestions::update_suggestion(self, ctx, id, suggestion).await
    }
    async fn delete_suggestion(&self, ctx: &WriteCtx, id: &str) -> Result<(), AppError> {
        suggestions::delete_suggestion(self, ctx, id).await
    }

    async fn create_position(&self, ctx: &WriteCtx, position: PositionWrite) -> Result<PositionWrite, AppError> {
        positions::create_position(self, ctx, position).await
    }
    async fn update_position(&self, ctx: &WriteCtx, key: &str, position: PositionWrite) -> Result<PositionWrite, AppError> {
        positions::update_position(self, ctx, key, position).await
    }
    async fn delete_position(&self, ctx: &WriteCtx, key: &str) -> Result<(), AppError> {
        positions::delete_position(self, ctx, key).await
    }

    async fn create_love_status(&self, ctx: &WriteCtx, status: LoveStatusWrite) -> Result<LoveStatusWrite, AppError> {
        love_statuses::create_love_status(self, ctx, status).await
    }
    async fn update_love_status(&self, ctx: &WriteCtx, key: &str, status: LoveStatusWrite) -> Result<LoveStatusWrite, AppError> {
        love_statuses::update_love_status(self, ctx, key, status).await
    }
    async fn delete_love_status(&self, ctx: &WriteCtx, key: &str) -> Result<(), AppError> {
        love_statuses::delete_love_status(self, ctx, key).await
    }
}
```

### D1 entity stub files
Every stub follows one pattern. Write each file exactly as listed; `<doc>` is the first line given per file.

Pattern of one stub (example for `create_card`):
```rust
pub async fn create_card(
    _db: &D1MasterData,
    _ctx: &WriteCtx,
    _card: CardWrite,
) -> Result<CardWrite, AppError> {
    Err(not_implemented("create_card"))
}
```

#### File: `admin/src/adapters/d1_master_data/cards.rs`
```rust
//! Cards with their `card_meanings` and `card_details` rows (SPEC-002b-p3 fills the stubs).

use crate::adapters::d1_master_data::D1MasterData;
use crate::error::AppError;
use crate::master_data::model::CardWrite;
use crate::master_data::store::not_implemented;
use crate::master_data::write::WriteCtx;

pub async fn create_card(
    _db: &D1MasterData,
    _ctx: &WriteCtx,
    _card: CardWrite,
) -> Result<CardWrite, AppError> {
    Err(not_implemented("create_card"))
}

pub async fn update_card(
    _db: &D1MasterData,
    _ctx: &WriteCtx,
    _id: &str,
    _card: CardWrite,
) -> Result<CardWrite, AppError> {
    Err(not_implemented("update_card"))
}

pub async fn delete_card(_db: &D1MasterData, _ctx: &WriteCtx, _id: &str) -> Result<(), AppError> {
    Err(not_implemented("delete_card"))
}
```

#### File: `admin/src/adapters/d1_master_data/card_art.rs`
Same as `cards.rs` with: doc line `//! Card art entries (SPEC-002b-p3 fills the stubs).`, type `CardArtWrite` (import `crate::master_data::model::CardArtWrite`), functions `create_card_art(_db, _ctx, _art: CardArtWrite) -> Result<CardArtWrite, AppError>`, `update_card_art(_db, _ctx, _card_id: &str, _art: CardArtWrite) -> Result<CardArtWrite, AppError>`, `delete_card_art(_db, _ctx, _card_id: &str) -> Result<(), AppError>`, each returning `Err(not_implemented("<function name>"))`.

#### File: `admin/src/adapters/d1_master_data/categories.rs`
Doc `//! Categories, including the D10 delete (SPEC-002b-p2 fills the stubs).`; type `CategoryWrite`; functions `create_category(_db, _ctx, _category: CategoryWrite) -> Result<CategoryWrite, AppError>`, `update_category(_db, _ctx, _key: &str, _category: CategoryWrite) -> Result<CategoryWrite, AppError>`, `delete_category(_db, _ctx, _key: &str) -> Result<(), AppError>`.

#### File: `admin/src/adapters/d1_master_data/situations.rs`
Doc `//! Situations of non-love categories (SPEC-002b-p2 fills the stubs).`; type `SituationWrite`; functions `create_situation(_db, _ctx, _situation: SituationWrite) -> Result<SituationWrite, AppError>`, `update_situation(_db, _ctx, _key: &str, _situation: SituationWrite) -> Result<SituationWrite, AppError>`, `delete_situation(_db, _ctx, _key: &str) -> Result<(), AppError>`.

#### File: `admin/src/adapters/d1_master_data/suggestions.rs`
Doc `//! Suggested questions; admin-created ids are UUIDv4 (SPEC-002b-p2 fills the stubs).`; import `crate::master_data::model::{SuggestionCreate, SuggestionRecord}`; functions `create_suggestion(_db, _ctx, _suggestion: SuggestionCreate) -> Result<SuggestionRecord, AppError>`, `update_suggestion(_db, _ctx, _id: &str, _suggestion: SuggestionRecord) -> Result<SuggestionRecord, AppError>`, `delete_suggestion(_db, _ctx, _id: &str) -> Result<(), AppError>`.

#### File: `admin/src/adapters/d1_master_data/positions.rs`
Doc `//! 3-card positions (SPEC-002b-p2 fills the stubs).`; type `PositionWrite`; functions `create_position`, `update_position(_db, _ctx, _key: &str, _position: PositionWrite)`, `delete_position(_db, _ctx, _key: &str)` (same shapes as categories).

#### File: `admin/src/adapters/d1_master_data/love_statuses.rs`
Doc `//! Love statuses, with the stored-text guard and the daily bump (SPEC-002b-p3 fills the stubs).`; type `LoveStatusWrite`; functions `create_love_status(_db, _ctx, _status: LoveStatusWrite) -> Result<LoveStatusWrite, AppError>`, `update_love_status(_db, _ctx, _key: &str, _status: LoveStatusWrite) -> Result<LoveStatusWrite, AppError>`, `delete_love_status(_db, _ctx, _key: &str) -> Result<(), AppError>`.

#### File: `admin/src/adapters/d1_master_data/daily.rs` (append below the existing content, before `#[cfg(test)]`)
Add these imports to the existing `use` block:
```rust
use crate::adapters::d1_master_data::D1MasterData;
use crate::error::AppError;
use crate::master_data::model::{DailyCardWrite, DailyMetadata, DailyMetadataWrite};
use crate::master_data::store::not_implemented;
use crate::master_data::write::WriteCtx;
```
and these functions after `daily_bump_stmt`:
```rust
pub async fn create_daily_card(
    _db: &D1MasterData,
    _ctx: &WriteCtx,
    _entry: DailyCardWrite,
) -> Result<DailyCardWrite, AppError> {
    Err(not_implemented("create_daily_card"))
}

pub async fn update_daily_card(
    _db: &D1MasterData,
    _ctx: &WriteCtx,
    _card_id: &str,
    _entry: DailyCardWrite,
) -> Result<DailyCardWrite, AppError> {
    Err(not_implemented("update_daily_card"))
}

pub async fn delete_daily_card(
    _db: &D1MasterData,
    _ctx: &WriteCtx,
    _card_id: &str,
) -> Result<(), AppError> {
    Err(not_implemented("delete_daily_card"))
}

pub async fn update_daily_metadata(
    _db: &D1MasterData,
    _ctx: &WriteCtx,
    _metadata: DailyMetadataWrite,
) -> Result<DailyMetadata, AppError> {
    Err(not_implemented("update_daily_metadata"))
}
```

#### File: `admin/src/adapters/d1_master_data/read.rs` (stub; task 06 replaces it)
```rust
//! Admin GETs on D1 (task 06 replaces these stubs).

use crate::adapters::d1_master_data::D1MasterData;
use crate::error::AppError;
use crate::master_data::model::{AdminDailyDocument, AdminReadingConfig, CardArtWrite, CardWrite};
use crate::master_data::store::not_implemented;

pub async fn admin_cards(_db: &D1MasterData) -> Result<Vec<CardWrite>, AppError> {
    Err(not_implemented("admin_cards"))
}

pub async fn admin_daily(_db: &D1MasterData) -> Result<AdminDailyDocument, AppError> {
    Err(not_implemented("admin_daily"))
}

pub async fn admin_card_art(_db: &D1MasterData) -> Result<Vec<CardArtWrite>, AppError> {
    Err(not_implemented("admin_card_art"))
}

pub async fn admin_reading_config(_db: &D1MasterData) -> Result<AdminReadingConfig, AppError> {
    Err(not_implemented("admin_reading_config"))
}
```

### File: `admin/src/adapters/memory_master_data/mod.rs`
```rust
//! In-memory master data for host tests (SPEC-002b). Writes run on a cloned state that is
//! swapped in only on success, like an atomic D1 batch. Audit rows go into the shared
//! `MemoryStore.audit_events`. One trait impl delegates to the entity files.

pub mod card_art;
pub mod cards;
pub mod categories;
pub mod daily;
pub mod fixture;
pub mod love_statuses;
pub mod positions;
pub mod read;
pub mod situations;
pub mod suggestions;

use crate::error::AppError;
use crate::master_data::daily_version::bump_version;
use crate::master_data::model::{
    AdminDailyDocument, AdminReadingConfig, CardArtWrite, CardWrite, CategoryWrite,
    DailyCardWrite, DailyMetadata, DailyMetadataWrite, LoveStatusWrite, PositionWrite,
    SituationWrite, SuggestionCreate, SuggestionRecord,
};
use crate::master_data::store::MasterDataStore;
use crate::master_data::write::{new_audit_id, AuditSpec, WriteCtx};
use crate::ports::AuditEventInput;
use async_trait::async_trait;
use backend_master_data::rows::{
    CardArtRow, CardRow, CategoryRow, DailyCardRow, DailyMetaRow, LoveStatusRow, PositionRow,
    SituationRow, SuggestionRow,
};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// Typed copies of the 12 master tables. Child text rows live in the parent row's map
/// (`CardRow.meanings`, `CardRow.details`, `DailyCardRow.love_by_status`); `CardArtRow.sort_order`
/// is ignored here and taken from the card when read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MasterState {
    pub love_statuses: BTreeMap<String, LoveStatusRow>,
    pub cards: BTreeMap<String, CardRow>,
    pub card_art: BTreeMap<String, CardArtRow>,
    pub daily_meta: Option<DailyMetaRow>,
    pub daily_cards: BTreeMap<String, DailyCardRow>,
    pub categories: BTreeMap<String, CategoryRow>,
    pub situations: BTreeMap<String, SituationRow>,
    pub suggestions: BTreeMap<String, SuggestionRow>,
    pub positions: BTreeMap<String, PositionRow>,
}

impl MasterState {
    /// The daily `updated` / `version` bump, same rule as `DAILY_BUMP_SQL`.
    pub fn bump_daily(&mut self, today: &str) {
        if let Some(meta) = self.daily_meta.as_mut() {
            meta.version = bump_version(&meta.version, today);
            meta.updated = today.to_string();
        }
    }
}

pub struct MemoryMasterData {
    state: Mutex<MasterState>,
    audit: Arc<Mutex<Vec<AuditEventInput>>>,
    /// Scenario 25 on host: every write returns 503 and changes nothing.
    pub fail_audit: AtomicBool,
    /// Every read and write returns 503.
    pub db_down: AtomicBool,
}

impl Default for MemoryMasterData {
    fn default() -> Self {
        Self::with_state(MasterState::default(), Arc::default())
    }
}

impl MemoryMasterData {
    pub fn with_state(state: MasterState, audit: Arc<Mutex<Vec<AuditEventInput>>>) -> Self {
        Self {
            state: Mutex::new(state),
            audit,
            fail_audit: AtomicBool::new(false),
            db_down: AtomicBool::new(false),
        }
    }

    /// The fixed fixture of `fixture::state()` with its own audit sink.
    pub fn seeded() -> Self {
        Self::seeded_with_audit(Arc::default())
    }

    /// The fixture, writing audit rows into `audit` (`MemoryStore.audit_events`).
    pub fn seeded_with_audit(audit: Arc<Mutex<Vec<AuditEventInput>>>) -> Self {
        Self::with_state(fixture::state(), audit)
    }

    pub fn snapshot(&self) -> MasterState {
        self.state.lock().unwrap().clone()
    }

    pub fn replace_state(&self, state: MasterState) {
        *self.state.lock().unwrap() = state;
    }

    fn check_up(&self) -> Result<(), AppError> {
        if self.db_down.load(Ordering::SeqCst) {
            Err(AppError::service_unavailable("simulated D1 outage"))
        } else {
            Ok(())
        }
    }

    pub fn read<T>(&self, f: impl FnOnce(&MasterState) -> T) -> Result<T, AppError> {
        self.check_up()?;
        Ok(f(&self.state.lock().unwrap()))
    }

    /// Applies `f` to a clone of the state. On `Ok((value, audits))` the audit rows are
    /// pushed and the clone replaces the state; on `Err`, or when `fail_audit` is set,
    /// nothing changes.
    pub fn apply_write<T>(
        &self,
        ctx: &WriteCtx,
        f: impl FnOnce(&mut MasterState) -> Result<(T, Vec<AuditSpec>), AppError>,
    ) -> Result<T, AppError> {
        self.check_up()?;
        let mut state = self.state.lock().unwrap();
        let mut next = state.clone();
        let (value, audits) = f(&mut next)?;
        if self.fail_audit.load(Ordering::SeqCst) {
            return Err(AppError::service_unavailable("simulated audit insert failure"));
        }
        let mut audit = self.audit.lock().unwrap();
        for spec in &audits {
            audit.push(spec.to_event(ctx, new_audit_id()));
        }
        *state = next;
        Ok(value)
    }
}

#[async_trait]
impl MasterDataStore for MemoryMasterData {
    async fn admin_cards(&self) -> Result<Vec<CardWrite>, AppError> {
        read::admin_cards(self)
    }
    async fn admin_daily(&self) -> Result<AdminDailyDocument, AppError> {
        read::admin_daily(self)
    }
    async fn admin_card_art(&self) -> Result<Vec<CardArtWrite>, AppError> {
        read::admin_card_art(self)
    }
    async fn admin_reading_config(&self) -> Result<AdminReadingConfig, AppError> {
        read::admin_reading_config(self)
    }

    async fn create_card(&self, ctx: &WriteCtx, card: CardWrite) -> Result<CardWrite, AppError> {
        cards::create_card(self, ctx, card)
    }
    async fn update_card(&self, ctx: &WriteCtx, id: &str, card: CardWrite) -> Result<CardWrite, AppError> {
        cards::update_card(self, ctx, id, card)
    }
    async fn delete_card(&self, ctx: &WriteCtx, id: &str) -> Result<(), AppError> {
        cards::delete_card(self, ctx, id)
    }

    async fn create_daily_card(&self, ctx: &WriteCtx, entry: DailyCardWrite) -> Result<DailyCardWrite, AppError> {
        daily::create_daily_card(self, ctx, entry)
    }
    async fn update_daily_card(&self, ctx: &WriteCtx, card_id: &str, entry: DailyCardWrite) -> Result<DailyCardWrite, AppError> {
        daily::update_daily_card(self, ctx, card_id, entry)
    }
    async fn delete_daily_card(&self, ctx: &WriteCtx, card_id: &str) -> Result<(), AppError> {
        daily::delete_daily_card(self, ctx, card_id)
    }
    async fn update_daily_metadata(&self, ctx: &WriteCtx, metadata: DailyMetadataWrite) -> Result<DailyMetadata, AppError> {
        daily::update_daily_metadata(self, ctx, metadata)
    }

    async fn create_card_art(&self, ctx: &WriteCtx, art: CardArtWrite) -> Result<CardArtWrite, AppError> {
        card_art::create_card_art(self, ctx, art)
    }
    async fn update_card_art(&self, ctx: &WriteCtx, card_id: &str, art: CardArtWrite) -> Result<CardArtWrite, AppError> {
        card_art::update_card_art(self, ctx, card_id, art)
    }
    async fn delete_card_art(&self, ctx: &WriteCtx, card_id: &str) -> Result<(), AppError> {
        card_art::delete_card_art(self, ctx, card_id)
    }

    async fn create_category(&self, ctx: &WriteCtx, category: CategoryWrite) -> Result<CategoryWrite, AppError> {
        categories::create_category(self, ctx, category)
    }
    async fn update_category(&self, ctx: &WriteCtx, key: &str, category: CategoryWrite) -> Result<CategoryWrite, AppError> {
        categories::update_category(self, ctx, key, category)
    }
    async fn delete_category(&self, ctx: &WriteCtx, key: &str) -> Result<(), AppError> {
        categories::delete_category(self, ctx, key)
    }

    async fn create_situation(&self, ctx: &WriteCtx, situation: SituationWrite) -> Result<SituationWrite, AppError> {
        situations::create_situation(self, ctx, situation)
    }
    async fn update_situation(&self, ctx: &WriteCtx, key: &str, situation: SituationWrite) -> Result<SituationWrite, AppError> {
        situations::update_situation(self, ctx, key, situation)
    }
    async fn delete_situation(&self, ctx: &WriteCtx, key: &str) -> Result<(), AppError> {
        situations::delete_situation(self, ctx, key)
    }

    async fn create_suggestion(&self, ctx: &WriteCtx, suggestion: SuggestionCreate) -> Result<SuggestionRecord, AppError> {
        suggestions::create_suggestion(self, ctx, suggestion)
    }
    async fn update_suggestion(&self, ctx: &WriteCtx, id: &str, suggestion: SuggestionRecord) -> Result<SuggestionRecord, AppError> {
        suggestions::update_suggestion(self, ctx, id, suggestion)
    }
    async fn delete_suggestion(&self, ctx: &WriteCtx, id: &str) -> Result<(), AppError> {
        suggestions::delete_suggestion(self, ctx, id)
    }

    async fn create_position(&self, ctx: &WriteCtx, position: PositionWrite) -> Result<PositionWrite, AppError> {
        positions::create_position(self, ctx, position)
    }
    async fn update_position(&self, ctx: &WriteCtx, key: &str, position: PositionWrite) -> Result<PositionWrite, AppError> {
        positions::update_position(self, ctx, key, position)
    }
    async fn delete_position(&self, ctx: &WriteCtx, key: &str) -> Result<(), AppError> {
        positions::delete_position(self, ctx, key)
    }

    async fn create_love_status(&self, ctx: &WriteCtx, status: LoveStatusWrite) -> Result<LoveStatusWrite, AppError> {
        love_statuses::create_love_status(self, ctx, status)
    }
    async fn update_love_status(&self, ctx: &WriteCtx, key: &str, status: LoveStatusWrite) -> Result<LoveStatusWrite, AppError> {
        love_statuses::update_love_status(self, ctx, key, status)
    }
    async fn delete_love_status(&self, ctx: &WriteCtx, key: &str) -> Result<(), AppError> {
        love_statuses::delete_love_status(self, ctx, key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::master_data::write::{Action, Entity};
    use axum::http::StatusCode;

    fn ctx() -> WriteCtx {
        WriteCtx::new("u-admin", "req-1", 1_795_194_000)
    }

    fn rename_past(state: &mut MasterState) -> Result<((), Vec<AuditSpec>), AppError> {
        state.positions.get_mut("past").unwrap().label = "Changed".to_string();
        state.bump_daily("2026-11-21");
        Ok((
            (),
            vec![AuditSpec {
                entity: Entity::Position,
                action: Action::Update,
                key: "past".to_string(),
                changed_fields: vec!["label".to_string()],
            }],
        ))
    }

    #[test]
    fn apply_write_swaps_state_and_pushes_audit() {
        let audit = Arc::default();
        let store = MemoryMasterData::seeded_with_audit(Arc::clone(&audit));
        store.apply_write(&ctx(), rename_past).unwrap();
        let state = store.snapshot();
        assert_eq!(state.positions["past"].label, "Changed");
        let meta = state.daily_meta.unwrap();
        assert_eq!(meta.version, "daily-v1-draft-2026-11-21");
        assert_eq!(meta.updated, "2026-11-21");
        let events = audit.lock().unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].event_type, "master_data.position.update");
        assert_eq!(events[0].actor_user_id.as_deref(), Some("u-admin"));
    }

    #[test]
    fn rejected_write_changes_nothing() {
        let audit: Arc<Mutex<Vec<AuditEventInput>>> = Arc::default();
        let store = MemoryMasterData::seeded_with_audit(Arc::clone(&audit));
        let before = store.snapshot();
        let err = store
            .apply_write(&ctx(), |state| -> Result<((), Vec<AuditSpec>), AppError> {
                state.positions.clear();
                Err(AppError::conflict("rejected"))
            })
            .unwrap_err();
        assert_eq!(err.status, StatusCode::CONFLICT);
        assert_eq!(store.snapshot(), before);
        assert!(audit.lock().unwrap().is_empty());
    }

    #[test]
    fn fail_audit_returns_503_and_changes_nothing() {
        let audit: Arc<Mutex<Vec<AuditEventInput>>> = Arc::default();
        let store = MemoryMasterData::seeded_with_audit(Arc::clone(&audit));
        store.fail_audit.store(true, Ordering::SeqCst);
        let before = store.snapshot();
        let err = store.apply_write(&ctx(), rename_past).unwrap_err();
        assert_eq!(err.status, StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(store.snapshot(), before);
        assert!(audit.lock().unwrap().is_empty());
    }

    #[test]
    fn db_down_fails_reads_and_writes() {
        let store = MemoryMasterData::seeded();
        store.db_down.store(true, Ordering::SeqCst);
        assert_eq!(
            store.read(|s| s.cards.len()).unwrap_err().status,
            StatusCode::SERVICE_UNAVAILABLE
        );
        assert_eq!(
            store.apply_write(&ctx(), rename_past).unwrap_err().status,
            StatusCode::SERVICE_UNAVAILABLE
        );
    }

    #[test]
    fn fixture_references_are_consistent() {
        let state = MemoryMasterData::seeded().snapshot();
        assert!(state.love_statuses.len() >= 3);
        for (id, art) in &state.card_art {
            assert_eq!(state.cards[id].art.as_deref(), Some(art.art.as_str()), "{id}");
        }
        for card in state.cards.values() {
            for key in card.meanings.keys().chain(card.details.keys()) {
                assert!(state.love_statuses.contains_key(key), "{key}");
            }
        }
        for entry in state.daily_cards.values() {
            assert!(state.cards.contains_key(&entry.card_id));
            for key in entry.love_by_status.keys() {
                assert!(state.love_statuses.contains_key(key), "{key}");
            }
        }
        for situation in state.situations.values() {
            if let Some(category) = &situation.category {
                assert!(state.categories.contains_key(category));
            }
        }
        for suggestion in state.suggestions.values() {
            if let Some(category) = &suggestion.category {
                assert!(state.categories.contains_key(category));
            }
        }
        assert!(state.daily_meta.is_some());
    }
}
```

### File: `admin/src/adapters/memory_master_data/fixture.rs`
```rust
//! A small fixed copy of the 12 master tables for host tests (not the full seed). Every
//! value passes the contract validation, so GET bodies can be PUT back unchanged.

use super::MasterState;
use backend_master_data::rows::{
    CardArtRow, CardRow, CategoryRow, DailyCardRow, DailyMetaRow, LoveStatusRow, PositionRow,
    SituationRow, SuggestionRow, TextMap,
};

pub const THE_FOOL_ART: &str = "/cards/v3/the-fool-e11e1ee168a4.webp";
pub const THE_MAGICIAN_ART: &str = "/cards/v3/the-magician-0123456789ab.webp";

fn texts(pairs: &[(&str, Option<&str>)]) -> TextMap {
    pairs
        .iter()
        .map(|(key, text)| (key.to_string(), text.map(str::to_string)))
        .collect()
}

fn status(key: &str, daily: i64, reading: i64) -> (String, LoveStatusRow) {
    (
        key.to_string(),
        LoveStatusRow {
            key: key.to_string(),
            daily_label: format!("Daily {key}"),
            reading_label: format!("Reading {key}"),
            daily_sort_order: daily,
            reading_sort_order: reading,
        },
    )
}

fn card(id: &str, art: Option<&str>, sort_order: i64, meanings: TextMap, details: TextMap) -> (String, CardRow) {
    (
        id.to_string(),
        CardRow {
            id: id.to_string(),
            name: format!("Card {id}"),
            keyword: format!("Keyword {id}"),
            art: art.map(str::to_string),
            sort_order,
            meanings,
            details,
        },
    )
}

fn situation(key: &str, category: Option<&str>, sort_order: i64) -> (String, SituationRow) {
    (
        key.to_string(),
        SituationRow {
            key: key.to_string(),
            category: category.map(str::to_string),
            label: format!("Situation {key}"),
            sort_order,
        },
    )
}

fn suggestion(id: &str, category: Option<&str>, sort_order: i64) -> (String, SuggestionRow) {
    (
        id.to_string(),
        SuggestionRow {
            id: id.to_string(),
            category: category.map(str::to_string),
            text: format!("Question {id}"),
            sort_order,
        },
    )
}

fn position(key: &str, sort_order: i64) -> (String, PositionRow) {
    (
        key.to_string(),
        PositionRow {
            key: key.to_string(),
            label: format!("Position {key}"),
            sort_order,
        },
    )
}

fn category(key: &str, sort_order: i64) -> (String, CategoryRow) {
    (
        key.to_string(),
        CategoryRow {
            key: key.to_string(),
            label: format!("Category {key}"),
            icon: "*".to_string(),
            hint: format!("Hint {key}"),
            sort_order,
        },
    )
}

/// Love statuses `single` (daily 0, reading 0), `crush` (daily 1, reading 2),
/// `complicated` (daily 2, reading 1). Cards `the-fool` (art, art entry, partial texts),
/// `the-magician` (art, no art entry), `six-of-wands` (no art). Daily entry for
/// `the-fool` only, version `daily-v1-draft-2026-10-20`. Categories `love`, `work`;
/// situations `current_job`, `job_seeking` (work) and `side_project` (uncategorized);
/// suggestions `love-1`, `work-1` and `loose-1` (uncategorized); positions past, present, future.
pub fn state() -> MasterState {
    MasterState {
        love_statuses: [status("single", 0, 0), status("crush", 1, 2), status("complicated", 2, 1)]
            .into_iter()
            .collect(),
        cards: [
            card(
                "the-fool",
                Some(THE_FOOL_ART),
                0,
                texts(&[("single", Some("Fool single")), ("crush", Some("Fool crush"))]),
                texts(&[("single", Some("Fool single details")), ("complicated", None)]),
            ),
            card("the-magician", Some(THE_MAGICIAN_ART), 1, texts(&[]), texts(&[])),
            card("six-of-wands", None, 2, texts(&[]), texts(&[])),
        ]
        .into_iter()
        .collect(),
        card_art: [(
            "the-fool".to_string(),
            CardArtRow {
                id: "the-fool".to_string(),
                art: THE_FOOL_ART.to_string(),
                width: 637,
                height: 1024,
                rendered_width: 600,
                rendered_height: 965,
                sha256: "0a".repeat(32),
                bytes: 48_213,
                sort_order: 0,
            },
        )]
        .into_iter()
        .collect(),
        daily_meta: Some(DailyMetaRow {
            schema_version: 1,
            version: "daily-v1-draft-2026-10-20".to_string(),
            updated: "2026-10-20".to_string(),
            status: "draft_pending_owner_review".to_string(),
            scope: "Homepage one-card daily guidance.".to_string(),
            auto_fallback_to_general_or_spread: false,
        }),
        daily_cards: [(
            "the-fool".to_string(),
            DailyCardRow {
                card_id: "the-fool".to_string(),
                name: "The Fool".to_string(),
                arcana: "major".to_string(),
                reading_mode: "daily_single".to_string(),
                time_horizon: "today".to_string(),
                orientation: "upright_only".to_string(),
                content_status: "assistant_draft_pending_review".to_string(),
                approved_for_web: false,
                theme: "Theme".to_string(),
                overview: "Overview\nsecond line".to_string(),
                work: "Work".to_string(),
                money: "Money".to_string(),
                rabbit_message: "Rabbit".to_string(),
                colors: "Yellow".to_string(),
                affirmation: "Affirmation".to_string(),
                summary_theme: Some("Summary".to_string()),
                overview_theme: None,
                sort_order: 0,
                love_by_status: texts(&[("single", Some("Daily single")), ("complicated", None)]),
            },
        )]
        .into_iter()
        .collect(),
        categories: [category("love", 0), category("work", 1)].into_iter().collect(),
        situations: [
            situation("current_job", Some("work"), 0),
            situation("job_seeking", Some("work"), 1),
            situation("side_project", None, 2),
        ]
        .into_iter()
        .collect(),
        suggestions: [
            suggestion("love-1", Some("love"), 0),
            suggestion("work-1", Some("work"), 0),
            suggestion("loose-1", None, 1),
        ]
        .into_iter()
        .collect(),
        positions: [position("past", 0), position("present", 1), position("future", 2)]
            .into_iter()
            .collect(),
    }
}
```

### Memory entity stub files
Same function names and parameter lists as the D1 stubs, but synchronous and taking `_store: &MemoryMasterData` instead of `_db: &D1MasterData`. Imports per file: `use crate::adapters::memory_master_data::MemoryMasterData; use crate::error::AppError; use crate::master_data::store::not_implemented; use crate::master_data::write::WriteCtx;` plus the model types the file uses. Example (`cards.rs`, write it exactly):
```rust
//! Cards on the memory adapter (SPEC-002b-p3 fills the stubs).

use crate::adapters::memory_master_data::MemoryMasterData;
use crate::error::AppError;
use crate::master_data::model::CardWrite;
use crate::master_data::store::not_implemented;
use crate::master_data::write::WriteCtx;

pub fn create_card(
    _store: &MemoryMasterData,
    _ctx: &WriteCtx,
    _card: CardWrite,
) -> Result<CardWrite, AppError> {
    Err(not_implemented("create_card"))
}

pub fn update_card(
    _store: &MemoryMasterData,
    _ctx: &WriteCtx,
    _id: &str,
    _card: CardWrite,
) -> Result<CardWrite, AppError> {
    Err(not_implemented("update_card"))
}

pub fn delete_card(_store: &MemoryMasterData, _ctx: &WriteCtx, _id: &str) -> Result<(), AppError> {
    Err(not_implemented("delete_card"))
}
```
Files and functions (doc line, then functions as in the D1 list above):
- `memory_master_data/card_art.rs`: `//! Card art entries on the memory adapter (SPEC-002b-p3 fills the stubs).`; `create_card_art`, `update_card_art`, `delete_card_art`.
- `memory_master_data/daily.rs`: `//! Daily entries and metadata on the memory adapter (SPEC-002b-p4 fills the stubs).`; `create_daily_card`, `update_daily_card`, `delete_daily_card`, `update_daily_metadata`.
- `memory_master_data/categories.rs`: `//! Categories on the memory adapter (SPEC-002b-p2 fills the stubs).`; `create_category`, `update_category`, `delete_category`.
- `memory_master_data/situations.rs`: `//! Situations on the memory adapter (SPEC-002b-p2 fills the stubs).`; `create_situation`, `update_situation`, `delete_situation`.
- `memory_master_data/suggestions.rs`: `//! Suggestions on the memory adapter (SPEC-002b-p2 fills the stubs).`; `create_suggestion`, `update_suggestion`, `delete_suggestion`.
- `memory_master_data/positions.rs`: `//! Positions on the memory adapter (SPEC-002b-p2 fills the stubs).`; `create_position`, `update_position`, `delete_position`.
- `memory_master_data/love_statuses.rs`: `//! Love statuses on the memory adapter (SPEC-002b-p3 fills the stubs).`; `create_love_status`, `update_love_status`, `delete_love_status`.
- `memory_master_data/read.rs` (stub; task 06 replaces it): `//! Admin GETs on the memory adapter (task 06 replaces these stubs).`; `pub fn admin_cards(_store: &MemoryMasterData) -> Result<Vec<CardWrite>, AppError>`, `admin_daily(...) -> Result<AdminDailyDocument, AppError>`, `admin_card_art(...) -> Result<Vec<CardArtWrite>, AppError>`, `admin_reading_config(...) -> Result<AdminReadingConfig, AppError>`, each `Err(not_implemented("<name>"))`.

### File: `admin/src/adapters/mod.rs`
```rust
pub mod d1_master_data;
pub mod memory;
pub mod memory_master_data;
pub mod worker_env;
```

### File: `admin/src/ports.rs`
Add `use crate::master_data::store::MasterDataStore;` to the imports and the field to `AppPorts` after `clock`:
```rust
    pub master_data: Arc<dyn MasterDataStore>,
```

### File: `admin/src/adapters/memory.rs`
1. Add imports `use crate::adapters::memory_master_data::MemoryMasterData;`.
2. In `pub struct MemoryStore`, replace `pub audit_events: Mutex<Vec<AuditEventInput>>,` with:
```rust
    /// Shared with `master_data`, so admin master-data writes and SPEC-001 events land in one list.
    pub audit_events: Arc<Mutex<Vec<AuditEventInput>>>,
    pub master_data: Arc<MemoryMasterData>,
```
3. Replace the body of `pub fn new(...)` with:
```rust
        let audit_events: Arc<Mutex<Vec<AuditEventInput>>> = Arc::default();
        Arc::new(Self {
            db_healthy: AtomicBool::new(true),
            r2_healthy: AtomicBool::new(true),
            rate_limit_max: AtomicU64::new(100),
            now_secs: AtomicU64::new(1_700_000_000),
            pepper: pepper.into(),
            kek_b64: kek_b64.into(),
            master_data: Arc::new(MemoryMasterData::seeded_with_audit(Arc::clone(&audit_events))),
            audit_events,
            ..Default::default()
        })
```
4. In `into_ports`, add after `clock: self.clone(),`:
```rust
            master_data: self.master_data.clone(),
```

### File: `admin/src/adapters/worker_env.rs`
Add imports `use crate::adapters::d1_master_data::D1MasterData;` and `use crate::master_data::store::MasterDataStore;`. Replace the body of `pub fn into_ports(self)` with:
```rust
        let config = self.load_config()?;
        let master_data: Arc<dyn MasterDataStore> = Arc::new(D1MasterData::new(self.db()?));
        let shared = Arc::new(self);
        Ok(AppPorts {
            config,
            repo: shared.clone(),
            storage: shared.clone(),
            rate_limiter: shared.clone(),
            secrets: shared.clone(),
            clock: shared,
            master_data,
        })
```

## 6. Green + standards check
```bash
cargo test -p backend-admin
cargo fmt --all && cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo clippy --workspace --exclude create-user --exclude seed-build --exclude d1-local --target wasm32-unknown-unknown --locked -- -D warnings
make check
```
Expected: the 9 new tests pass, every earlier admin test passes (`spec_001_scenarios` unchanged: it reads `store.audit_events.lock()`, which works through the `Arc`); fmt, both clippy runs and `make check` clean. `grep -c "not_implemented(" admin/src/adapters/d1_master_data/*.rs admin/src/adapters/memory_master_data/*.rs` counts 29 stubs per adapter (25 writes + 4 reads); task 06 removes the 8 read stubs.
