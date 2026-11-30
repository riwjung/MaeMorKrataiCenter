---
model: sonnet
effort: medium
reason: "Pure assembly functions, two thin adapter read modules, the route tree and four GET handlers, all written out."
---

# Task 06: Admin read model, the four admin GETs, the master-data route tree

- **Executor / Coder Rule**:
  1. ALWAYS read [00_OVERVIEW.md](./00_OVERVIEW.md) first before starting execution.
  2. Execute ONLY this single task. When done and verified, terminate so a fresh Executor / Coder agent handles the next task.
  3. Apply exact code below without assumption or improvisation. Order: harness, tests, red, implementation, green, standards check.
  4. A compile, clippy or rustfmt error in the supplied code is a plan defect: stop and report it. Never add `#[allow]`, never improvise a fix.

Lean environment for every command (from `backend/`):
```bash
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=4 PATH="$HOME/.cargo/bin:$PATH"
```

## 1. Action Items
- [ ] `admin/src/master_data/mod.rs`: add `pub mod read;` and `pub mod routes;` (alphabetical position)
- [ ] Create `admin/src/master_data/read.rs`
- [ ] Replace `admin/src/adapters/d1_master_data/read.rs` and `admin/src/adapters/memory_master_data/read.rs` (the stubs of task 05)
- [ ] Add `From<RowsError>` to `admin/src/error.rs`
- [ ] Create `admin/src/master_data/routes/{mod,cards,card_art,daily,categories,situations,suggestions,positions,love_statuses}.rs`
- [ ] `admin/src/lib.rs`: merge the master-data routes
- [ ] Red, implementation, green, standards check

## 2. Harness
None (the HTTP tests of these GETs are task 07).

## 3. Tests
The test module of `admin/src/master_data/read.rs` (5 tests) is part of the full file below.

## 4. Red
Write `read.rs` with only its test module and `use` lines, add `pub mod read;`, then:
```bash
cargo test -p backend-admin --lib master_data::read
```
Expected: FAIL to compile, `cannot find function `assemble_admin_cards`` (and the three other `assemble_admin_*`), E0425.

## 5. Implementation

