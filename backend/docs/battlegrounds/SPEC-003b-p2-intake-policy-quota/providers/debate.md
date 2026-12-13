# Provider wait and response parsing

Planner compared a local deadline with provider cancellation, and independent safety-field parsing with an all-or-nothing decode. Separate slots were occupied during this comparison.

| Priority | Local timer and per-field parse | Provider completion or all-or-nothing decode |
| --- | --- | --- |
| Security | Late or malformed responses cannot open typed intake. A valid stop remains actionable if other fields are absent. Reservation accounting stays conservative after a timeout. | Binding completion may take longer than two seconds. Whole-result shape rejection can hide a valid stop and reach the exact-text fallback. |
| Technical debt | Reuse Workers AI and the existing Turnstile guard. The timer and parser can each be tested locally. | Relies on provider cancellation or complete schema availability, neither of which establishes D41 and D50 behavior. |
| Implementation speed | One typed request, one model future and four independent safety fields. | Less parsing code, but unsafe failure semantics. |

Use the local timer and independent parsing. The binding request carries the question, the fixed prompt and decision schema. No caller identifiers or credentials reach the model. A usable classification is only a recommendation after safety clears. [Clef model](https://developers.cloudflare.com/workers-ai/models/clef/) · [Decision models](https://developers.cloudflare.com/workers-ai/concepts/decision-models/) · [D38](../../../decisions/D38.md) · [D48](../../../decisions/D48.md) · [D50](../../../decisions/D50.md)
