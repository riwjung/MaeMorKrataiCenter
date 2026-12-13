# SPEC-003b p1 verification feedback

- **Verified on** 2026-12-11
- **Result** FAIL on retention under load. Coordinate this change with [p4](../SPEC-003b-p4-client-api-verification/failure-feedback.md).

## V003B-01 automatic deletion can fall behind indefinitely

D39 and D45 require automatic removal of expired readings and traces. AC45 covers timely loss of access and physical cleanup. Reads close at the deadline. Physical cleanup selects at most 100 readings per pass, the Worker executes one pass every 15 minutes, and admission has no corresponding global limit. Approved predefined fallback can admit questions across many IPs without using model quota. A sustained expiry rate over 400 per hour leaves a growing queue of customer results and traces. [D39](../../decisions/D39.md) · [D45](../../decisions/D45.md) · [Cleanup SQL](../../../client/src/readings/store/cleanup.rs#L15) · [Worker composition](../../../client/src/adapters/reading_services.rs#L85)

An isolated SQLite check applied migrations 0003 and 0004 with foreign keys enabled and exercised the production delete statement. It gave each of 500 synthetic readings one stage part and trace per hour and ran four scheduled passes against each hourly cohort. After successive hours, 100, 200 and 300 expired readings remained with matching part and trace counts. No real release or question data was used.

Plan a bounded cleanup strategy with capacity tied to the supported admission volume and explicit handling of backlog or failed passes. Keep the expiry predicates that close access immediately and preserve atomic deletion of the reading, parts and trace. Test a backlog exceeding a single batch, ongoing expirations, and failure followed by catch-up.
