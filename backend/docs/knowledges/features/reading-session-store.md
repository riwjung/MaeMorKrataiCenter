# Customer reading session store

`backend_client::readings::store` connects the customer Worker to the published Engine A release and the reading lifecycle in D1. The Worker supplies its `DB` binding to `SqlReadingStore::from_d1`. Intake and lifecycle use `Arc<dyn ReadingStore>`. The owner-controlled policy installer uses the separate `PolicyAuthority` interface.

## Authority and replay

A verified intake issues a random 128-bit intake ID and a 256-bit session bearer. The confirming client sends the bearer in the Authorization header and the intake ID in the command. The store persists the intake-bound SHA-256 verifier. Use `SessionBearer::into_response_secret` only when forming the intake grant, and derive `SessionProof` from the header for authorized operations.

Pending clearance expires at completion time plus 600 seconds. A policy or catalog change requires new screening. An active release switch requires confirmation of the new generation while the clearance remains valid. A guarded refresh retains the first deadline.

Start consumes the clearance and stores one reading. An exact selection replay with valid authority retrieves the committed reading until its reading expiry. Changed normalized selections conflict. Retrying a deleted or expired reading cannot create a new one.

## Saved results and cleanup

The reading keeps its original release, normalized context, initial card names and Engine A text. Expansion uses the pinned release and adds one fourth card and its output. A baseline awaiting missing owner data is ineligible for expansion. The private trace stores calculation row keys, scores, applied weights, verdict evidence and missing-knowledge diagnostics. The customer projection contains only the authorized reading. SPEC-003c owns the trace endpoint.

Access expires at the start instant plus 2,592,000 seconds. Authorized deletion and expiry cleanup remove the session, saved output parts and trace together. The retention scheduler invokes separate bounded passes for expired clearances and readings. Each D1 batch can remove 100 clearances or 25 readings. Access checks reject expired rows even when deletion has yet to run or failed.

## Local verification

Use synthetic release and policy fixtures. From `backend/`, run these commands with the repo's installed local Wrangler.

```sh
cargo test --locked -p backend-client --test reading_store_types
cargo test --locked -p backend-client --test reading_release_bounds -- --nocapture --test-threads=1
cargo test --locked -p backend-client --test d1_readings_store -- --ignored --test-threads=1
```

See the [architecture](../../architectures/reading-session-store.md), [SPEC-003b](../../specs/SPEC-003b-customer-reading-api.md) and [release storage](../../architectures/engine-a-release-storage.md).
