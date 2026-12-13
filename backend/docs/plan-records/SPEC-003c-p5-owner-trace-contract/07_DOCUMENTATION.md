---
model: sonnet
effort: medium
reason: "Documentation with exact text supplied; the executor checks each fact against the implemented code."
---

# Task 07: Documentation & Architecture Update

- **Plan Overview**: [00_OVERVIEW.md](./00_OVERVIEW.md)
- **Target Knowledge File**: `docs/knowledges/features/owner-reading-trace.md` (new)
- **Executor / Coder Rule**:
  1. ALWAYS read [00_OVERVIEW.md](./00_OVERVIEW.md) first before executing.
  2. Execute ONLY this documentation task as a fresh agent. When complete, hand off to Verifier.
  3. Follow the `deslop` skill (`.gb-sdlc/skills/deslop/SKILL.md`): plain sentences, sentence-case headings, no em dashes, no inline-header lists.
  4. Do not write `HANDOFF.md` or `TODO.md`. Edit only the files named below. Run after Tasks 01 to 06 and after the p1 to p4 documentation tasks (this task links to their feature files and appends after their code-standards sections).
  5. Before writing, open the implemented files (`admin/src/knowledge/{reading_model,reading_sql,cursor,reading_routes}.rs`, `admin/src/adapters/{d1_readings,memory_readings}.rs`, `engine-a/src/reading_records.rs`). If a fact below differs from the code, write what the code does and list the difference in the run report.

All paths are relative to `backend/` unless they start with `../`.

## 1. Feature file

Create `docs/knowledges/features/owner-reading-trace.md` with exactly this content:

```markdown
# Owner reading list and trace view (SPEC-003c p5)

## Overview
The owner can list unexpired customer readings and open the calculation trace of one reading on the admin Worker. Both routes need role `owner`; `admin` and `user` get `403` and nothing is read or audited. The store reads the shared D1 tables from migration 0004 (`reading_sessions`, `reading_stage_parts`, `reading_traces`). The stored records are the types in `engine-a/src/reading_records.rs`, shared with the client Worker, so both Workers decode the same JSON.

## API

| Method and path | Success | Errors |
| :--- | :--- | :--- |
| `GET /v1/admin/readings?needs_owner=true&cursor=…` | `200 {"readings":[…], "next_cursor": "…"}` | `400 VALIDATION_FAILED`, `401`, `403`, `503` |
| `GET /v1/admin/readings/{reading_id}` | `200` reading trace | `404 NOT_FOUND` "Reading not found.", `401`, `403`, `503` |

The contract is `../docs/api/admin/openapi.yaml` v0.4.0 (tag `readings`).

## Reading list
- Only readings with `expires_at` later than the D1 clock (`unixepoch()`) are listed, newest first by start time, ties by reading ID descending. A page holds at most 50 entries.
- Each entry holds exactly seven fields: `reading_id`, `started_at`, `release_id`, `category`, `question_type`, `fourth_card_drawn`, `needs_owner`. No cards, scores, answer text, question, intake ID or verifier.
- `needs_owner=true` keeps readings whose baseline or expansion result state is `needs_owner`. The filter reads part 0 of each stage in SQL and treats malformed JSON as not matching (`CASE WHEN json_valid(...)`), so one bad row cannot fail the page.
- Paging is keyset on the existing index `reading_sessions_expiry (expires_at, reading_id)`. Because `expires_at = started_at + 2592000` (CHECK in 0004), ordering by `expires_at` is ordering by start time. No migration was added.
- `next_cursor` appears only when another page exists. It is an 86-character URL-safe token: a 32-byte payload (version 1, filter flag, `started_at`, reading ID) and its HMAC-SHA256 tag. The tag key is HMAC-SHA256 of the label `mmk-admin/reading-list-cursor/v1` under `KEY_ENCRYPTION_KEY`. The tag is checked in constant time before the payload is used. A tampered token, a token for the other filter, an unknown parameter or a repeated parameter is `400 VALIDATION_FAILED`.
- Listing writes no audit event.

## Trace view
- The response holds the reading ID, release ID, selection, cards and one entry per stored stage: `stage` (1 baseline, 2 expansion), the stored result, the expansion `advice_target` when present, and the calculation trace (scores, row keys, role, weights, verdict, diagnostics).
- One D1 batch does the whole read. Its first statement inserts the audit event `knowledge.reading.trace_read` only if an unexpired session with that ID exists. Every read statement after it is anchored on that audit row (`EXISTS (SELECT 1 FROM audit_events WHERE id = ?)`), so rows come back only when the audit row committed in the same batch.
- The audit row names the owner (`actor_user_id`), `target_id` = reading ID and metadata `{"reading_id":"…"}`. It holds no trace content.
- A reading that never existed, has expired, was deleted by the customer, or a malformed ID all return the same `404` body and write no audit event.
- If the audit insert fails, the batch fails and the route returns `503` with no trace.
- Stage text is reassembled from its 32 KiB parts and checked against the stored byte length, part count and SHA-256 digest before decoding. A stored reading that fails these checks is `500`; its audit row has already committed.

## How it is wired
- Port: `ReadingAdminStore` in `admin/src/knowledge/store.rs` (p3), `AppPorts.readings`.
- Production: `D1Readings` (`admin/src/adapters/d1_readings.rs`) runs the statements from `admin/src/knowledge/reading_sql.rs`.
- Host tests: `MemoryReadings` (`admin/src/adapters/memory_readings.rs`) shares `MemoryStore.audit_events`, has its own clock for the list (`set_now`) and a `set_audit_failure` switch.
- Routes: `admin/src/knowledge/reading_routes.rs`; cursor: `admin/src/knowledge/cursor.rs`.

## Tests
- `cargo test -p backend-admin --test spec_003c_readings`: scenarios 1 to 3 for the reading routes and 30 to 37 over HTTP on the memory adapter, plus query validation, expiry and audit failure.
- `make test-d1-readings-admin` (`admin/tests/d1_readings.rs`): the same statements on real local D1, one database per test, including the query plan check and the forced audit failure.
- Unit tests in `knowledge::reading_sql` and `knowledge::cursor`; `engine-a/tests/reading_records.rs` for the moved records.

## Operations
Rotating `KEY_ENCRYPTION_KEY` invalidates every outstanding list cursor; the owner starts again from page one. Trace-read audit rows are kept with all other audit rows; no retention job exists yet.

## Linked decisions
D39, D52, D54, D55, D56, D58. Spec: `docs/specs/SPEC-003c-knowledge-admin-api.md`. Release routes: `docs/knowledges/features/knowledge-release-admin-routes.md`.
```

