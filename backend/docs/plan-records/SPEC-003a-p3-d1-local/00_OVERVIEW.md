# SPEC-003a p3. Local D1 release storage

## Scope

Add migration 0003, test the shared workflow invariants and expose the local import and preview commands. The plan uses p1 for validation and readiness and p2 for rendering. SPEC-003b and SPEC-003c own the customer and administrator HTTP paths.

## Task manifest

| Task | Work | Executor | Status |
| --- | --- | --- | --- |
| [01 local D1 import](01_LOCAL_D1_IMPORT.md) | Migration, private local adapter, draft import and rehydration | sonnet/medium | Complete |
| [02 review and activation](02_REVIEW_AND_ACTIVATION.md) | Revision and evidence checks, readiness, publication and rollback | sonnet/medium | Complete |
| [03 local preview and gates](03_LOCAL_PREVIEW_AND_GATES.md) | CLI, local preview, Makefile and CI | sonnet/medium | Complete |
| [04 documentation](04_DOCUMENTATION.md) | Storage architecture, usage and standards | haiku/low | Complete |

## Interface Ledger

| Task | Writes | Exports and inputs |
| --- | --- | --- |
| 01 | `Cargo.toml`, `Cargo.lock`, `Makefile`, `../.github/workflows/backend-ci.yml`, `migrations/0003_reading_knowledge.sql`, `tools/knowledge-local/{Cargo.toml,src/{lib,d1,storage}.rs,tests/d1/{main,import}.rs}` | Adds host workspace member `knowledge-local`. `Store::open(&Path) -> Result<Store, StoreError>`. `initialize(&self) -> Result<(), StoreError>` applies the local schema before direct storage reads. `import(&[u8]) -> Result<ImportOutcome, StoreError>`, `load(&ReleaseId) -> Result<StoredRelease, StoreError>`. `StoredRelease` contains state, revision, evidence generation and `ReleaseSnapshot`. Uses p1 parser and canonical bytes. The internal D1 adapter runs generated SQL files with bounded literals. |
| 02 | Edits `lib.rs`, `tests/d1/main.rs`. Creates `src/{review,activation}.rs`, `tests/d1/{fixtures,workflow}.rs`. | `Store::{submit,reopen,edit,confirm,copy_draft,evidence,active,load_published,load_active,prepare_publication,rollback}`. `Publication::commit(self) -> Result<Active, StoreError>`. `Confirmation` takes staff actor, time and short review reference. Consumes p1 digest/readiness and Task 01 storage fields. |
| 03 | Creates `src/main.rs`, `tests/d1/preview.rs`. Edits `tests/d1/main.rs` and `Makefile`. | CLI `import`/ `preview`. Calls p2 `baseline`, `expand`, `display_parts` and `UNAVAILABLE_ANSWER`. `make test-d1-knowledge` is a prerequisite of `make test-d1`. The existing CI D1 job installs the pinned Wrangler and calls the composite Make target. |
| 04 | Adds `docs/architectures/engine-a-release-storage.md` and `docs/knowledges/features/local-release-preview.md`. Appends standards. | Uses prior tasks and edits standards after p1 documentation. |

## Cross-Plan Assumptions

- p1 creates the workspace member, shared release parser, canonical bytes, field digests, and `publication_issues`. p2 creates the complete evaluation API and order for output. Task 01 adds one lock stanza after p1's locked changes.
- Task 01 adds the host-only exclusions to the wasm commands alongside workspace member registration. The Engine A reference path triggers the same CI workflow when the oracle changes.
- p3 owns the DDL and local D1 implementation. Its tests verify transitions at the storage boundary and expose the exact state rules for 003c. 003b and 003c own HTTP authorization, responses, pinned session storage and request intake.
- Both binary commands are local to the dedicated private state directory. The persistent store keeps the validated encoding. Equality uses p1's canonical representation.

## Acceptance coverage

| Criteria from SPEC-003a §5 | Task evidence |
| --- | --- |
| 17, 20–22, 28–29, 36–38, 48–49, 52–53, 56–57 | 02 tests incomplete publication, immutable published data, stale confirmations, changed evidence, draft copy, pinned snapshot data, activation rollback and active generation through A to B to A. 01 verifies a migrated database preserves prior master data. |
| 39–41, 54, 59–60 | 01 checks invalid data, same-ID equality/conflict, race/reopen, maximum validated bytes, migration and file-batch rollback. |
| 49–51 | 01 permits a validated incomplete draft. 02 rejects publication while incomplete. 03 previews a selected draft and returns the unavailable message and keyed diagnostics when the follow-up is missing content. |

## Battleground

[Local D1 and bounded release storage](../../battlegrounds/SPEC-003a-p3-d1-local/01_local_d1_import/debate.md).

## Proto-Spec Candidates

None.