### File: `admin/src/master_data/read.rs`
```rust
//! Pure assembly of the admin GET bodies from the shared master-data rows. Shared by the D1
//! and memory adapters. Bodies use the write types, so each record can be PUT back.
//! Orders: cards and daily entries by `sort_order` then key; love-status maps carry every
//! current love-status key (`null` where no text is stored) and drop stale keys;
//! `missing_fields` lists the `null` daily texts in daily love-status order.

use crate::master_data::model::{
    AdminDailyDocument, AdminReadingConfig, CardArtWrite, CardWrite, CategoryWrite,
    DailyCardWrite, DailyContent, DailyVariants, LoveStatusWrite, LoveTextMap, PositionWrite,
    SituationWrite, SuggestionRecord,
};
use backend_master_data::order::{by_order_then_key, in_daily_order, in_reading_order};
use backend_master_data::rows::{
    CardArtRow, DailyCardRow, DailyRows, ReadingCardRows, ReadingConfigRows, TextMap,
    MISSING_LOVE_TEXT_PREFIX,
};

fn fill(keys: &[String], mut texts: TextMap) -> LoveTextMap {
    keys.iter()
        .map(|key| (key.clone(), texts.remove(key).flatten()))
        .collect()
}

pub fn assemble_admin_cards(rows: ReadingCardRows) -> Vec<CardWrite> {
    let keys: Vec<String> = rows.love_statuses.into_iter().map(|s| s.key).collect();
    let mut cards = rows.cards;
    cards.sort_by(|a, b| by_order_then_key(a.sort_order, &a.id, b.sort_order, &b.id));
    cards
        .into_iter()
        .map(|card| CardWrite {
            meanings: fill(&keys, card.meanings),
            details: fill(&keys, card.details),
            id: card.id,
            name: card.name,
            keyword: card.keyword,
            art: card.art,
            sort_order: card.sort_order,
        })
        .collect()
}

fn daily_entry(keys: &[String], card: DailyCardRow) -> DailyCardWrite {
    let love_by_status = fill(keys, card.love_by_status);
    let missing_fields = keys
        .iter()
        .filter(|key| matches!(love_by_status.get(key.as_str()), Some(None)))
        .map(|key| format!("{MISSING_LOVE_TEXT_PREFIX}{key}"))
        .collect();
    DailyCardWrite {
        card_id: card.card_id,
        name: card.name,
        arcana: card.arcana,
        reading_mode: card.reading_mode,
        time_horizon: card.time_horizon,
        orientation: card.orientation,
        content_status: card.content_status,
        approved_for_web: card.approved_for_web,
        missing_fields: Some(missing_fields),
        variants: DailyVariants {
            summary_theme: card.summary_theme,
            overview_theme: card.overview_theme,
        },
        content: DailyContent {
            theme: card.theme,
            overview: card.overview,
            work: card.work,
            money: card.money,
            love_by_status,
            rabbit_message: card.rabbit_message,
            colors: card.colors,
            affirmation: card.affirmation,
        },
        sort_order: card.sort_order,
    }
}

pub fn assemble_admin_daily(rows: DailyRows) -> AdminDailyDocument {
    let keys: Vec<String> = in_daily_order(rows.love_statuses)
        .into_iter()
        .map(|s| s.key)
        .collect();
    let mut cards = rows.cards;
    cards.sort_by(|a, b| by_order_then_key(a.sort_order, &a.card_id, b.sort_order, &b.card_id));
    let meta = rows.meta;
    AdminDailyDocument {
        schema_version: meta.schema_version,
        version: meta.version,
        updated: meta.updated,
        status: meta.status,
        scope: meta.scope,
        auto_fallback_to_general_or_spread: meta.auto_fallback_to_general_or_spread,
        cards: cards.into_iter().map(|card| daily_entry(&keys, card)).collect(),
    }
}

pub fn assemble_admin_card_art(rows: Vec<CardArtRow>) -> Vec<CardArtWrite> {
    let mut rows = rows;
    rows.sort_by(|a, b| by_order_then_key(a.sort_order, &a.id, b.sort_order, &b.id));
    rows.into_iter()
        .map(|row| CardArtWrite {
            id: row.id,
            art: row.art,
            width: row.width,
            height: row.height,
            rendered_width: row.rendered_width,
            rendered_height: row.rendered_height,
            sha256: row.sha256,
            bytes: row.bytes,
        })
        .collect()
}

/// Every stored situation (the table holds no love situations; love situations are the
/// love statuses) and every suggestion, including uncategorized ones (D10).
pub fn assemble_admin_reading_config(rows: ReadingConfigRows) -> AdminReadingConfig {
    let mut categories = rows.categories;
    categories.sort_by(|a, b| by_order_then_key(a.sort_order, &a.key, b.sort_order, &b.key));
    let mut situations = rows.situations;
    situations.sort_by(|a, b| by_order_then_key(a.sort_order, &a.key, b.sort_order, &b.key));
    let mut suggestions = rows.suggestions;
    suggestions.sort_by(|a, b| by_order_then_key(a.sort_order, &a.id, b.sort_order, &b.id));
    let mut positions = rows.positions;
    positions.sort_by(|a, b| by_order_then_key(a.sort_order, &a.key, b.sort_order, &b.key));
    AdminReadingConfig {
        categories: categories
            .into_iter()
            .map(|c| CategoryWrite {
                key: c.key,
                label: c.label,
                icon: c.icon,
                hint: c.hint,
                sort_order: c.sort_order,
            })
            .collect(),
        situations: situations
            .into_iter()
            .map(|s| SituationWrite {
                key: s.key,
                category: s.category,
                label: s.label,
                sort_order: s.sort_order,
            })
            .collect(),
        suggestions: suggestions
            .into_iter()
            .map(|s| SuggestionRecord {
                id: s.id,
                category: s.category,
                text: s.text,
                sort_order: s.sort_order,
            })
            .collect(),
        positions: positions
            .into_iter()
            .map(|p| PositionWrite {
                key: p.key,
                label: p.label,
                sort_order: p.sort_order,
            })
            .collect(),
        love_statuses: in_reading_order(rows.love_statuses)
            .into_iter()
            .map(|s| LoveStatusWrite {
                key: s.key,
                daily_label: s.daily_label,
                reading_label: s.reading_label,
                daily_sort_order: s.daily_sort_order,
                reading_sort_order: s.reading_sort_order,
            })
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapters::memory_master_data::fixture;
    use backend_master_data::rows::DailyMetaRow;

    fn card_rows() -> ReadingCardRows {
        let state = fixture::state();
        ReadingCardRows {
            love_statuses: state.love_statuses.values().cloned().collect(),
            cards: state.cards.values().rev().cloned().collect(),
        }
    }

    #[test]
    fn cards_are_ordered_and_carry_every_current_love_key() {
        let mut rows = card_rows();
        rows.cards[0]
            .meanings
            .insert("stale_key".to_string(), Some("x".to_string()));
        let cards = assemble_admin_cards(rows);
        let ids: Vec<&str> = cards.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, ["the-fool", "the-magician", "six-of-wands"]);
        let fool = &cards[0];
        let keys: Vec<&str> = fool.meanings.keys().map(String::as_str).collect();
        assert_eq!(keys, ["complicated", "crush", "single"]);
        assert_eq!(fool.meanings["complicated"], None);
        assert_eq!(fool.meanings["single"].as_deref(), Some("Fool single"));
        assert_eq!(fool.details["complicated"], None);
        assert!(cards.iter().all(|c| !c.meanings.contains_key("stale_key")));
        assert!(cards[2].meanings.values().all(Option::is_none));
    }

    #[test]
    fn daily_missing_fields_follow_daily_order() {
        let state = fixture::state();
        let doc = assemble_admin_daily(DailyRows {
            meta: state.daily_meta.clone().unwrap(),
            love_statuses: state.love_statuses.values().cloned().collect(),
            cards: state.daily_cards.values().cloned().collect(),
        });
        assert_eq!(doc.version, "daily-v1-draft-2026-10-20");
        assert_eq!(
            doc.cards[0].missing_fields.as_deref(),
            Some(
                &[
                    "content.love_by_status.crush".to_string(),
                    "content.love_by_status.complicated".to_string()
                ][..]
            )
        );
        assert_eq!(
            doc.cards[0].content.love_by_status["single"].as_deref(),
            Some("Daily single")
        );
    }

    #[test]
    fn card_art_is_ordered_by_card_sort_order() {
        let mut rows: Vec<CardArtRow> = fixture::state().card_art.into_values().collect();
        let mut second = rows[0].clone();
        second.id = "a-card".to_string();
        second.sort_order = 5;
        rows.insert(0, second);
        let art = assemble_admin_card_art(rows);
        assert_eq!(art[0].id, "the-fool");
        assert_eq!(art[1].id, "a-card");
        assert_eq!(art[0].rendered_height, 965);
    }

    #[test]
    fn reading_config_keeps_uncategorized_items_and_reading_order() {
        let state = fixture::state();
        let config = assemble_admin_reading_config(ReadingConfigRows {
            categories: state.categories.values().cloned().collect(),
            situations: state.situations.values().cloned().collect(),
            suggestions: state.suggestions.values().cloned().collect(),
            positions: state.positions.values().cloned().collect(),
            love_statuses: state.love_statuses.values().cloned().collect(),
        });
        let situations: Vec<(&str, Option<&str>)> = config
            .situations
            .iter()
            .map(|s| (s.key.as_str(), s.category.as_deref()))
            .collect();
        assert_eq!(
            situations,
            [
                ("current_job", Some("work")),
                ("job_seeking", Some("work")),
                ("side_project", None)
            ]
        );
        let suggestions: Vec<&str> = config.suggestions.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(suggestions, ["love-1", "work-1", "loose-1"]);
        let statuses: Vec<&str> = config.love_statuses.iter().map(|s| s.key.as_str()).collect();
        assert_eq!(statuses, ["single", "complicated", "crush"]);
        let positions: Vec<&str> = config.positions.iter().map(|p| p.key.as_str()).collect();
        assert_eq!(positions, ["past", "present", "future"]);
    }

    #[test]
    fn every_get_record_deserializes_as_its_write_type() {
        for card in assemble_admin_cards(card_rows()) {
            let json = serde_json::to_string(&card).unwrap();
            assert_eq!(serde_json::from_str::<CardWrite>(&json).unwrap(), card);
        }
        let state = fixture::state();
        let doc = assemble_admin_daily(DailyRows {
            meta: DailyMetaRow {
                version: "daily-v1".to_string(),
                ..state.daily_meta.clone().unwrap()
            },
            love_statuses: state.love_statuses.values().cloned().collect(),
            cards: state.daily_cards.values().cloned().collect(),
        });
        let json = serde_json::to_string(&doc).unwrap();
        assert_eq!(serde_json::from_str::<AdminDailyDocument>(&json).unwrap(), doc);
        let entry_json = serde_json::to_string(&doc.cards[0]).unwrap();
        assert!(serde_json::from_str::<DailyCardWrite>(&entry_json).is_ok());
    }
}
```

