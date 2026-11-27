---
model: sonnet
effort: medium
reason: "Documentation from the facts in this plan; no code."
---

# Task 09: Documentation and architecture update

- **Plan Overview**: [00_OVERVIEW.md](./00_OVERVIEW.md)
- **Target Knowledge File**: `docs/knowledges/features/master-data-admin.md` (new)
- **Executor / Coder Rule**:
  1. ALWAYS read [00_OVERVIEW.md](./00_OVERVIEW.md) first before executing.
  2. Execute ONLY this documentation task as a fresh agent. When complete, hand off to the Verifier.
  3. Write plain English per `.gb-sdlc/skills/deslop/SKILL.md` (no em dashes, sentence-case headings). Describe only what tasks 01 to 08 built; p2 to p5 extend the file later.

## 1. Tests
None (documentation). Gate: `grep -c "—" docs/knowledges/features/master-data-admin.md` prints 0, and every path named in the file exists (`ls` each one).

## 2. Feature documentation: `docs/knowledges/features/master-data-admin.md`
Sections, in this order:
1. **Overview**: SPEC-002b admin master-data API on the `admin` Worker; p1 delivered the shared crate, error codes, 405/404, CORS methods, the write engine and the four admin GETs; entity writes come from p2, p3, p4.
2. **Crates and modules**: `master-data/` (`backend-master-data`: `rows`, `order`, `parse`, `sql`; used by `client` and `admin`, D16); `admin/src/master_data/` (`model`, `validate`, `write`, `daily_version`, `store`, `extract`, `read`, `routes`); `admin/src/adapters/d1_master_data/` and `memory_master_data/` with one file per entity.
3. **Admin GETs**: the four paths, response types (`Vec<CardWrite>`, `AdminDailyDocument`, `Vec<CardArtWrite>`, `AdminReadingConfig`), ordering rules from `master_data/read.rs`, `Cache-Control: no-store`, role `admin`, D1 cost (one batch, at most 5 statements, plus 2 auth queries).
4. **Errors**: the table of codes from `AppError` (`VALIDATION_FAILED`, `INVALID_REFERENCE`, `NOT_FOUND`, `CONFLICT`, `METHOD_NOT_ALLOWED`; `BAD_REQUEST` stays on SPEC-001 auth routes), the 405 `Allow` rule and the 404 rule for unknown paths (D15), CORS `GET, POST, PUT, DELETE, OPTIONS` (D16).
5. **Validation**: `MasterJson<T>` (parse failure or `Validate` violation is 400 `VALIDATION_FAILED`; message names field and rule only); the text rule copied from `validate/text.rs` module doc (code points, control characters, visible character, U+00A0 counts as visible); limits table (200, 2,000, 10,000, key and card-id patterns, art path).
6. **Write engine (for p2, p3, p4)**: the anchored-batch rule (copy the 4 numbered rules from the `master_data/write.rs` module doc), `run_guarded`, `query_rows` for pre-reads, `classify_d1_error` as backstop, `daily_bump_stmt(today, audit_id)`, `changed_fields` / `all_fields` (alphabetical dotted names, `ignore = ["missing_fields"]` for daily), audit `event_type` and `metadata_json` format, the memory adapter's `apply_write`, `fail_audit`, `db_down`.
7. **Testing**: `cargo test -p backend-admin --test spec_002b` (host scenarios, helpers in `common.rs`), `make test-d1-write` (real local D1, helpers in `tests/d1_write/support.rs`), what each covers; the regression set of the move (`cargo test -p backend-client`, `make test-d1-read`, `make smoke-local`).
8. **Guidelines and invariants**: never format a bare `worker::d1::D1Error` with `{}` (it throws in wasm; use `D1Error::cause()`); integers are bound as REAL, so SQL never emits a bound integer through `json_object`; every statement after the audit is anchored on the audit id; handlers take `RequireAdmin` first and never set `Cache-Control`.
9. **Linked decisions**: D05, D06, D08, D09, D10, D15, D16; battlegrounds under `docs/battlegrounds/SPEC-002b-p1-foundation-read/`.

## 3. Architecture update
- `docs/architectures/`: open the file that lists the workspace crates (find it with `grep -rln "tools/d1-local\|backend-client" docs/architectures/`) and add `master-data/` (`backend-master-data`, host and wasm32, no `worker` dependency, shared by both Workers, D16). If no file lists crates, add a short "Workspace crates" section to `docs/architectures/tech-stack.md`. No new library, service or environment variable was added.

## 4. Code standards: `docs/knowledges/code-standards.md`, section 4 "Learned Rules"
Append these lines (date 2026-11-27, plan `SPEC-002b-p1-foundation-read`), each with "(enforced by: review only)" unless stated:
- Code shared by both Workers lives in `master-data/` (no `worker` dependency); a Worker crate never depends on the other Worker crate (two `#[event(fetch)]` exports).
- A trait implemented by entity files across plans has one `impl` per adapter that delegates to free functions in the entity files; entity plans replace function bodies, never the trait impl.
- Admin write batches follow the anchored-batch rule; D1 tests prove "nothing changed" with `support::snapshot`, which includes `audit_events`.
- Format D1 errors through `D1Error::cause()` or `worker::Error`'s `Display`, never a bare `D1Error` with `{}`.
- Add the `make test-d1-write` command to section 2 (Test Harness) next to `make test-d1`.
