# SPEC-003a Plan Audit

- **Audited** 2026-12-09
- **Plans covered** [Release contract](../SPEC-003a-p1-release-contract/00_OVERVIEW.md), [Engine A](../SPEC-003a-p2-engine-a/00_OVERVIEW.md) and [local D1](../SPEC-003a-p3-d1-local/00_OVERVIEW.md)
- **Verdict** ALIGNED
- **Inputs** [Approved spec](../../specs/SPEC-003a-engine-a-knowledge-data.md) and [accepted estimate and Shared Contract](SPEC-003a-ESTIMATE.md)

## 1. Findings and fixes

| # | Type | Where | Finding | Fix |
| --- | --- | --- | --- | --- |
| 1 | Match | Shared Contract, p1/02, p2/02 | Expansion templates could repeat the verdict or advice already returned by the engine, render an empty block, or omit the fourth card condition from a turn. | Bound the template grammar, preserve the structured advice target, and assemble each conclusion once. Put the turn verdict first and include the available fourth-card condition in the separate explanation. Added tests for both template forms, ordering and empty output. |
| 2 | Ordering | p3/01, p3/03 | The host-only tool needs a wasm exclusion as soon as it becomes a workspace member. Reference-only changes also need to trigger backend CI. | Patch both wasm checks in task 01 and add the reference directory to backend CI path filters. Task 03 adds the D1 suite to the Make target already run by CI. |
| 3 | Harness | p3/01 | Concurrent Wrangler invocations on one local persistence directory could conflict before SQL reached the transaction. The original size examples did not exercise an input near the accepted ceiling. | Serialize access to each local directory with an advisory lock. Exercise two conflicting writers, persistence after restart, and a 16 MiB file with over 16 million canonical JSON bytes. Include an injected failure during the second chunk write. |
| 4 | Coverage | p3/02 | The storage tests needed to exercise pinned releases through both activation and rollback, and to reject stale review tokens and partial readiness against an existing active release. | Use real D1 snapshots for both pinned reads, live metadata rename and deletion, rollback, ABA changes, stale field confirmations, rule evidence reuse, and a reviewed draft with 311 confirmations while a complete release stays active. Test rollback after partial activation and the initialized empty pointer. |
| 5 | Harness | p3/03 | The approved local preview requires incomplete drafts and preservation of the baseline when expansion is unavailable. | Invoke the built binary with an imported synthetic draft. Assert the three baseline texts, the Thai unavailable message and the diagnostic, and verify the invocation leaves the state as a draft. |
| 6 | Ownership | p1–p3 and Shared Contract | The executor needs an explicit order for workspace manifests and module registration, plus a common definition of the data passed between slices. | p1 establishes the pure crate, release parsing, evidence and readiness. p2 adds evaluation and parity to that crate. p3 consumes both APIs, owns migration 0003 and the host-only tool, and extends Make and backend CI. Each slice ends with its own documentation task. |

## 2. Global execution order

| Order | Plan/task | Deliverable |
| --- | --- | --- |
| 1 | [p1/01](../SPEC-003a-p1-release-contract/01_KNOWLEDGE_TYPES.md) | Knowledge types |
| 2 | [p1/02](../SPEC-003a-p1-release-contract/02_RULES_AND_TEMPLATE_GRAMMAR.md) | Rules and template grammar |
| 3 | [p1/03](../SPEC-003a-p1-release-contract/03_RELEASE_IMPORT.md) | Release JSON validation and canonical encoding |
| 4 | [p1/04](../SPEC-003a-p1-release-contract/04_FIELD_EVIDENCE.md) | Field evidence |
| 5 | [p1/05](../SPEC-003a-p1-release-contract/05_PUBLICATION_READINESS.md) | Readiness and initial coverage |
| 6 | [p1/06](../SPEC-003a-p1-release-contract/06_DOCUMENTATION.md) | Release format documentation |
| 7 | [p2/01](../SPEC-003a-p2-engine-a/01_BASELINE.md) | Three-card baseline |
| 8 | [p2/02](../SPEC-003a-p2-engine-a/02_NUMERICAL_FOLLOW_UP.md) | Numerical expansion and display output |
| 9 | [p2/03](../SPEC-003a-p2-engine-a/03_REFERENCE_PARITY.md) | Reference parity |
| 10 | [p2/04](../SPEC-003a-p2-engine-a/04_DOCUMENTATION.md) | Engine A documentation |
| 11 | [p3/01](../SPEC-003a-p3-d1-local/01_LOCAL_D1_IMPORT.md) | Migration and atomic local import |
| 12 | [p3/02](../SPEC-003a-p3-d1-local/02_REVIEW_AND_ACTIVATION.md) | Review, publication and rollback primitives |
| 13 | [p3/03](../SPEC-003a-p3-d1-local/03_LOCAL_PREVIEW_AND_GATES.md) | Preview CLI and local D1 test gate |
| 14 | [p3/04](../SPEC-003a-p3-d1-local/04_DOCUMENTATION.md) | Local workflow documentation |
| 15 | [p4/01](../SPEC-003a-p4-verification-remediation/01_SHARED_JSON_RESOLUTION.md) | Shared Rust JSON lock and compatibility |
| 16 | [p4/02](../SPEC-003a-p4-verification-remediation/02_LOCAL_WRANGLER_TOOLCHAIN.md) | Locked local Wrangler and D1 harnesses |
| 17 | [p4/03](../SPEC-003a-p4-verification-remediation/03_TERMINAL_SAFE_PREVIEW.md) | Terminal-safe CLI preview |
| 18 | [p4/04](../SPEC-003a-p4-verification-remediation/04_CHECKED_ROLLBACK_TARGET.md) | Checked rollback target |
| 19 | [p4/05](../SPEC-003a-p4-verification-remediation/05_REVIEW_AND_PINNING_REGRESSIONS.md) | Published confirmation and numerical release pinning |
| 20 | [p4/06](../SPEC-003a-p4-verification-remediation/06_DOCUMENTATION.md) | Operator documentation and full regression |

