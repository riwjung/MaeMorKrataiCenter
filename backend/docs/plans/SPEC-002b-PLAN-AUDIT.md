# Plan Audit: SPEC-002b

- **Audited**: 2026-11-27 (first pass, then a completion pass the same day after the disk-full interruption)
- **Plans covered**: `SPEC-002b-p1-foundation-read`, `SPEC-002b-p2-taxonomy-writes`, `SPEC-002b-p3-cards-art-love`, `SPEC-002b-p4-daily-writes`, `SPEC-002b-p5-integration-docs`
- **Verdict**: ALIGNED (all plans share the names, counts and ownership below; nothing needs a spec or owner decision; the plans were not compiled, see section 5)

p1 is the source of truth for shared code. Method: read every `00_OVERVIEW.md` (Interface Ledger, Cross-Plan Assumptions, deviations) and p1 tasks 04 to 08 by line range, then align p2 to p4 by scripted, reviewed edits and read all p5 tasks. The completion pass read p5 tasks 01 to 06 against p1 and the repository, scanned all Rust code blocks of p2 to p4 for unused imports and unbalanced fences, and recounted every stated test count. No cargo command was run, no source file changed, no commit made. The first pass stopped because the disk holding the session temp directory was full (ENOSPC); the completion pass started after space was freed.

