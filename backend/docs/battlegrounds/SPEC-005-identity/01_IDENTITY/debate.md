# Single-use authorization state

SPEC-005 identity, task 01. Resolved on 2026-12-20 by design review.

| Criterion in priority order | Signed flow cookie alone | D1 conditional deletion and browser cookie |
|---|---|---|
| Security | The previous valid cookie could be replayed until expiry. Two requests could reach the token service. | Only one request can delete a valid state bound to that provider and browser. The Worker derives the PKCE verifier from the random browser cookie. D1 holds only digests and a nonce. |
| Maintenance | Requires separate signing secrets and key rotation. | Uses the existing DB with an expiry index. |
| Speed | Saves a D1 operation but needs a replay store to meet the spec. | One statement takes the state before the network call. |

Use conditional deletion. Reject valid cancellations after consuming state. Rotating the member session uses a separate transaction after successful verification.
