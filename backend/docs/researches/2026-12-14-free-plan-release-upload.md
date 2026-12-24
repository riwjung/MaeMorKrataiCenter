# Knowledge release uploads on Workers Free

## Evidence

The admin Worker accepted every synthetic staging request and D1 stored every byte. The Worker CPU measurements differed even for equal input sizes. Success on a single request did not establish Free-plan headroom.

| Staging release upload | Worker CPU | D1 write span |
|---|---:|---:|
| Original route, 2 MiB | 435 ms | 369 ms |
| Optimized route, 2 MiB | 152 ms | No traced write measurement |
| Optimized route, 838,840 bytes, two requests | 228 ms and 84 ms | No traced write measurement |
| Optimized route, 68-byte control | 9 ms | No traced write measurement |

The optimized route avoids field-digest and canonical JSON construction for files with no evidence to copy. It binds the chunk payload as hex text so D1 decodes the BLOB. That improvement still leaves the complete upload above the budget. The measurements establish end-to-end costs, without a breakdown of how much CPU each parsing, authentication or binding operation consumed. [Staging measurements](../../HANDOFF.md)

Workers Free budgets 10 ms of CPU per HTTP request. Workflows Free also budgets 10 ms per step and imposes separate limits on persisted state, steps and subrequests. D1 applies its bound value and statement limits per statement, with one query charged to the Worker per batch. D1 batches run as a transaction. [Workers limits](https://developers.cloudflare.com/workers/platform/limits/#cpu-time) · [Workflows limits](https://developers.cloudflare.com/workflows/reference/limits/) · [D1 limits](https://developers.cloudflare.com/d1/platform/limits/) · [D1 batch semantics](https://developers.cloudflare.com/d1/worker-api/d1-database/#batch)

## Architecture choices

| Approach | Security and correctness | Implementation and operation |
|---|---|---|
| Browser advances bounded server jobs stored in D1 | Every advance uses the admin API and a D1 checkpoint. Committing a validated file is a guarded transaction with the release audit event. | Uses the existing Worker and D1. Processing pauses while the tab is closed and resumes later. Authenticated requests must fit the same CPU budget. |
| Cloudflare Workflows advances bounded jobs stored in D1 | A Workflow still needs verified job identity, checkpointed writes and the same final guard. | The job can run after the tab closes. Adds a binding, workflow lifecycle and subrequest budgeting. It still needs a per-step CPU benchmark on Free. |
| Upload parts and then validate the assembled file in one request | Existing whole-file checks could be reused directly. | The final request would still read and parse the whole file. This leaves the measured CPU problem unresolved. |

The draft proposes the browser-driven option. The validation slice size and request count require a staging spike. Direct remote D1 importing and treating browser-produced validation as authoritative conflict with the current admin API boundary. [D55](../decisions/D55.md)

## Storage spike

A disposable SQLite 3.55.0 database used the existing auth and knowledge migrations. It stored a synthetic 2,097,152-byte Thai JSON fixture in 256 parts of 8 KiB. SQL coalesced them into 64 existing-format 32 KiB BLOBs. The final insert copied database rows without rebinding the upload body. Read-back matched the original bytes exactly. An injected audit-key collision rolled back the draft, payload rows and job status. A retry after a successful transaction produced one release and one upload audit event.

The spike establishes SQL shape and atomicity on local SQLite. It did not implement Engine A validation, a remote Worker, resumable authentication or CPU measurement. In particular, 8 KiB is an input candidate for the first Free-plan spike. It is not a production limit or a claim that 8 KiB requests fit within Free.
