---
model: sonnet
effort: medium
reason: "Complete handler code supplied; green gate is the task 05 scenario tests."
---

# Task 06: Write routes for cards, art entries and love statuses (green)

- **Executor / Coder Rule**:
  1. ALWAYS read [00_OVERVIEW.md](./00_OVERVIEW.md) first, including its Preflight and Cross-Plan Assumptions.
  2. Execute ONLY this single task. When done and verified, terminate so a fresh Executor / Coder agent handles the next task.
  3. Apply exact code below without assumption or improvisation. The tests are task 05's; this task records their red run again, implements, and runs them green.
  4. A compile, clippy or rustfmt error in the supplied code is a **plan defect**. Stop and report it as a deviation (workflow 03). Never silence it with `#[allow]`, never improvise a fix. If p1's route files do not have the `write_routes` stub of Cross-Plan Assumption A10, report it instead of restructuring p1's code.

**Preconditions:** tasks 01 to 05 are done.

Lean environment (from `backend/`):
```bash
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=4 PATH="$HOME/.cargo/bin:$PATH"
```

## 1. Action Items
- [ ] `admin/src/master_data/routes/cards.rs`: merge `writes::routes()` into p1's `routes()` and append the `writes` module
- [ ] `admin/src/master_data/routes/card_art.rs`: the same
- [ ] Replace the whole content of `admin/src/master_data/routes/love_statuses.rs` (p1 creates it with an empty `routes()`)
- [ ] Red (task 05 tests), implement, green, standards check

Rules the handlers follow (Shared Contract 3.2):
- Extractor order: `State`, `Extension<RequestId>`, `RequireAdmin`, then `Path`, then `MasterJson` last (p2 and p4 put `RequireAdmin` first; both orders reject with 401/403 before the body is parsed because `MasterJson` is last). 401 / 403 come before any body check; the body cap (413) runs in p1's middleware first.
- A PUT whose body key differs from the path key is 400 `VALIDATION_FAILED` before the store runs.
- POST 201, PUT 200 with the stored record (the accepted body), DELETE 204 with an empty body. Handlers never set `Cache-Control`; p1's middleware adds `no-store`.
- Messages never echo submitted values.

The handler code lives in a private `writes` module at the end of each p1 file, so its `use` lines cannot collide with p1's imports. The handlers use p1's `routes::{write_ctx, respond, respond_no_content}`; p3 defines no helper of its own.

## 2. Harness
None.

## 3. Tests
The 13 tests in `admin/tests/spec_002b/cards.rs` (task 05).

## 4. Red
```bash
cargo test -p backend-admin --test spec_002b cards::
```
Expected: `test result: FAILED. 0 passed; 13 failed` (writes answer 405 or 404), as recorded in task 05.

## 5. Implementation

### File: `admin/src/master_data/routes/cards.rs` (two edits)

Edit 1: replace p1's `routes()` (p1 has no `write_routes` stub; the GET route stays)
```rust
pub fn routes() -> Router<AppPorts> {
    Router::new().route("/v1/admin/cards", get(get_admin_cards))
}
```
with
```rust
pub fn routes() -> Router<AppPorts> {
    Router::new()
        .route("/v1/admin/cards", get(get_admin_cards))
        .merge(writes::routes())
}
```

