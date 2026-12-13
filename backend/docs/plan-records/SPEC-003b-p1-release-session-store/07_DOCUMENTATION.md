---
model: haiku
effort: low
reason: "Apply the exact feature, architecture and standards documentation."
---

# Document the release and session store

Read [00_OVERVIEW.md](00_OVERVIEW.md) first. Run from `backend/` after Task 06.

## Harness

Use the shell and ripgrep.

## Tests

```sh
test -s docs/knowledges/features/reading-session-store.md
test -s docs/architectures/reading-session-store.md
rg -q '^## Patterns from SPEC-003b p1' docs/knowledges/code-standards.md
```

## Red

The documents and the p1 standards heading are absent before applying the patch. These checks exit nonzero.

## Implementation

Apply the documentation patch.

```diff
diff --git a/docs/architectures/reading-session-store.md b/docs/architectures/reading-session-store.md
new file mode 100644
index 0000000..bb76338
--- /dev/null
+++ b/docs/architectures/reading-session-store.md
@@ -0,0 +1,13 @@
+# Customer reading persistence
+
+Migration 0004 follows the existing knowledge tables from migration 0003. It starts with empty customer and policy tables. A reading references its published release. The foreign key and the 003a published-history rule preserve the release across activation changes. Engine A options, names and card keys are read from the release itself.
+
+The Worker starts each D1 batch with a fresh `first-primary` session. The release reader loads a published manifest and at most 64 chunks per ordered page. It verifies contiguous parts, exact lengths, SHA-256, version-one JSON and the release ID. The legal envelope is 16 MiB, at most 512 chunks of 32 KiB and at most 9 primary queries including the manifest. Each page brings at most 4 MiB of hexadecimal payload text to the loader. The loader has no request-crossing cache. Published knowledge remains immutable under the 003a writer and the 003c publication boundary.
+
+Policy material lives in immutable version rows and digests cover the exact bytes. The highest activation generation selects a version and the ordered catalog revision map. Compare-and-swap prevents a second activation from using stale catalog history. A policy rollback increments the generation. Editing, removing or recreating a suggestion increments its text revision. Removal stores a tombstone. The effective policy installer checks owner evidence and exact-text fallback approval.
+
+A clearance and a committed session use separate tables. The start batch checks stored proof, deadline, current source and policy, the server-presented activation and the current published manifest. It inserts the session and its baseline result parts and trace, then consumes the clearance in the same batch. An authorized replay reads its committed winner in the same batch or from a fresh primary view. The expansion update inserts its result parts and trace in one batch. The session row holds the serialized stage’s byte length, part count and SHA-256 digest. Ordered parts hold at most 32 KiB of UTF-8 each, split at character boundaries. The primary read verifies the whole stage before decoding it. The reading-to-part and reading-to-trace foreign keys cascade on delete.
+
+UTC seconds come from the D1 clock within each production guard. Host tests can inject a clock and entropy. Intake proof uses constant-time comparison in Rust. The SQL mutation compares the previously authenticated row verifier as an identity anchor. External DTOs read only the authorized projection.
+
+The 16 MiB host boundary test measures checks and transport decoding with a synthetic SQL adapter. A separate dense synthetic fixture exercises Engine A allocations. Local D1 tests execute production statement text with typed literals and prove rollback and commit ordering. The assembled Worker loopback verifies binding behavior and cold loads from D1. Before customer activation, measure production-equivalent CPU, memory, D1 batch size and latency with representative approved release data and its largest rendered stages. [D1 limits](https://developers.cloudflare.com/d1/platform/limits/) · [Workers limits](https://developers.cloudflare.com/workers/platform/limits/)
diff --git a/docs/knowledges/code-standards.md b/docs/knowledges/code-standards.md
index 260c2ef..d361538 100644
--- a/docs/knowledges/code-standards.md
+++ b/docs/knowledges/code-standards.md
@@ -102,3 +102,12 @@ The import, grammar, evidence and readiness tests enforce these patterns.
 ## Engine A local D1 checks
 
 Run `make test-d1-knowledge` for import, review, activation and preview against isolated local D1. CI runs that target through `make test-d1` after `npm ci` in `backend/admin`. Encode release-derived control characters at the CLI output boundary. Keep the pure Engine A crate in host and wasm32 checks. The `knowledge-local` CLI is a host-only workspace member and is excluded from wasm32 check and clippy commands.
+
+## Patterns from SPEC-003b p1 (customer reading persistence)
+
+- Authoritative D1 checks use a fresh primary session. Put authorization, deadline and version preconditions in the mutation statement and test data changed after an earlier read.
+- Prove protected session verifiers with constant-time comparison. Keep raw bearer values out of generic serialization and formatting. The separate response extraction path belongs to the intake grant.
+- Use exact JSON record encodings for bound D1 statements. Snapshot content and policy material need bounded content validation in the store before customer use.
+- Run the full `d1_readings_store` binary on local D1 to check migration preservation, guarded writes, injected write rollback, expiry and both commit orders. The host transport executes the same statement text as the Worker.
+
+The crate tests and review enforce these patterns. Rustfmt and Clippy apply the existing rules.
diff --git a/docs/knowledges/features/reading-session-store.md b/docs/knowledges/features/reading-session-store.md
new file mode 100644
index 0000000..363f7fb
--- /dev/null
+++ b/docs/knowledges/features/reading-session-store.md
@@ -0,0 +1,29 @@
+# Customer reading session store
+
+`backend_client::readings::store` connects the customer Worker to the published Engine A release and the reading lifecycle in D1. The Worker supplies its `DB` binding to `SqlReadingStore::from_d1`. Intake and lifecycle use `Arc<dyn ReadingStore>`. The owner-controlled policy installer uses the separate `PolicyAuthority` interface.
+
+## Authority and replay
+
+A verified intake issues a random 128-bit intake ID and a 256-bit session bearer. The confirming client sends the bearer in the Authorization header and the intake ID in the command. The store persists the intake-bound SHA-256 verifier. Use `SessionBearer::into_response_secret` only when forming the intake grant, and derive `SessionProof` from the header for authorized operations.
+
+Pending clearance expires at completion time plus 600 seconds. A policy or catalog change requires new screening. An active release switch requires confirmation of the new generation while the clearance remains valid. A guarded refresh retains the first deadline.
+
+Start consumes the clearance and stores one reading. An exact selection replay with valid authority retrieves the committed reading until its reading expiry. Changed normalized selections conflict. Retrying a deleted or expired reading cannot create a new one.
+
+## Saved results and cleanup
+
+The reading keeps its original release, normalized context, initial card names and Engine A text. Expansion uses the pinned release and adds one fourth card and its output. A baseline awaiting missing owner data is ineligible for expansion. The private trace stores calculation row keys, scores, applied weights, verdict evidence and missing-knowledge diagnostics. The customer projection contains only the authorized reading. SPEC-003c owns the trace endpoint.
+
+Access expires at the start instant plus 2,592,000 seconds. Authorized deletion and expiry cleanup remove the session, saved output parts and trace together. Cleanup processes up to 100 expired clearances and 100 expired readings per call. Failures can be retried because every access check rejects expired rows independently of cleanup.
+
+## Local verification
+
+Use synthetic release and policy fixtures. From `backend/`, run these commands with the repo's installed local Wrangler.
+
+```sh
+cargo test --locked -p backend-client --test reading_store_types
+cargo test --locked -p backend-client --test reading_release_bounds -- --nocapture --test-threads=1
+cargo test --locked -p backend-client --test d1_readings_store -- --ignored --test-threads=1
+```
+
+See the [architecture](../../architectures/reading-session-store.md), [SPEC-003b](../../specs/SPEC-003b-customer-reading-api.md) and [release storage](../../architectures/engine-a-release-storage.md).
```

## Green

Repeat the three checks above. Expect all to exit successfully.

## Standards

Run `git diff --check`. Expect exit 0.
