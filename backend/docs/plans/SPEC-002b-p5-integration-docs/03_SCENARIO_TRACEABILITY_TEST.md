---
model: haiku
effort: low
reason: "One small test file with complete code; the only judgement is reporting a missing scenario, which the failure message names."
---

# Task 03: Scenario traceability test

- **Executor / Coder Rule**:
  1. ALWAYS read [00_OVERVIEW.md](./00_OVERVIEW.md) first before starting execution.
  2. Execute ONLY this single task. When done and verified, terminate so a fresh Executor / Coder agent handles the next task.
  3. Apply exact code below without assumption or improvisation. Order: harness, tests, red, implementation, green, standards check.
  4. A compile, clippy or rustfmt error in this task is a **plan defect**. Stop and report it as a deviation (workflow 03). Never silence it with `#[allow]`, never improvise a fix. If the test reports a missing scenario, do not add or rename tests: report the scenario id (a plan defect of the plan that owns it, see `00_OVERVIEW.md`).

**Preconditions:** tasks 01 and 02 are done; plans p1 to p4 are merged.

Convention this test enforces (Cross-Plan Assumption 9): every test that proves acceptance scenario N of SPEC-002b is a function named `scenario_<N>_<slug>` (scenario B1 is `scenario_b1_<slug>`), in any file under `admin/tests/`, including `admin/tests/d1_write/`. `spec_001_scenarios.rs` already uses the same pattern.

Lean environment for every cargo command:

```bash
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=4 PATH="$HOME/.cargo/bin:$PATH"
```

## 1. Action Items
- [ ] Create `admin/tests/spec_002b_integration/traceability.rs`
- [ ] Append `mod traceability;` to `admin/tests/spec_002b_integration/main.rs`
- [ ] Run red by mutation, then green, fmt and clippy

## 2. Harness
none

## 3. Tests

### File: `admin/tests/spec_002b_integration/main.rs` (replace with this content)
```rust
//! SPEC-002b plan p5: checks that run after the entity plans (p2 to p4) are merged.
//! Each module is one check. Later p5 tasks append their `mod` line below.

mod store_contract;
mod surface;
mod traceability;
```

### File: `admin/tests/spec_002b_integration/traceability.rs` (new, full content)
```rust
//! Every acceptance scenario of SPEC-002b has at least one test named `scenario_<id>_...`.

use std::fs;
use std::path::Path;

/// Scenarios 7 to 26, 29 and B1 (SPEC-002b section 7, D11 traceability).
pub const SCENARIOS: [&str; 22] = [
    "7", "8", "9", "10", "11", "12", "13", "14", "15", "16", "17", "18", "19", "20", "21", "22",
    "23", "24", "25", "26", "29", "b1",
];

fn read_all_rs(dir: &Path, out: &mut String) {
    for entry in fs::read_dir(dir).expect("read test directory") {
        let path = entry.expect("directory entry").path();
        if path.is_dir() {
            read_all_rs(&path, out);
        } else if path.extension().and_then(|e| e.to_str()) == Some("rs") {
            out.push_str(&fs::read_to_string(&path).expect("read test file"));
            out.push('\n');
        }
    }
}

#[test]
fn every_spec_002b_scenario_has_a_named_test() {
    let tests_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let mut sources = String::new();
    read_all_rs(&tests_dir, &mut sources);
    let missing: Vec<&str> = SCENARIOS
        .iter()
        .copied()
        .filter(|id| !sources.contains(&format!("fn scenario_{id}_")))
        .collect();
    assert!(
        missing.is_empty(),
        "no test named `scenario_<id>_<slug>` for scenarios: {missing:?}"
    );
}

#[test]
fn scenario_list_has_22_unique_ids() {
    let mut ids = SCENARIOS.to_vec();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), 22);
}
```

## 4. Red
Mutation, then revert: in `traceability.rs` change the `"b1"` entry to `"b9"` and run

```bash
cargo test -p backend-admin --test spec_002b_integration --locked traceability
```

Expected: FAIL. `every_spec_002b_scenario_has_a_named_test` fails with `no test named `scenario_<id>_<slug>` for scenarios: ["b9"]`; `scenario_list_has_22_unique_ids` passes. Revert the edit to `"b1"`.

## 5. Implementation
The file in section 3 is the implementation. Run `cargo fmt --all`, then `cargo fmt --all --check` (run the first command twice if the check still reports a diff).

## 6. Green + Standards Check
```bash
cargo test -p backend-admin --test spec_002b_integration --locked
cargo fmt --all --check
cargo clippy -p backend-admin --all-targets --locked -- -D warnings
```
Expected: `13 passed; 0 failed` (3 from task 01, 8 from task 02, 2 here). Fmt and clippy print nothing.

If `every_spec_002b_scenario_has_a_named_test` fails with a real list of ids, stop and report that list. The owner plans (Shared Contract note 15, as aligned by the Plan Auditor; a scenario may have tests in several plans) are: p1: 8, 9, 10, 13, b1; p2: 14, 15, 16, 18, 21, 22, 25, 26; p3: 7, 11, 12, 14, 17, 19, 20, 23, 25, 26, 29; p4: 14, 24, 25, 26.
