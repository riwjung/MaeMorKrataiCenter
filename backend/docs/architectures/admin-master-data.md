# Admin master-data architecture

> The master-data write path of the `admin` Worker (`admin/`), as of plan `SPEC-002b-p5-integration-docs`. The public read path is in [client-worker.md](client-worker.md). Behavior and rules: [master-data-admin-write.md](../knowledges/features/master-data-admin-write.md).

## Module map

| Path | Role |
| :--- | :--- |
| `master-data/` (crate `backend-master-data`) | Shared row structs, `sql_bool`, `OrderedMap`, read SQL constants and the parse helper. `client` and `admin` both use it. `client` re-exports its old public names. No `worker` dependency. |
| `admin/src/master_data/model.rs` | Write and read types, one per contract schema, all `deny_unknown_fields`. |
| `admin/src/master_data/validate/` | `Validate` trait, `Violation`, the text toolkit (`text.rs`) and one file per entity group. |
| `admin/src/master_data/extract.rs` | `MasterJson<T>`: parse and validate the body, any failure is `400 VALIDATION_FAILED`. |
| `admin/src/master_data/write.rs` | `WriteCtx`, `AuditSpec`, `Entity`, `Action`, and the field-diff helpers `all_fields` and `changed_fields` (alphabetical, dotted paths). |
| `admin/src/master_data/daily_version.rs` | `bangkok_date` and `bump_version`, pure functions. |
| `admin/src/master_data/card_rules.rs` | Card, art entry and love-status integrity rules (`CardFacts`, `CardArtFacts`, `LoveStatusFacts`) shared by both adapters (p3). |
| `admin/src/master_data/daily_diff.rs` | Daily entry rules: unknown love keys, response record, storage form, changed-field wrappers over `write.rs` (p4). |
| `admin/src/master_data/read.rs` | Pure assembly of the four admin GET bodies from the shared rows. |
| `admin/src/master_data/store.rs` | `MasterDataStore`: 4 reads and 25 writes, no default bodies. |
| `admin/src/master_data/routes/` | One router per entity, merged by `routes/mod.rs`. |
| `admin/src/adapters/d1_master_data/` | `D1MasterData`: `stmt.rs` (`SqlStmt`, `SqlParam`), `error_map.rs` (`classify_d1_error`), the batch runner in `mod.rs`, and one file of static SQL per entity. |
| `admin/src/adapters/memory_master_data/` | `MemoryMasterData` for host tests: writes are applied to a cloned state and swapped in on success, with `fail_audit` and `db_down` switches. |
| `admin/src/ports.rs` | `AppPorts.master_data: Arc<dyn MasterDataStore>`. |
| `admin/src/error.rs` | `validation_failed`, `invalid_reference`, `not_found`, `conflict`, `method_not_allowed` next to the SPEC-001 constructors. |
| `admin/src/middleware/security.rs` | Request id, CORS (`GET, POST, PUT, DELETE, OPTIONS`), `Origin` check, body cap (64 KiB; 2 MiB for the release upload route, `body_cap`), `no-store`. |
| `admin/src/knowledge/release_routes.rs` | The ten knowledge release routes (SPEC-003c p4); role extractor first, one `KnowledgeAdminStore` call per request. |
| `admin/src/knowledge/http_error.rs` | The one mapping from `KnowledgeError` to `AppError` with typed `details`. |
| `admin/src/knowledge/reading_routes.rs` | Owner reading list and trace routes (SPEC-003c p5). |
| `admin/src/knowledge/reading_sql.rs` | Reading list and trace statements and row decoders; the trace batch starts with its guarded audit insert. |
| `admin/src/knowledge/cursor.rs` | Signed opaque reading-list cursor (HMAC-SHA256 under a key derived from `KEY_ENCRYPTION_KEY`). |
| `admin/src/adapters/d1_readings.rs` / `memory_readings.rs` | `ReadingAdminStore` on D1 and in memory. |
| `admin/tests/spec_003c_readings.rs` / `d1_readings.rs` | Reading routes over HTTP; reading SQL on local D1 (`make test-d1-readings-admin`). |
| `admin/src/lib.rs` | `build_router`: the routes, `method_not_allowed_fallback`, `fallback_not_found`. |
| `admin/tests/spec_002b/` | Host scenario tests on the memory adapters. |
| `admin/tests/d1_write/` | Real local D1 tests of every admin statement (`make test-d1-write`). |
| `admin/tests/spec_002b_integration/` | Plan p5 checks: trait contract, full surface, traceability. |
| `scripts/smoke-admin-master-data.sh` | Local smoke through the real Worker (`make smoke-admin-local`). |

## Write path

1. `RequireAdmin` then `MasterJson<T>` then the handler (path key against body key, `WriteCtx`).
2. The `MasterDataStore` method builds `Vec<SqlStmt>` with the main statement first, then `audit_stmt`, then child rows and the daily bump when the operation requires it.
3. `run_guarded` (built on `run_write`) sends them in one `D1Database::batch` inside one `SendFuture` and reports whether the main statement applied. A failure is classified by `classify_d1_error` (`Duplicate`, `MissingReference`, `ReferencedDelete`, `Other`). When the batch was not applied, or failed, the store runs diagnostic `SELECT`s to name the missing key or the conflict.
4. The result becomes `201`, `200`, `204` or one of the error statuses in the feature document.

## Cloudflare features used

- D1 binding `DB`, shared with `client`. `admin` is the only writer of master data.
- No new binding, library or environment variable was added by SPEC-002b. The only configuration change is the CORS method list in code.
- Free plan limit: 50 D1 queries per invocation. Authentication uses 2 and a write uses at most 15 including authentication (card update, failure path).
- Free plan CPU limit: 10 ms per request. Validation is single-pass and has no regex dependency.
