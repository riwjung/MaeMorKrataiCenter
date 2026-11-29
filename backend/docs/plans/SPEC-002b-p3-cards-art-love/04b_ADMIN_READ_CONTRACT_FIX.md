---
model: sonnet
effort: medium
reason: "Three small exact edits (one new struct, one handler, one test) plus a doc table row; the red run is a runtime assertion on p1's own test."
---

# Task 04b: Admin read contract fix (`GET /v1/admin/card-art` answers `{"cards": [...]}`)

> Corrective task. It fixes a p1 contract mismatch that the executor of p3 task 05 found (deviation, verified by the orchestrator). It runs between task 04 and task 05. It changes p1's code, p1's test and p1's feature doc text only; no p3 task text changes, because tasks 05 to 08, p4 and p5 already follow the contract.

- **Executor / Coder Rule**:
  1. ALWAYS read [00_OVERVIEW.md](./00_OVERVIEW.md) first, including its Preflight and Cross-Plan Assumptions.
  2. Execute ONLY this single task. When done and verified, terminate so a fresh Executor / Coder agent handles the next task.
  3. Apply exact code below without assumption or improvisation. Order: harness, tests, red, implementation, green, standards check.
  4. A compile, clippy or rustfmt error in the supplied code is a **plan defect**. Stop and report it as a deviation (workflow 03). Never silence it with `#[allow]`, never improvise a fix.

**Preconditions:** tasks 01 to 04 are done and committed. The working tree has no uncommitted change under `admin/` (changes to `docs/plans/SPEC-002b-PLAN-AUDIT.md` and `docs/plans/.obsidian/` are unrelated; leave them alone).

Lean environment (from `backend/`):
```bash
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=4 PATH="$HOME/.cargo/bin:$PATH"
```

## 0. The mismatch (evidence)

Contract `../docs/api/admin/openapi.yaml` v0.3.0 (owner-reviewed in decision D15), checked against p1's code for each of the four admin GETs:

| GET | Contract 200 schema (file:line) | p1 code | Verdict |
| :--- | :--- | :--- | :--- |
| `/v1/admin/cards` | `CardWriteList`, an array of `CardWrite` (`openapi.yaml:244`, `:1269-1272`; `CardWrite` `:1247-1268`) | `Vec<CardWrite>`: `master_data/store.rs:16`, `master_data/read.rs` `assemble_admin_cards`, struct `master_data/model.rs:22-32` | match |
| `/v1/admin/daily-cards` | `AdminDailyDocument`: 6 metadata fields plus `cards` of `DailyCardWrite`, closed (`openapi.yaml:354`, `:1377-1400`) | `AdminDailyDocument` (`model.rs:96-105`) with the same 7 fields, `DailyCardWrite` (`model.rs:57-73`) with `missing_fields` on reads; `assemble_admin_daily` (`read.rs`) | match |
| `/v1/admin/reading-config` | `AdminReadingConfig`: `categories`, `situations`, `suggestions`, `positions`, `love_statuses`, closed (`openapi.yaml:596`, `:1510-1541`) | `AdminReadingConfig` (`model.rs:183-190`) with the same 5 arrays of `CategoryWrite`, `SituationWrite`, `SuggestionRecord`, `PositionWrite`, `LoveStatusWrite`; `assemble_admin_reading_config` | match |
| `/v1/admin/card-art` | `../client/openapi.yaml#/components/schemas/CardArtManifest` (`openapi.yaml:492`): an object `{"cards": [CardArt, ...]}` (`client/openapi.yaml:381-388`, required `[cards]`); `CardArtWrite` is `CardArt` closed (`openapi.yaml:1401-1405`) | a bare JSON array of `CardArtWrite`: trait `store.rs:18` (`-> Result<Vec<CardArtWrite>, AppError>`), `read.rs` `assemble_admin_card_art -> Vec<CardArtWrite>`, `adapters/d1_master_data/read.rs:29`, `adapters/memory_master_data/read.rs` `admin_card_art`, route `routes/card_art.rs:17-27` (`respond(StatusCode::OK, ports.master_data.admin_card_art().await, ..)`), p1 test `tests/spec_002b/foundation.rs:48-50` (`Vec<CardArtWrite>` from the whole body, `body[0]["renderedWidth"]`), doc `docs/knowledges/features/master-data-admin.md:37` (`Vec<CardArtWrite>`) | **MISMATCH** |

