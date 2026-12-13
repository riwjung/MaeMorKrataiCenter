---
model: haiku
effort: low
reason: Apply three exact documentation blocks.
---

# Task 05. Document the reading lifecycle

Apply after Task 04. Run a documentation presence check before and after the changes. This task adds no runtime behavior or lint rule. Rust's type system separates the customer reading record and the private trace input.

## Harness

Use the existing shell and local check commands.

## Tests

Run this command from `backend/`.

```bash
test -s docs/knowledges/features/customer-reading-lifecycle.md &&
test -s docs/architectures/customer-reading-lifecycle.md &&
rg -q 'SPEC-003b-p3-reading-lifecycle' docs/knowledges/code-standards.md
```

## Red

Expect exit status 1 because the first file is absent.

## Implementation

Create `docs/knowledges/features/customer-reading-lifecycle.md`.

```markdown
# Customer reading lifecycle

Intake provides the browser with an intake ID, a bearer and its screening deadline. The browser confirms its category, question type and applicable relationship status with the current presented release generation. Sending the confirm request is the first-draw request. Keep the bearer for later calls. Start, retrieval, expansion and deletion require the bearer as session authority. The reading ID identifies the record.

A typed question can reuse its screening when only the eligible selection changes. A predefined suggestion keeps its reviewed pair. Love uses the current release's labeled relationship statuses. A release switch requires the browser to review the new release's options and confirm again. The deadline stays ten minutes after screening completed. Stale policy or revised suggestion text requires fresh intake. Changing the question also requires fresh intake.

A completed confirmation can be replayed with its original selection and valid bearer while the saved reading is accessible. The ten-minute screening deadline applies before the first draw. A different selection in an authorized replay conflicts with the saved choice.

The first draw records distinct past, present and future cards and their Engine A baseline. Expansion records a fourth distinct card and the ordered follow-up with its conclusion. Advice includes its Engine A target position. The default is the future position. A template can select the past or present position. The saved baseline is returned as originally recorded. A stage with missing required knowledge displays “ข้อมูลสำหรับคำอ่านนี้ยังไม่พร้อม”. An unavailable baseline keeps its three cards and prevents expansion. An unavailable expansion keeps its fourth card and the baseline. Repeated expansion retrieves the saved outcome.

Options use the active release. Saved readings use their pinned release's names, statuses and text. Retrieval, expansion and deletion use existing proof without another Turnstile challenge. Access expires at 30 days after start. Authorized deletion ends access and removes output and calculation trace. Automatic cleanup retries failed removal while access stays closed.

[Approved specification](../../specs/SPEC-003b-customer-reading-api.md) · [Lifecycle architecture](../../architectures/customer-reading-lifecycle.md) · [Engine A evaluation](engine-a-evaluation.md)
```

Create `docs/architectures/customer-reading-lifecycle.md`.

```markdown
# Customer reading lifecycle architecture

[ReadingService](../../client/src/readings/lifecycle.rs) reads the authorized confirmation first. A committed result takes precedence over conditions that apply to a pending question. A pending request uses an authoritative active release, current reviewed safety policy and bound source. The service validates the submitted and previously presented generation and the selected pair and status. A guarded refresh records the exact active presentation with the original clearance deadline. It checks screening freshness before returning a release mismatch.

The store guards proof, deadline, release identity and generation, policy and exact source again in the first-write transaction. This write stores three cards, baseline, private trace and replay binding together. A request that races and loses the write uses the authorized result returned by the store. A stale release allows refresh and reconfirmation on that attempt. An expired or outdated screening requires fresh intake. A superseded candidate remains internal.

The draw module uses system entropy and rejects words in the partial tail before reducing modulo the pool size. A drawn key is removed from the pool. The first draw uses the release's 78 keys and expansion excludes all three saved keys.

The expansion service loads the authorized reading before the pinned snapshot. It reconstructs the Engine A baseline using the saved keys and selection. Engine A produces the ordered follow-up and any advice target, and the service keeps the stored baseline text. It commits expansion and trace against the eligible saved baseline. The store returns the authoritative fourth stage. Deletion and expansion follow the store's commit order. If deletion wins, later requests cannot restore that reading.

`AuthorizedReading` carries the customer projection. `TraceRecord` carries the calculation data and diagnostic keys into persistence. The stage result and trace share one persistence transaction and the same retention boundary. Cleanup forwards one bounded store pass. Every authority check enforces expiry separately, including after a failed cleanup. Owner-only trace access belongs to SPEC-003c.

Run `cargo test --locked -p backend-client --lib readings::lifecycle::tests` for service checks with synthetic Engine A releases and controlled store outcomes. p1 covers real local D1 guards, expiry and write ordering. p4 covers the HTTP contract and scheduler composition.

[Engine A architecture](engine-a-evaluation.md) · [Release storage](engine-a-release-storage.md) · [Approved specification](../specs/SPEC-003b-customer-reading-api.md)
```

Append this line under the existing learned rules in `docs/knowledges/code-standards.md`.

```markdown
- 2026-12-11 SPEC-003b-p3-reading-lifecycle: Project Engine A customer text into saved reading stages and calculation evidence into the store's private trace type. Use the pinned snapshot and saved card keys to reconstruct expansion input. Preserve stored baseline text in the customer result. The separate record types enforce the projection boundary.
```

## Green

Re-run the documentation presence check. Expect status 0 and the matching code-standards line. Run the standards checks in [00_OVERVIEW](00_OVERVIEW.md). Expect success.
