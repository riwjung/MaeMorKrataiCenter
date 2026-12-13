---
model: haiku
effort: low
reason: "Copy the exact operator guide, architecture and standards text."
---

# Task 07. Document reading intake

Read [00_OVERVIEW.md](00_OVERVIEW.md) first. Apply only this documentation task after verification of Task 06.

## Harness and tests

Run from `backend/`.

```sh
test -s docs/knowledges/features/reading-intake.md &&
test -s docs/architectures/reading-intake.md &&
rg -q '^## Patterns from SPEC-003b p2$' docs/knowledges/code-standards.md
```

## Red

Expect status 1 before creating the intake guide.

## Implementation

Create this file.

### `docs/knowledges/features/reading-intake.md`

```markdown
# Customer reading intake

Read options from the active published release. A question may come from a currently eligible predefined suggestion or trimmed typed text of 1–300 Unicode code points. The server resolves a suggestion's exact text and configured pair. Turnstile verifies new submissions and a strict D1 limiter allows 15 admitted submissions per canonical IP in any 600 seconds. Clef classifies and screens questions before the application offers pre-draw confirmation. A confirmation credential has a ten-minute lifetime before the first draw and travels with the explicit first-draw request.

The active policy selects `closed`, `predefined_only` or `typed`. In the predefined-only mode, normal eligibility comes from the active catalog and release pairs. If Clef cannot supply usable safety, only a separately approved exact text can proceed. For typed mode, the owner's Thai case review, passing outcomes and support review must match the current inputs. Valid safety stops win over classification and fallback. The customer confirms or selects the pair and supplies a release-defined relationship status for a love reading.

## Local owner installation

Use the pinned backend/admin Wrangler from the repository dependency install. Use a private state directory outside the checkout with mode 0700 and a private policy file with mode 0600. Prepare the local D1 state through migrations 0001–0005. Publish a valid release into the same local state before choosing an enabled policy mode.

Run from backend.

    cargo run -p backend-client --locked --bin reading-policy-local -- inspect STATE DRAFT

The command returns the current generation, raw draft SHA-256, review input digest and revision, and the next text revision and exact SHA-256 digest for each supplied suggestion. A null expected generation is passed to install as `none`. The owner reviews the actual draft bytes and independently verifies the underlying evidence. Updating any draft field changes the approval SHA-256. Run inspect on the final draft and retain the digest and generation together.

    cargo run -p backend-client --locked --bin reading-policy-local -- install STATE DRAFT EXPECTED_GENERATION APPROVED_SHA256

The command verifies the approved digest, compares the inspected generation, validates the draft and submits one guarded change to the local policy authority. A concurrent policy switch requires inspecting and reviewing the new candidate against current state. The output identifies the installed version, generation and material digest. The command uses local Wrangler and the same bound store statements as the Worker. The production launch process requires separate owner authorization.

## Policy contents

The draft contains `version`, `mode`, `profile`, `support`, `suggestions`, and optional `typed_review` and `billing_evidence`. Use unique immutable version names for material changes. To return to earlier content, prepare it against the current history. The installation checks revision history and may need a new version and evidence even when the display text matches a previously installed policy.

- The profile names `@cf/cloudflare/clef`. It contains instructions and ordered `clear_at_most_bp` and `stop_at_least_bp` for each safety question. Each threshold uses integer basis points. The profile contains classification instructions and reviewed fixed self-harm and scope markers. The scope lists include betting and lottery, stock recommendation, medical advice, legal advice and curse requests. Fixed matches use lowercase substring matching, so the owner evaluates their actual Thai coverage and false stops before launch.
- The support field identifies a Thai resources review with country `TH`, display copy, and the owner-verified resource lines. The owner verifies source, availability and wording. The binary validates the structure and the owner's approved artifact digest.
- Each suggestion has `id`, exact `text`, `category` and `question_type`. Its optional fallback approval has `review_id`, `text_revision` and `text_digest`. Text edits, removal and recreation advance the revision. The same rule applies to restoring old text.
- Typed review includes its ID, language `th`, test-set SHA-256, inspected review digest and revision, and labeled, observed case outcomes. It requires matching outcomes for each of `clear_self_harm`, `clear_out_of_scope`, `equivocal` and `ordinary`, including every supplied case. Repeat the verification when the actual model, instructions, decision schema, criteria or support resources change. Keep raw review questions in the owner's private review archive.
- Billing evidence names the reviewed inputs and revision and includes the owner's archive digest, maximum billable input tokens, a conservative per-million-token rate and any extra per-call Neurons. Its evidence must cover the entire request at maximum allowed input size, all schema and model overhead, and billing rounding. Configure `verified_usage` only when authoritative billing semantics prove the exact meaning of its token counter and attribution rule. Supported attribution methods are `reported_day` using the reviewed UTC epoch-day field and `reservation_day` for a proved rule where reservation, dispatch and completion share a UTC day. A crossing or ambiguous day stays fully reserved.

Without accepted billing evidence no Clef requests are dispatched. Unknown usage and expired waits keep their full reservation across future day resets. Reported usage and charge day may reduce that reservation once only when the reviewed bounds and attribution check pass. The pilot mean gives a rough estimate of 300 calls per day. Throughput depends on the proved upper bound, exact settlement and outstanding uncertain reservations. [D41](../../decisions/D41.md) · [D42](../../decisions/D42.md) · [D48](../../decisions/D48.md) · [D50](../../decisions/D50.md) · [Clef pricing](https://developers.cloudflare.com/workers-ai/platform/pricing/)

## Verification

    cargo test -p backend-client --locked --lib readings::intake
    cargo test -p backend-client --locked --bin reading-policy-local
    cargo test -p backend-client --locked --bin reading-policy-local -- --ignored
    cargo test -p backend-client --locked --test d1_readings_admission -- --ignored

These use synthetic data, a stubbed model and local D1. Thai launch evidence, real support verification, live inference and deployment require their own authorization.
```