### File: `admin/src/adapters/d1_master_data/read.rs` (replaces the stub)
```rust
//! Admin GETs on D1: the shared read batches of `backend_master_data::sql`, parsed by the
//! shared parsers and assembled into write shapes by `master_data::read`. Each GET is one
//! D1 batch (at most 5 statements; with auth, at most 7 queries per request).

use crate::adapters::d1_master_data::D1MasterData;
use crate::error::AppError;
use crate::master_data::model::{AdminDailyDocument, AdminReadingConfig, CardArtWrite, CardWrite};
use crate::master_data::read::{
    assemble_admin_card_art, assemble_admin_cards, assemble_admin_daily,
    assemble_admin_reading_config,
};
use backend_master_data::parse::{
    card_art_from_sets, daily_from_sets, reading_cards_from_sets, reading_config_from_sets,
};
use backend_master_data::sql::{
    CARD_ART_BATCH, DAILY_CARDS_BATCH, READING_CARDS_BATCH, READING_CONFIG_BATCH,
};

pub async fn admin_cards(db: &D1MasterData) -> Result<Vec<CardWrite>, AppError> {
    let sets = db.run_static_read(READING_CARDS_BATCH).await?;
    Ok(assemble_admin_cards(reading_cards_from_sets(sets)?))
}

pub async fn admin_daily(db: &D1MasterData) -> Result<AdminDailyDocument, AppError> {
    let sets = db.run_static_read(DAILY_CARDS_BATCH).await?;
    Ok(assemble_admin_daily(daily_from_sets(sets)?))
}

pub async fn admin_card_art(db: &D1MasterData) -> Result<Vec<CardArtWrite>, AppError> {
    let sets = db.run_static_read(CARD_ART_BATCH).await?;
    Ok(assemble_admin_card_art(card_art_from_sets(sets)?))
}

pub async fn admin_reading_config(db: &D1MasterData) -> Result<AdminReadingConfig, AppError> {
    let sets = db.run_static_read(READING_CONFIG_BATCH).await?;
    Ok(assemble_admin_reading_config(reading_config_from_sets(sets)?))
}
```

