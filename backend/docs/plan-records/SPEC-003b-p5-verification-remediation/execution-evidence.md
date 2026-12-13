# SPEC-003b p5 execution evidence

- **Date** 2026-12-12 (Asia/Bangkok)
- **Checkout** MaeMorKratai backend checkout with isolated local Wrangler D1
- **Order** Tasks 01–06 at global positions 25–30

| Task | Expected failing check | Result after the exact patch |
| --- | --- | --- |
| 01 Retention storage | Test compilation lacked `PurgeStream` and `purge_stream`. | Six D1 atomic cases and 28 lifecycle cases passed. |
| 02 Retention scheduler | The staged stub lacked `drain` and `Outcome`. | The streaming budget, commit count and partial failure regression passed. |
| 03 Saved-reading HTTP contract | The malformed capture returned 400 where the test required 404. | All four HTTP tests passed. |
| 04 Turnstile and intake events | Compilation lacked the endpoint guard and typed event entry point. | All 73 client-library tests and the loopback Worker passed. |
| 05 Integration evidence | The scheduled cohort seed helper was absent. | 440 workspace host tests, 18 D1 reading tests, the full Worker smoke and independent curl checks passed. |
| 06 Documentation | The p5 code-standards section was absent. | Updated guide, architecture, deployment and code-standards pages passed the documented checks. |

Rustfmt, host and wasm32 Clippy with warnings denied, `make check`, and `git diff --check` passed. The 27 final target files match the exact plan replay.

Task 05 initially selected a stale cached D1 test binary whose embedded `CARGO_MANIFEST_DIR` referred to a planning scratch tree. The execution agent invalidated only the `d1-local` Cargo cache, rebuilt both reading D1 binaries, verified their actual checkout paths and reran the suite serially. The retry used the same source and audited patch.

The verification lane wrote the completed spec and handoff metadata after the local commands passed, before the final evidence write and archive. The coordinating lane confirmed the independent verdict and checked the final status and links after archiving.