Item shape is not affected: `CardArtWrite` (`model.rs:110-122`) already has the `CardArt` fields with the client wire names (`renderedWidth`, `renderedHeight`). No other admin GET exists in the contract (there is no `GET /v1/admin/daily-metadata`, no GET per record) and p1 exposes none (`routes/daily.rs` registers only `/v1/admin/daily-cards`). All four answer 200, `Cache-Control: no-store` and a bare document with no envelope, as the contract says.

Why the contract wins: SPEC-002b section 5 (API surface, line 39) lists `/v1/admin/card-art` only as a path of contract v0.3.0 and nowhere asks for a bare array; the "Vec<CardArtWrite>" is a type of the plan's Shared Contract (`SPEC-002b-ESTIMATE.md` lines 69 and 109), which is an internal Rust signature, and `p5/00_OVERVIEW.md` item 6 already records that "the route wraps it". So only the HTTP body changes; the store trait, `assemble_admin_card_art`, both adapters' `admin_card_art` and the D1 read tests keep returning `Vec<CardArtWrite>`.

Fix: a small response type `AdminCardArtManifest { cards: Vec<CardArtWrite> }` in `model.rs`, wrapped in the route handler.

Not changed (and why): `master_data/store.rs`, `master_data/read.rs`, `adapters/d1_master_data/read.rs`, `adapters/memory_master_data/read.rs`, `tests/d1_write/engine.rs` (its `admin_read_batches_assemble_the_full_seed` calls `assemble_admin_card_art` and uses the `Vec`), p1's unit tests in `read.rs`. So `make test-d1-write` has no changed test or SQL; it is not re-run here (task 07 runs it). p1's task files (`06_ADMIN_READS.md`, `07_SCENARIO_HARNESS.md`, `09_DOCUMENTATION.md`, `05_STORE_PORTS.md`) are history of a finished plan and are not edited; this task supersedes their card-art GET lines.

## 1. Action Items
- [ ] Tests first: edit p1's `admin_gets_return_write_shapes_with_no_store` in `admin/tests/spec_002b/foundation.rs` (card-art block)
- [ ] Red
- [ ] `admin/src/master_data/model.rs`: add `AdminCardArtManifest` after `CardArtWrite`
- [ ] `admin/src/master_data/routes/card_art.rs`: import it and wrap the GET result
- [ ] `docs/knowledges/features/master-data-admin.md`: fix the table row and add one rule line
- [ ] Green, standards check

## 2. Harness
None.

## 3. Tests

### File: `admin/tests/spec_002b/foundation.rs` (one edit, no import change)
Find (inside `admin_gets_return_write_shapes_with_no_store`, exactly these four lines):
```rust
    let (_, _, body) = app.send(Method::GET, "/v1/admin/card-art", Some(&token), None);
    let art: Vec<CardArtWrite> = serde_json::from_value(body.clone()).unwrap();
    assert_eq!(art.len(), 1);
    assert_eq!(body[0]["renderedWidth"], 600);
```
Replace with:
```rust
    let (_, _, body) = app.send(Method::GET, "/v1/admin/card-art", Some(&token), None);
    // `CardArtManifest` (contract v0.3.0): an object with the single key `cards`, not an array.
    assert_eq!(body.as_object().map(|keys| keys.len()), Some(1), "{body}");
    let art: Vec<CardArtWrite> = serde_json::from_value(body["cards"].clone()).unwrap();
    assert_eq!(art.len(), 1);
    assert_eq!(body["cards"][0]["renderedWidth"], 600);
```
`CardArtWrite` stays imported and used. Do not touch anything else in the file.

## 4. Red (run before implementing)
```bash
cargo test -p backend-admin --test spec_002b -- admin_gets_return_write_shapes_with_no_store
```
Expected: FAIL (the code compiles). The panic is at the new first assertion:
```
assertion `left == right` failed: [{"id":"the-fool", ...}]
  left: None
 right: Some(1)
```
because p1's route still answers a bare array, so `body.as_object()` is `None`. `test result: FAILED. 0 passed; 1 failed`.

