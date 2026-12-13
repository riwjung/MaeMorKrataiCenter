---
model: haiku
effort: low
---

# Document retention and the reading boundary

Read [00_OVERVIEW.md](00_OVERVIEW.md) first. Apply the tasks in manifest order.

## Harness and tests

Use the guide, deployment runbook and standards already in the checkout.

## Red

Run `rg -q '^## Patterns from SPEC-003b p5$' docs/knowledges/code-standards.md`. Expect exit status 1.

## Implementation

```diff
diff --git a/docs/architectures/customer-reading-api.md b/docs/architectures/customer-reading-api.md
--- a/docs/architectures/customer-reading-api.md
+++ b/docs/architectures/customer-reading-api.md
@@ -2,6 +2,6 @@
 
 The client router registers the six reading operations before its method fallback. `routes::readings` maps service outcomes to customer responses. The HTTP mapper includes the saved card identities, display names and ordered plain-text results. Trace data belongs to the persistence boundary.
 
-Production composition gives the lifecycle and intake services one reading-store instance over `DB`. It uses the existing Turnstile transport. Strict intake admission uses `READING_LIMITER_KEY`. The direct `AI` binding provides Clef for independently approved and admitted calls. Missing AI uses the existing unavailable decision. A scheduled Worker event calls the bounded expiry cleanup. An access check enforces expiry before cleanup runs.
+Production composition gives the lifecycle and intake services one reading-store instance over `DB`. It uses the existing Turnstile transport. Strict intake admission uses `READING_LIMITER_KEY`. The direct `AI` binding provides Clef for independently approved and admitted calls. Missing AI uses the existing unavailable decision. The scheduled Worker drains reading and clearance streams independently. The five-minute tick limits each stream to eight passes and checks its 10-second elapsed budget between passes. Rows that outlast the tick remain indexed for the next scheduled attempt. Access checks enforce expiry even when a pass fails.
 
-`make test-d1-reading` uses isolated pinned-Wrangler persistence for SQL paths. `make smoke-reading-local` runs the Rust Worker on loopback with a synthetic published release, isolated D1, a loopback Turnstile verifier and a temporary synthetic AI binding adapter. It exercises the approved suggestion fallback, a typed Clef response and deadline, concurrent creates and expansions, replay, retrieval, deletion and scheduled cleanup. It checks for the typed test marker in local persistence, the customer response and Worker logs. Actual safety evaluation, activation and provider billing evidence remain release prerequisites. [SPEC-003b](../specs/SPEC-003b-customer-reading-api.md) · [D48](../decisions/D48.md) · [D50](../decisions/D50.md)
+`make test-d1-reading` uses isolated pinned-Wrangler persistence for SQL paths. `make smoke-reading-local` runs the Rust Worker on loopback with a synthetic published release, isolated D1, fixture-only fetch interception for the official Turnstile endpoint and a temporary synthetic AI binding. It exercises the approved suggestion fallback, a typed Clef response and deadline, concurrent creates and expansions, replay, retrieval, deletion and scheduled cleanup. It checks for the typed test marker in local persistence, the customer response and Worker logs. Actual safety evaluation, activation and provider billing evidence remain release prerequisites. [SPEC-003b](../specs/SPEC-003b-customer-reading-api.md) · [D48](../decisions/D48.md) · [D50](../decisions/D50.md)
diff --git a/docs/architectures/reading-intake.md b/docs/architectures/reading-intake.md
--- a/docs/architectures/reading-intake.md
+++ b/docs/architectures/reading-intake.md
@@ -1,6 +1,6 @@
 # Reading intake architecture
 
-The client Worker composes the reading store, strict D1 admission, existing Turnstile guard and direct Workers AI. The intake service is the only new-question entry point. The source request holds raw question text in memory until screening returns. The Clef provider receives only that question and fixed reviewed instructions and schema. The service returns reasons, options and pre-draw authority. Screened authority stores only typed or current predefined identity metadata, policy identity, release presentation and screening time. The customer drawing path validates the current inputs again before committing.
+The client Worker composes the reading store, strict D1 admission, existing Turnstile guard and direct Workers AI. The intake service is the only new-question entry point. Production Turnstile dispatch accepts the exact official HTTPS Siteverify URL and never follows a redirect. The local verification bundle supplies its own synthetic fetch handler. The source request holds raw question text in memory until screening returns. The Clef provider receives only that question and fixed reviewed instructions and schema. The service returns reasons, options and pre-draw authority. Screened authority stores only typed or current predefined identity metadata, policy identity, release presentation and screening time. The customer drawing path validates the current inputs again before committing.
 
 Migration 0005 adds the intake IP event table and the Clef reservation table. Primary D1 executes conditional writes using its own UTC clock. IP keys are derived from a private stable key and canonical binary IP address. The IP store retains rows as counting inputs for 600 seconds and removes older rows in bounded batches during admission. Maintain one limiter key across all Worker isolates. To rotate it, close admission on all serving instances for a full 600 seconds before reopening with the new key. There is no persisted raw IP.
 
diff --git a/docs/deployment.md b/docs/deployment.md
--- a/docs/deployment.md
+++ b/docs/deployment.md
@@ -141,4 +141,10 @@
 
 Provision `READING_LIMITER_KEY` as a private 32-byte random secret encoded in hex for the target environment. Use a stable key throughout the active 600-second request window. Before rotating it, pause intake for the full window. Set a real Turnstile secret before customer intake. The local smoke suite uses synthetic configuration and isolated state.
 
-Apply the reading migrations before enabling customer entry. Confirm the applicable published release, approved safety policy and catalog, support resources and rollout mode. Typed activation additionally requires owner-reviewed Thai verification and applicable provider billing evidence. Review resource headroom with representative release data. The cron configuration runs a bounded pass every 15 minutes. An expired reading stays inaccessible during retry. Owner authorization controls live inference, Cloud targets and rollout. [API guide](knowledges/features/customer-reading-api.md) · [SPEC-003b](specs/SPEC-003b-customer-reading-api.md)
+Apply the reading migrations before enabling customer entry. Confirm the applicable published release, approved safety policy and catalog, support resources and rollout mode. Typed activation additionally requires owner-reviewed Thai verification and applicable provider billing evidence. Review resource headroom with representative release data. The cron configuration runs every five minutes. Access still closes at expiry. The scheduler processes the two streams independently and emits aggregate `drained`, `saturated` or `failed` results with pass and removal counts. A single saturated tick can mean the last batch was full. Repeated saturation means the operator should check database headroom and cleanup lag. A failing reading pass leaves the clearance stream eligible for work and retries expired rows on the next tick. The production Turnstile destination must exactly match the official Siteverify endpoint. The transport refuses redirects. [Siteverify documentation](https://developers.cloudflare.com/turnstile/get-started/server-side-validation/)
+
+Each tick can issue at most 16 D1 batches and 32 SQL statements across both streams. Each stream checks a soft 10-second elapsed budget between batches. The two streams therefore have up to 20 seconds of combined budget plus any in-flight batch time. The Worker CPU limit applies separately. The batch sizes allow at most 200 readings and 800 clearances per tick, giving arithmetic ceilings of 2,400 readings and 9,600 clearances per hour. D1 counts each batch as one query toward the Free limit of 50 per invocation. [D1 limits](https://developers.cloudflare.com/d1/platform/limits/) · [Workers CPU limits](https://developers.cloudflare.com/workers/platform/limits/#cpu-time)
+
+The local fixture supplies one hour of 500 expirations per stream, a seeded backlog, an interrupted pass and overlapping scheduled requests. It demonstrates catch-up and committed counts for that workload. At 500 expanded readings per hour for 24 hours, a representative path performs at least 180,000 table-row mutations across clearance, admission, session, parts and traces before indexes or shared traffic. D1 Free includes 100,000 written rows per account per day. Before launch, measure Worker CPU, D1 batch duration and bytes, daily rows read and written, and backlog age using representative stage sizes and concurrent D1 traffic on the intended allocation. [D1 row accounting](https://developers.cloudflare.com/d1/platform/pricing/)
+
+Customer error envelopes remain independent of the private bounded outcome codes. The application records only the trusted request ID and fixed operation/outcome names for HTTP events. Scheduled events carry only fixed codes and aggregate counters. Owner authorization controls live inference, Cloud targets and rollout. [API guide](knowledges/features/customer-reading-api.md) · [SPEC-003b](specs/SPEC-003b-customer-reading-api.md)
diff --git a/docs/knowledges/code-standards.md b/docs/knowledges/code-standards.md
--- a/docs/knowledges/code-standards.md
+++ b/docs/knowledges/code-standards.md
@@ -119,3 +119,7 @@
 - Keep owner policy review data outside the repository. Use the feature-specific host-only `reading-policy-local` command in the client crate to avoid another dependency graph. Its wasm binary stub has no filesystem or cloud access. Use exact reviewed file digests and expected activation generations, and report redacted errors.
 
 - 2026-12-11 SPEC-003b-p3-reading-lifecycle: Project Engine A customer text into saved reading stages and calculation evidence into the store's private trace type. Use the pinned snapshot and saved card keys to reconstruct expansion input. Preserve stored baseline text in the customer result. The separate record types enforce the projection boundary.
+
+## Patterns from SPEC-003b p5
+
+Collect operational outcomes at the boundary that can distinguish them. Emit fixed event variants with the server-owned reading request ID. Keep questions, credentials, user or reading identifiers, IPs, request paths, provider results and raw error text outside application events. Verify the saved-reading envelope after framework path decoding. Validate secret-bearing transport destinations before building or sending the request and refuse redirects.
diff --git a/docs/knowledges/features/customer-reading-api.md b/docs/knowledges/features/customer-reading-api.md
--- a/docs/knowledges/features/customer-reading-api.md
+++ b/docs/knowledges/features/customer-reading-api.md
@@ -4,6 +4,6 @@
 
 Send one `suggestion_id` or `question_text` to `POST /v1/readings/intake` with a Turnstile proof. The response gives an action and may give a pre-draw confirmation ID and session bearer. Keep the bearer within the initiating browser. Use the server's `release_generation` and the selected category, question type and applicable relationship status in `POST /v1/readings`, with the bearer in `Authorization`. Follow a request to reselect, reconfirm or rescreen before opening cards.
 
-A new start returns `201`. An authorized matching replay returns `200` with the same reading ID. Use `GET /v1/readings/{id}` to retrieve the saved state. `POST /v1/readings/{id}/expansion` opens the fourth card once and returns its advice target when the result refers to a prior position. `DELETE /v1/readings/{id}` removes the reading and private trace. Reading access expires 30 days after the first draw. Use the bearer on all three saved-reading operations.
+A new start returns `201`. An authorized matching replay returns `200` with the same reading ID. Use `GET /v1/readings/{id}` to retrieve the saved state. `POST /v1/readings/{id}/expansion` opens the fourth card once and returns its advice target when the result refers to a prior position. `DELETE /v1/readings/{id}` removes the reading and private trace. Reading access expires 30 days after the first draw. Use the bearer on all three saved-reading operations. Invalid IDs and inaccessible readings return the shared JSON `404 NOT_FOUND` with `ไม่พบคำอ่านนี้`.
 
 Responses carry plain Thai copy and `Cache-Control: no-store`. A lost bearer has no recovery flow. Calculation details use the owner access boundary in SPEC-003c. The shared client OpenAPI defines the exact response fields. [Client OpenAPI](../../../../docs/api/client/openapi.yaml) · [SPEC-003b](../../specs/SPEC-003b-customer-reading-api.md)
diff --git a/docs/knowledges/features/reading-session-store.md b/docs/knowledges/features/reading-session-store.md
--- a/docs/knowledges/features/reading-session-store.md
+++ b/docs/knowledges/features/reading-session-store.md
@@ -14,7 +14,7 @@
 
 The reading keeps its original release, normalized context, initial card names and Engine A text. Expansion uses the pinned release and adds one fourth card and its output. A baseline awaiting missing owner data is ineligible for expansion. The private trace stores calculation row keys, scores, applied weights, verdict evidence and missing-knowledge diagnostics. The customer projection contains only the authorized reading. SPEC-003c owns the trace endpoint.
 
-Access expires at the start instant plus 2,592,000 seconds. Authorized deletion and expiry cleanup remove the session, saved output parts and trace together. Cleanup processes up to 100 expired clearances and 100 expired readings per call. Failures can be retried because every access check rejects expired rows independently of cleanup.
+Access expires at the start instant plus 2,592,000 seconds. Authorized deletion and expiry cleanup remove the session, saved output parts and trace together. The retention scheduler invokes separate bounded passes for expired clearances and readings. Each D1 batch can remove 100 clearances or 25 readings. Access checks reject expired rows even when deletion has yet to run or failed.
 
 ## Local verification
 
```

## Green and standards

Repeat the heading check. Expect exit 0. Verify the five-minute schedule and separate pass sizes in the runbook and architecture documentation. Run `git diff --check` and the standards in the overview.
