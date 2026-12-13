---
model: haiku
effort: low
reason: "Record customer API usage, Worker composition and activation prerequisites."
---

# Documentation

Read [00_OVERVIEW.md](00_OVERVIEW.md) first. Apply each patch from the project root with `git apply --check`, then `git apply`. Run commands from `backend/`. Use the standards commands in the overview after green.

## Tests

Use the two guide files and the deployment heading as the documentation check. Run from `backend/`.

```sh
test -s docs/knowledges/features/customer-reading-api.md &&
test -s docs/architectures/customer-reading-api.md &&
rg -q '^### Customer 3\+1 reading prerequisites$' docs/deployment.md
```

## Red

The guide files are absent before this task, so the check exits with status 1.

## Documentation patch

```diff
diff --git a/backend/docs/knowledges/features/customer-reading-api.md b/backend/docs/knowledges/features/customer-reading-api.md
new file mode 100644
index 0000000..ac10703
--- /dev/null
+++ b/backend/docs/knowledges/features/customer-reading-api.md
@@ -0,0 +1,9 @@
+# Customer 3+1 reading API
+
+Load `GET /v1/reading-options`. The active release supplies supported category and question-type pairs and relationship statuses. The reviewed catalog supplies eligible suggestions. An active release is required for a new reading, and typed questions require approved launch evidence.
+
+Send one `suggestion_id` or `question_text` to `POST /v1/readings/intake` with a Turnstile proof. The response gives an action and may give a pre-draw confirmation ID and session bearer. Keep the bearer within the initiating browser. Use the server's `release_generation` and the selected category, question type and applicable relationship status in `POST /v1/readings`, with the bearer in `Authorization`. Follow a request to reselect, reconfirm or rescreen before opening cards.
+
+A new start returns `201`. An authorized matching replay returns `200` with the same reading ID. Use `GET /v1/readings/{id}` to retrieve the saved state. `POST /v1/readings/{id}/expansion` opens the fourth card once and returns its advice target when the result refers to a prior position. `DELETE /v1/readings/{id}` removes the reading and private trace. Reading access expires 30 days after the first draw. Use the bearer on all three saved-reading operations.
+
+Responses carry plain Thai copy and `Cache-Control: no-store`. A lost bearer has no recovery flow. Calculation details use the owner access boundary in SPEC-003c. The shared client OpenAPI defines the exact response fields. [Client OpenAPI](../../../../docs/api/client/openapi.yaml) · [SPEC-003b](../../specs/SPEC-003b-customer-reading-api.md)
diff --git a/backend/docs/architectures/customer-reading-api.md b/backend/docs/architectures/customer-reading-api.md
new file mode 100644
index 0000000..17c3490
--- /dev/null
+++ b/backend/docs/architectures/customer-reading-api.md
@@ -0,0 +1,7 @@
+# Customer reading Worker composition
+
+The client router registers the six reading operations before its method fallback. `routes::readings` maps service outcomes to customer responses. The HTTP mapper includes the saved card identities, display names and ordered plain-text results. Trace data belongs to the persistence boundary.
+
+Production composition gives the lifecycle and intake services one reading-store instance over `DB`. It uses the existing Turnstile transport. Strict intake admission uses `READING_LIMITER_KEY`. The direct `AI` binding provides Clef for independently approved and admitted calls. Missing AI uses the existing unavailable decision. A scheduled Worker event calls the bounded expiry cleanup. An access check enforces expiry before cleanup runs.
+
+`make test-d1-reading` uses isolated pinned-Wrangler persistence for SQL paths. `make smoke-reading-local` runs the Rust Worker on loopback with a synthetic published release, isolated D1, a loopback Turnstile verifier and a temporary synthetic AI binding adapter. It exercises the approved suggestion fallback, a typed Clef response and deadline, concurrent creates and expansions, replay, retrieval, deletion and scheduled cleanup. It checks for the typed test marker in local persistence, the customer response and Worker logs. Actual safety evaluation, activation and provider billing evidence remain release prerequisites. [SPEC-003b](../specs/SPEC-003b-customer-reading-api.md) · [D48](../decisions/D48.md) · [D50](../decisions/D50.md)
diff --git a/backend/docs/deployment.md b/backend/docs/deployment.md
index a3c8610..0465af7 100644
--- a/backend/docs/deployment.md
+++ b/backend/docs/deployment.md
@@ -136,3 +136,9 @@ These steps change cloud state and have not been run. Do not run them without th
    Expected: `201`, then the position shows within about 10 minutes, then `204`, then it is gone within about 10 minutes. Record the two measured delays in `HANDOFF.md`. If a delay is clearly longer than 10 minutes, report it as a D05 finding.
 5. `curl -s -D - -o /dev/null -X DELETE -H "Authorization: Bearer $TOKEN" $S/v1/admin/reading-config` returns `405` with an `allow` header. `curl -s -D - -o /dev/null -X POST $S/v1/admin/nope` returns `404`.
 6. `unset TOKEN`.
+
+### Customer 3+1 reading prerequisites
+
+Provision `READING_LIMITER_KEY` as a private 32-byte random secret encoded in hex for the target environment. Use a stable key throughout the active 600-second request window. Before rotating it, pause intake for the full window. Set a real Turnstile secret before customer intake. The local smoke suite uses synthetic configuration and isolated state.
+
+Apply the reading migrations before enabling customer entry. Confirm the applicable published release, approved safety policy and catalog, support resources and rollout mode. Typed activation additionally requires owner-reviewed Thai verification and applicable provider billing evidence. Review resource headroom with representative release data. The cron configuration runs a bounded pass every 15 minutes. An expired reading stays inaccessible during retry. Owner authorization controls live inference, Cloud targets and rollout. [API guide](knowledges/features/customer-reading-api.md) · [SPEC-003b](specs/SPEC-003b-customer-reading-api.md)
```

## Green

Run the documentation check again and expect exit status zero. Resolve the relative links in the new guide and architecture files against the repository, then run the standards commands in the overview.