## 2. Operator guide: `docs/knowledges/features/local-release-preview.md`

1. Directly under the title line `# Local release import and preview`, insert one blank line and this paragraph:

```markdown
`knowledge-local` works only on a local D1 state directory on this machine. It never connects to staging or production. Knowledge changes in staging and production go through the admin API (`/v1/admin/knowledge/releases`, see `docs/knowledges/features/knowledge-release-admin-routes.md` and `../docs/api/admin/openapi.yaml` v0.4.0), with role checks, revisions and audit events.
```

2. At the end of the file, add:

```markdown
## Moving a release to the cloud
Upload the same release JSON through `PUT /v1/admin/knowledge/releases/{id}`, then submit, confirm and publish through the admin API. Real release data may be uploaded only after the measurement gate in `docs/deployment.md` ("Knowledge release admin: upload measurement gate") is met.
```

## 3. Runbook: `docs/deployment.md`

Insert this section directly before `### Customer 3+1 reading prerequisites` (it closes the admin section, after step 6 of the master-data staging verification):

```markdown
## Knowledge release admin: upload measurement gate

The admin Worker accepts release uploads up to 2,097,152 bytes on `PUT /v1/admin/knowledge/releases/{id}` (D54). The whole release is parsed and validated before one D1 batch writes the header, chunks, evidence and audit row.

Do not upload real release data to staging or production until both of these have been measured on the target environment with a representative 2 MB synthetic release:
- the Worker CPU time of the upload request, validation included;
- the D1 write duration of the upload batch.

If the measured CPU time exceeds the Workers Free per-request CPU limit, the owner decides whether to move the admin Worker to Workers Paid before any real upload (D53). Record the two measurements and the decision in `HANDOFF.md`. The measurement run changes cloud state and needs the owner's approval; it is not part of SPEC-003c. [Workers limits](https://developers.cloudflare.com/workers/platform/limits/) · [D1 limits](https://developers.cloudflare.com/d1/platform/limits/)

Local checks: `make test-d1-knowledge-admin` (release store on local D1) and `make test-d1-readings-admin` (owner reading list and trace on local D1). Both run under `make test-d1`.

`KEY_ENCRYPTION_KEY` also keys the owner reading-list cursor. Rotating it invalidates outstanding cursors and nothing else in this feature.
```