The [remediation audit](SPEC-003a-REMEDIATION-PLAN-AUDIT.md) aligned p4 on 2026-12-10 after the p1–p3 execution and initial verification. Resume `/gb-execute` at p4/01.

## 3. Acceptance criteria

Numbers follow the order in spec section 5. The HTTP lifecycle, access and routing cases follow the owning API specs. The local tests cover the underlying release behavior where applicable.

| # | Criterion | Planned evidence |
| --- | --- | --- |
| 1 | Every declared parity vector matches | p2/03 `every_reference_vector_matches` includes the declared-count assertion |
| 2 | Exact totals 4, 5.5 and 7 have levels 2, 3 and 3 | p2/02 exact ladder assertions, p2/03 oracle |
| 3 | B, four sevens, confirm, exact 7 and level 3 | p2/02 role and weights assertions, p2/03 oracle |
| 4 | Provisional B weights and A/B coverage | p1/02 configured weights, p2/02 configured paths, p2/03 both reference profiles |
| 5 | Change the reference before regenerating vectors | p2/03 generator output comparison and workflow |
| 6 | Three positions only before expansion, unchanged after | p2/01 baseline and p2/02 baseline retained verbatim |
| 7 | Role edge cases 4/6, 5/7 and 7/5 | p2/02 configured cases, p2/03 oracle |
| 8 | Amplify 7/7/7/9 | p2/02 exact and final levels, p2/03 oracle |
| 9 | Cap 3/3/7/5 | p2/02 exact and final levels, p2/03 oracle |
| 10 | Turn 2/3/2/7 | p2/02 first-three weighting, p2/03 oracle |
| 11 | Both polarities keep the same numbers and select their wording | p2/02 same-level context assertions, p2/03 oracle |
| 12 | Missing score returns `needs_owner` with diagnostics | p2/01 missing-field test, p2/03 missing-row vectors |
| 13 | Missing follow-up text preserves baseline and displays unavailable | p2/02 missing outcome test, p3/03 CLI preview |
| 14 | Default advice targets future and shows the action | p2/02 advice target and advice-only display tests |
| 15 | Valid alternate advice target is honored | p2/02 past and present targets |
| 16 | Direct A/B intake requests reframing before a draw | SPEC-003b customer intake |
| 17 | Only 311 confirmed scores cannot replace the active release | p3/02 `one_missing_score_confirmation_cannot_replace_the_active_release` |
| 18 | All 312 scores cannot compensate for missing or unconfirmed content | p1/05 missing text and rule tests, p3/02 storage readiness guard |
| 19 | Owner-only publication and rollback, staff can edit and submit | SPEC-003c HTTP role enforcement, p3/02 state guards |
| 20 | Published knowledge is immutable | p3/02 edit and confirmation rejection after publication |
| 21 | Session pinned to A expands under A after B activates | p3/02 evaluates saved A baseline and fresh B baseline, SPEC-003b persists and retrieves the pin |
| 22 | Rollback to A preserves readings pinned to B | p3/02 evaluates saved B baseline after rollback, SPEC-003b persists and retrieves the pin |
| 23 | Relationship status changes text with the same score | p2/02 `release_and_expansion_own_their_texts` |
| 24 | Complete override supplies score and text, absent override uses base | p2/01 baseline selection, p2/02 override and love variants |
| 25 | Partial override produces `needs_owner` | p2/01 effective-key diagnostics, p1/05 partial override readiness |
| 26 | Missing required love variant prevents publication | p1/05 required variants and no inheritance |
| 27 | Love intake needs a status before drawing | SPEC-003b intake, p2/01 validates supplied status against the snapshot |
| 28 | In-review edit rejected until reopened | p3/02 review lock and reopen workflow |
| 29 | Confirmation persists actor, time, reference and field digest | p3/02 reads back matching evidence |
| 30 | Content edits invalidate matching old evidence | p1/04–05 field digest and readiness, p3/02 stale confirmation and edit |
| 31 | Unchanged field evidence may carry to a new draft | p1/04 evidence identity, p3/02 copy and review workflow |
| 32 | Required keyword, meaning, action and verdict text gate publication | p1/05 missing text and exact context assertions |
| 33 | Empty optional phrases are omitted | p2/01 `optional_groups_are_atomic_and_values_are_literal_data`, p2/02 optional omission |
| 34 | Turn explanation uses expansion condition while the baseline keeps its own | p2/02 `release_and_expansion_own_their_texts` and turn display test |
| 35 | Five statuses fail first-publication readiness | p1/05 `scenario_33_first_launch_requires_every_approved_status_and_the_context_matrix` |
| 36 | Available statuses follow the active or pinned snapshot | p3/02 snapshot status and pinned expansion assertions, SPEC-003b exposes those options |
| 37 | Failed switch leaves release A active | p3/02 injected activation failure checks state and pointer |
| 38 | Stale active-switch request sees the current release | p3/02 compare-and-swap and current active view assertions |
| 39 | Invalid score 11 rejects the entire file | p3/01 import validation and zero persisted rows |
| 40 | Identical ID and content is idempotent | p3/01 canonical replay and row counts |
| 41 | Changed content for an existing ID conflicts | p3/01 canonical conflict and concurrent writer persistence |
| 42 | Exact D30 coverage of eight advice and eight verdict pairs | p1/05 exact 16-context test |
| 43 | Work advice must be present for enabled work contexts | p1/05 `scenario_43_missing_required_text_is_keyed_to_the_selected_context` |
| 44 | Equal levels in work, money and life use their own wording | p2/02 `same_levels_select_distinct_context_wording` |
| 45 | Another category cannot supply the missing outcome-level text | p1/05 exact `verdicts/work/outcome/2` diagnostic |
| 46 | Synthetic template outputs exactly `C1 — M1` | p2/01 `baseline_only_uses_three_positions_and_templates` |
| 47 | Past and present targets work and fourth-card target is rejected | p2/02 advice targets and p1/02 grammar validation |
| 48 | Old A token is rejected after A → B → A | p3/02 ABA generation assertion |
| 49 | Incomplete release imports as a draft and previews as unavailable | p3/01 draft import, p3/03 CLI preview with `needs_owner` |
| 50 | Incomplete imported draft fails readiness | p1/05 incomplete-draft test, p3/02 storage readiness guard |
| 51 | No active release prevents intake and yields zero Clef calls and draws | p3/02 initialized empty pointer, SPEC-003b intake message and call counts |
| 52 | Old and new readings use their release-specific labels | p3/02 live rename, A/B snapshot comparisons and pinned baseline, SPEC-003b session integration |
| 53 | Rollback resolves historical keys and labels after a live deletion | p3/02 live D1 delete followed by rollback and evaluation |
| 54 | Duplicate identifier and invalid weight sum reject before writes | p3/01 zero-row assertions across malformed documents |
| 55 | Edited rules require only their own evidence to be renewed | p1/04 field digests, p1/05 readiness, p3/02 rule-only reconfirmation |
| 56 | Confirmation for stale R returns latest revision and leaves R+1 unconfirmed | p3/02 stale revision and evidence generation assertions |
| 57 | Reopen and edit invalidates older publication request | p3/02 rejects stale reviewed content and checks the active pointer |
| 58 | Missing baseline text yields diagnostics and no fabricated reading | p2/01 `missing_fields_use_effective_keys_and_do_not_echo_values` |
| 59 | Partial import rolls back and an unknown template field rejects with zero writes | p3/01 second-chunk fault injection and invalid template import |
| 60 | Migration preserves existing master data and supports import and preview | p3/01 upgrade from populated 0002, p3/03 import and preview CLI |

## 4. Audit evidence

- The final implementation blocks were assembled in a temporary checkout. `cargo test --workspace --locked` passed 377 tests. Rustfmt, host and wasm32 Clippy, and `make check` passed. Engine A matched all 1,211 synthetic reference vectors, and regeneration reproduced the checked-in vectors.
- The planned red tests failed as expected for baseline, expansion, parity, local import, review and activation, and CLI preview. All 12 tests in `make test-d1-knowledge` passed with pinned Wrangler and temporary local D1 storage.
- This audit used only repository reference data and synthetic fixtures. The full legacy local D1 suite remains in the execution verification gate.

## 5. Open questions

None. The next workflow is `/gb-execute`, starting with the next unchecked task, p4/01.
