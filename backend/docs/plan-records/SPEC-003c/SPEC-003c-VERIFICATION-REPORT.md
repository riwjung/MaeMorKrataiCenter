# SPEC-003c Verification Report

- **Spec**: [SPEC-003c Knowledge Release Admin API and Owner Trace Access](../../specs/SPEC-003c-knowledge-admin-api.md)
- **Verified**: 2026-12-13, role `.gb-sdlc/agents/verifier.md`, workspace `backend/` at HEAD `4acb6b0` plus the uncommitted SPEC-003c work (156 changed paths, unchanged by this run)
- **Plans verified**: p1 to p5 (34 tasks, all ticked, including the p2 deviation fix 03b)
- **Verdict**: **PASS**
- **Blocking issues**: none
- **Scope limits kept**: no `--remote`, no `[CLOUD]` target, no deploy, no real inference, no commit or push, `knowledge-prep` untouched, no secret printed, `cargo fmt` only with `--check`, no plan folder moved, `HANDOFF.md`, `TODO.md` and the spec status not edited.

## 1. Command results

All with `CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=4`, logs in `/private/tmp/claude-501/s/375524798141/scratchpad/`.

| Command | rc | Result |
| :--- | :---: | :--- |
| `cargo test --workspace --locked` | 0 | 618 passed, 0 failed, 160 ignored (57 test binaries and doc-test groups). Re-run at the end after the mutation probes: identical. |
| `cargo fmt --all --check` | 0 | clean (run again at the end, clean) |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | clean |
| `cargo clippy --workspace --exclude create-user --target wasm32-unknown-unknown --locked -- -D warnings` | 101 | Fails only on `knowledge-local` (10 errors: `std::os::unix`, `libc::flock`, `OpenOptionsExt::mode`; it is a host-only tool). Nothing else failed. |
| same, with the exclusions `make check` and CI use (`--exclude create-user --exclude seed-build --exclude d1-local --exclude knowledge-local`) | 0 | clean |
| `make check` | 0 | wasm32 `cargo check` of both Workers and the shared crates passes |
| `make test-d1` (local D1 only) | 0 | 159 passed, 0 failed, about 29 minutes serial. Breakdown: seed-build `d1` 10, client `d1_master_data_sql` 1, admin `d1_write` 65, `knowledge-local` lib 7 and `d1` 10, admin `d1_knowledge` 39, admin `d1_readings` 9, client `d1_readings_store` 17, client `d1_readings_admission` 1. |
| `make smoke-admin-local` | 0 | 436 `ok` lines, 0 `FAIL`, "all checks passed", local D1 restored to the seeded baseline, no Worker left running. |
| ad hoc owner and reading exercise (section 6) | 0 | 93 checks passed, 0 failed, local D1 restored (users 1, audit rows 5, releases 0, readings 0, same as before). |

### 160 ignored versus 159 run by `make test-d1`

`cargo test --workspace` lists 160 ignored tests (39 + 9 + 65 in admin, 17 + 1 + 1 + 1 in client, 7 + 10 in `knowledge-local`, 10 in seed-build). `make test-d1` runs 159. The uncovered one is `host::tests::owner_install_is_guarded_and_reopens_the_same_local_policy` in the `reading-policy-local` bin of `backend-client` (`client/src/bin/reading_policy_local/tests.rs:36`, SPEC-003b). No `test-d1` prerequisite runs it; `docs/knowledges/features/reading-intake.md` tells the operator to run it by hand. It is expected and is not a SPEC-003c gap. I ran it by hand: `cargo test -p backend-client --locked --bin reading-policy-local -- --ignored` gave rc=0, 1 passed (10.9 s, isolated local D1). A Makefile gap is logged as suggestion S4.

## 2. Acceptance scenarios (42)

Test location shorthand: **RL** = `admin/tests/spec_003c_releases/` (HTTP on the memory adapters), **RD** = `admin/tests/spec_003c_readings.rs` (HTTP on memory adapters), **DK** = `admin/tests/d1_knowledge/` (the production `SqlKnowledgeStore` on real local D1), **DR** = `admin/tests/d1_readings.rs` (reading SQL on real local D1). Every test name in the traceability table of `docs/knowledges/features/owner-reading-trace.md` exists; I read the assertions of each. All listed tests pass (workspace run for RL and RD, `make test-d1` for DK and DR).

