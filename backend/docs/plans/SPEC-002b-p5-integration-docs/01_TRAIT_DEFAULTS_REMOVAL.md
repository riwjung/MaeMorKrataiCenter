---
model: sonnet
effort: medium
reason: "Complete test code supplied; the edit deletes one stub helper and three #[ignore] lines; a compile error exposes a plan defect in p2 to p4."
---

# Task 01: Remove the last stub (`store::not_implemented`) and enable the write auth scenarios

- **Executor / Coder Rule**:
  1. ALWAYS read [00_OVERVIEW.md](./00_OVERVIEW.md) first before starting execution.
  2. Execute ONLY this single task. When done and verified, terminate so a fresh Executor / Coder agent handles the next task.
  3. Apply exact code below without assumption or improvisation. Order: harness, tests, red, implementation, green, standards check.
  4. A compile, clippy or rustfmt error in this task is a **plan defect**. Stop and report it as a deviation (workflow 03). Never silence it with `#[allow]`, never improvise a fix. In particular, if deleting `not_implemented` makes any file fail to compile, that file is a leftover stub of plan p2, p3 or p4: report the file and the function name.

**Preconditions:** plans p1 to p4 are merged and verified on their own. `admin/src/master_data/store.rs` declares `trait MasterDataStore` with 4 read methods and 25 write methods (Shared Contract 3.2). p1 declared them **without default bodies** (each ends in `;`), so no default body has to be removed. The only stub machinery p1 left is the helper `pub fn not_implemented(op: &str) -> AppError` at the end of `store.rs` (its body contains the text `not implemented`), which p1's entity stubs called until p2, p3 and p4 replaced them. p1 also left three tests in `admin/tests/spec_002b/foundation.rs` marked `#[ignore = "enabled by SPEC-002b-p5 once every write route exists"]`: `scenario_8_writes_without_a_token_are_401`, `scenario_9_writes_with_a_user_token_are_403`, `scenario_10_writes_with_an_inactive_admin_are_403`.

Lean environment for every cargo command in this task:

```bash
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=4 PATH="$HOME/.cargo/bin:$PATH"
```

## 1. Action Items
- [ ] Create `admin/tests/spec_002b_integration/main.rs` and `admin/tests/spec_002b_integration/store_contract.rs`
- [ ] Run the tests (red: the stub-marker scan fails on `not_implemented`)
- [ ] Check that no adapter still calls `not_implemented(`, then delete the helper and its doc comment from `admin/src/master_data/store.rs`
- [ ] Remove the three `#[ignore = "enabled by SPEC-002b-p5 ..."]` lines from `admin/tests/spec_002b/foundation.rs`
- [ ] Run the tests (green), `cargo fmt`, clippy, wasm check

## 2. Harness

### File: `admin/tests/spec_002b_integration/main.rs` (new, full content)
```rust
//! SPEC-002b plan p5: checks that run after the entity plans (p2 to p4) are merged.
//! Each module is one check. Later p5 tasks append their `mod` line below.

mod store_contract;
```

## 3. Tests

### File: `admin/tests/spec_002b_integration/store_contract.rs` (new, full content)
```rust
//! The `MasterDataStore` trait has no default method bodies, and no stub marker is left in `admin/src`.

use std::fs;
use std::path::Path;

const STORE_SOURCE: &str = include_str!("../../src/master_data/store.rs");

/// Method names fixed by Shared Contract 3.2 (4 reads and 25 writes).
const EXPECTED_METHODS: [&str; 29] = [
    "admin_card_art",
    "admin_cards",
    "admin_daily",
    "admin_reading_config",
    "create_card",
    "create_card_art",
    "create_category",
    "create_daily_card",
    "create_love_status",
    "create_position",
    "create_situation",
    "create_suggestion",
    "delete_card",
    "delete_card_art",
    "delete_category",
    "delete_daily_card",
    "delete_love_status",
    "delete_position",
    "delete_situation",
    "delete_suggestion",
    "update_card",
    "update_card_art",
    "update_category",
    "update_daily_card",
    "update_daily_metadata",
    "update_love_status",
    "update_position",
    "update_situation",
    "update_suggestion",
];

fn trait_body() -> &'static str {
    let start = STORE_SOURCE
        .find("trait MasterDataStore")
        .expect("store.rs declares trait MasterDataStore");
    let rest = &STORE_SOURCE[start..];
    let end = rest
        .find("\n}\n")
        .expect("the trait ends with a closing brace in column 0");
    &rest[..end]
}

/// Returns (names declared with `;`, names that have a `{ ... }` body).
fn classify_methods() -> (Vec<String>, Vec<String>) {
    let mut required = Vec::new();
    let mut with_default = Vec::new();
    for part in trait_body().split("async fn ").skip(1) {
        let name = part.split('(').next().unwrap_or_default().trim().to_string();
        match part.chars().find(|c| *c == ';' || *c == '{') {
            Some(';') => required.push(name),
            _ => with_default.push(name),
        }
    }
    (required, with_default)
}

#[test]
fn store_trait_declares_every_method_without_a_default_body() {
    let (required, with_default) = classify_methods();
    assert!(
        with_default.is_empty(),
        "methods that still have a default body: {with_default:?}"
    );
    assert_eq!(required.len(), EXPECTED_METHODS.len(), "declared: {required:?}");
}

#[test]
fn store_trait_method_names_match_the_shared_contract() {
    let (mut required, with_default) = classify_methods();
    required.extend(with_default);
    required.sort();
    assert_eq!(required, EXPECTED_METHODS.to_vec());
}

fn collect_stub_markers(dir: &Path, hits: &mut Vec<String>) {
    for entry in fs::read_dir(dir).expect("read source directory") {
        let path = entry.expect("directory entry").path();
        if path.is_dir() {
            collect_stub_markers(&path, hits);
            continue;
        }
        if path.extension().and_then(|e| e.to_str()) != Some("rs") {
            continue;
        }
        let text = fs::read_to_string(&path).expect("read source file");
        for (index, line) in text.lines().enumerate() {
            if line.to_ascii_lowercase().contains("not implemented") {
                hits.push(format!("{}:{}", path.display(), index + 1));
            }
        }
    }
}

#[test]
fn no_stub_marker_is_left_in_admin_sources() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut hits = Vec::new();
    collect_stub_markers(&root, &mut hits);
    assert!(hits.is_empty(), "stub markers left in admin/src: {hits:#?}");
}
```