## 4. Architecture

1. `docs/architectures/reading-session-store.md`: append this paragraph after the paragraph that starts `A clearance and a committed session use separate tables.`:

```markdown
The stored record types (`Selection`, `ReadingCard`, `StageText`, `BaselineRecord`, `ExpansionRecord`, `TraceRecord` and its parts) and the stage split, reassembly and digest checks live in `engine-a/src/reading_records.rs` (SPEC-003c p5, D58). The client re-exports them from `client/src/readings/store.rs`, so its paths and the stored JSON are unchanged. The admin Worker reads the same tables through `admin/src/knowledge/reading_sql.rs`: an owner-only list on the `reading_sessions_expiry` index and a trace read whose audit insert anchors every read in the same batch. The admin side never selects `intake_id` or `verifier`.
```

2. `docs/architectures/admin-master-data.md` module map: after the rows p4 adds for `admin/src/knowledge/http_error.rs`, add:

```markdown
| `admin/src/knowledge/reading_routes.rs` | Owner reading list and trace routes (SPEC-003c p5). |
| `admin/src/knowledge/reading_sql.rs` | Reading list and trace statements and row decoders; the trace batch starts with its guarded audit insert. |
| `admin/src/knowledge/cursor.rs` | Signed opaque reading-list cursor (HMAC-SHA256 under a key derived from `KEY_ENCRYPTION_KEY`). |
| `admin/src/adapters/d1_readings.rs` / `memory_readings.rs` | `ReadingAdminStore` on D1 and in memory. |
| `admin/tests/spec_003c_readings.rs` / `d1_readings.rs` | Reading routes over HTTP; reading SQL on local D1 (`make test-d1-readings-admin`). |
```

3. `docs/architectures/tech-stack.md`: no change (no new crate, binding, secret or environment variable).

## 5. Code standards

Append to the end of `docs/knowledges/code-standards.md`:

```markdown
## Patterns from SPEC-003c p5 (owner reading trace)

- 2026-12-12 SPEC-003c-p5-owner-trace-contract: A read that must be audited puts its audit insert first in the same D1 batch, guarded by the existence check, and anchors every read statement after it on that audit row; a failed audit returns no rows (enforced by: `admin/tests/d1_readings.rs`).
- 2026-12-12 SPEC-003c-p5-owner-trace-contract: Not found, expired, deleted and malformed IDs share one `404` body and write no audit event, so a response never tells them apart (enforced by: `scenario_36_*` tests).
- 2026-12-12 SPEC-003c-p5-owner-trace-contract: Opaque cursors are HMAC-tagged, bound to their filter, checked in constant time before decoding, and every failure is the same `400` (enforced by: `knowledge::cursor` tests).
- 2026-12-12 SPEC-003c-p5-owner-trace-contract: SQL that reads stored JSON guards `json_extract` with `json_valid` so one malformed row cannot fail a list (enforced by: `scenario_31_needs_owner_filter_on_d1_survives_long_and_malformed_parts`).
- 2026-12-12 SPEC-003c-p5-owner-trace-contract: Record types read by both Workers live in `engine-a` (wasm-safe, no `worker` dependency) and the client re-exports them, so stored JSON has one definition (enforced by: `engine-a/tests/reading_records.rs`, the SPEC-003b client tests).
```

## 6. Acceptance traceability

Append to `docs/knowledges/features/owner-reading-trace.md` this section. Scenario numbers count the checkboxes of SPEC-003c section 5 in order. Before writing, confirm each named test exists (`grep -rn "fn <name>"`); replace a name only with the test that proves the same scenario, and report it.

