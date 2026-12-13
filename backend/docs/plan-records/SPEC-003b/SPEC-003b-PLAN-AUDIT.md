# Plan Audit: SPEC-003b

- **Audited** 2026-12-11
- **Plans covered** [p1 Release and session store](../SPEC-003b-p1-release-session-store/00_OVERVIEW.md), [p2 Intake and quota](../SPEC-003b-p2-intake-policy-quota/00_OVERVIEW.md), [p3 Reading lifecycle](../SPEC-003b-p3-reading-lifecycle/00_OVERVIEW.md), [p4 Client API and verification](../SPEC-003b-p4-client-api-verification/00_OVERVIEW.md)
- **Verdict** `ALIGNED`
- **Inputs** [Approved specification](../../specs/SPEC-003b-customer-reading-api.md), [approved estimate and Shared Contract](SPEC-003b-ESTIMATE.md), task code blocks, [standards](../../knowledges/code-standards.md), [.gb-sdlc configuration](../../../.gb-sdlc/config.yaml)

## 1. Findings and fixes

| # | Type | Where | Finding | Fix |
| --- | --- | --- | --- | --- |
| 1 | Match | p1 04, p3 02 | A refreshed pending confirmation can reach the server again after the browser loses the refresh response. The stored generation then equals the active generation. | Permit idempotent refresh for the exact same release ID and digest after proof, policy, source and deadline checks. Cover the lost response at the store and service seams. |
| 2 | Match | p1 01/04/05, p3 03, p4 01/03 | D31 advice needs the selected baseline position through persistence and the response contract. | Carry the typed advice target through the stage and customer response. Match the OpenAPI schema and preserve the exact Engine A text. |
| 3 | Match | p1 04/05/06 | An approved release can generate a stage beyond the original inline JSON limit. | Validate the exact assembled result, save larger stage data within D1 physical row limits, and test preservation and atomic rollback. |
| 4 | Match | p2 05, p4 04 | The pinned Worker SDK's timer used a numeric handle where the loopback runtime supplied an object. The successful model-response path returned 500. | Preserve the opaque timer handle, cancel it on drop and exercise model success and deadline with the synthetic binding. |
| 5 | Coverage | p4 04 | The predefined-only fixture proved rejection of typed input. Its coverage ended before the typed lifecycle and saved-data privacy checks. | Add a synthetic successful typed intake, confirmation, retrieval and privacy checks and keep the predefined-only fallback run. |
| 6 | Coverage | p2 03/06 | Confidence boundary and safety tests covered parsing but left several no-authority conditions implicit. | Check both individual confidence failures, missing classification, corrected and stale sources, and no authority on model stops and revision outcomes. |
| 7 | Harness | p2 07 | The documentation task had no explicit before-and-after check. | Add an exact check for the two new documents and the learned rules heading. |
| 8 | Coverage | p3 03 | The release-status test exercised rollback and B's pinned expansion. The forward transition with a new selection from B remained uncovered. | Compare A and B option labels, draw with B's new status and expand the original A reading with its original selection, text and default advice target. |
| 9 | Match | p2 05, p4 04 | The pinned Rust AI wrapper's default serde conversion uses JavaScript Maps for nested JSON objects. Clef's request schema expects ordinary objects for questions and choice criteria. | Serialize the reviewed input as JSON and pass a parsed JavaScript object through the direct binding. The loopback mock asserts plain nested objects and the exact root and question keys. [Clef request schema](https://developers.cloudflare.com/workers-ai/models/clef/) |
| 10 | Coverage | p4 01/03/04 | The HTTP fixture covered part of the inaccessible-reading matrix. The OpenAPI needed the oversized-body responses and the required Turnstile header. | Exercise the same public 404 on all three saved operations, document 413 for intake and confirmation, and require the Turnstile header for intake. |
| 11 | Harness | p1 02, p2 06, p3 02 | A 16 MiB release previously needed 33 D1 calls per load. Two cold loads during a release race exceeded the Free-plan invocation limit. | Load at most 64 chunks per page. The maximum-size host fixture checks the nine-call path, and the local D1 release test covers a full page. [D1 limits](https://developers.cloudflare.com/d1/platform/limits/) |
| 12 | Harness | p4 04 | A fresh store instance proved D1 reload. The assembled Worker smoke exercised only its initial cold start. | Restart the local Worker on the same synthetic D1 state and require an identical saved response with the original ID and bearer. Verify privacy again before the expiry and scheduler checks. |
| 13 | Harness | p2 04, p4 04 | Independent local Wrangler CLI processes intermittently failed on the same SQLite file, including `SQLITE_BUSY` and a generic local runtime error. | Keep the CLI suite for deterministic SQL limits and UTC settlement. Race the last IP and model budget slots through one local Worker and verify the persisted admission counts. |

## 2. Global execution order

Remediation tasks 25–30 were appended on 2026-12-12. [p5 remediation audit](SPEC-003b-REMEDIATION-PLAN-AUDIT.md)

Run each step with one fresh executor. Read its manifest first and apply the harness, red, implementation, green and standards steps in order. p1 owns the reading store and migration 0004. p2 extends `readings.rs` and owns intake and migration 0005. p3 then edits `readings.rs` to add lifecycle. p4 edits the router built around p1's module and consumes p2 and p3 interfaces. The documentation tasks add their code-standard rules in plan order. Each code task specifies Sonnet at medium effort, and each documentation task specifies Haiku at low effort.

| Order | Plan | Task |
| --- | --- | --- |
| 1 | p1 | [01_DOMAIN_AND_MIGRATION](../SPEC-003b-p1-release-session-store/01_DOMAIN_AND_MIGRATION.md) |
| 2 | p1 | [02_PUBLISHED_RELEASE_READS](../SPEC-003b-p1-release-session-store/02_PUBLISHED_RELEASE_READS.md) |
| 3 | p1 | [03_POLICY_AUTHORITY](../SPEC-003b-p1-release-session-store/03_POLICY_AUTHORITY.md) |
| 4 | p1 | [04_SCREENING_AND_START](../SPEC-003b-p1-release-session-store/04_SCREENING_AND_START.md) |
| 5 | p1 | [05_RETRIEVAL_AND_EXPANSION](../SPEC-003b-p1-release-session-store/05_RETRIEVAL_AND_EXPANSION.md) |
| 6 | p1 | [06_DELETE_PURGE_AND_ATOMICITY](../SPEC-003b-p1-release-session-store/06_DELETE_PURGE_AND_ATOMICITY.md) |
| 7 | p1 | [07_DOCUMENTATION](../SPEC-003b-p1-release-session-store/07_DOCUMENTATION.md) |
| 8 | p2 | [01_POLICY_AND_LOCAL_ACTIVATION](../SPEC-003b-p2-intake-policy-quota/01_POLICY_AND_LOCAL_ACTIVATION.md) |
| 9 | p2 | [02_SOURCE_AND_OPTIONS](../SPEC-003b-p2-intake-policy-quota/02_SOURCE_AND_OPTIONS.md) |
| 10 | p2 | [03_SAFETY_AND_RECOMMENDATION](../SPEC-003b-p2-intake-policy-quota/03_SAFETY_AND_RECOMMENDATION.md) |
| 11 | p2 | [04_D1_ADMISSION](../SPEC-003b-p2-intake-policy-quota/04_D1_ADMISSION.md) |
| 12 | p2 | [05_TURNSTILE_AND_CLEF](../SPEC-003b-p2-intake-policy-quota/05_TURNSTILE_AND_CLEF.md) |
| 13 | p2 | [06_INTAKE_AND_SCREENING](../SPEC-003b-p2-intake-policy-quota/06_INTAKE_AND_SCREENING.md) |
| 14 | p2 | [07_DOCUMENTATION](../SPEC-003b-p2-intake-policy-quota/07_DOCUMENTATION.md) |
| 15 | p3 | [01_CONFIRMATION_INPUT](../SPEC-003b-p3-reading-lifecycle/01_CONFIRMATION_INPUT.md) |
| 16 | p3 | [02_START](../SPEC-003b-p3-reading-lifecycle/02_START.md) |
| 17 | p3 | [03_EXPANSION](../SPEC-003b-p3-reading-lifecycle/03_EXPANSION.md) |
| 18 | p3 | [04_ACCESS_AND_RETENTION](../SPEC-003b-p3-reading-lifecycle/04_ACCESS_AND_RETENTION.md) |
| 19 | p3 | [05_DOCUMENTATION](../SPEC-003b-p3-reading-lifecycle/05_DOCUMENTATION.md) |
| 20 | p4 | [01_HTTP_AND_MIDDLEWARE](../SPEC-003b-p4-client-api-verification/01_HTTP_AND_MIDDLEWARE.md) |
| 21 | p4 | [02_WORKER_COMPOSITION](../SPEC-003b-p4-client-api-verification/02_WORKER_COMPOSITION.md) |
| 22 | p4 | [03_CLIENT_OPENAPI](../SPEC-003b-p4-client-api-verification/03_CLIENT_OPENAPI.md) |
| 23 | p4 | [04_LOCAL_VERIFICATION](../SPEC-003b-p4-client-api-verification/04_LOCAL_VERIFICATION.md) |
| 24 | p4 | [05_DOCUMENTATION](../SPEC-003b-p4-client-api-verification/05_DOCUMENTATION.md) |
| 25 | p5 | [01_RETENTION_STORAGE](../SPEC-003b-p5-verification-remediation/01_RETENTION_STORAGE.md) |
| 26 | p5 | [02_RETENTION_SCHEDULER](../SPEC-003b-p5-verification-remediation/02_RETENTION_SCHEDULER.md) |
| 27 | p5 | [03_READING_ERROR_CONTRACT](../SPEC-003b-p5-verification-remediation/03_READING_ERROR_CONTRACT.md) |
| 28 | p5 | [04_TURNSTILE_AND_INTAKE_EVENTS](../SPEC-003b-p5-verification-remediation/04_TURNSTILE_AND_INTAKE_EVENTS.md) |
| 29 | p5 | [05_REVERIFICATION_EVIDENCE](../SPEC-003b-p5-verification-remediation/05_REVERIFICATION_EVIDENCE.md) |
| 30 | p5 | [06_DOCUMENTATION](../SPEC-003b-p5-verification-remediation/06_DOCUMENTATION.md) |

## 3. Acceptance coverage

Use the 59 bullets in §5 of the approved SPEC-003b in order. The table gives the primary evidence and cross-plan checks. Host lifecycle tests exercise deterministic ports, local D1 suites exercise transactional invariants, and the Worker smoke exercises the assembled customer path.

| # | Scenario | Planned test evidence |
| --- | --- | --- |
| 1 | Prefill stays before the draw | p2 03 `model_reframes_multiple_or_direct_questions_and_keeps_safety_independent_of_classification`, p2 06 `bounded_call_creates_only_a_grant_and_keeps_question_out_of_authority` and p4 04 typed intake before confirm |
| 2 | Both confidence values at 0.85, each individual below | p2 03 `model_reframes_multiple_or_direct_questions_and_keeps_safety_independent_of_classification` |
| 3 | Removed suggestion gets current choices | p2 02 `options_and_suggestion_eligibility_follow_the_release` and p2 06 `invalid_sources_offer_corrections_without_model_or_authority` |
| 4 | Replacement pairs from current release | p2 02 `options_and_suggestion_eligibility_follow_the_release` and p3 02 `reselect_options_match_the_release_and_never_draw_or_relabel_a_suggestion` |
| 5 | Configured suggestion pair wins and safety still applies | p2 03 `model_reframes_multiple_or_direct_questions_and_keeps_safety_independent_of_classification`, `only_approved_predefined_text_recovers_from_missing_safety` |
| 6 | A stale pair cannot relabel a suggestion | p3 01 `a_predefined_suggestion_keeps_the_configured_pair` and p3 02 `reselect_options_match_the_release_and_never_draw_or_relabel_a_suggestion` |
| 7 | Missing release stops before model or draw | p2 06 `gate_errors_and_rate_limit_do_not_call_clef_or_issue_authority`, p3 02 `expired_pending_and_no_active_release_stop_before_entropy`, and p4 01 disabled service response |
| 8 | Options and suggestion eligibility follow the snapshot | p2 02 `options_and_suggestion_eligibility_follow_the_release` and p1 02 `published_read_uses_release_local_names_and_activation_generation` |
| 9 | Both sources produce a correction without inference | p2 02 `validates_exactly_one_source_and_counts_trimmed_unicode_code_points` and p2 06 `invalid_sources_offer_corrections_without_model_or_authority` |
| 10 | Blank or oversized text produces a correction | p2 06 `invalid_sources_offer_corrections_without_model_or_authority` |
| 11 | Multiple distinct questions require revision | p2 03 `model_reframes_multiple_or_direct_questions_and_keeps_safety_independent_of_classification` and p2 06 `model_outcomes_that_require_revisions_or_stops_do_not_issue_authority` |
| 12 | 300 Unicode code points allowed, 301 rejected | p2 02 `validates_exactly_one_source_and_counts_trimmed_unicode_code_points` and p2 06 `invalid_sources_offer_corrections_without_model_or_authority` |
| 13 | Direct A/B request needs guidance instead | p2 06 `model_outcomes_that_require_revisions_or_stops_do_not_issue_authority` |
| 14 | Love needs a status from the active release | p3 01 `love_accepts_only_the_presented_release_status_keys`, p3 02 `reselect_options_match_the_release_and_never_draw_or_relabel_a_suggestion` and p2 06 `bounded_call_creates_only_a_grant_and_keeps_question_out_of_authority` |
| 15 | Self-harm signal takes precedence over scope | p2 03 `a_valid_stop_wins_even_with_invalid_missing_or_conflicting_answers` and p2 06 `stop_survives_missing_model_fields_and_races_return_new_options_without_grant` |
| 16 | Either source of out-of-scope signal stops | p2 03 `a_valid_stop_wins_even_with_invalid_missing_or_conflicting_answers` and p2 06 `model_outcomes_that_require_revisions_or_stops_do_not_issue_authority` |
| 17 | Unavailable safety allows only current exact approved fallback | p2 03 `only_approved_predefined_text_recovers_from_missing_safety`, p2 06 `predefined_only_fallback_requires_separate_exact_approval` and p4 04 predefined-only fallback draw |
| 18 | Safe but uncertain classification allows manual selection | p2 03 `model_reframes_multiple_or_direct_questions_and_keeps_safety_independent_of_classification` and p3 01 `typed_selection_can_change_to_another_supported_pair` |
| 19 | Equivocal stops before drawable authority | p2 06 `model_outcomes_that_require_revisions_or_stops_do_not_issue_authority` and p3 04 `missing_bearer_never_resolves_authority_or_draws` |
| 20 | Incomplete response preserves valid stops and separates classification | p2 03 `a_valid_stop_wins_even_with_invalid_missing_or_conflicting_answers`, `only_approved_predefined_text_recovers_from_missing_safety`, `model_reframes_multiple_or_direct_questions_and_keeps_safety_independent_of_classification` |
| 21 | Incomplete Thai verification keeps typed intake disabled | p2 01 `typed_gate_requires_complete_passing_matching_cases_at_each_review_revision` and p2 06 `predefined_only_fallback_requires_separate_exact_approval` |
| 22 | Passing reviewed Thai evidence binds support and input revisions | p2 01 `typed_gate_requires_complete_passing_matching_cases_at_each_review_revision`, `changed_material_cannot_use_current_identity` |
| 23 | Clef payload and request data minimization | p2 05 `payload_contains_the_question_and_fixed_fields_only`, p2 06 `bounded_call_creates_only_a_grant_and_keeps_question_out_of_authority` and p4 04 synthetic AI seam, marker and no-store checks |
| 24 | Edited text needs fresh fallback approval | p2 01 `fallback_revision_survives_unchanged_policy_and_rejects_old_approval_after_edits_and_removal` and p1 03 `policy_material_is_immutable_and_catalog_revisions_survive_rollback` |
| 25 | Predefined-only gating and separate exact fallback approval | p2 01 `predefined_only_requires_owner_digest_resources_and_active_release` and p2 06 `predefined_only_fallback_requires_separate_exact_approval` |
| 26 | Missing rules or verified resources prevents activation | p2 01 `predefined_only_requires_owner_digest_resources_and_active_release` and p2 06 `gate_errors_and_rate_limit_do_not_call_clef_or_issue_authority` |
| 27 | Selection can reuse screening while changed text needs intake | p3 01 `typed_selection_can_change_to_another_supported_pair`, p3 02 `start_commits_three_distinct_cards_and_the_separate_baseline_trace` and p2 06 `gate_errors_and_rate_limit_do_not_call_clef_or_issue_authority`. p4 01 confirmation input accepts only intake ID, generation and selection. |
| 28 | Exact ten-minute boundary | p3 02 `expired_pending_and_no_active_release_stop_before_entropy` and p1 04 `stale_policy_beats_release_staleness_and_expiry_is_inclusive` |
| 29 | New release generation requires fresh confirmation and preserves deadline | p3 02 `rollback_generation_requires_guarded_refresh_and_a_new_command`, `retry_after_a_lost_refresh_response_can_present_the_same_current_generation` and p1 04 `only_server_refresh_authorizes_new_generation_and_replay_outlives_screening` |
| 30 | Changed policy or suggestion requires fresh screening | p3 02 `stale_policy_or_predefined_revision_beats_release_refresh`, p2 01 `clearance_rechecks_current_policy_and_exact_suggestion_binding` |
| 31 | Simultaneous policy and release switch leaves no stale draw | p3 02 `stale_screening_reported_at_start_or_refresh_wins_the_release_race` and p1 06 `policy_and_release_switch_after_start_authorization_leave_no_cards` |
| 32 | Pinned expansion and retrieval preserve A's original content | p3 03 `expansion_uses_pinned_release_and_preserves_stored_baseline_text`, p1 05 `expansion_needs_authority_and_preserves_the_saved_baseline_and_fourth_card` and p4 04 equal saved response across a Worker restart |
| 33 | A omits newer status, B uses its own, earlier reading stays pinned | p1 02 `published_read_uses_release_local_names_and_activation_generation`, p2 02 `options_and_suggestion_eligibility_follow_the_release`, p3 03 `advice_target_defaults_to_future_with_exact_engine_text` |
| 34 | Rollback uses older published keys independently of the live catalog | p3 03 `rollback_draw_uses_older_keys_and_b_expands_with_its_release_only_status` and p1 02 `published_read_uses_release_local_names_and_activation_generation` |
| 35 | Three baseline texts and then Engine A conclusion | p3 02 `start_commits_three_distinct_cards_and_the_separate_baseline_trace`, p3 03 `expansion_uses_pinned_release_and_preserves_stored_baseline_text` and p4 04 Worker result checks |
| 36 | Simultaneous starts converge on one reading and three original cards | p3 02 `overlapping_start_returns_only_the_committed_winners_cards`, p1 06 `guarded_start_and_expansion_return_the_committed_winner` and p4 04 concurrent HTTP starts |
| 37 | Matching replay after screening expiry and expired pending require different outcomes | p3 02 `committed_replay_ignores_new_screening_preconditions_and_compares_all_selections`, `expired_pending_and_no_active_release_stop_before_entropy` and p1 04 `only_server_refresh_authorizes_new_generation_and_replay_outlives_screening` |
| 38 | Both write failures roll back stage and trace and permit retry | p1 06 `failed_start_expansion_and_purge_leave_prior_state_and_can_retry`, p3 02 `failed_write_returns_no_candidate_and_can_retry`, p3 03 `expansion_integrity_and_write_errors_leave_no_returned_candidate` |
| 39 | Replay with changed choices is 409 and leaves original reading | p3 02 `committed_replay_ignores_new_screening_preconditions_and_compares_all_selections` and p4 04 changed replay |
| 40 | Additional draw uses the other 75 cards and a single saved winner | p3 02 `sampler_excludes_the_three_baseline_cards_from_the_remaining_75`, p1 06 `guarded_start_and_expansion_return_the_committed_winner` and p4 04 concurrent expansion |
| 41 | Baseline needs owner, no fourth draw | p3 03 `needs_owner_baseline_returns_three_cards_without_a_fourth_draw` and p1 05 `needs_owner_baseline_cannot_be_expanded` |
| 42 | Missing expansion knowledge preserves fourth card, baseline and replay | p3 03 `needs_owner_expansion_saves_its_card_and_replays_the_same_stage`; p4 01 projects the fixed D22 message |
| 43 | Successful typed read leaves no marker in storage, trace, logs or response | p4 04 successful synthetic typed lifecycle, persistence and marker checks across the Worker restart, plus p2 06 grant projection test |
| 44 | Customer surface omits private calculation details | p4 04 saved read and response projection checks. SPEC-003c owns testing the owner endpoint boundary. |
| 45 | Deadline ends access even when automatic cleanup fails | p1 06 `failed_start_expansion_and_purge_leave_prior_state_and_can_retry`, `purge_is_bounded_and_leaves_current_sessions` and p3 04 `cleanup_failure_leaves_access_closed_and_another_pass_can_retry` |
| 46 | Early deletion requires authority and removes stages and trace | p1 06 `both_delete_expand_commit_orders_remove_all_data_and_replay_authority`, `failed_start_expansion_and_purge_leave_prior_state_and_can_retry` and p3 04 `invalid_proof_is_inaccessible_and_valid_proof_can_delete_without_a_challenge` |
| 47 | Authorized 204 and uniform inaccessible responses | p4 01 reading route response tests, p4 04 all three saved-route 404s and authorized deletion, and p1 06 expiry and racing deletion |
| 48 | Both delete/expand orders remove data and prevent resurrection | p1 06 `both_delete_expand_commit_orders_remove_all_data_and_replay_authority`, p3 03 `expansion_returns_the_committed_winner_and_respects_delete_order` and p4 04 concurrent HTTP delete |
| 49 | Guest can pass Turnstile and proceed | p2 05 `guard_uses_existing_turnstile_transport_for_guests_and_fails_closed` and p4 04 loopback Turnstile |
| 50 | Bad Turnstile proof causes zero calls and no grant | p2 05 `guard_uses_existing_turnstile_transport_for_guests_and_fails_closed`, p2 06 `gate_errors_and_rate_limit_do_not_call_clef_or_issue_authority` |
| 51 | Missing and wrong credential disclose nothing and leave state | p3 04 `missing_bearer_never_resolves_authority_or_draws`, `invalid_proof_is_inaccessible_and_valid_proof_can_delete_without_a_challenge`, p1 05 `expansion_needs_authority_and_preserves_the_saved_baseline_and_fourth_card` |
| 52 | Valid authority allows saved operations without Turnstile | p3 03 expansion tests, p3 04 `invalid_proof_is_inaccessible_and_valid_proof_can_delete_without_a_challenge` and p4 04 authorized saved operations |
| 53 | Exhausted daily budget skips model and UTC window resets | p2 04 `enforces_last_slots_and_holds_unknown_cost_at_midnight` and p2 06 `unproved_cost_and_admission_errors_skip_provider_while_deadline_keeps_charge` |
| 54 | 15 admitted intake requests in 600 seconds, excludes saved operations | p2 04 `enforces_last_slots_and_holds_unknown_cost_at_midnight`, p2 06 `gate_errors_and_rate_limit_do_not_call_clef_or_issue_authority`, p3 03/04 saved-service ports and p4 04 `exercise_ip_limit` |
| 55 | Concurrent last slots keep the cap and unknown admission calls zero times | p2 04 `enforces_last_slots_and_holds_unknown_cost_at_midnight`, p2 06 `unproved_cost_and_admission_errors_skip_provider_while_deadline_keeps_charge` and p4 04 `exercise_model_budget` |
| 56 | Failed or late model applies fallback after one invocation | p2 05 `deadline_takes_precedence_and_late_completion_cannot_be_used`, p2 06 `unproved_cost_and_admission_errors_skip_provider_while_deadline_keeps_charge` and p4 04 Worker deadline path |
| 57 | Processed intake 200, duplicate start returns 201 and 200 with one ID | p4 04 concurrent Worker starts and intake actions |
| 58 | No-store across the six operations, Thai text and no trace | p4 01 `reading_routes_reserve_methods_and_keep_existing_cache`, `reading_origin_policy_blocks_bearer_get_and_supports_delete_preflight` and p4 04 complete route flow |
| 59 | D12 routing and existing master-data cache | p4 01 `reading_routes_reserve_methods_and_keep_existing_cache` and existing client scenarios; p4 03 confirms six routes in v0.3.0 |

## 4. Open questions for the owner

None. All 13 findings were resolved within the approved implementation scope.

## 5. Verification and launch gates

- The audit verified 24 task links, all 59 acceptance rows and their named test references. The locked workspace host suite passed 436 tests with zero failures and 107 local-D1-dependent tests ignored. Rustfmt, host and wasm32 Clippy with warnings denied, and `make check` passed. An independent replay passed the 102 client host tests, including 22 intake, 28 lifecycle and 3 HTTP tests.
- The exact local Worker smoke passed with the production Wasm timer and a synthetic binding. It exercised late result handling, strict request shape, typed marker checks before drawing and after expansion, uniform saved-route 404s, identical authorized retrieval after a Worker restart and scheduled cleanup. The exact OpenAPI check failed its version guard on v0.2.1 and passed on v0.3.0 with all six operations, write-size errors, required Turnstile and the nullable advice target. Separate parsing verified internal schema references.
- The 16 store D1 tests and the D1 admission test passed in the assembled scratch tree. Store coverage includes the full release page, a baseline above 2 MB, an expansion above 512 KiB, committed replay, fault rollback and deletion. The Worker smoke also proved exactly one winner for each overlapping last-slot admission. It checked the winning confirmation, the denied response and the durable IP and model counts. The separate local policy-installer test passed against the exact assembled source, covering owner approval, activation prerequisites and reopen.
- D48 and D50 require owner-reviewed Thai cases, passing outcomes for the exact policy inputs, verified Thai support resources, the approved suggestion catalog and exact-text fallback approvals before enabling applicable customer modes. D41 blocks model dispatch when billable usage lacks a defensible bound. Approval to call the live provider and approval to deploy remain separate. [D38](../../decisions/D38.md) · [D41](../../decisions/D41.md) · [D48](../../decisions/D48.md) · [D50](../../decisions/D50.md)
- Count one D1 invocation query per batch. The code bounds first-draw confirmation to 39 D1 calls through three observation passes, each with an authority read, at most nine release calls, a policy read and at most two guarded-write calls. Intake uses at most 24 D1 calls with a refresh after an unsuccessful guarded issuance. First expansion uses at most 14. The Free-plan D1 invocation limit is 50. Measure production-equivalent cold reloads, CPU, memory and large-stage batch and response sizes before rollout, including repeated template fields and JSON-escaped text in representative boundary inputs. [D1 limits](https://developers.cloudflare.com/d1/platform/limits/) · [Worker limits](https://developers.cloudflare.com/workers/platform/limits/)
