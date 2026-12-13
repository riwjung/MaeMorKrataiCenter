# Confirmation guards and ordered sampling

Plan [SPEC-003b p3](../../../plan-records/SPEC-003b-p3-reading-lifecycle/00_OVERVIEW.md). The Planner compared the following options while the coordinated planning agents occupied the available concurrent slots.

## Confirmation guard

| Option | Security | Technical debt | Implementation |
| --- | --- | --- | --- |
| Read authority, validate, compute and use a guarded store commit | The commit rechecks proof, deadline, release ID and generation, policy identity and exact predefined source. An accessible committed winner takes precedence over pending-only rules. Any candidate remains private until commit. | Rust owns Engine A and presentation logic. D1 owns transaction order and one guarded write. | Requires one explicit result for each guarded outcome and tests at both seams. |
| Hold an application lock while reading, drawing and writing | Isolate-local synchronization cannot guard multiple Workers or D1 mutations. A distributed lock would need fencing and still need proof, expiry and freshness checks at commit. | Adds lock lifecycle, failure and retry paths around reviewed persistence. | Requires infrastructure and fault tests beyond the existing D1 store. |

The guarded store wins. A transaction may observe a commit that preflight did not see. Code returns only the stored winner after that transaction. A guarded release refresh rechecks stale screening and the actual release again. After a write reports a stale release, the request can refresh and reconfirm only. A quick succession of release switches can produce a redacted service error after three observations, leaving the pending record and expiry rules authoritative. [D28](../../../decisions/D28.md) · [D43](../../../decisions/D43.md) · [D46](../../../decisions/D46.md) · [D50](../../../decisions/D50.md)

## Draw implementation

| Option | Security | Technical debt | Implementation |
| --- | --- | --- | --- |
| Rejection sampling with one system random 32-bit word per accepted index and swap removal | Reject the equal-probability tail of the word range before reducing modulo the current pool size. Every card has the same probability at each position. Removal excludes previous cards. Entropy failure terminates the candidate before persistence. | Uses the existing `getrandom` dependency and one integer calculation. A finite rejection limit handles a failing injected source. | Unit tests cover tail rejection, low and high indices, the 78, 77, 76 and 75 bounds and invalid deck state. |
| Shuffle the whole deck with a new random-distribution dependency | The distribution can be uniform if configured with a system RNG. The customer needs only the first three draws and a later fourth draw. | Adds a dependency and touches the shared lockfile boundary. Stores or discards a sequence that is unnecessary for customer continuity. | Requires additional wasm and lockfile verification. |

Rejection sampling with swap removal wins. The release enumeration supplies the pool. Expansion starts a new draw from the pinned release's eligible complement. The stored fourth card is the replay authority. [D23](../../../decisions/D23.md) · [D44](../../../decisions/D44.md)
