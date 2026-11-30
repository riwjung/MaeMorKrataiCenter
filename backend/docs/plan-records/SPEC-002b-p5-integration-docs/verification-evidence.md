# SPEC-002b verification evidence (plan p5)

- Date: 2026-11-29
- Rust: rustc 1.100.0 (0ef1bc386 2026-11-09)
- wrangler: 4.169.1 (run from admin/)
- Environment: lean cargo env from task 05 (CARGO_PROFILE_DEV_DEBUG=0, CARGO_PROFILE_TEST_DEBUG=0, CARGO_INCREMENTAL=0, CARGO_BUILD_JOBS=4). Commands run one at a time, from backend/. All runs local only; no [CLOUD] target, no deploy, no --remote.

| # | Command | Result |
| :--- | :--- | :--- |
| 1 | `cargo fmt --all --check` | clean (no output, exit 0) |
| 2 | `cargo clippy --workspace --all-targets --locked -- -D warnings` | PASS, ends `Finished` (exit 0), 0 warnings |
| 3 | `cargo clippy --workspace --exclude create-user --exclude seed-build --exclude d1-local --target wasm32-unknown-unknown --locked -- -D warnings` | PASS, ends `Finished` (exit 0), 0 warnings |
| 4 | `make check` | PASS, ends `Finished` (exit 0) |
| 5 | `cargo test --workspace --locked` | PASS (exit 0). Total 343 passed, 0 failed, 76 ignored (see breakdown) |
| 6 | `cargo test -p backend-admin --test spec_002b_integration --locked` | 13 passed, 0 failed |
| 7 | `make test-d1` | PASS (exit 0). d1_write 65 passed, 0 failed (1 filtered out); client d1_master_data_sql 1 passed; seed-build d1 10 passed, 0 failed. d1_write ran 939.41 s |
| 8 | `make smoke-local` | PASS (exit 0). 70 ok lines, 0 FAIL lines. Final line `smoke-local: all checks passed`. 11 s |
| 9 | `make smoke-admin-local` | PASS (exit 0). 375 ok lines, 0 FAIL lines. Final line `smoke-admin-local: all checks passed`. `ok    restore: local D1 matches the seeded state taken before the run`. 30 s |
| 10 | `cargo test -p backend-admin --test spec_002b_integration --locked every_spec_002b_scenario_has_a_named_test` | 1 passed, 0 failed (12 filtered out) |

Test breakdown for command 5 (every `test result:` line, 0 failed on all):

| Binary | Passed | Ignored |
| :--- | :--- | :--- |
| backend-admin lib (unittests) | 136 | 0 |
| backend-admin d1_write | 1 | 65 |
| backend-admin spec_001_scenarios | 6 | 0 |
| backend-admin spec_002b | 96 | 0 |
| backend-admin spec_002b_integration | 13 | 0 |
| backend-client lib | 20 | 0 |
| backend-client d1_master_data_sql | 0 | 1 |
| backend-client spec_001_scenarios | 5 | 0 |
| backend-client spec_002a_scenarios | 13 | 0 |
| backend-client spec_002a_seed_scenarios | 6 | 0 |
| backend-master-data lib | 6 | 0 |
| create-user main | 3 | 0 |
| d1-local lib | 0 | 0 |
| seed-build lib | 5 | 0 |
| seed-build main | 3 | 0 |
| seed-build d1 | 0 | 10 |
| seed-build migrations_ddl_only | 3 | 0 |
| seed-build seed_files | 7 | 0 |
| seed-build seed_validation | 20 | 0 |
| doc-tests (empty binaries) | 0 | 0 |

Totals are the sums of the printed lines: passed 343 (136+1+6+96+13+20+5+13+6+6+3+5+3+3+7+20), ignored 76 (65+1+10).

Read-only checks:
- `grep -rn "not implemented" admin/src`: no stub markers
- `grep -n -- '--remote' scripts/smoke-admin-master-data.sh`: smoke has no remote flag
- `git status --short` (run in backend/): only unrelated pre-existing changes (` M docs/plans/SPEC-002b-PLAN-AUDIT.md`, `?? docs/plans/.obsidian/`). No new or changed source files from this run; this evidence file is the only file written by task 05.

Process check after the run: no wrangler or workerd process running; ports 8788 and 8789 free.

Changed files (from `git status --short`): none from p5 task 05 beyond this evidence file (`docs/plans/SPEC-002b-p5-integration-docs/verification-evidence.md`).

Deviations found during p5: none in the gate. Predicted numbers all matched (spec_002b_integration 13, d1_write 65 ignored with 1 passed on host, make test-d1-write 65 passed, smoke-admin-local 375 checks ok, admin lib 136, spec_001_scenarios 6, spec_002b 96). Note: the first run of the traceability test (command 10) printed no result line through a grep filter; a re-run with full output showed `1 passed`, and that re-run is the recorded result.