```markdown
## SPEC-003c acceptance traceability

| # | Scenario | Plan | Evidence |
| :--- | :--- | :--- | :--- |
| 1 | No token: 401 with `no-store` on all twelve operations | p4, p5 | `admin/tests/spec_003c_releases/` access tests; `spec_003c_readings::scenario_1_reading_routes_need_a_token`; 401 sweep in `spec_002b_integration/surface.rs` |
| 2 | `admin` token: 403 on publish, rollback, list, trace | p4, p5 | `spec_003c_releases` access tests; `spec_003c_readings::scenario_2_admin_gets_403_and_nothing_is_audited` |
| 3 | `user` token: 403 | p4, p5 | `spec_003c_releases` access tests; `spec_003c_readings::scenario_3_user_gets_403` |
| 4 | 1.5 MB release becomes a draft at revision 1 | p4, p3 | `spec_003c_releases::scenario_4_*`; `d1_knowledge::a_one_and_a_half_megabyte_release_uploads_and_downloads_identically` |
| 5 | 2,097,153 bytes is `413`, no release | p4 | `spec_003c_releases::scenario_5_*` |
| 6 | 70 KB on another admin write route is `413` | p4 | `spec_003c_releases::scenario_6_*` |
| 7 | Invalid score names record and field, nothing stored | p4, p3 | `spec_003c_releases::scenario_7_*`; `d1_knowledge::an_invalid_score_names_the_record_and_field_and_writes_nothing` |
| 8 | Release ID differs from the target | p4, p3 | `spec_003c_releases::scenario_8_*`; `d1_knowledge::a_body_for_another_release_id_is_rejected` |
| 9 | Re-upload keeps evidence of unchanged fields | p3, p1 | `d1_knowledge::replacing_a_draft_keeps_evidence_of_unchanged_fields_only`; `knowledge-store/tests/upload.rs` |
| 10 | Second tab with a stale revision gets a conflict | p4, p3 | `spec_003c_releases::scenario_10_*`; `d1_knowledge::a_second_tab_with_a_stale_revision_gets_the_current_revision` |
| 11 | New draft copies source evidence for identical fields | p4, p3 | `spec_003c_releases::scenario_11_*`; `d1_knowledge::a_new_draft_carries_source_evidence_for_identical_fields_only`; `a_draft_from_a_published_source_carries_evidence_of_identical_fields_only` |
| 12 | Unknown source is rejected | p4, p3 | `spec_003c_releases::scenario_12_*`; `d1_knowledge::an_unknown_source_is_rejected_and_nothing_changes` |
| 13 | Upload to `in_review` or `published` is rejected | p4, p3 | `spec_003c_releases::scenario_13_*`; `d1_knowledge::upload_to_a_release_under_review_is_rejected` |
| 14 | Submit then reopen | p4, p3 | `spec_003c_releases::scenario_14_*`; `d1_knowledge::submit_and_reopen_each_increment_the_revision_and_audit_once` |
| 15 | Category confirmation records exactly its items | p4, p3, p1 | `spec_003c_releases::scenario_15_*`; `d1_knowledge::confirming_the_love_group_records_exactly_its_fields_with_provenance`; `engine-a/tests/confirm_groups.rs` |
| 16 | Confirmation naming an old revision is rejected | p4, p3 | `spec_003c_releases::scenario_16_*`; `d1_knowledge::rejected_confirmations_record_no_evidence` |
| 17 | Confirmation of a draft is rejected | p4, p3 | `spec_003c_releases::scenario_17_*`; `d1_knowledge::rejected_confirmations_record_no_evidence` |
| 18 | `rules` group confirms only the three rules | p4, p3, p1 | `spec_003c_releases::scenario_18_*`; `d1_knowledge::confirming_the_rules_group_touches_only_the_three_rules` |
| 19 | 129-byte review reference is rejected | p4, p1 | `spec_003c_releases::scenario_19_*`; `knowledge-store/tests/review.rs` |
| 20 | Draft deletion removes content and evidence | p4, p3 | `spec_003c_releases::scenario_20_*`; `d1_knowledge::deleting_a_draft_removes_content_and_evidence_and_audits_once` |
| 21 | Deleting `in_review` or published is rejected | p4, p3 | `spec_003c_releases::scenario_21_*`; `d1_knowledge::delete_rejects_review_state_stale_revision_and_missing_release` |
| 22 | One unconfirmed base score is reported and blocks publication | p4, p3, p1 | `spec_003c_releases::scenario_22_*`; `d1_knowledge::one_unconfirmed_base_row_blocks_publication_with_the_same_report`; `engine-a/tests/readiness_report.rs` |
| 23 | Publish switches to the next generation; a started reading keeps its release | p4, p3 | `spec_003c_releases::scenario_23_*`; `d1_knowledge::publishing_over_an_active_release_switches_and_keeps_the_old_one_readable`; the pinned fourth card is SPEC-003b `client` test `expansion_uses_pinned_release_and_preserves_stored_baseline_text` |
| 24 | First publication becomes generation 1 | p4, p3 | `spec_003c_releases::scenario_24_*`; `d1_knowledge::first_publication_becomes_active_at_generation_one` |
| 25 | Second owner tab is rejected, first publish stays | p4, p3 | `spec_003c_releases::scenario_25_*`; `d1_knowledge::the_second_owner_tab_is_rejected_with_the_new_active_release` |
| 26 | Rollback to a published release | p4, p3 | `spec_003c_releases::scenario_26_*`; `d1_knowledge::rollback_reactivates_an_earlier_published_release` |
| 27 | Rollback to a draft is rejected | p4, p3 | `spec_003c_releases::scenario_27_*`; `d1_knowledge::rollback_rejects_an_unpublished_target_and_a_stale_view` |
| 28 | Publish switch fails before commit | p3 | `d1_knowledge::a_failed_switch_leaves_the_previous_release_active_and_r_in_review`; memory `a_simulated_outage_fails_one_write_and_changes_nothing` |
| 29 | A published release cannot be edited or deleted | p4, p3 | `spec_003c_releases::scenario_29_*`; `d1_knowledge::a_published_release_cannot_be_edited_reviewed_or_deleted` |
| 30 | Pages of 50, 50, 20 | p5 | `scenario_30_pages_of_50_50_20_newest_first`; `scenario_30_pages_of_50_50_20_newest_first_on_d1` |
| 31 | `needs_owner` filter | p5 | `scenario_31_needs_owner_filter_returns_exactly_those_readings`; `scenario_31_needs_owner_filter_on_d1_survives_long_and_malformed_parts` |
| 32 | Seven list fields only | p5 | `scenario_32_list_entry_holds_only_the_seven_fields` |
| 33 | Tampered cursor rejected | p5 | `scenario_33_tampered_or_foreign_cursor_is_rejected`; `knowledge::cursor::tests::scenario_33_tampered_cursor_is_rejected` |
| 34 | Trace with both stages and one audit event | p5 | `scenario_34_trace_returns_both_stages_and_one_audit_event`; `scenario_34_trace_on_d1_returns_both_stages_and_one_audit_row` |
| 35 | Question marker never leaves the store | p5 | `scenario_35_responses_hold_no_session_secret_or_question`; `scenario_35_session_secrets_never_leave_d1` |
| 36 | Same 404 for missing, expired, deleted | p5 | `scenario_36_missing_expired_deleted_and_malformed_ids_are_the_same_404`; `scenario_36_missing_expired_and_deleted_readings_are_none_without_audit` |
| 37 | Listing writes no audit | p5 | `scenario_37_listing_writes_no_audit_event`; `scenario_37_listing_on_d1_writes_no_audit_row` |
| 38 | One audit event per committed write | p3, p1 | `d1_knowledge::each_of_the_seven_writes_commits_exactly_one_audit_event_without_content` |
| 39 | Failed write leaves nothing | p3, p1 | `d1_knowledge::a_failed_audit_insert_leaves_no_trace_of_any_write` |
| 40 | Merged contract, twelve operations, new minor version | p5 | `spec_002b_integration::surface::route_table_matches_contract_v0_4_0`, `scenario_40_route_table_has_12_spec_003c_operations`; YAML check in plan p5 task 06 |
| 41 | `knowledge-local` local D1 only | p5 | `docs/knowledges/features/local-release-preview.md` first paragraph |
| 42 | Runbook measurement gate and Workers Paid decision | p5 | `docs/deployment.md` "Knowledge release admin: upload measurement gate" |
```

## 7. Check

```bash
cd backend
grep -n "local D1 state directory on this machine" docs/knowledges/features/local-release-preview.md
grep -n "upload measurement gate\|Workers Paid" docs/deployment.md
grep -n "reading_records.rs" docs/architectures/reading-session-store.md
grep -c "SPEC-003c-p5-owner-trace-contract" docs/knowledges/code-standards.md
grep -c "^| [0-9]" docs/knowledges/features/owner-reading-trace.md
grep -n "—" docs/knowledges/features/owner-reading-trace.md docs/knowledges/features/local-release-preview.md || echo "no em dash"
git diff --stat -- HANDOFF.md TODO.md
```

Expected: each grep finds its line; code standards count `5`; traceability rows `42`; `no em dash`; no diff for `HANDOFF.md` or `TODO.md`.