Edit 2: append at the end of the file (above any `#[cfg(test)]` module, if p1 wrote one):
```rust
/// Card writes (plan SPEC-002b-p3). Also holds the helpers the card-art and love-status route
/// files reuse.
mod writes {
    use crate::error::AppError;
    use crate::master_data::extract::MasterJson;
    use crate::master_data::model::CardWrite;
    use crate::master_data::routes::{respond, respond_no_content, write_ctx};
    use crate::middleware::auth::RequireAdmin;
    use crate::middleware::security::RequestId;
    use crate::ports::AppPorts;
    use axum::extract::{Path, State};
    use axum::http::StatusCode;
    use axum::response::Response;
    use axum::routing::{post, put};
    use axum::{Extension, Router};

    pub(super) fn routes() -> Router<AppPorts> {
        Router::new()
            .route("/v1/admin/cards", post(create_card))
            .route(
                "/v1/admin/cards/{card_id}",
                put(update_card).delete(delete_card),
            )
    }

    async fn create_card(
        State(ports): State<AppPorts>,
        Extension(request_id): Extension<RequestId>,
        RequireAdmin(caller): RequireAdmin,
        MasterJson(card): MasterJson<CardWrite>,
    ) -> Response {
        let ctx = write_ctx(&ports, &caller, &request_id);
        let result = ports.master_data.create_card(&ctx, card).await;
        respond(StatusCode::CREATED, result, &request_id)
    }

    async fn update_card(
        State(ports): State<AppPorts>,
        Extension(request_id): Extension<RequestId>,
        RequireAdmin(caller): RequireAdmin,
        Path(card_id): Path<String>,
        MasterJson(card): MasterJson<CardWrite>,
    ) -> Response {
        if card.id != card_id {
            return AppError::validation_failed("Body id must equal the path card_id.")
                .into_response_with_request_id(&request_id.0);
        }
        let ctx = write_ctx(&ports, &caller, &request_id);
        let result = ports.master_data.update_card(&ctx, &card_id, card).await;
        respond(StatusCode::OK, result, &request_id)
    }

    async fn delete_card(
        State(ports): State<AppPorts>,
        Extension(request_id): Extension<RequestId>,
        RequireAdmin(caller): RequireAdmin,
        Path(card_id): Path<String>,
    ) -> Response {
        let ctx = write_ctx(&ports, &caller, &request_id);
        let result = ports.master_data.delete_card(&ctx, &card_id).await;
        respond_no_content(result, &request_id)
    }
}
```

### File: `admin/src/master_data/routes/card_art.rs` (two edits)

Edit 1: replace p1's `routes()` (same shape as in `cards.rs`)
```rust
pub fn routes() -> Router<AppPorts> {
    Router::new().route("/v1/admin/card-art", get(get_admin_card_art))
}
```
with
```rust
pub fn routes() -> Router<AppPorts> {
    Router::new()
        .route("/v1/admin/card-art", get(get_admin_card_art))
        .merge(writes::routes())
}
```

Edit 2: append at the end of the file (above any `#[cfg(test)]` module):
```rust
/// Art entry writes (plan SPEC-002b-p3).
mod writes {
    use crate::error::AppError;
    use crate::master_data::extract::MasterJson;
    use crate::master_data::model::CardArtWrite;
    use crate::master_data::routes::{respond, respond_no_content, write_ctx};
    use crate::middleware::auth::RequireAdmin;
    use crate::middleware::security::RequestId;
    use crate::ports::AppPorts;
    use axum::extract::{Path, State};
    use axum::http::StatusCode;
    use axum::response::Response;
    use axum::routing::{post, put};
    use axum::{Extension, Router};

    pub(super) fn routes() -> Router<AppPorts> {
        Router::new()
            .route("/v1/admin/card-art", post(create_card_art))
            .route(
                "/v1/admin/card-art/{card_id}",
                put(update_card_art).delete(delete_card_art),
            )
    }

    async fn create_card_art(
        State(ports): State<AppPorts>,
        Extension(request_id): Extension<RequestId>,
        RequireAdmin(caller): RequireAdmin,
        MasterJson(entry): MasterJson<CardArtWrite>,
    ) -> Response {
        let ctx = write_ctx(&ports, &caller, &request_id);
        let result = ports.master_data.create_card_art(&ctx, entry).await;
        respond(StatusCode::CREATED, result, &request_id)
    }

    async fn update_card_art(
        State(ports): State<AppPorts>,
        Extension(request_id): Extension<RequestId>,
        RequireAdmin(caller): RequireAdmin,
        Path(card_id): Path<String>,
        MasterJson(entry): MasterJson<CardArtWrite>,
    ) -> Response {
        if entry.id != card_id {
            return AppError::validation_failed("Body id must equal the path card_id.")
                .into_response_with_request_id(&request_id.0);
        }
        let ctx = write_ctx(&ports, &caller, &request_id);
        let result = ports.master_data.update_card_art(&ctx, &card_id, entry).await;
        respond(StatusCode::OK, result, &request_id)
    }

    async fn delete_card_art(
        State(ports): State<AppPorts>,
        Extension(request_id): Extension<RequestId>,
        RequireAdmin(caller): RequireAdmin,
        Path(card_id): Path<String>,
    ) -> Response {
        let ctx = write_ctx(&ports, &caller, &request_id);
        let result = ports.master_data.delete_card_art(&ctx, &card_id).await;
        respond_no_content(result, &request_id)
    }
}
```

