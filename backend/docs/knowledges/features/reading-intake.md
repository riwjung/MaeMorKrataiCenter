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