| # | Scenario | Test(s) and what they assert | Result |
| ---: | :--- | :--- | :--- |
| 1 | No token: 401 and `no-store` on all twelve | RL `access::scenario_1_every_release_operation_without_a_token_is_401_no_store` (10 operations, status, code, `no-store`, no `details`, nothing created); RD `scenario_1_reading_routes_need_a_token` (2 operations) | PASS |
| 2 | `admin` on publish, rollback, list, trace: 403, nothing changes | RL `scenario_2_admin_token_on_publish_and_rollback_is_403_and_changes_nothing` (list identical before and after, still `in_review`, active unchanged); RD `scenario_2_admin_gets_403_and_nothing_is_audited` | PASS |
| 3 | `user` token: 403 | RL `scenario_3_user_token_on_every_release_operation_is_403`; RD `scenario_3_user_gets_403` | PASS |
| 4 | 1.5 MB draft at revision 1, download equivalent | RL `upload::scenario_4_*` (1,572,864 bytes, 201, `{draft, revision 1}`, canonical JSON of download equals upload); DK `a_one_and_a_half_megabyte_release_uploads_and_downloads_identically`; smoke `PUT 1.5 MB` on wrangler | PASS (note: the 1.5 MB body is a valid release padded with whitespace; DK uses real content) |
| 5 | 2,097,153 bytes: 413, no row | RL `surface::scenario_5_*` (413 `PAYLOAD_TOO_LARGE`, list empty, release 404) plus `upload_of_exactly_2097152_bytes_is_accepted`; smoke curl 413 | PASS |
| 6 | 70 KB on another write route: 413 | RL `scenario_6_seventy_kilobyte_bodies_on_other_admin_write_routes_are_413` (5 release routes, one master-data POST, one PUT; release state untouched) | PASS |
| 7 | Invalid score names record and field | RL `scenario_7_*` (400, `details.diagnostics[0]` field `score`, record contains `base_rows/0`, no release row); DK `an_invalid_score_names_the_record_and_field_and_writes_nothing` (all tables identical, 0 chunks) | PASS |
| 8 | Body ID differs from target | RL `scenario_8_*`; DK `a_body_for_another_release_id_is_rejected` (tables unchanged) | PASS |
| 9 | Draft at revision 3, A and B confirmed, only B changed: revision 4, A keeps evidence, B none | DK `replacing_a_draft_keeps_evidence_of_unchanged_fields_only` (kept rows equal exactly `[A]`, revision 4, content replaced); `knowledge-store/tests/upload.rs` | PASS (no HTTP-level test; the route forwards the body and revision unchanged) |
| 10 | Second tab with stale revision: conflict with current revision | RL `scenario_10_*` (409 `CONFLICT`, `details.current_revision` 2, stored revision still 2); DK `a_second_tab_with_a_stale_revision_gets_the_current_revision` (`StaleRevision{4}`, tables unchanged) | PASS |
| 11 | New draft from source copies identical fields' evidence with original actor, time, ref | DK `a_new_draft_carries_source_evidence_for_identical_fields_only` and `a_draft_from_a_published_source_carries_evidence_of_identical_fields_only` (carried rows equal source rows minus the changed field; actor and ref unchanged); RL `scenario_11_*` asserts only the 201 | PASS |
| 12 | Unknown source rejected | RL `scenario_12_*` (400, list empty); DK `an_unknown_source_is_rejected_and_nothing_changes` | PASS |
| 13 | Upload to `in_review` or `published` rejected | RL `scenario_13_*` (409, `details.state` `in_review`, unchanged) and `scenario_29_*` (published); DK `upload_to_a_release_under_review_is_rejected` | PASS |
| 14 | Submit n gives n+1, reopen gives n+2 | RL `scenario_14_*` (exact bodies, states and revisions); DK `submit_and_reopen_each_increment_the_revision_and_audit_once` | PASS |
| 15 | Confirm `love` with "session-3": evidence for exactly the `love` items naming admin, time, ref | RL `scenario_15_*` (count equals the drop in `unconfirmed`, ref not echoed); DK `confirming_the_love_group_records_exactly_its_fields_with_provenance`; `engine-a/tests/confirm_groups.rs`; ad hoc run confirmed actor and review ref in D1 rows through the Worker | PASS |
| 16 | Confirmation naming a stale revision: rejected, current revision, no evidence | RL `scenario_16_*` (409, `current_revision` 5, readiness identical); DK `rejected_confirmations_record_no_evidence`; ad hoc run (409, current revision 2, 0 evidence rows) | PASS |
| 17 | Confirmation of a draft rejected | RL `scenario_17_*` (409, `details.state` `draft`); DK `rejected_confirmations_record_no_evidence` | PASS |
| 18 | `rules` group: only four-card weights, turn weights, bounds | RL `scenario_18_*` (confirmed = 3); DK `confirming_the_rules_group_touches_only_the_three_rules`; ad hoc run (exactly 3 evidence rows on D1 via the Worker) | PASS |
| 19 | 129-byte review reference rejected | RL `scenario_19_*` (129 gives 400, 128 gives 200, no evidence after rejection); `knowledge::dto` unit test `scenario_19_review_ref_is_1_to_128_bytes_without_control_characters` (also empty and multibyte); `knowledge-store/tests/review.rs`; smoke curl | PASS |
| 20 | Delete draft at revision n: release, chunks, evidence gone | RL `scenario_20_*` (204, 404 after, list empty); DK `deleting_a_draft_removes_content_and_evidence_and_audits_once`; ad hoc run (evidence rows 0 after delete) | PASS |
| 21 | Delete `in_review` or published rejected | RL `scenario_21_*` (409, still readable) and `scenario_29_*`; DK `delete_rejects_review_state_stale_revision_and_missing_release` | PASS |
| 22 | 311 of 312 confirmed: report lists the row, publish rejected, active unchanged | RL `scenario_22_*` (78-card, 312-row fixture; `unconfirmed` 1, issue `base_rows/the-fool/work`/`score`; owner publish 409 `RELEASE_NOT_READY` with the same report; active and state unchanged); DK `one_unconfirmed_base_row_blocks_publication_with_the_same_report`; `engine-a/tests/readiness_report.rs` | PASS |
| 23 | Publish R naming revision and A at g: R published, active g+1, started reading keeps A | RL `scenario_23_*` (active `rel-b` generation 2, both published); DK `publishing_over_an_active_release_switches_and_keeps_the_old_one_readable`; pin: `client` `expansion_uses_pinned_release_and_preserves_stored_baseline_text` (active "b", pinned "a" used for the fourth card) | PASS (pin proven by the SPEC-003b test, not in the admin crate) |
| 24 | No active release: first publish gives generation 1 | RL `scenario_24_*`; DK `first_publication_becomes_active_at_generation_one` | PASS |
| 25 | Two owner tabs: second rejected, first stays | RL `scenario_25_*` (409, `details` `{current_revision, active: rel-r at 2}`, `rel-q` still `in_review`); DK `the_second_owner_tab_is_rejected_with_the_new_active_release` | PASS |
| 26 | Rollback to A naming B: A active, pinned readings unchanged | RL `scenario_26_*` (active `rel-a` generation 3); DK `rollback_reactivates_an_earlier_published_release` | PASS (the "pinned readings unchanged" half holds by construction, rollback writes only `knowledge_active`; no admin-level assertion, see S7) |
| 27 | Rollback to a draft rejected | RL `scenario_27_*` (409, active unchanged, unknown ID 404); DK `rollback_rejects_an_unpublished_target_and_a_stale_view`; ad hoc run on the Worker (409, generation still 0) | PASS |
| 28 | Failed atomic switch: previous release serves, R still `in_review` | DK `a_failed_switch_leaves_the_previous_release_active_and_r_in_review`; DK `a_failed_audit_insert_leaves_no_trace_of_any_write` (forced trigger failure on publish and rollback, tables identical); memory `a_simulated_outage_fails_one_write_and_changes_nothing` | PASS |
| 29 | Published release immutable | RL `scenario_29_*` (upload, delete, submit, reopen all 409, content byte-identical); DK `a_published_release_cannot_be_edited_reviewed_or_deleted`; no edit or delete route exists for published content (route table) | PASS |
| 30 | 120 readings: pages 50, 50, 20, cursor on the first two | RD `scenario_30_pages_of_50_50_20_newest_first` (sizes, cursor flags, exact newest-first order); DR `scenario_30_pages_of_50_50_20_newest_first_on_d1`; ad hoc run (56 readings: 50 then 6, no overlap, expired excluded) | PASS |
| 31 | `needs_owner` filter returns exactly those | RD `scenario_31_*` (2 of 32, newest first, no cursor, `needs_owner=false` returns all); DR `scenario_31_needs_owner_filter_on_d1_survives_long_and_malformed_parts`; ad hoc run (3 of 56, including one flagged only in stage 2) | PASS |
| 32 | List entry has only the seven fields | RD `scenario_32_*` (exact JSON equality); DR; ad hoc run (sorted key list equals the seven) | PASS |
| 33 | Tampered cursor rejected | `knowledge::cursor::tests::scenario_33_tampered_cursor_is_rejected` and `cursor_is_bound_to_filter_and_key` (both fail when the HMAC check is removed, see below); RD `scenario_33_tampered_or_foreign_cursor_is_rejected` (400 `VALIDATION_FAILED`; but see S1); ad hoc run (tampered, foreign-filter and garbage cursors all 400, cursor not echoed) | PASS (HTTP test is weaker than it looks, S1) |
| 34 | Both stage traces and one audit event, no trace content | RD `scenario_34_*` (2 stages with exact stored traces; audit row event, actor, target, metadata equal `{"reading_id":...}`, time); DR `scenario_34_trace_on_d1_returns_both_stages_and_one_audit_row`; ad hoc run on the Worker (stage count, scores, one new audit row, metadata exactly the reading ID) | PASS |
| 35 | Marker absent from list, trace and audit | DR `scenario_35_session_secrets_never_leave_d1` (marker planted in intake ID and verifier, searched in list rows, trace rows, response and every audit row); RD `scenario_35_*` (keyword check only); ad hoc run (marker absent from both responses and all audit rows). The raw typed question is never stored (D39, SPEC-003b), so the marker travels in the credential fields. | PASS |
| 36 | Never existed, expired, customer-deleted: same 404 | RD `scenario_36_*` (four IDs, identical bodies apart from `request_id`, no audit); DR `scenario_36_*`; ad hoc run (unknown, expired, malformed give byte-identical bodies, no audit row) | PASS |
| 37 | Listing writes no audit | RD `scenario_37_*`; DR `scenario_37_*`; ad hoc run (audit count unchanged across list, filtered list, 400s) | PASS |
| 38 | Exactly one audit event per write, no content | DK `each_of_the_seven_writes_commits_exactly_one_audit_event_without_content` (event, actor, release, revision, keys limited to `release_id` and `revision`); smoke audit check; ad hoc run (event types upload, submit, confirm, reopen, delete; no `four_weights` or review ref in metadata) | PASS |
| 39 | Failed write leaves nothing | DK `a_failed_audit_insert_leaves_no_trace_of_any_write` (all eight write kinds with an abort trigger on `audit_events`, every table identical afterwards); DK `spike::failed_guard_rolls_back_the_whole_batch_and_is_a_rejection`, `a_failing_last_statement_leaves_no_chunk_of_the_batch` | PASS |
| 40 | Merged contract: twelve operations, valid refs, new minor | `spec_002b_integration::surface::route_table_matches_contract_v0_4_0` (route table equals YAML paths and methods, version 0.4.0) and `scenario_40_route_table_has_12_spec_003c_operations`. I also parsed the YAML: 12 operations, unique `operationId`s, every internal `$ref` (427 total, only the pre-existing `../client/openapi.yaml#` cross-file refs are external) resolves. | PASS (the `$ref` check was manual, S6) |
| 41 | Operator doc states `knowledge-local` is local D1 only | `docs/knowledges/features/local-release-preview.md` line 3 states it and points to the admin API | PASS |
| 42 | Runbook states the 2 MB measurement gate and Workers Paid decision | `docs/deployment.md` section "Knowledge release admin: upload measurement gate" (lines 140 to 148): both measurements, representative 2 MB body, owner decides on Workers Paid | PASS |