### File: `admin/src/master_data/routes/love_statuses.rs` (full content)
```rust
//! Love-status writes (plan SPEC-002b-p3). Love statuses have no admin GET of their own; they
//! are read through `GET /v1/admin/reading-config`. Every write bumps the daily version in the
//! store.

use crate::error::AppError;
use crate::master_data::extract::MasterJson;
use crate::master_data::model::LoveStatusWrite;
use crate::master_data::routes::{respond, respond_no_content, write_ctx};
use crate::middleware::auth::RequireAdmin;
use crate::middleware::security::RequestId;
use crate::ports::AppPorts;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::{post, put};
use axum::{Extension, Router};

pub fn routes() -> Router<AppPorts> {
    Router::new()
        .route("/v1/admin/love-statuses", post(create_love_status))
        .route(
            "/v1/admin/love-statuses/{key}",
            put(update_love_status).delete(delete_love_status),
        )
}

async fn create_love_status(
    State(ports): State<AppPorts>,
    Extension(request_id): Extension<RequestId>,
    RequireAdmin(caller): RequireAdmin,
    MasterJson(status): MasterJson<LoveStatusWrite>,
) -> Response {
    let ctx = write_ctx(&ports, &caller, &request_id);
    let result = ports.master_data.create_love_status(&ctx, status).await;
    respond(StatusCode::CREATED, result, &request_id)
}

async fn update_love_status(
    State(ports): State<AppPorts>,
    Extension(request_id): Extension<RequestId>,
    RequireAdmin(caller): RequireAdmin,
    Path(key): Path<String>,
    MasterJson(status): MasterJson<LoveStatusWrite>,
) -> Response {
    if status.key != key {
        return AppError::validation_failed("Body key must equal the path key.")
            .into_response_with_request_id(&request_id.0);
    }
    let ctx = write_ctx(&ports, &caller, &request_id);
    let result = ports.master_data.update_love_status(&ctx, &key, status).await;
    respond(StatusCode::OK, result, &request_id)
}

async fn delete_love_status(
    State(ports): State<AppPorts>,
    Extension(request_id): Extension<RequestId>,
    RequireAdmin(caller): RequireAdmin,
    Path(key): Path<String>,
) -> Response {
    let ctx = write_ctx(&ports, &caller, &request_id);
    let result = ports.master_data.delete_love_status(&ctx, &key).await;
    respond_no_content(result, &request_id)
}
```

## 6. Green + Standards Check
```bash
cargo test -p backend-admin --test spec_002b cards::
cargo test -p backend-admin --test spec_002b
cargo fmt --all
cargo fmt --all
cargo fmt --all --check
cargo clippy -p backend-admin --all-targets --locked -- -D warnings
cargo clippy -p backend-admin --target wasm32-unknown-unknown --locked -- -D warnings
make check
! grep -n "allow(" admin/src/master_data/routes/cards.rs admin/src/master_data/routes/card_art.rs admin/src/master_data/routes/love_statuses.rs
```
Expected: first command `test result: ok. 13 passed; 0 failed`. The whole `spec_002b` binary passes (p1's `foundation` tests and any p2 / p4 modules already merged). fmt `--check` prints nothing. Both clippy runs and `make check` report no errors. The grep prints nothing.

A 13-test failure that shows `500 INTERNAL_ERROR` with "not implemented" means p1's trait impl does not delegate to the entity free functions (p1 task 05 stubs): report it.