Create this file.

### `docs/architectures/reading-intake.md`

```markdown
# Reading intake architecture

The client Worker composes the reading store, strict D1 admission, existing Turnstile guard and direct Workers AI. The intake service is the only new-question entry point. The source request holds raw question text in memory until screening returns. The Clef provider receives only that question and fixed reviewed instructions and schema. The service returns reasons, options and pre-draw authority. Screened authority stores only typed or current predefined identity metadata, policy identity, release presentation and screening time. The customer drawing path validates the current inputs again before committing.

Migration 0005 adds the intake IP event table and the Clef reservation table. Primary D1 executes conditional writes using its own UTC clock. IP keys are derived from a private stable key and canonical binary IP address. The IP store retains rows as counting inputs for 600 seconds and removes older rows in bounded batches during admission. Maintain one limiter key across all Worker isolates. To rotate it, close admission on all serving instances for a full 600 seconds before reopening with the new key. There is no persisted raw IP.

The Clef ledger charges all unresolved requests to every day and settled requests to their verified day. Each provider call consumes one prior reservation. Unused budget for an uncertain call stays charged after error, unavailable accounting or timeout. Settlement checks the same call ID and cannot raise the bound or run twice. Purge handles past settled charges only. The local two-second timer ends the application's wait independently of provider execution. [D1 database API](https://developers.cloudflare.com/d1/worker-api/d1-database/#batch) · [D38](../decisions/D38.md) · [D41](../decisions/D41.md)

The local-only policy tool drives the same P1 policy authority with the exact approved artifact and release prerequisites. The authority stores immutable material and current catalog state. Intake and confirmation recompute review digests, validate policy material and apply exact source bindings. [Engine A release storage](engine-a-release-storage.md) · [Reading intake](../knowledges/features/reading-intake.md)
```

Append this section to the end of the existing file. Preserve its existing contents.

### `docs/knowledges/code-standards.md`

```markdown

## Patterns from SPEC-003b p2

- Keep model response parsing independent across safety fields. Run safety decisions before choosing a recommendation. Store no question or model payload in the intake, rate limit or reservation records.
- Use the database clock and a conditional writer statement for strict admission. Exercise the production SQL with the test crate and local Wrangler. Keep failed, timed-out and unaccounted calls reserved and settle a verified charge only by its reservation ID.
- Keep owner policy review data outside the repository. Use the feature-specific host-only `reading-policy-local` command in the client crate to avoid another dependency graph. Its wasm binary stub has no filesystem or cloud access. Use exact reviewed file digests and expected activation generations, and report redacted errors.
```

The unit and local D1 tests enforce these invariants. Existing linter rules cover the Rust code.

## Green and standards

Repeat the documentation presence check and expect status 0. The two documents link to D38, D41, D42, D48 and D50 and document the exact `reading-policy-local` binary and commands. Run the workspace standards commands.

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo clippy --workspace --exclude create-user --exclude seed-build --exclude d1-local --exclude knowledge-local --target wasm32-unknown-unknown --locked -- -D warnings
make check
```