### File: `admin/src/adapters/memory_master_data/read.rs` (replaces the stub)
```rust
//! Admin GETs on the memory adapter, through the same assembly as D1.

use crate::adapters::memory_master_data::MemoryMasterData;
use crate::error::AppError;
use crate::master_data::model::{AdminDailyDocument, AdminReadingConfig, CardArtWrite, CardWrite};
use crate::master_data::read::{
    assemble_admin_card_art, assemble_admin_cards, assemble_admin_daily,
    assemble_admin_reading_config,
};
use backend_master_data::parse::RowsError;
use backend_master_data::rows::{CardArtRow, DailyRows, ReadingCardRows, ReadingConfigRows};

pub fn admin_cards(store: &MemoryMasterData) -> Result<Vec<CardWrite>, AppError> {
    store.read(|state| {
        assemble_admin_cards(ReadingCardRows {
            love_statuses: state.love_statuses.values().cloned().collect(),
            cards: state.cards.values().cloned().collect(),
        })
    })
}

pub fn admin_daily(store: &MemoryMasterData) -> Result<AdminDailyDocument, AppError> {
    store
        .read(|state| {
            state.daily_meta.clone().map(|meta| {
                assemble_admin_daily(DailyRows {
                    meta,
                    love_statuses: state.love_statuses.values().cloned().collect(),
                    cards: state.daily_cards.values().cloned().collect(),
                })
            })
        })?
        .ok_or_else(|| AppError::from(RowsError::MissingDailyMeta))
}

pub fn admin_card_art(store: &MemoryMasterData) -> Result<Vec<CardArtWrite>, AppError> {
    store.read(|state| {
        assemble_admin_card_art(
            state
                .card_art
                .values()
                .map(|art| CardArtRow {
                    sort_order: state
                        .cards
                        .get(&art.id)
                        .map_or(art.sort_order, |card| card.sort_order),
                    ..art.clone()
                })
                .collect(),
        )
    })
}

pub fn admin_reading_config(store: &MemoryMasterData) -> Result<AdminReadingConfig, AppError> {
    store.read(|state| {
        assemble_admin_reading_config(ReadingConfigRows {
            categories: state.categories.values().cloned().collect(),
            situations: state.situations.values().cloned().collect(),
            suggestions: state.suggestions.values().cloned().collect(),
            positions: state.positions.values().cloned().collect(),
            love_statuses: state.love_statuses.values().cloned().collect(),
        })
    })
}
```

