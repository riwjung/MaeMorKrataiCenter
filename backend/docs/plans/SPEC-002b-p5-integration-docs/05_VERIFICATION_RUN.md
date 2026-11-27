---
model: haiku
effort: low
reason: "Mechanical: run a fixed list of commands one at a time and copy their summary lines into one evidence file."
---

# Task 05: Verification run and evidence file

- **Executor / Coder Rule**:
  1. ALWAYS read [00_OVERVIEW.md](./00_OVERVIEW.md) first before starting execution.
  2. Execute ONLY this single task. When done and verified, terminate so a fresh Executor / Coder agent handles the next task.
  3. Apply exact commands below without assumption or improvisation.
  4. Any failing command is a **plan defect** or a defect of an earlier plan. Record it in the evidence file as `FAILED`, stop, and report it (workflow 03). Never fix source code, never change a test, never use `#[allow]`.

**Preconditions:** tasks 01 to 04 are done. The Mac has 8 GB of memory: run the commands strictly one after another, never in parallel, and stop any `wrangler dev` of your own first.

Lean environment for every cargo command:

```bash
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=4 PATH="$HOME/.cargo/bin:$PATH"
```

## 1. Action Items
- [ ] Run the 10 commands in section 3 in order
- [ ] Write `docs/plans/SPEC-002b-p5-integration-docs/verification-evidence.md` from section 5

## 2. Harness
none

## 3. Tests
Run each command from `backend/`. For each one, keep the last lines of its output (the `test result:` lines, `Finished`, or the final `smoke...` line).

| # | Command | Pass condition |
| :--- | :--- | :--- |
| 1 | `cargo fmt --all --check` | no output |
| 2 | `cargo clippy --workspace --all-targets --locked -- -D warnings` | ends with `Finished`, no warning |
| 3 | `cargo clippy --workspace --exclude create-user --exclude seed-build --exclude d1-local --target wasm32-unknown-unknown --locked -- -D warnings` | ends with `Finished`, no warning |
| 4 | `make check` | ends with `Finished` |
| 5 | `cargo test --workspace --locked` | every `test result:` line says `0 failed` |
| 6 | `cargo test -p backend-admin --test spec_002b_integration --locked` | `13 passed; 0 failed` |
| 7 | `make test-d1` | every `test result:` line says `0 failed`; the `d1_write` binary ran (its line shows `passed`, not `0 passed`) |
| 8 | `make smoke-local` | `smoke-local: all checks passed` |
| 9 | `make smoke-admin-local` | `smoke-admin-local: all checks passed` and `ok    restore: ...` |
| 10 | `cargo test -p backend-admin --test spec_002b_integration --locked every_spec_002b_scenario_has_a_named_test` | `1 passed` |

Then run these read-only checks and keep their output:

```bash
grep -rn "not implemented" admin/src || echo "no stub markers"
grep -n -- '--remote' scripts/smoke-admin-master-data.sh || echo "smoke has no remote flag"
git status --short
```

Expected: `no stub markers`, `smoke has no remote flag`, and a list of changed and new files that contains only paths named in `00_OVERVIEW.md` or in plans p1 to p4 (no `admin/.dev.vars`, no `seed/build/`).

## 4. Red
Not applicable: this task adds no behavior. A failing command is the finding.

## 5. Implementation

### File: `docs/plans/SPEC-002b-p5-integration-docs/verification-evidence.md` (new)
Write this file. Replace each `<...>` with the real value from the run; copy numbers exactly; write `FAILED` plus the first error line for a failed command. Use the real date from `date +%F`.

```markdown
# SPEC-002b verification evidence (plan p5)

- Date: <date +%F>
- Rust: <rustc --version>
- wrangler: <npx wrangler --version, run from admin/>

| # | Command | Result |
| :--- | :--- | :--- |
| 1 | `cargo fmt --all --check` | <clean or FAILED> |
| 2 | `cargo clippy` host, all targets | <clean or FAILED> |
| 3 | `cargo clippy` wasm32 | <clean or FAILED> |
| 4 | `make check` | <ok or FAILED> |
| 5 | `cargo test --workspace --locked` | <total passed>, <total failed>, <total ignored> |
| 6 | `spec_002b_integration` | <passed> passed, <failed> failed |
| 7 | `make test-d1` | <passed> passed, <failed> failed (the `d1_write` binary: <n> passed) |
| 8 | `make smoke-local` | <number of ok lines> ok, <number of FAIL lines> FAIL |
| 9 | `make smoke-admin-local` | <number of ok lines> ok, <number of FAIL lines> FAIL, restore <ok or FAILED> |
| 10 | scenario traceability test | <passed or FAILED> |

Read-only checks: stub markers <none or the hits>; smoke remote flag <none or the hits>.

Changed files (from `git status --short`): <one path per line>

Deviations found during p5: <none, or one line each>
```

Count the `ok` and `FAIL` lines with `grep -c '^ok ' <output file>` and `grep -c '^FAIL ' <output file>` after saving the command output with `tee` (use a file under `/tmp`, for example `make smoke-admin-local 2>&1 | tee /tmp/smoke-admin.out`).

## 6. Green + Standards Check
```bash
test -s docs/plans/SPEC-002b-p5-integration-docs/verification-evidence.md && echo "evidence written"
grep -c "<" docs/plans/SPEC-002b-p5-integration-docs/verification-evidence.md
```
Expected: `evidence written`, then `0` (no placeholder is left).