**Mutation probes** (temporary, restored and byte-compared with `shasum` afterwards, workspace file list unchanged at 156):
- `body_cap` forced to return the 64 KB cap for the upload route: 19 of 44 tests in `spec_003c_releases` fail (scenarios 4, 7, 15 to 19, 22 to 27, 29, the exact-cap test and more). The cap tests are not vacuous.
- `mac.verify_slice(tag)` removed from `decode_cursor`: the two `cursor` unit tests fail, but the HTTP test `scenario_33_tampered_or_foreign_cursor_is_rejected` still passes (it flips the first character, which changes the version byte, not the tag). Logged as S1.

## 3. EARS requirements

| Requirement group | Honoured by | Result |
| :--- | :--- | :--- |
| Twelve operations, roles (admin/owner for ten, owner for publish, rollback, list, trace) | `release_routes.rs` (`RequireAdmin` on eight handlers, `RequireOwner` on publish and rollback), `reading_routes.rs` (`RequireOwner`); the extractor is the first handler argument everywhere, so 401 and 403 precede path, query and body checks | PASS |
| 401 without token, 403 for insufficient role and nothing changes | access tests above; `middleware/auth.rs` also rejects inactive accounts | PASS |
| `no-store` on every response, admin envelope, CORS and CSRF | handlers never set `Cache-Control`; the security middleware forces `no-store`; `assert_error` checks it on every error test; CORS and the Origin rule for state-changing methods unchanged (D16 methods already present); preflight and 405 tests in `surface.rs` | PASS |
| Upload cap 2,097,152 bytes on the upload route only, 413 before parsing | `body_cap` matches `PUT` plus one non-empty path segment after `/v1/admin/knowledge/releases/`; the Content-Length check and `to_bytes(.., cap)` run in the middleware before any handler | PASS |
| Whole-release validation before any write; ID mismatch; new draft at revision 1; source evidence copy; unknown source; replace keeps and drops evidence; stale revision; locked states | `knowledge-store` `validate_upload` and `plan_upload` (pure, before reads of stored rows), guards in one batch | PASS |
| Submit, reopen, confirmation (records, category group, `rules` group), stale revision, wrong state, unknown selection, empty or over-long reference, no private data, draft delete only | `knowledge-store/src/review.rs`, `dto.rs` (`ConfirmInput`, `deny_unknown_fields`, 1 to 128 bytes, no control characters; actor and time from the token and the clock, never the body) | PASS |
| Readiness report from the same check as publication | `publication_report` is called by `plan_publish`, `SqlKnowledgeStore::read_release` and the memory adapter | PASS |
| Publish with revision and active guard, not-ready report, atomic switch, rollback to any published release, never-published rejected, serving continuity, immutability | `knowledge-store/src/publish.rs` and `guard::switch` (active pointer and release row compared inside the guard statement of the same batch); no operation edits or deletes a published release | PASS |
| Release list, download with revision and state, 404 | `release_routes.rs`, DK `reads.rs` | PASS |
| Reading list (50, newest first, opaque cursor, seven fields, `needs_owner` filter) and trace view (selection, cards, stages, stored trace) | `reading_sql.rs`, `cursor.rs`, `reading_routes.rs` | PASS |
| One audit event per trace open, none for the list, uniform 404, no credential, verifier, intake ID or question | guarded audit insert in the same batch as the reads, every read anchored on that audit row; `intake_id` and `verifier` are never selected; malformed ID, unknown, expired and deleted all return `Reading not found.` | PASS |
| One audit event per write in the same atomic operation, none on failure | guard, changes, guard clear, audit last, one D1 batch | PASS |
| `knowledge-local` local only, documented | doc line, p2 regression suite (7 lib and 10 `d1` tests pass on local D1) | PASS |
| Contract merged under a new minor | `openapi.yaml` 0.4.0 | PASS |
| Runbook measurement gate | `docs/deployment.md` | PASS |

