# Battleground debate for the retention scheduler

- **Plan** SPEC-003b p5 verification remediation
- **Task** 02
- **Date** 2026-12-12
- **Status** RESOLVED

V003B-01 found that expired rows accumulated because the current schedule could remove only 400 readings per hour. Access checks already enforce the expiry deadline.

| Approach | Security | Technical debt | Speed |
| --- | --- | --- | --- |
| Increase cron frequency and keep one combined pass | Increases nominal throughput. A failed pass can keep the other stream from making progress. Missed ticks reduce catch-up capacity. | Keeps the existing combined cleanup contract. | Smallest patch. |
| Run independent bounded streams in the existing Worker | A failed batch preserves committed counts and leaves the other stream eligible. Oldest-first indexed passes make progress across invocations. | Keeps one Worker and D1. Adds a small scheduler and bounded events. | Local D1 and Worker fixtures can reproduce interruption and retry. |
| Add a dedicated queue or Durable Object | Can isolate cleanup work and coordinate it. | Adds another runtime, state and recovery operations. | Requires additional provisioning and integration. |

The plan uses independent streams on the existing Worker. It preserves atomic cascades, records committed deletions, and bounds work to eight passes per stream per five-minute tick. The local fixture tests catch-up, failure recovery and overlapping requests. The runbook records the separate launch measurements for CPU and account-level D1 headroom.
