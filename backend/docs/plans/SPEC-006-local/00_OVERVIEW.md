# Local summary

- [x] Bind screened typed input to its grant, server selection and policy. Exercise modified and missing input first.
- [x] Gate the summary on ownership, expansion and atomic allowance. Simulate only fixed fixture outputs and reject mismatches, timeouts and unsafe output.
- [x] Integrate opt-in and cancellation in the customer app. Exercise real browser paths with synthetic data.

## Interface ledger

The synthetic API owns intake, confirm, expansion and summary behind an isolated test server. No dev bypass on the public Worker. The customer app consumes an optional proof and never puts the question in Saved.

## Cross-plan assumptions

No production or provider integration. No session data imported from a real account.

## Proto-spec candidates

None.

## Verification

Five Node tests passed. Run node --test client/summary/summary.test.mjs with Node 24. The local browser ran three opt-ins and a declined case at 360 px. A normal build, member flow and original reading regression passed separately. The synthetic simulator uses an ephemeral key, in-memory sessions, atomic SQLite reservations and exact fixture matching. It does not validate open-ended generation or production quota. The [Thai test set](thai-review.md) awaits human scoring.