## 1. Findings & Fixes Applied
| # | Type | Where | Problem | Fix applied |
| :--- | :--- | :--- | :--- | :--- |
| 1 | match | p2 tasks 02 to 06 (D1) | p2 built its own engine: `guarded_audit_stmt` (`WHERE EXISTS`), `require_one_row`, `run_write(stmts)` without `WriteKind`, delete batches with the audit row before the data statement, `Vec<&'static str>` field lists, `struct` literals with `uuid` audit ids. None of it exists in p1 (`audit_stmt(ctx, spec, audit_id)` with `WHERE changes() = 1`, `run_guarded`). | Regenerated the D1 production blocks of tasks 02 to 05: builders take `audit_id: &str`, main statement first then `audit_stmt`, `run_guarded(WriteKind::Upsert/Delete, ..)`, `Ok(false)` is 404, `Vec<String>` field lists, p1's `all_fields` / `changed_fields`. Task 06 category delete reordered to six statements (moved-item audit rows, two `UPDATE`s, `DELETE` main at index 4, `audit_stmt`), `DELETE_MAIN_INDEX` removed. Unit tests, D1 tests and call sites patched (`"audit-1"` argument, `.to_string()` lists, alphabetical `changed_fields` JSON, anchored-statement assertions). |
| 2 | match | p2, p3, p4 entity files | p2 and p3 assumed inherent `create_x_d1` / `_mem` methods, p4 assumed `daily_create` etc.; p1 delegates to free functions named exactly like the trait methods (`create_category(db, ctx, body)`, memory `create_category(store, ctx, body)`). | p2 and p3 generated as free functions; p4 renamed `daily_create/update/delete/metadata_update` to `create_daily_card/update_daily_card/delete_daily_card/update_daily_metadata` in every file. Overviews rewritten. |
| 3 | match | p2, p3, p4 memory adapters | They assumed `MemoryState` with `Vec<CardWrite>`, `BTreeMap<String, CategoryWrite>`, `daily_meta: DailyMetadata`, a public `state` mutex and `commit`. p1 has `MasterState` with `BTreeMap<String, <shared-crate Row>>`, `daily_meta: Option<DailyMetaRow>`, a private state and `apply_write`, `snapshot`, `replace_state`, `bump_daily`. | p2 (4 entities + D10), p3 (`cards`, `card_art`, `love_statuses`) and p4 (task 03, whole task) memory code and unit tests rewritten on `MasterState` rows with private `to_write` / `to_row` conversions. |
| 4 | match / compile | p3 task 02 | Duplicate `use super::{MemoryMasterData, MemoryState};` line (E0252). | Gone with the rewrite of the memory file. |
| 5 | ownership | p2 `taxonomy_diff.rs`, p4 `daily_diff.rs`, p3 `card_rules.rs` | p2 and p4 duplicated p1's `changed_fields` in declaration order. | p2: module removed entirely (no `pub mod` line; task 01 now only validation). p4: `daily_diff.rs` keeps `unknown_love_key`, `daily_card_record`, `storage_form`; the three `changed_fields_on_*` functions are thin wrappers over p1's `all_fields` / `changed_fields` (alphabetical; expected lists in tasks 01, 04, 05 updated). p3: `card_rules.rs` is domain rules, no duplicate, kept. `master_data/mod.rs` lines: p3 adds `pub mod card_rules;`, p4 adds `pub mod daily_diff;`, p2 none. |
| 6 | match | p2, p3, p4 routes | Each plan defined its own `write_ctx` with different argument orders, p3 and p4 assumed a `write_routes()` stub that p1 does not create. | All handlers call p1's `routes::{write_ctx, respond, respond_no_content}` (`RequireAdmin(caller)`); p3 merges `writes::routes()` into p1's `routes()` for cards and card art; p4's import block is spelled out exactly (no "merge the use lines"). |
| 7 | match | p2, p3, p4 test harness | Three different `common` APIs (`setup_store`, async `send`, `test_app`, `App`, `admin_token(&store)`). p1 provides `app() -> TestApp` with synchronous `send(Method, &str, Option<&str>, Option<String>)`. | p2: `Harness` wraps `TestApp` (adds `mem`, `call_as`); task 07 only adds module lines. p3: `use super::common::{app as test_app, ..}` and `call`. p4: `TestApp as App`, `set_version` via `snapshot()` / `replace_state()`, fault hooks through `app.store.master_data`. |
| 8 | ordering | p1 07, p5 03 | p5's traceability test needs `fn scenario_<id>_...` but p1 named its tests `scenarios_8_9_10_*`. p2 tests used generic names. | p1 task 07 split into `scenario_{8,9,10}_reads_*` (3 tests) and `scenario_{8,9,10}_writes_*` (3, ignored until p5); counts updated to `8 passed; 3 ignored`. p2 tests renamed `scenario_14/15/16/18/21/22/25/26_...`. p3 and p4 already followed the rule. Scenario 14 (situation, `nope`) is owned by p2. |
| 9 | existence | p5 task 01, overview | Assumed p1 left default bodies in the trait; p1's trait has none, `store::not_implemented` is the only stub helper, and no task un-ignored the three write auth scenarios. | Task 01 rewritten: it deletes `not_implemented` (after checking no adapter calls it) and the three `#[ignore]` lines of `foundation.rs`; red is `1 failed; 2 passed`; `spec_002b` is then 96 tests with 0 ignored. Overview objective, ledger, assumption 2, manifest and Cross-Plan notes aligned. |
| 10 | ownership | p2 08, p3 08, p1 09, p4 06 | `master-data-admin-write.md` and `admin-master-data.md` belong to p5. p2 08 and p3 08 wrote into them; p3 08 also edited an architecture file. | p2 08 fixed in the first pass. p3 08 now creates `master-data-admin-cards-art-love.md` and edits no architecture file. p1 09 (`master-data-admin.md`) and p4 06 (`master-data-admin-daily.md`) were checked and are clean. p5 06 links all four entity pages from the feature doc. |
| 11 | match | p3 overview A14, p4 overview A10 | Both assumed the memory fixture has six love statuses / a daily entry; p1's fixture has three love statuses (`single`, `crush`, `complicated`), `the-fool` and one daily entry. | Overviews corrected; verified in the completion pass (finding 17): no test counts statuses. |
| 12 | harness | p1 07 | `TestApp` import for the new helper. | Added to the `foundation.rs` use line. |
| 13 | existence | p5 task 04, overview 10 | Said p1 added the `smoke-admin-local` target and `.PHONY` entry; p1 moved both to p5 (p1 section 3c item 9) and its Makefile edit adds only `test-d1-write`. | Task 04 now adds the target (and the `.PHONY` entry) as the expected case; overview assumption 10 and ledger row reworded. |
| 14 | match | p5 tasks 03, overview 9 | Scenario owner list predated the alignment (p2 also owns 14, 25, 26; p3 26; p4 25). | Owner lists updated; a scripted check found at least one `fn scenario_<id>_` in p1 to p4 for each of the 22 ids. |
| 15 | match | p5 task 06 | Documented the old engine (guard statements, `run_write`, changed-field order, "at most 12 statements"). | Rewritten for the anchored batch (`run_guarded`, `audit_stmt` with `WHERE changes() = 1`), alphabetical `changed_fields`, a statement budget of 15 including authentication (p3 card update, failure path); module map rows for `write.rs` fixed. |
| 16 | counts | p2 02, p4 05, p5 01 | p2 task 02 said 5 lib tests (there are 2); p4 task 05 said 12 (there are 13); p5 task 01 gave a stale `spec_002b` total. | Corrected to 2, 13 and 96. p2 tasks 02 to 05 red text still named `require_one_row`, `DELETE_MAIN_INDEX` and an old test name; removed or renamed. |
| 17 | existence | p3 05 and p4 03 fixture facts | The open question whether a p3 test counts six love statuses. | Checked: no p3, p4 or p2 test asserts a status count against the memory fixture (three statuses); the only `6` values are on the real seed in the `d1_write` tests and the smoke (the seed has 6 statuses), which is correct. |

