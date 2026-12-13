# SPEC-003a p2. Engine A evaluation

## Scope

Implement three- and four-card evaluation and verify cross-runtime arithmetic against the reference oracle. The caller supplies a validated release, resolved category and intent, relationship status where applicable, and ordered card keys.

## Tasks

| Task | Work | Executor | Status |
| --- | --- | --- | --- |
| [01 baseline](01_BASELINE.md) | Baseline outcome, input and knowledge diagnostics, and safe rendering | sonnet/medium | Complete |
| [02 numerical follow-up](02_NUMERICAL_FOLLOW_UP.md) | Exact role and verdict, fourth-card explanation, ordered display and trace | sonnet/medium | Complete |
| [03 reference parity](03_REFERENCE_PARITY.md) | Compare all 1,211 reference vectors and every declared expectation | sonnet/medium | Complete |
| [04 documentation](04_DOCUMENTATION.md) | Feature guide and architecture | sonnet/medium | Complete |

Execute this plan after p1. p3 depends on p2. The status here records execution, so authoring and prototype checks leave tasks pending.

## Interface ledger

| Task | Files | Exports and inputs |
| --- | --- | --- |
| 01 | Edits `engine-a/src/lib.rs`. Creates `src/evaluation.rs` and `tests/baseline.rs` under `engine-a/`. | `evaluation::baseline(&ReleaseSnapshot, &ReadingContext, [CardKey;3]) -> Result<BaselineOutcome, InputError>`. `BaselineOutcome::{Ready(Box<Baseline>), NeedsOwner(NeedsOwner)}`. `Baseline` has release ID, context, card keys, readings, scores and row keys. `PositionReading` has position, card key and display text. `UNAVAILABLE_ANSWER` is public. Uses p1 types and snapshot lookups. |
| 02 | Appends to `evaluation.rs`. Creates `evaluation/numerical.rs` and `tests/expansion.rs`. | `evaluation::expand(&ReleaseSnapshot, &Baseline, CardKey) -> Result<FollowUpOutcome, InputError>`. `FollowUpOutcome::{Ready(Box<FollowUp>), NeedsOwner { baseline: Box<Baseline>, missing: NeedsOwner }}`. `FollowUp` exports baseline, expansion, role, conclusion and trace fields with `display_parts(&self) -> Vec<&str>`. `Conclusion::{Verdict { text, advice }, Advice { action, target }}`. `Trace` exposes release ID, exact row keys and scores, role and optional verdict fields. |
| 03 | Appends test module registration to `evaluation.rs`. Creates `evaluation/parity.rs`. | Test consumes p1 release parse and p2 row selection and numerical functions. The unchanged vectors file lives at the repo root under `docs/reference/engine-a/`. |
| 04 | Creates `docs/knowledges/features/engine-a-evaluation.md` and `docs/architectures/engine-a-evaluation.md`. | Records the engine interface and parity commands. |

## Cross-Plan Assumptions

- p1 publishes the pure crate, parsed snapshot with the shared API and the checked knowledge fields. `supports_status(&StatusKey) -> bool` checks membership even if a draft lacks a label. A valid release can be incomplete.
- p2 owns the `pub mod evaluation;` line before p1's `pub mod knowledge;`. No p2 dependency changes.
- p3 imports `baseline`, `expand`, both outcome enums, and `UNAVAILABLE_ANSWER`; p3 can print `FollowUp::display_parts` in customer order.
- The references use synthetic values. WORKERS and network paths do not enter evaluation.

## Acceptance coverage

| Criteria from SPEC-003a §5 | Task evidence |
| --- | --- |
| 1–3, 5, 7–10 | 03 parses the count and compares exact fields for all vectors, including both configs, every ladder boundary and role. 02 adds direct B boundary and below-boundary rounding cases. Reference fixture updates go through the Python generator. |
| 6, 12, 23–25, 33, 46, 58 | 01 tests text generation, optional omission, diagnostics and full-row selection. 02 tests different love-status texts using unchanged scores and preserved baseline. 03 compares every successful and missing oracle result. |
| 11, 13–15, 34, 44, 47 | 02 tests outcome wording per context, the D26 turn condition, missing follow-up data, advice modes with all three targets, and ordering. p1 owns malformed advice target validation for criterion 47. |

## Battleground

[Exact arithmetic and reference projection](../../battlegrounds/SPEC-003a-p2-engine-a/02_NUMERICAL_FOLLOW_UP/debate.md). Use phase-fixed denominators and separate customer rendering cases from the numerical parity projection.

## Proto-Spec Candidates

None.