### File: `admin/src/error.rs`
Insert directly above `#[cfg(test)]`:
```rust
/// Row-parse failures of the shared master-data crate: a missing `daily_meta` row is 503
/// (the seed has not run), any other parse problem is 500.
impl From<backend_master_data::parse::RowsError> for AppError {
    fn from(err: backend_master_data::parse::RowsError) -> Self {
        match &err {
            backend_master_data::parse::RowsError::MissingDailyMeta => {
                Self::service_unavailable(err.to_string())
            }
            backend_master_data::parse::RowsError::Decode(_)
            | backend_master_data::parse::RowsError::SetCount { .. } => {
                Self::internal(err.to_string())
            }
        }
    }
}
```

### File: `admin/src/master_data/routes/mod.rs`
```rust
//! Master-data routes. Each entity file returns one `Router<AppPorts>` that `routes()` merges;
//! the entity plans add their write routes in their own file only. Every handler takes
//! `RequireAdmin` first, so 401/403 come before body parsing (400) and the store. Handlers
//! never set `Cache-Control`: the security middleware adds `no-store` to every response.
//! Status codes: GET 200, POST 201, PUT 200, DELETE 204 with an empty body.

pub mod card_art;
pub mod cards;
pub mod categories;
pub mod daily;
pub mod love_statuses;
pub mod positions;
pub mod situations;
pub mod suggestions;

use crate::error::AppError;
use crate::master_data::write::WriteCtx;
use crate::middleware::auth::{AuthenticatedCaller, RequireAdmin};
use crate::middleware::security::RequestId;
use crate::ports::AppPorts;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Extension, Json, Router};
use serde::Serialize;

pub fn routes() -> Router<AppPorts> {
    Router::new()
        .route("/v1/admin/reading-config", get(get_admin_reading_config))
        .merge(cards::routes())
        .merge(card_art::routes())
        .merge(daily::routes())
        .merge(categories::routes())
        .merge(situations::routes())
        .merge(suggestions::routes())
        .merge(positions::routes())
        .merge(love_statuses::routes())
}

/// The write context of one request: actor from the verified token, Bangkok date from the
/// `Clock` port.
pub fn write_ctx(ports: &AppPorts, caller: &AuthenticatedCaller, req_id: &RequestId) -> WriteCtx {
    WriteCtx::new(caller.user.id.clone(), req_id.0.clone(), ports.clock.now_secs())
}

/// `status` with the JSON body on success, the error envelope otherwise.
pub fn respond<T: Serialize>(status: StatusCode, result: Result<T, AppError>, req_id: &RequestId) -> Response {
    match result {
        Ok(body) => (status, Json(body)).into_response(),
        Err(err) => err.into_response_with_request_id(&req_id.0),
    }
}

/// 204 with an empty body on success (DELETE), the error envelope otherwise.
pub fn respond_no_content(result: Result<(), AppError>, req_id: &RequestId) -> Response {
    match result {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(err) => err.into_response_with_request_id(&req_id.0),
    }
}

pub async fn get_admin_reading_config(
    RequireAdmin(_caller): RequireAdmin,
    State(ports): State<AppPorts>,
    Extension(req_id): Extension<RequestId>,
) -> Response {
    respond(StatusCode::OK, ports.master_data.admin_reading_config().await, &req_id)
}
```