Verified without change (p5): `surface.rs` route table equals openapi v0.3.0 (25 paths, 29 operations), its request bodies match p1's model types and the key and id patterns, the 25 write operations and 38 audit rows of the smoke are consistent with p2 to p4 (D10 rows, no child rows on a love status create, dotted `content.theme`), and seed counts (78 cards, 78 daily, 74 art, 4 categories, 9 non-love situations plus 3 love, 12 suggestions, 3 positions, 6 love statuses) match `seed/*.json`.

Counts: 17 findings, all fixed in place (finding 9 and 10 by the completion pass).

## 2. Global Execution Order
Sequential, one executor per task, no parallel plans (p3 and p4 both edit `master_data/mod.rs`; p2 and p3 both append to `validate/taxonomy.rs`, p2 first).

1. p1: `01_SHARED_CRATE`, `02_ERRORS_405_CORS`, `03_MODEL_VALIDATION`, `04_WRITE_ENGINE`, `05_STORE_PORTS`, `06_ADMIN_READS`, `07_SCENARIO_HARNESS`, `08_D1_WRITE_HARNESS`, `09_DOCUMENTATION`
2. p2: `01_SHARED_VALIDATION_AND_DIFF` (validation only), `02_CATEGORIES_CREATE_UPDATE`, `03_SITUATIONS`, `04_SUGGESTIONS`, `05_POSITIONS`, `06_CATEGORY_DELETE_D10`, `07_CROSS_CUTTING_TESTS`, `08_DOCUMENTATION`
3. p3: `01_CARD_RULES_AND_VALIDATION`, `02_CARD_STORE`, `03_CARD_ART_STORE`, `04_LOVE_STATUS_STORE`, `05_SCENARIO_TESTS`, `06_ROUTES`, `07_D1_WRITE_TESTS`, `08_DOCUMENTATION`
4. p4: `01_DAILY_RULES`, `02_D1_DAILY_STATEMENTS`, `03_MEMORY_DAILY_ADAPTER`, `04_DAILY_ROUTES_AND_SCENARIOS`, `05_D1_DAILY_SQL_TESTS`, `06_DOCUMENTATION`
5. p5: `01_TRAIT_DEFAULTS_REMOVAL`, `02_FULL_SURFACE_TEST`, `03_SCENARIO_TRACEABILITY_TEST`, `04_ADMIN_SMOKE_SCRIPT`, `05_VERIFICATION_RUN`, `06_DOCUMENTATION`

Executor bar: every task keeps `[sonnet/...]` or `[haiku/...]`; no Opus executor found in the five manifests.