## 4. Red
```bash
cargo test -p backend-admin --test spec_002b_integration --locked
```
Expected: `no_stub_marker_is_left_in_admin_sources` FAILS and lists `admin/src/master_data/store.rs:<line>` once (the `format!("{op} not implemented")` line of `not_implemented`). `store_trait_declares_every_method_without_a_default_body` and `store_trait_method_names_match_the_shared_contract` PASS at once, because p1 declared the trait without defaults; they stay as regression pins. Expected summary: `1 failed; 2 passed`.

If a method-name or default-body test fails, p1, p2, p3 or p4 changed the trait: stop and report the difference (plan defect). If the stub scan lists any file other than `store.rs`, that file is a leftover stub of p2, p3 or p4: stop and report it.

## 5. Implementation

1. Make sure no caller is left. This must print nothing:
```bash
grep -rn "not_implemented(" admin/src | grep -v "admin/src/master_data/store.rs"
```
If it prints a line, that adapter function is an unreplaced stub of p2, p3 or p4: stop and report it.

2. In `admin/src/master_data/store.rs`, delete the helper together with the doc comment above it (the two `///` lines, the `pub fn not_implemented` signature, its one-line body and the closing brace), and the blank line before the doc comment. After the edit the file ends with the closing brace of the trait, in column 0, followed by a newline:
```rust
/// Body of an entity stub until its owner plan implements it. SPEC-002b-p5 checks with
/// `grep -rn "not_implemented(" admin/src/adapters` that no stub remains.
pub fn not_implemented(op: &str) -> AppError {
    AppError::internal(format!("{op} not implemented"))
}
```
`AppError` stays imported, because the trait signatures use it. Do not touch any trait method or any signature.

3. In `admin/tests/spec_002b/foundation.rs`, delete each of the three lines
```rust
#[ignore = "enabled by SPEC-002b-p5 once every write route exists"]
```
(one directly above each of `scenario_8_writes_without_a_token_are_401`, `scenario_9_writes_with_a_user_token_are_403`, `scenario_10_writes_with_an_inactive_admin_are_403`). Nothing else in that file changes. These tests loop over p1's `WRITE_OPERATIONS` (25 write operations) and now find a real route for each.
```bash
grep -n "enabled by SPEC-002b-p5" admin/tests/spec_002b/foundation.rs || echo "no ignore left"
```

4. Run rustfmt, twice if the second run still changes files:
```bash
cargo fmt --all
cargo fmt --all --check
```

Now confirm `admin/tests/spec_002b_integration/main.rs` is exactly the file from section 2.

## 6. Green + Standards Check
```bash
cargo test -p backend-admin --test spec_002b_integration --locked
cargo test -p backend-admin --test spec_002b --locked
cargo test -p backend-admin --locked
cargo fmt --all --check
cargo clippy -p backend-admin --all-targets --locked -- -D warnings
cargo check -p backend-admin --target wasm32-unknown-unknown --locked
grep -rn "not implemented" admin/src || echo "no stub markers"
```
Expected: the integration binary reports `3 passed; 0 failed`; `spec_002b` reports `0 failed; 0 ignored` and includes the three write auth scenarios (96 tests in total once p1 to p4 are merged: p1 11, p2 49, p3 13, p4 23; a different total means a plan changed its test list, report it); the full admin test run reports `0 failed` (the D1 tests stay ignored); fmt and clippy print nothing; the wasm check ends with `Finished`; the grep prints `no stub markers`.

If a write auth scenario fails with a status other than 401 or 403, the route of the named operation is missing or its extractor order is wrong: report the operation (plan defect of p2, p3 or p4). If `cargo test -p backend-admin` fails to compile with `cannot find function not_implemented`, report the file (leftover stub).