### File: `admin/src/master_data/routes/cards.rs`
```rust
//! `/v1/admin/cards` (SPEC-002b-p3 adds POST, PUT and DELETE here).

use crate::master_data::routes::respond;
use crate::middleware::auth::RequireAdmin;
use crate::middleware::security::RequestId;
use crate::ports::AppPorts;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};

pub fn routes() -> Router<AppPorts> {
    Router::new().route("/v1/admin/cards", get(get_admin_cards))
}

pub async fn get_admin_cards(
    RequireAdmin(_caller): RequireAdmin,
    State(ports): State<AppPorts>,
    Extension(req_id): Extension<RequestId>,
) -> Response {
    respond(StatusCode::OK, ports.master_data.admin_cards().await, &req_id)
}
```

### File: `admin/src/master_data/routes/card_art.rs`
Same as `cards.rs` with doc `//! `/v1/admin/card-art` (SPEC-002b-p3 adds POST, PUT and DELETE here).`, route `"/v1/admin/card-art"`, handler name `get_admin_card_art`, store call `ports.master_data.admin_card_art().await`.

### File: `admin/src/master_data/routes/daily.rs`
Same as `cards.rs` with doc `//! `/v1/admin/daily-cards` and `/v1/admin/daily-metadata` (SPEC-002b-p4 adds the writes here).`, route `"/v1/admin/daily-cards"`, handler name `get_admin_daily_cards`, store call `ports.master_data.admin_daily().await`.

### Files: `routes/categories.rs`, `routes/situations.rs`, `routes/suggestions.rs`, `routes/positions.rs`, `routes/love_statuses.rs`
Each file is exactly (with its own doc line):
```rust
//! `/v1/admin/categories` (SPEC-002b-p2 adds the routes here).

use crate::ports::AppPorts;
use axum::Router;

pub fn routes() -> Router<AppPorts> {
    Router::new()
}
```
Doc lines: categories `` `/v1/admin/categories` (SPEC-002b-p2 adds the routes here). ``; situations `` `/v1/admin/situations` (SPEC-002b-p2 adds the routes here). ``; suggestions `` `/v1/admin/suggestions` (SPEC-002b-p2 adds the routes here). ``; positions `` `/v1/admin/positions` (SPEC-002b-p2 adds the routes here). ``; love_statuses `` `/v1/admin/love-statuses` (SPEC-002b-p3 adds the routes here). ``.

### File: `admin/src/lib.rs`
Directly after the line `        .route("/v1/admin/auth/keys/rotate", post(post_rotate_keys))` add:
```rust
        .merge(crate::master_data::routes::routes())
```
(It must stay above `.method_not_allowed_fallback(...)` from task 02.)

## 6. Green + standards check
```bash
cargo test -p backend-admin
cargo fmt --all && cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo clippy --workspace --exclude create-user --exclude seed-build --exclude d1-local --target wasm32-unknown-unknown --locked -- -D warnings
make check
```
Expected: the 5 `master_data::read` tests pass with every earlier test; fmt, clippy and `make check` clean. `grep -c "not_implemented(" admin/src/adapters/*/read.rs` prints 0 for both files.
