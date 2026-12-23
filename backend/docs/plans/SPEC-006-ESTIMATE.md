# SPEC-006 estimate

[Approved scope](../decisions/D62.md). One local plan, three tasks. About 24k tokens including verification. The separate estimator could not start due to workspace credits. The orchestrator reviewed the repo directly.

| Order | Scope | Shared contract |
|---|---|---|
| 1 | Synthetic intake and ownership | A successful typed recommendation can include summary_proof. Bind exact question, grant, policy and release without persisting text. |
| 2 | Local summary endpoint and tests | POST /v1/readings/{id}/summary. Bearer plus question_text, summary_proof and consent. A one-time reservation belongs to the reading. |
| 3 | Customer UI and mobile tests | Offer choice only on proof. Render validated JSON after successful expansion. Keep original reading and history intact. |

Use existing Node 24, SQLite, browser and TypeScript tooling. No new runtime dependencies or migration for staging. The simulator must use only fixtures, have no access to the live AI binding and run on loopback.
