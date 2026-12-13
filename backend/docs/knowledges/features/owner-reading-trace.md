# Owner reading list and trace view (SPEC-003c p5)

## Overview
The owner can list unexpired customer readings and open the calculation trace of one reading on the admin Worker. Both routes need role `owner`; `admin` and `user` get `403` and nothing is read or audited. The store reads the shared D1 tables from migration 0004 (`reading_sessions`, `reading_stage_parts`, `reading_traces`). The stored records are the types in `engine-a/src/reading_records.rs`, shared with the client Worker, so both Workers decode the same JSON.

## API

| Method and path | Success | Errors |
| :--- | :--- | :--- |
| `GET /v1/admin/readings?needs_owner=true&cursor=…` | `200 {"readings":[…], "next_cursor": "…"}` | `400 VALIDATION_FAILED`, `401`, `403`, `503` |
| `GET /v1/admin/readings/{id}` | `200` reading trace | `404 NOT_FOUND` "Reading not found.", `401`, `403`, `503` |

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
- `make test-d1-readings-admin` (`admin/tests/d1_readings.rs`, 9 ignored tests run with `--ignored`): the same statements on real local D1, one database per test (names like `admin_readings_*`), including the query plan check and the forced audit failure.
- Unit tests in `knowledge::reading_sql` and `knowledge::cursor`; `engine-a/tests/reading_records.rs` for the moved records.

## Operations
Rotating `KEY_ENCRYPTION_KEY` invalidates every outstanding list cursor; the owner starts again from page one. Trace-read audit rows are kept with all other audit rows; no retention job exists yet.

## Linked decisions
D39, D52, D54, D55, D56, D58. Spec: `docs/specs/SPEC-003c-knowledge-admin-api.md`. Release routes: `docs/knowledges/features/knowledge-release-admin-routes.md`.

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
