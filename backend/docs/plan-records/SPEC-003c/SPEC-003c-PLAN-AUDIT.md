# Plan Audit: SPEC-003c

- **Audited**: 2026-12-12
- **Plans covered**: [p1 release-store core](SPEC-003c-p1-release-store-core/00_OVERVIEW.md), [p2 knowledge-local re-point](SPEC-003c-p2-knowledge-local-repoint/00_OVERVIEW.md), [p3 admin release store](SPEC-003c-p3-admin-release-store/00_OVERVIEW.md), [p4 admin release routes](SPEC-003c-p4-admin-release-routes/00_OVERVIEW.md), [p5 owner trace and contract](SPEC-003c-p5-owner-trace-contract/00_OVERVIEW.md)
- **Verdict**: ALIGNED
- **Inputs**: [spec](../../specs/SPEC-003c-knowledge-admin-api.md) (APPROVED, `complex`, 42 scenarios), decisions D52 to D58, [estimate and Shared Contract](SPEC-003c-ESTIMATE.md), the five overviews (Interface Ledgers first, task files opened only to check or fix a mismatch), [code standards](../../knowledges/code-standards.md), `.gb-sdlc/config.yaml`, `.gb-sdlc/skills/deslop`
- **Size**: 5 plans, 33 tasks (8 + 4 + 8 + 6 + 7, each plan ends with its documentation task), all `sonnet` / `medium`, none `opus`
- **Not done**: nothing was compiled. The fixes edit plan text only. p1 and p5 report scratch compiles from planning; the p2 changes below were not built. Every executor still runs red, green, fmt and clippy.

## 1. Findings & Fixes Applied

