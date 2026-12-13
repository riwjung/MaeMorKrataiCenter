# Policy authority and reviewed text

Planner compared owner-controlled private draft installation through D1 with per-isolate configuration. Separate slots were occupied during this comparison.

| Priority | Owner-reviewed file and guarded D1 activation | Worker configuration as policy authority |
| --- | --- | --- |
| Security | Review binds the exact draft SHA-256 and inspected active generation. A primary D1 switch publishes immutable material and the full catalog together. Stored generations and tombstones let the draw transaction reject stale clearance and fallback approvals. | Isolates and staged rollouts can see different versions. An atomic D1 draw guard would still require an authoritative matching policy pointer and revision history. |
| Technical debt | One current policy record and one revision computation path. The private owner CLI reuses P1's SQL contract. | Requires cross-system generation coordination, plus activation invalidation and rollback handling. |
| Implementation speed | Exact command and synthetic evidence are locally testable. | Loading a config is fast by itself. Coordinating it with the atomic draw is a second write. |

Owner-controlled D1 installation wins. Store support verification and typed and fallback review references with the approved material. Keep removal tombstones. A restored suggestion text uses a new revision and has the same approval requirements as a fresh edit. A change to safety inputs advances their review revision, including a return to old values. This prevents old typed launch evidence from authorizing a new behavior change. [D38](../../../decisions/D38.md) · [D42](../../../decisions/D42.md) · [D48](../../../decisions/D48.md) · [D50](../../../decisions/D50.md)