## 5. Implementation

### File: `admin/src/master_data/model.rs`
Find (the end of `CardArtWrite` and the start of the next struct):
```rust
    #[serde(rename = "renderedHeight")]
    pub rendered_height: i64,
    pub sha256: String,
    pub bytes: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CategoryWrite {
```
Replace with:
```rust
    #[serde(rename = "renderedHeight")]
    pub rendered_height: i64,
    pub sha256: String,
    pub bytes: i64,
}

/// Body of `GET /v1/admin/card-art`: the client `CardArtManifest` (`{"cards": [..]}`, contract
/// v0.3.0) with every item in `CardArtWrite` shape. The store returns the bare list; the
/// route wraps it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdminCardArtManifest {
    pub cards: Vec<CardArtWrite>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CategoryWrite {
```

### File: `admin/src/master_data/routes/card_art.rs`
Edit 1. Find:
```rust
use crate::master_data::routes::respond;
```
Replace with:
```rust
use crate::master_data::model::AdminCardArtManifest;
use crate::master_data::routes::respond;
```

Edit 2. Find (the whole handler body):
```rust
) -> Response {
    respond(
        StatusCode::OK,
        ports.master_data.admin_card_art().await,
        &req_id,
    )
}
```
Replace with:
```rust
) -> Response {
    let result = ports.master_data.admin_card_art().await;
    respond(
        StatusCode::OK,
        result.map(|cards| AdminCardArtManifest { cards }),
        &req_id,
    )
}
```
Leave `routes()` as it is: p3 task 06 edits it later and its find text must still match. Leave the file's doc line as it is.

### File: `docs/knowledges/features/master-data-admin.md`
Edit 1. Find:
```
| `GET /v1/admin/card-art` | `Vec<CardArtWrite>` | `sort_order`, then `id`. |
```
Replace with:
```
| `GET /v1/admin/card-art` | `AdminCardArtManifest`: the object `{"cards": [CardArtWrite, ...]}` (the client `CardArtManifest`) | `sort_order`, then `id`. |
```
Edit 2. Find:
```
- `card-art` takes its `sort_order` from the card row.
```
Replace with:
```
- `card-art` takes its `sort_order` from the card row.
- `GET /v1/admin/card-art` is an object with the key `cards`, as contract v0.3.0 requires (`CardArtManifest`); the other three GETs answer their document directly (`GET /v1/admin/cards` is a bare array of `CardWrite`). The store method `admin_card_art` and `assemble_admin_card_art` return the bare `Vec<CardArtWrite>`; `routes/card_art.rs` wraps it in `AdminCardArtManifest`.
```

## 6. Green + Standards Check
```bash
cargo test -p backend-admin --test spec_002b -- admin_gets_return_write_shapes_with_no_store
cargo test -p backend-admin
cargo test -p backend-admin --test d1_write --no-run
cargo fmt --all
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
make check
! grep -n "allow(" admin/src/master_data/routes/card_art.rs admin/src/master_data/model.rs
```
Expected: the first run `test result: ok. 1 passed`. `cargo test -p backend-admin` passes in full (lib unit tests, `spec_001_scenarios`, `spec_002b` with its `#[ignore]`d tests still ignored, `d1_write` listed as ignored); no test count changes. The `--no-run` build of `d1_write` compiles (the public `assemble_admin_card_art` signature is unchanged; `make test-d1-write` is not needed, no SQL or D1 read test changed). fmt `--check` prints nothing. Clippy and `make check` report no warnings. The grep prints nothing.

Then confirm the contract by hand: `grep -n "AdminCardArtManifest" -r admin/src` shows the struct in `model.rs` and the use in `routes/card_art.rs`, and `git diff --stat` lists only `admin/src/master_data/model.rs`, `admin/src/master_data/routes/card_art.rs`, `admin/tests/spec_002b/foundation.rs` and `docs/knowledges/features/master-data-admin.md`.
