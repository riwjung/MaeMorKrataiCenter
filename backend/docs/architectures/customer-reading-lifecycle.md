# Customer reading lifecycle architecture

[ReadingService](../../client/src/readings/lifecycle.rs) reads the authorized confirmation first. A committed result takes precedence over conditions that apply to a pending question. A pending request uses an authoritative active release, current reviewed safety policy and bound source. The service validates the submitted and previously presented generation and the selected pair and status. A guarded refresh records the exact active presentation with the original clearance deadline. It checks screening freshness before returning a release mismatch.

The store guards proof, deadline, release identity and generation, policy and exact source again in the first-write transaction. This write stores three cards, baseline, private trace and replay binding together. A request that races and loses the write uses the authorized result returned by the store. A stale release allows refresh and reconfirmation on that attempt. An expired or outdated screening requires fresh intake. A superseded candidate remains internal.

The draw module uses system entropy and rejects words in the partial tail before reducing modulo the pool size. A drawn key is removed from the pool. The first draw uses the release's 78 keys and expansion excludes all three saved keys.

The expansion service loads the authorized reading before the pinned snapshot. It reconstructs the Engine A baseline using the saved keys and selection. Engine A produces the ordered follow-up and any advice target, and the service keeps the stored baseline text. It commits expansion and trace against the eligible saved baseline. The store returns the authoritative fourth stage. Deletion and expansion follow the store's commit order. If deletion wins, later requests cannot restore that reading.

`AuthorizedReading` carries the customer projection. `TraceRecord` carries the calculation data and diagnostic keys into persistence. The stage result and trace share one persistence transaction and the same retention boundary. Cleanup forwards one bounded store pass. Every authority check enforces expiry separately, including after a failed cleanup. Owner-only trace access belongs to SPEC-003c.

Run `cargo test --locked -p backend-client --lib readings::lifecycle::tests` for service checks with synthetic Engine A releases and controlled store outcomes. p1 covers real local D1 guards, expiry and write ordering. p4 covers the HTTP contract and scheduler composition.

[Engine A architecture](engine-a-evaluation.md) · [Release storage](engine-a-release-storage.md) · [Approved specification](../specs/SPEC-003b-customer-reading-api.md)