## 3. Acceptance Criteria Coverage
| Criterion | Test (plan / task) |
| :--- | :--- |
| 7 | p3 05 `scenario_7_keyword_update_is_stored_audited_and_not_cached`; p3 07 `scenario_7_card_update_stores_keyword_and_audit_row` |
| 8, 9, 10 | p1 07 `scenario_8_*`, `scenario_9_*`, `scenario_10_*` (reads active, writes enabled by p5 01); p2 07 and p3 05 matrices |
| 11 | p3 05 `scenario_11_duplicate_card_id_is_409`; p3 07 `scenario_11_card_create_and_duplicate_id` |
| 12 | p3 05 `scenario_12_invalid_card_payloads_are_400` |
| 13 | p1 07 `scenario_13_oversized_write_is_413_and_changes_nothing`; p2 07 `an_oversized_body_is_413_and_changes_nothing`; p4 04 `oversized_body_is_413` |
| 14 | daily: p4 04 `scenario_14_unknown_card_*`, `scenario_14_unknown_love_status_key_*`; art entry and `meanings`: p3 05 `scenario_14_unknown_card_and_love_status_references_are_400`, p3 07 `scenario_14_unknown_love_status_key_writes_nothing`, `scenario_14_and_17_art_entry_rules`; situation: p2 03 `scenario_14_situation_with_an_unknown_category_is_400_invalid_reference` |
| 15 | p2 03 `scenario_15_situation_with_category_love_is_400_and_changes_nothing` |
| 16 | p2 02 `scenario_16_put_with_another_category_key_is_400_and_the_old_key_stays` |
| 17 | p3 05 `scenario_17_art_entry_must_match_its_card`; p3 07 `scenario_14_and_17_art_entry_rules` (name is `scenario_14_and_17_...`; the host test carries `scenario_17_`) |
| 18 | p2 02 `scenario_18_put_to_an_unknown_category_is_404_and_writes_nothing`; p2 06 `scenario_18_delete_of_an_unknown_category_is_404_and_writes_nothing` |
| 19 | p3 05 `scenario_19_card_with_dependents_is_409_until_they_are_deleted`; p3 07 `scenario_19_card_delete_conflicts_until_dependents_are_gone` |
| 20 | p3 05 `scenario_20_love_status_with_stored_text_is_409`; p3 07 `scenario_20_love_status_delete_needs_no_stored_text_and_drops_null_rows` |
| 21 | p2 06 host `scenario_21_delete_work_moves_items_to_uncategorized_and_audits_each_moved_item`; D1 `scenario_21_deleting_work_writes_seven_audit_rows_and_uncategorizes_its_items` |
| 22 | p2 06 D1 `scenario_22_deleting_love_moves_love_suggestions_and_keeps_love_statuses_and_texts` (write side; read side is SPEC-002a A1, proto-spec PS-P2-05) |
| 23 | p3 05 `scenario_23_new_love_status_reads_as_null_and_bumps_daily_version`; p3 07 `scenario_23_love_status_create_and_update_bump_daily_version` |
| 24 | p4 04 `scenario_24_*` (4 tests); p4 05 `version_bump_edge_cases_agree_with_the_rust_rule_and_the_bangkok_date` (not named `scenario_24_`, host tests are) |
| 25 | p3 05 `scenario_25_failed_audit_is_503_and_changes_nothing`; p3 07 `scenario_25_failed_audit_insert_rolls_back_the_card_update`; p2 07 `scenario_25_*` (2 tests); p4 04 `failing_audit_and_down_database_are_503_and_change_nothing` |
| 26 | p4 04 `scenario_26_put_back_unchanged_keeps_the_entry_and_lists_no_fields`; p3 05 `scenario_26_unchanged_round_trip_is_200_with_no_changed_fields`; p2 `scenario_26_put_back_of_a_read_<entity>_...` (4 tests) |
| 29 | p3 05 `scenario_29_art_change_while_art_entry_exists_is_409`; p3 07 `scenario_29_art_change_with_art_entry_writes_nothing` |
| B1 | p1 07 `scenario_b1_wrong_method_is_405_and_unknown_path_is_404`; p5 02 full-surface 405/404 test |

Every spec scenario 7 to 26, 29 and B1 has at least one test whose name starts with `scenario_<id>_`, so p5 task 03 (`fn scenario_{id}_` substring check) can pass, provided p5 task 01 enables the writes tests.

## 4. Owner Steps
1. Run `/gb-execute` on p1 `01_SHARED_CRATE` (HANDOFF status is `PLANNED`; `Active Plan` points here). Execute p1 to p5 strictly in order, one fresh executor per task.
2. Keep the Mac's free disk space above a few GB during execution: the first pass of this audit stopped when the volume filled, and each cargo build writes to `target/`.
3. Cloud steps (`[CLOUD]`, agents never run them): none are planned inside SPEC-002b; p5 `04_ADMIN_SMOKE_SCRIPT` uses local D1 and local Workers only. The staging verification in the p5 deployment doc is for the owner.

## 5. Open Questions for the Human
None. No spec scope, decision or owner choice was changed or is needed.

Residual risks (accepted, not blocking):
- **The plans were not compiled** (the audit may not run cargo). The import scan was a heuristic on the code blocks, so a compile or clippy error can remain; an executor reports it as a plan defect and does not patch it with `#[allow]`. The highest-risk spots are the long regenerated p2 blocks and the p5 `surface.rs` harness (it logs in through PBKDF2 like `spec_001_scenarios.rs`; if the SPEC-001 login needs a JWKS key that `MemoryStore::new` does not create, task 02 fails at `harness()` with `login must succeed`).
- `tools/create-user` on the owner's Mac needs `admin/.dev.vars`; p5 task 04 checks it in preflight.
- The p2 D1 integration tests run builders through `run_stmts` without the applied probe, so `Ok(false)` is not asserted there; the probe path is covered by p1 task 08 and p3 task 07. Accepted.
- p5 `verification-evidence.md` records 13 integration tests (task 05 runs before task 06 adds the doc guard test, which makes 14); task 06 reruns the binary.

Proto-Spec candidates of all five plans were merged into `TODO.md` as `TODO-023` to `TODO-039` (PS-P2-01 to 05, P3-PS1 to 3, P4-PS-1 to 3, PS-p1-1 to 3, P5-PS1 to 5; P4-PS-1 reworded because p1 shares `write_ctx`, P4-PS-2 and P4-PS-3 kept, P2-PS-03 and P4-PS-1 merged into `TODO-025`, P2-PS-04 and P4-PS-3 into `TODO-026`). The next free ID is `TODO-040`. `HANDOFF.md` was updated (status `PLANNED`, Active Plan, next step, leftovers).