## 4. Decisions

| Decision | Honoured | Evidence |
| :--- | :---: | :--- |
| D52 whole-release upload, trace by ID plus list, backend only, groundwork | Yes | no per-row editing routes, no frontend work, no deployment; `knowledge.openapi.yaml` draft untouched as reference |
| D53 route-specific cap, re-upload replaces a draft with revision guard, named source, partial confirmation | Yes | `body_cap`; scenarios 9 to 13 and 15 to 19. The CPU measurement gate is documented and not run (needs owner authorization). |
| D54 2 MB cap, draft deletion by admin or owner, seven-field list, trace-read audit without content, list not audited | Yes | scenarios 5, 20, 21, 32, 34, 37 |
| D55 rollback to any published release with active guard, readiness for any state, 50 per page with cursor revealing nothing new, CLI local only, download in any state, admin/owner reads and owner-only readings | Yes | scenarios 22, 26, 27, 30, 33; cursor payload is version, filter flag, `started_at`, reading ID (all shown by the list) plus HMAC tag |
| D56 write audit, uniform 404 with no tombstone, draft-only deletion, complexity | Yes | scenarios 36, 38, 21; no reading tombstone in the migrations (grep) |
| D57 sign-off, deployment and real data need separate authorization | Yes | nothing deployed, only local D1 touched |
| D58 five plans, shared reading types in `engine-a`, confirmation groups, query parameters and `details` envelope, `RELEASE_NOT_READY` | Yes | `knowledge-store` crate, `engine-a/src/reading_records.rs`, `ConfirmGroup`, `?revision`/`?source` upload parameters, `details` in the envelope, `AppError::release_not_ready` |
| D12 error envelope and 405/404 rules | Yes | 405 with `Allow` and `no-store` tests |
| D16 admin CORS methods | Yes | `GET, POST, PUT, DELETE, OPTIONS` unchanged, preflight test |
| D23 owner-only publication, 78 cards and 312 rows complete, immutable published, one active, pinned readings | Yes | scenarios 2, 22 to 29 |
| D25 review lock, staff-recorded confirmation, changed items need new confirmation, identical copies keep evidence | Yes | scenarios 9, 11, 14, 15 |
| D28 atomic switch, stale owner request reports current active | Yes | scenarios 25, 28 |
| D29 whole-release validation and identity | Yes | scenarios 7, 8 |
| D34 confirmation follows reviewed content | Yes | scenarios 9, 16 |
| D39 no raw question, owner-only trace, 30-day retention, customer deletion | Yes | scenarios 35, 36; list and trace honour `expires_at` |
| D01 to D04 (axum on workers-rs, shared D1, JWT roles, public client baseline) | Yes | no change to the stack; new routes use the existing auth extractors and shared D1; client Worker has no new public route from SPEC-003c |
| p2 deviation 03b (evidence statements under D1's 100,000-byte statement limit) | Yes | `MAX_STATEMENT_BYTES` and `evidence_statements_fit_the_d1_statement_limit_when_rendered`; `knowledge-local` suite passes on local D1 |
| p4 deviations (boxed `details`, 413 retry in smoke) | Accepted | wire format unchanged; smoke retry only for a workerd connection-close artifact |

## 5. OWASP Top 10 (guardrail `security-owasp.md`)

No high or critical finding. No OWASP category fails.

| Category | Result | Findings |
| :--- | :---: | :--- |
| A01 Broken Access Control | PASS | Role extractor is the first argument of all twelve handlers, deny by default. Store ports carry no role check, so the route layer is the only gate (informational, matches the master-data pattern). Uniform `Reading not found.` 404 for unknown, expired, deleted and malformed IDs, with no audit row and an identical body (verified on the Worker). Trace reads cannot be attributed to a missing audit row: every read statement is anchored on the audit insert of the same batch. |
| A02 Cryptographic Failures | PASS | Cursor is HMAC-SHA256 over a 32-byte payload, key derived by HMAC from `KEY_ENCRYPTION_KEY` with a fixed label, tag compared in constant time (`verify_slice`) before the payload is used, version and filter flag checked, token length checked. No secret in source. Info: the cursor key reuses the KEK, so rotating it invalidates cursors (documented, P5-PS3). |
| A03 Injection | PASS | Every statement is a constant with bound parameters; no `format!` builds SQL text in the new code (grep checked; the only `format!` hits are in test code); release JSON and evidence travel as bound params through `json_each`; no `unwrap` or `expect` on request data outside tests. Low, informational: validator diagnostics return a schema path, and the shape check can include a submitted JSON key name in `record`. A probe with a 1.5 MB top-level key returned a 209-byte generic 400, so there is no amplification there. Nested paths were not probed and the response only reaches the authenticated uploader. |
| A04 Insecure Design | PASS with one Low | Guard statement plus `CHECK` makes revision, state, digest and active-pointer checks atomic with the change and the audit row; at most two attempts then a 409 busy; the re-read after a failed batch reports the specific rule error. **Low (L1)**: the security middleware buffers the whole body (up to 2 MiB on the upload route) before the auth extractor runs, so an unauthenticated caller gets a 413 or consumes buffering before a 401. Bounded by the cap and by Cloudflare's edge; see S2. |
| A05 Security Misconfiguration | PASS | `no-store`, `nosniff`, referrer policy on every response including 413 and 405; CORS allowlist unchanged; Origin check on state-changing methods; no new bindings, vars or dev credentials; `wrangler` pinned to 4.172.1 with `npm ci`. |
| A06 Vulnerable Components | PASS, not scanned | No new third-party crate in `admin`, `engine-a` or `knowledge-store` (only workspace path crates); `Cargo.lock` adds local crates, `subtle` and `tokio` (client, SPEC-003b) and a patch bump of `serde_json` 1.0.154 to 1.0.157. `cargo audit` and `cargo deny` are not installed, so no automated CVE scan ran (S9). |
| A07 Authentication Failures | PASS | No new auth path; routes reuse the JWT extractor with the DB-backed role and `is_active` check. Info: no per-user rate limit on the new routes (the existing limiter covers login). |
| A08 Software and Data Integrity | PASS | Whole-release validation before write; stored release verified by size and digest on read (`a_damaged_chunk_is_corrupt_and_never_served`); stage text verified by manifest bytes, part count and SHA-256 before decoding; typed decode of traces; signed cursor. |
| A09 Security Logging and Monitoring | PASS | One audit event per committed write with release ID and revision only (checked: no release content, no review reference, no `four_weights`); trace reads audited with reading ID only; error bodies are generic (`SERVICE_UNAVAILABLE`, `INTERNAL_ERROR` with `internal_detail` kept out of the body; a stored reading with inconsistent stage records returned a `code, message, request_id` envelope on the Worker). Accepted and documented: the trace audit row commits before decoding, so a corrupt reading is a 500 with an audit row. No audit retention job (out of scope). |
| A10 SSRF | PASS | The new code makes no outbound request (no fetch, no URL input). |

## 6. What was exercised locally

All against local D1 under `backend/admin/.wrangler/state`; nothing remote, nothing deployed. The state was snapshotted before each run and restored afterwards; the final state matched the original (users 1, audit rows 5, releases 0, readings 0) and no `wrangler`, `workerd`, `cargo` or `make` process was left.

1. `make smoke-admin-local` (unmodified script): migrate and seed, throwaway admin user with random password, real admin Worker via `wrangler dev` on 8789, then the client Worker on 8788. Release section: list, upload new draft (201), replace at revision 1 (200), stale revision (409 with `current_revision`), read with readiness, download, 2,097,153-byte PUT (413, `PAYLOAD_TOO_LARGE`, `no-store`, no row afterwards), 1.5 MB PUT (201), 70 KB submit (413), submit, 129-byte review reference (400), admin publish and rollback (403), delete of an `in_review` release (409), reopen, delete drafts (204), release list clean, then the audit-row check. 436 checks, 0 failures, state restored.
2. Ad hoc script (not committed, not part of the repo): `/private/tmp/claude-501/s/375524798141/scratchpad/adhoc/owner_readings.sh`, final run log `.../adhoc/run4.log`. It applied `make migrate-local`, created a throwaway owner and a throwaway admin (random password, never printed), ran the admin Worker on port 8791, seeded 56 unexpired and 1 expired synthetic readings plus a synthetic published release `rel-a` directly into local D1 (one reading carries a marker in its intake ID and verifier, one has a baseline and expansion that disagree), and exercised:
   - Access: no token 401 and admin role 403 on both reading routes (with `no-store`, and no audit row from the 403s).
   - List: 50 entries then a cursor page of 6 with no further cursor, no overlap, newest first, expired reading absent, exactly seven fields, 86-character cursor; `needs_owner=true` returned exactly the three flagged readings (one flagged only in stage 2); the unfiltered cursor on a filtered request, a first-character-tampered cursor, a garbage cursor, `page=2` and `needs_owner=yes` all returned 400 `VALIDATION_FAILED` without echoing the cursor; the list wrote no audit row.
   - Trace: opening a reading with two stages returned 200 with stages, scores and cards, added exactly one `knowledge.reading.trace_read` row whose actor is the owner, target the reading ID and metadata exactly `{"reading_id":...}`; the marker reading's trace and all audit rows held no marker; an inconsistent stored reading gave a generic 500 envelope with the (documented) audit row.
   - Uniform 404: unknown, expired and a malformed ID returned byte-identical bodies (apart from `request_id`), `no-store`, and wrote no audit row.
   - Owner-only release routes on the Worker runtime: admin publish 403; owner publish of an unready release 409 `RELEASE_NOT_READY` with the readiness counts; rollback to an unpublished release 409 with the active pointer unchanged; confirm of the `rules` group by an admin returned 200 with 3 confirmed and stored exactly 3 evidence rows naming the admin and the review reference (through the real D1 binding, where the evidence batch splitting matters); a stale-revision confirm returned 409 with the current revision and stored nothing; reopen and delete removed the evidence; audit rows for upload, submit, confirm, reopen and delete carried no release content.
   - Probe: a 1.5 MB unknown key in an upload gave a 209-byte generic 400.
3. Not exercised on the Worker runtime (documented gap, covered on local D1 through `SqlKnowledgeStore` and on the host through memory adapters): a successful publish and rollback of a complete 312-row release, because that needs a full synthetic release and an owner-capable smoke path (S3). Staging and production, the CPU measurement of a 2 MB upload and loading real reader data were not touched (they need owner authorization).

## 7. Blocking issues

None.

## 8. Non-blocking suggestions (written so each can become a TODO entry)

- **S1. Strengthen the HTTP cursor tamper test.** In `admin/tests/spec_003c_readings.rs::scenario_33_tampered_or_foreign_cursor_is_rejected`, flip a character inside the tag (the last characters) and one inside the `started_at` region, so the test fails if `verify_slice` is dropped. Why: removing the HMAC check kept this test green; only the two `cursor` unit tests failed. Severity Low (test strength).
- **S2. Reject unauthenticated oversized uploads before buffering.** Make the request-size middleware check for a bearer token (or move the 2 MiB read behind the auth extractor) so an anonymous caller cannot make the Worker buffer up to 2 MiB on `PUT /v1/admin/knowledge/releases/{id}`, and return 401 before 413. Severity Low (A04); weigh against the existing "413 before parsing" rule.
- **S3. Extend the smoke with an owner and the reading routes.** Add an owner user, a rules-only synthetic release with confirmation, owner 403 and 409 paths, seeded synthetic readings (list, cursor, `needs_owner`, trace, uniform 404, audit counts) and ideally a complete synthetic 312-row release for owner publish and rollback success on the Worker runtime. The ad hoc script at the scratchpad path above can be the starting point.
- **S4. Put the `reading-policy-local` ignored test under `make test-d1-reading`.** One line: `cargo test --locked -p backend-client --bin reading-policy-local -- --ignored`. It explains the 160 versus 159 count today.
- **S5. Update `.claude/skills/gb-verify/SKILL.md` and `HANDOFF.md` command lists.** The documented wasm32 clippy line (`--exclude create-user` only) fails on `knowledge-local`; use the CI set (`--exclude create-user --exclude seed-build --exclude d1-local --exclude knowledge-local`).
- **S6. Automate the OpenAPI internal-reference check.** `route_table_matches_contract_v0_4_0` compares paths and methods only. Add a test (or a script step) that resolves every internal `$ref` and rejects duplicate `operationId`s, so scenario 40's "valid internal references" is machine-checked.
- **S7. Add an admin-level pin assertion for rollback and publish.** A DK or memory test that creates a reading pinned to B, rolls back to A and asserts the reading row and its release are unchanged (scenarios 23 and 26), instead of relying on the SPEC-003b client test and construction.
- **S8. Bound diagnostics echo.** Cap the length of `record` and `field` in validator diagnostics returned in `details` (and test a nested unknown key), so an uploader cannot get large submitted key names reflected.
- **S9. Run a dependency CVE scan before staging.** Install `cargo audit` (or `cargo deny`) and run `npm audit` for `admin/package-lock.json`; record the result. None was available in this run.
- **S10. Per-user rate limit and audit retention.** Consider a rate limit on the release and reading routes and the audit retention job already noted as P5-PS1; consider a dedicated cursor key (P5-PS3).
- **S11. Shorten `make test-d1`.** It takes about 29 minutes serial (the 65-test `d1_write` suite alone is about 10 minutes); consider parallel databases per test or a quick subset target for CI feedback.