| # | Type | Where | Problem | Fix applied |
| :--- | :--- | :--- | :--- | :--- |
| 1 | match | p2 02, 03, 00 | p2 asked for JSON-map decoders (`header_from_row`, `chunk_from_row`, `evidence_from_row`, `active_from_rows`). p1 declined (R1): decoders take `row_json` strings. | `bridge.rs` rewritten against `parse_header`, `parse_evidence`, `parse_active` and `ChunkReader`; each Wrangler row goes through `row["row_json"].as_str()`. `decode_release(&ReleaseId, &Header, &[Vec<u8>])` takes the header by reference. Ledger and section 3a of the p2 overview now record p1's answers. |
| 2 | match | p2 02, 03, 00, 04 | p1 changed p2's R4: audit is `Option<&AuditActor>`, not `&Audit`; `plan_publish(id, (header, snapshot, evidence), revision, current, expected, audit)`; `plan_rollback(target, header, current, expected, audit)`; `StaleActive { active, current_revision }`; `Confirmation`, `plan_transition`, `plan_confirm` live in `review`, publish and rollback in `publish`. | `local_audit(event, id, rev)` became `local_actor() -> AuditActor` (the planner builds the audit row, so the CLI names no event type). All planner calls pass `Some(&actor)`, `current` and the tuple. Imports and the `StaleActive` mapping fixed. `switched_active` from p1 replaces the CLI's own generation arithmetic. |
| 3 | match | p2 03, 04, 00 | p1 removed `evidence_generation` from every guard, so a confirmation between `prepare_publication` and `commit` no longer fails the batch. The existing CLI test `tests/d1/workflow.rs` (`ready.commit()` returns `StaleEvidence`) would break, and p2 promises `tests/d1` unchanged. | `StaleEvidence` stays a CLI-only check. `Publication::commit` re-reads pointer and header (`ensure_current`, old order: `StaleActive`, `StaleRevision` / `WrongState`, `StaleEvidence`) before running the batch, and the same re-read diagnoses a failed batch. `apply_release` drops the unreachable evidence branch. Docs task 04 updated. Candidate TODO-059 records the debt. |
| 4 | harness | p1 03, p2 02, p2 03 | Steps used `git diff -- Cargo.lock` and `git diff -- tools/knowledge-local/tests`. `Cargo.lock` already holds uncommitted work and `tools/knowledge-local/` is untracked, so neither diff proves anything. | Snapshot-and-`diff` steps (`/private/tmp/mmk-p*-lock-before`, `/private/tmp/mmk-p2-tests-before`). Expected diffs restated. |
| 5 | match | p3 05, 06 | Three tests built `StoreError::StaleActive(active)` (old tuple form). | Now `StaleActive { active, current_revision }` with the revision of the release being published or rolled back to (2 in all three tests). Task 05 intro states the rule. |
| 6 | match | p4 01, 04, 00 | p4 `http_error` and two scenario tests used the old tuple `StaleActive`, and `details` carried only `active`. | Arm maps `{"current_revision", "active"}` (Shared Contract 3.1 shape). Unit cases and the scenario 25 and rollback tests assert both keys. p4 O1 and R5 closed. |
| 7 | match | p4 01, 04, 00 | p4 expected `InvalidConfirmation` for an unknown record and a 400 in test `unknown_records_groups_and_empty_selections_are_400_...`. p1 returns `UnconfirmableField` for an unknown record or group, and the Shared Contract maps it to 409. | Unknown record asserts 409 `CONFLICT` (renamed test); unknown group, empty selection and forged member stay 400 from the DTO. Error messages corrected. A3 text corrected. |
| 8 | match | p4 00 | Preflight greps looked for `KnowledgeError` and the value types in `store.rs`. p3 defines them in `model.rs` and re-exports from `store.rs`. | Greps and R1 and R2 text point at `model.rs` and the re-export. Imports through `crate::knowledge::store::` stay valid. |
| 9 | match | p1 05, 06, 07, 00, 08; p5 00, 02 | p1 shipped `trace_read_stmt`, an unconditional insert that p5 does not use (p5 R2). p5 A5 asked for an event-string equality test, which did not exist. | `trace_read_stmt` and `ReadingMetadata` removed from p1 (the guarded insert is p5's). `EVENT_TRACE_READ` stays as a name. New p5 test `the_trace_event_name_is_the_shared_crate_constant` (7 `reading_sql` tests). Overviews and p1 docs task updated. |
| 10 | match | p1 08 | Docs said `knowledge-local` passes `None` for audit. p2 passes `Some`. | Text corrected (CLI `Some`, admin `Some`, memory adapter `None`). |
| 11 | standards | p4 01, 02, 03; p5 03; p3 04 | Task text appended `pub mod` lines at the end or "directly before" a neighbour. rustfmt keeps `mod` lists sorted (verified with a scratch `rustfmt --check`), so `cargo fmt --all --check` would fail. | Sorted anchors: `http_error` before `model`, `dto` before `http_error`, `release_routes` after `reading_model`, `cursor` first, `writes` after `support`. p5's `reading_sql` and `reading_routes` anchors were already sorted. Final list: `cursor, dto, http_error, model, reading_model, reading_routes, reading_sql, release_routes, rules, sql, sql_store, store, test_support`. |
| 12 | ownership | estimate 3.1, 3.3; p3 00 | Estimate said "p2 adds both `AppPorts` fields" and "`test-d1-knowledge-admin` (p2)". p3 task 06 and 02 do both. p3 overview said `Ports` and cited migration "0004". | Estimate corrected to p3 (and p5 for its Makefile line); p3 overview uses `AppPorts` and no migration note. Settles p3 A7. |
| 13 | match | p3 00 | Open question: delete audit has `"revision":null`. | Accepted: a deleted draft has no resulting revision. Task 07 asserts it, p3 docs state it. Other p3 open items moved to "settled" (CPU and batch limits belong to the runbook gate). |
| 14 | match | p5 00 | p5 O1 (trace-read audit commits before decode, so a corrupt reading is a 500 after the audit), O3 (list clock). | O1 accepted: every disclosure has an audit row and the feature doc already says so. O3 kept: `MemoryReadings` has its own clock, `list_readings` keeps p3's signature. |
| 15 | coverage | p5 07 | Traceability table named a directory for p3 and p1 owned scenarios. | One row per scenario with concrete test names (42 rows). Scenario 23's pinned fourth card points at SPEC-003b `expansion_uses_pinned_release_and_preserves_stored_baseline_text`. Check expects 42 rows. |
| 16 | standards | p3 00, p4 00, p5 00, p3 04 | Em dashes in task manifests (deslop rule 13). | Manifest lines use a colon. Em dashes inside code fixtures (`"{card} — {meaning}"`) and the `grep "—"` checks stay. |
| 17 | ordering | all overviews | `Status: IN_PROGRESS` after planning. | `READY`, with the global positions. |

Checked and found aligned (no edit): p3 follows p1's final signatures (`Option<&AuditActor>`, tuple and `current` in publish and rollback, `NeverPublished`, revision before state, no `StaleEvidence`); p3 and p4 agree on `KnowledgeError` and the port methods; p5 keeps p3's `reading_model` type names, `Default` on `ReadingPage` and both trait signatures; p4 O3 is closed because `guard::check` compares revision first and `check_active` runs before both on publish and rollback; `MissingSource` 400 and `NeverPublished` 409 are documented by p5 (A4); Makefile blocks do not collide; `Cargo.toml` and `Cargo.lock` have one writer per step; no `[CLOUD]` target, deployment, live inference or real data appears in any task; the Makefile gains only `test-d1-knowledge-admin` (p3) and `test-d1-readings-admin` (p5).

## 2. Global Execution Order

One fresh executor per task, read the plan overview first, run red, green, fmt and clippy in each task. Execution is sequential in this order. p2 and p3 depend only on p1 and could run in separate worktrees, but they both refresh `Cargo.lock` and p2 first gives the shared planners an early run against the real local D1 harness, so the audit orders p2 before p3.

| Pos | Plan | Task | Notes |
| ---: | :--- | :--- | :--- |
| 1 | p1 | `01_PUBLICATION_REPORT` | engine-a `PublicationReport` |
| 2 | p1 | `02_CONFIRMATION_GROUPS` | engine-a `ConfirmGroup`, `fields_of` |
| 3 | p1 | `03_CRATE_SCAFFOLD` | workspace `Cargo.toml` and `Cargo.lock` (first writer) |
| 4 | p1 | `04_RELEASE_READS` | |
| 5 | p1 | `05_GUARD_AUDIT_UPLOAD` | |
| 6 | p1 | `06_REVIEW_PLANNERS` | |
| 7 | p1 | `07_PUBLISH_ROLLBACK` | |
| 8 | p1 | `08_DOCUMENTATION` | appends `tech-stack.md`, `engine-a-release-storage.md`, `code-standards.md` |
| 9 | p2 | `01_CLI_PARITY` | pins today's CLI output (needs no p1 code) |
| 10 | p2 | `02_BRIDGE` | `knowledge-local` entry in `Cargo.lock` |
| 11 | p2 | `03_REPOINT_STORE` | removes `sha2` from `knowledge-local`; runs `make test-d1-knowledge` |
| 12 | p2 | `04_DOCUMENTATION` | appends `engine-a-release-storage.md`, `code-standards.md` (not `local-release-preview.md`) |
| 13 | p3 | `01_PORTS_AND_MODEL` | `admin/Cargo.toml` and `Cargo.lock` (`backend-admin` entry), `knowledge/mod.rs` created |
| 14 | p3 | `02_SQL_PORT_AND_D1_BINDING` | Makefile block `test-d1-knowledge-admin` |
| 15 | p3 | `03_SQL_STORE_READS` | |
| 16 | p3 | `04_SQL_STORE_WRITES` | |
| 17 | p3 | `05_SQL_STORE_ACTIVATION` | |
| 18 | p3 | `06_MEMORY_ADAPTERS_AND_WIRING` | `ports.rs`, `memory.rs`, `worker_env.rs` (both `AppPorts` fields) |
| 19 | p3 | `07_D1_ACCEPTANCE_AND_PARITY` | |
| 20 | p3 | `08_DOCUMENTATION` | |
| 21 | p4 | `01_ENVELOPE_CAP_ERRORS` | `error.rs`, `config.rs`, `security.rs`, `http_error.rs` |
| 22 | p4 | `02_REQUEST_RESPONSE_DTOS` | |
| 23 | p4 | `03_RELEASE_ROUTES` | `lib.rs` merge line (first of two) |
| 24 | p4 | `04_SCENARIO_TESTS` | |
| 25 | p4 | `05_LOCAL_SMOKE` | |
| 26 | p4 | `06_DOCUMENTATION` | |
| 27 | p5 | `01_READING_RECORDS_MOVE` | engine-a `lib.rs`, client store; no dependency on p3 or p4 |
| 28 | p5 | `02_READING_MODEL_AND_SQL` | replaces `reading_model.rs` contents |
| 29 | p5 | `03_LIST_CURSOR` | |
| 30 | p5 | `04_OWNER_ROUTES` | `lib.rs` merge line (after p4's); deletes `readings_stub.rs` |
| 31 | p5 | `05_D1_READINGS_TESTS` | Makefile block `test-d1-readings-admin` (after p3's) |
| 32 | p5 | `06_ADMIN_OPENAPI_0_4_0` | needs every p4 route |
| 33 | p5 | `07_DOCUMENTATION` | owns `local-release-preview.md`, `deployment.md` runbook gate |

Dependencies hold with no cycle. The only tasks that could move are p2 01 (any time before p2 02) and p5 01 (any time, it touches `engine-a/src/lib.rs` and the client only). Each red and green command is valid at its position: `--locked` runs come after the task that refreshes the lock; p3 and later `make` targets exist when called; p4 05 smoke needs p3's D1 adapter (position 17).

### Shared file ownership

| File | Writers in order |
| :--- | :--- |
| `Cargo.toml` (workspace) | p1 03 |
| `Cargo.lock` | p1 03, p2 02, p2 03, p3 01 (one refresh per task, each compared to a snapshot) |
| `admin/Cargo.toml` | p3 01 only (p5 02 edits it only if the line is missing, which it is not) |
| `admin/src/ports.rs`, `adapters/{memory,worker_env}.rs` | p3 06; p4 01 touches only the `AppConfig` literal line; p5 02 and 04 replace only the reading-wiring lines |
| `admin/src/lib.rs` | p3 01 (`pub mod knowledge;`), p4 03 (merge), p5 04 (merge after p4's) |
| `admin/src/knowledge/mod.rs` | p3 01, 02, 03; p4 01, 02, 03; p5 02, 03, 04, each at its sorted position |
| `admin/src/knowledge/reading_model.rs` | created by p3 01, replaced by p5 02 (names and trait signatures kept) |
| `admin/src/adapters/mod.rs` | p3 02, 06; p5 02 (`d1_readings`), 04 (`readings_stub` becomes `memory_readings`) |
| `engine-a/src/knowledge.rs` and submodules | p1 01, 02; `engine-a/src/lib.rs` p5 01 |
| `tools/knowledge-local/**` | p2 only |
| `Makefile` | p3 02, then p5 05 (recipe-less `test-d1` prerequisites) |
| `docs/architectures/engine-a-release-storage.md` | p1 08, p2 04 (append) |
| `docs/knowledges/code-standards.md` | p1 08, p2 04, p3 08, p4 06, p5 07 (append at the stated anchor) |
| `docs/architectures/tech-stack.md` | p1 08, p3 08 |
| `docs/architectures/admin-master-data.md` | p4 06, then p5 07 |
| `docs/knowledges/features/local-release-preview.md`, `docs/deployment.md` | p5 07 only |
| `../docs/api/admin/openapi.yaml`, `admin/tests/spec_002b_integration/surface.rs` | p5 06 only |

## 3. Acceptance Criteria Coverage

Scenario numbers follow the spec text in order (Access 1 to 3, Upload 4 to 13, Review and confirmation 14 to 21, Readiness 22 to 29, Reading 30 to 37, Audit and contract 38 to 42). p2's assumed numbering is correct. `d1_knowledge` is `admin/tests/d1_knowledge/`; `spec_003c_releases` is `admin/tests/spec_003c_releases/`.

| # | Criterion | Test (plan/task) |
| :--- | :--- | :--- |
| 1 | No token is 401 with `no-store` | p4 03 `scenario_1_every_release_operation_without_a_token_is_401_no_store`; p5 04 `scenario_1_reading_routes_need_a_token` |
| 2 | `admin` is 403 on publish, rollback, list, trace | p4 03 `scenario_2_admin_token_on_publish_and_rollback_is_403_and_changes_nothing`; p5 04 `scenario_2_admin_gets_403_and_nothing_is_audited` |
| 3 | `user` is 403 | p4 03 `scenario_3_user_token_on_every_release_operation_is_403`; p5 04 `scenario_3_user_gets_403` |
| 4 | 1.5 MB upload | p4 04 `scenario_4_*`; p3 07 `a_one_and_a_half_megabyte_release_uploads_and_downloads_identically` |
| 5 | 2,097,153 bytes is 413 | p4 03 `scenario_5_*`; p4 01 `body_cap` unit tests |
| 6 | 70 KB on another route is 413 | p4 03 `scenario_6_*` |
| 7 | Invalid score names record and field | p4 04 `scenario_7_*`; p3 04 `an_invalid_score_names_the_record_and_field_and_writes_nothing`; p1 05 `upload` tests |
| 8 | Release ID mismatch | p4 04 `scenario_8_*`; p3 04 `a_body_for_another_release_id_is_rejected` |
| 9 | Draft at revision 3, A kept, B dropped | p3 04 `replacing_a_draft_keeps_evidence_of_unchanged_fields_only`; p1 05 `upload` tests |
| 10 | Second tab, stale revision | p4 04 `scenario_10_*`; p3 04 `a_second_tab_with_a_stale_revision_gets_the_current_revision` |
| 11 | New draft copies source evidence | p4 04 `scenario_11_*`; p3 04 `a_new_draft_carries_source_evidence_for_identical_fields_only`; p3 07 `a_draft_from_a_published_source_carries_evidence_of_identical_fields_only` |
| 12 | Unknown source | p4 04 `scenario_12_*`; p3 04 `an_unknown_source_is_rejected_and_nothing_changes` |
| 13 | Upload to `in_review` or `published` | p4 04 `scenario_13_*`; p3 04 `upload_to_a_release_under_review_is_rejected` |
| 14 | Submit then reopen | p4 04 `scenario_14_*`; p3 04 `submit_and_reopen_each_increment_the_revision_and_audit_once` |
| 15 | Category confirmation (`love`) | p4 04 `scenario_15_*`; p3 04 `confirming_the_love_group_records_exactly_its_fields_with_provenance`; p1 02 `confirm_groups` |
| 16 | Stale-revision confirmation | p4 04 `scenario_16_*`; p3 04 `rejected_confirmations_record_no_evidence` |
| 17 | Confirmation of a draft | p4 04 `scenario_17_*`; p3 04 `rejected_confirmations_record_no_evidence` |
| 18 | `rules` group | p4 04 `scenario_18_*`; p3 04 `confirming_the_rules_group_touches_only_the_three_rules`; p1 02 `confirm_groups` |
| 19 | 129-byte review reference | p4 04 `scenario_19_*` (two tests); p4 02 DTO rules; p1 06 `review` tests |
| 20 | Draft deletion | p4 04 `scenario_20_*`; p3 04 `deleting_a_draft_removes_content_and_evidence_and_audits_once` |
| 21 | Delete `in_review` or published | p4 04 `scenario_21_*`; p3 04 `delete_rejects_review_state_stale_revision_and_missing_release` |
| 22 | 311 of 312 confirmed | p4 04 `scenario_22_*`; p3 05 `one_unconfirmed_base_row_blocks_publication_with_the_same_report`; p1 01 `readiness_report` |
| 23 | Publish to generation g+1, started reading keeps A | p4 04 `scenario_23_*`; p3 05 `publishing_over_an_active_release_switches_and_keeps_the_old_one_readable`; pin: SPEC-003b `expansion_uses_pinned_release_and_preserves_stored_baseline_text` |
| 24 | First publication, generation 1 | p4 04 `scenario_24_*`; p3 05 `first_publication_becomes_active_at_generation_one` |
| 25 | Two owner tabs | p4 04 `scenario_25_*`; p3 05 `the_second_owner_tab_is_rejected_with_the_new_active_release` |
| 26 | Rollback to a published release | p4 04 `scenario_26_*`; p3 05 `rollback_reactivates_an_earlier_published_release` |
| 27 | Rollback to a draft | p4 04 `scenario_27_*`; p3 05 `rollback_rejects_an_unpublished_target_and_a_stale_view` |
| 28 | Failed atomic switch | p3 05 `a_failed_switch_leaves_the_previous_release_active_and_r_in_review`; p3 06 memory `a_simulated_outage_fails_one_write_and_changes_nothing` |
| 29 | Published release is immutable | p4 04 `scenario_29_*`; p3 05 `a_published_release_cannot_be_edited_reviewed_or_deleted` |
| 30 | Pages of 50, 50, 20 | p5 04 `scenario_30_pages_of_50_50_20_newest_first`; p5 05 `scenario_30_*_on_d1` |
| 31 | `needs_owner` filter | p5 04 `scenario_31_needs_owner_filter_returns_exactly_those_readings`; p5 05 `scenario_31_*` |
| 32 | Seven list fields | p5 04 `scenario_32_list_entry_holds_only_the_seven_fields`; p5 02 `list_rows_must_have_exactly_the_seven_fields` |
| 33 | Tampered cursor | p5 04 `scenario_33_tampered_or_foreign_cursor_is_rejected`; p5 03 `scenario_33_tampered_cursor_is_rejected` |
| 34 | Both stage traces and one audit event | p5 04 `scenario_34_trace_returns_both_stages_and_one_audit_event`; p5 05 `scenario_34_*` |
| 35 | Marker never in response or audit | p5 04 `scenario_35_responses_hold_no_session_secret_or_question`; p5 05 `scenario_35_session_secrets_never_leave_d1` |
| 36 | Same 404 for missing, expired, deleted | p5 04 `scenario_36_missing_expired_deleted_and_malformed_ids_are_the_same_404`; p5 05 `scenario_36_*` |
| 37 | Listing writes no audit | p5 04 `scenario_37_listing_writes_no_audit_event`; p5 05 `scenario_37_*` |
| 38 | One audit event per write | p3 07 `each_of_the_seven_writes_commits_exactly_one_audit_event_without_content`; p2 03 `every_local_write_appends_one_audit_row_and_rejected_writes_append_none` (CLI) |
| 39 | Failed write leaves nothing | p3 07 `a_failed_audit_insert_leaves_no_trace_of_any_write`; p1 planner guard tests; p2 03 failed-batch tests |
| 40 | Merged contract, 12 operations, new minor | p5 06 `scenario_40_route_table_has_12_spec_003c_operations` and the 0.4.0 surface test |
| 41 | `knowledge-local` is local D1 only | p5 07 first paragraph of `local-release-preview.md` (grep check); p2 04 feature file |
| 42 | Runbook 2 MB measurement gate | p5 07 `docs/deployment.md` section "Knowledge release admin: upload measurement gate" (grep check) |

All 42 scenarios map to a concrete test or a grep-checked document.

### EARS requirement coverage

| Requirement group | Covered by |
| :--- | :--- |
| Twelve operations; roles; 401 and 403; `no-store`, error envelope, CORS, CSRF | p4 03 routes and access tests, p5 04 owner routes; CORS and CSRF come from the existing middleware stack and p4 03 `oversize_upload_from_an_allowed_origin_keeps_cors_and_security_headers` plus the 405 and `no-store` sweeps |
| Upload cap 2,097,152 bytes on the upload route only, 413 before parsing | p4 01 `body_cap`, p4 03 scenarios 5 and 6 and the boundary test |
| Whole-release validation before any write, invalid record and field, ID mismatch, new draft at revision 1, source evidence copy, unknown source, replace with evidence keep and drop, stale revision, wrong state | p1 05, p3 04, p4 04 (scenarios 4 to 13) |
| Submit, reopen, confirmation by record, category group or `rules` group (D58), stale revision, wrong state, unknown selection, 128-byte reference, no private data in evidence, draft delete | p1 02 and 06, p3 04, p4 02 and 04 (scenarios 14 to 21) |
| Readiness report from the publication check, publish with revision and active guard, not ready with report, stale revision or active with current values, rollback, never published, serving continuity, immutability | p1 01 and 07, p3 03 and 05, p4 04 (scenarios 22 to 29); `StaleActive.current_revision` and `details` per finding 6 |
| Release list, download, 404 | p3 03, p4 03 surface tests |
| Reading list (50 per page, cursor, `needs_owner`, seven fields), trace view, one audit event per trace read, none per list, uniform 404, no credential or typed question | p5 02 to 05 (scenarios 30 to 37) |
| One audit event per write in the same atomic batch, nothing partial on failure | p1 05 to 07 (guard first, audit last), p3 07 (scenarios 38 and 39) |
| `knowledge-local` stays local, documentation statement | p2 (regression only), p5 07 (scenario 41) |
| OpenAPI merge under a new minor version | p5 06 (0.4.0) |
| Runbook measurement gate and Workers Paid decision | p5 07 (scenario 42); no cloud run is planned |
| D58 confirmation groups and shared types | p1 02 (`ConfirmGroup`, `fields_of`, coverage test), p4 02 (`groups` body field), p5 06 (OpenAPI `groups` enum) |

## 4. Open Questions for the Human

None. Every question the planners raised was a technical choice that the spec, the decisions or the Shared Contract settle (findings 3, 7, 9, 13, 14). The cloud steps stay outside this spec: the 2 MB upload CPU and D1 write measurement and any Workers Paid decision need the owner's later authorization, as the runbook gate in p5 task 07 states.

## 5. Notes for executors

- `Cargo.lock` and `tools/knowledge-local/` carry uncommitted work. Use the snapshot steps; never `git checkout`, stash or clean.
- `tools/knowledge-local/` is untracked, so `git diff` shows nothing for it.
- p2 03 keeps `StaleEvidence` in the CLI only. If p1's executor reintroduces an evidence guard, the CLI pre-check becomes redundant but harmless.
- Planning-time scratch compiles were made by the p1 and p5 planners. The audit fixes (findings 1 to 11) were not compiled; a red or green failure in p2 02, p2 03, p4 01, p4 04 or p5 02 that traces to these edits is a plan defect to report, not an executor guess.
- Re-verification (2026-12-13): after the session was resumed, every plan file was grepped again. No occurrence of `header_from_row`, `chunk_from_row`, `evidence_from_row`, `active_from_rows` or a `local_audit` function remains. `StaleActive(` survives only as the CLI's own `StoreError::StaleActive(Active)` variant in p2 (documented in p2 00 R6), mapped from `SharedError::StaleActive { active, .. }`. `&Audit` appears only in p3's memory adapter and `audit_event`, where `Audit` is p1's type built with `Audit::new`, and in p1/p2 overviews as the declined form. `trace_read_stmt` appears only in notes that say it was removed. `StaleEvidence` exists only in p2. p2 03 uses `row_json` decoders through the bridge, `local_actor()` with `Some(&actor)`, `ensure_current` and the p1 planner signatures. All `mod` anchors are in rustfmt order. Verdict unchanged: ALIGNED.
- Execution deviation (2026-12-13, p2 task 03): local D1 rejected the rendered `confirm` batch with `statement too long: SQLITE_TOOBIG`; p1's `evidence_inserts` built literal statements of about 360 KB, over D1's 100,000-byte SQL statement limit. Fixed by the corrective task `docs/plan-records/SPEC-003c-p2-knowledge-local-repoint/03b_EVIDENCE_STATEMENT_SIZE.md` (runs at position 11b, before p2 `04_DOCUMENTATION`). The batch shape and every planner signature are unchanged, so p3 to p5 code is unaffected; the p3 overview wording about rows per statement was updated.
