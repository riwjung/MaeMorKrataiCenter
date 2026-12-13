---
model: sonnet
effort: medium
reason: "One new characterization test file with exact code; no production change."
---

# Task 01: Pin the CLI output before the re-point

- **Executor / Coder Rule**:
  1. ALWAYS read [00_OVERVIEW.md](./00_OVERVIEW.md) first before starting execution.
  2. Execute ONLY this single task. When done and verified, terminate so a fresh Executor / Coder agent handles the next task.
  3. Apply exact code below without assumption or improvisation.
  4. Run this task on the code as it is now, before tasks 02 and 03. It must not depend on `backend-knowledge-store`.
  5. Never revert, stash, clean or reformat files outside `tools/knowledge-local/tests/d1/`.

## 1. Objective

The estimate requires "CLI behavior, output and `make test-d1-knowledge` unchanged". `tests/d1/preview.rs` already pins `loaded`, `already loaded` and preview text. This task pins the remaining operator-visible messages of the binary (stdout, stderr, exit status) so tasks 02 and 03 are checked against today's output:

| Case | Exit | stdout | stderr |
| :--- | :--- | :--- | :--- |
| invalid release (duplicate card key, as in `tests/d1/import.rs`) | failure | empty | one or more diagnostic lines, then `knowledge-local: invalid release knowledge` |
| first import | success | `loaded` | empty |
| replay of the same release | success | `already loaded` | empty |
| same ID, different content | failure | empty | `knowledge-local: release ID conflict; use a new ID` |
| preview of an unknown release | failure | empty | `knowledge-local: release not found` |
| state directory inside the checkout | failure | empty | `knowledge-local: state directory must be private and outside the checkout` |

## 2. Action items
- [ ] Create `tools/knowledge-local/tests/d1/cli.rs`.
- [ ] Register `mod cli;` in `tools/knowledge-local/tests/d1/main.rs`.
- [ ] Run the new tests against the current code (they pass), then the standards check.

## 3. Harness

None. The test reuses `State` and `minimal` from `tests/d1/main.rs`.

## 4. Tests

### File: `tools/knowledge-local/tests/d1/cli.rs` (new)

```rust
use super::{minimal, State};
use serde_json::json;
use std::path::Path;
use std::process::{Command, Output};

fn cli(args: &[String]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_knowledge-local"))
        .args(args)
        .output()
        .unwrap()
}

fn import(input: &Path, state: &Path) -> Output {
    cli(&[
        "import".into(),
        format!("--input={}", input.display()),
        format!("--state-dir={}", state.display()),
    ])
}

fn failed_with(output: &Output, message: &str) {
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    assert_eq!(
        String::from_utf8_lossy(&output.stderr),
        format!("knowledge-local: {message}\n")
    );
}

#[test]
#[ignore = "needs pinned wrangler and local D1; run with make test-d1-knowledge"]
fn import_and_preview_messages_are_unchanged() {
    let state = State::new();
    let input = state.0.join("release.json");

    std::fs::write(&input, br#"{"schema_version":1,"release_id":"cli","cards":[{"card_key":"k"},{"card_key":"k"}]}"#)
        .unwrap();
    let invalid = import(&input, &state.0);
    assert!(!invalid.status.success());
    assert!(invalid.stdout.is_empty());
    let stderr = String::from_utf8(invalid.stderr).unwrap();
    let lines: Vec<_> = stderr.lines().collect();
    assert!(lines.len() >= 2, "{stderr}");
    assert_eq!(
        lines.last(),
        Some(&"knowledge-local: invalid release knowledge")
    );

    std::fs::write(&input, minimal("cli").to_string()).unwrap();
    let first = import(&input, &state.0);
    assert!(
        first.status.success(),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    assert_eq!(first.stdout, b"loaded\n");
    assert!(first.stderr.is_empty());

    let replay = import(&input, &state.0);
    assert!(replay.status.success());
    assert_eq!(replay.stdout, b"already loaded\n");
    assert!(replay.stderr.is_empty());

    let mut changed = minimal("cli");
    changed["cards"][0]["display_name"] = json!("Changed card");
    std::fs::write(&input, changed.to_string()).unwrap();
    failed_with(
        &import(&input, &state.0),
        "release ID conflict; use a new ID",
    );

    let preview = cli(&[
        "preview".into(),
        "--release=absent".into(),
        "--category=work".into(),
        "--intent=outcome".into(),
        "--past=the-fool".into(),
        "--present=the-fool".into(),
        "--future=the-fool".into(),
        format!("--state-dir={}", state.0.display()),
    ]);
    failed_with(&preview, "release not found");
}

#[test]
fn state_directory_inside_the_checkout_is_refused() {
    let state = State::new();
    let input = state.0.join("release.json");
    std::fs::write(&input, minimal("cli").to_string()).unwrap();
    let checkout = Path::new(env!("CARGO_MANIFEST_DIR"));
    failed_with(
        &import(&input, checkout),
        "state directory must be private and outside the checkout",
    );
}
```

The second test needs no Wrangler: `Store::open` rejects the path before any D1 call, so it is not `#[ignore]`.

### File: `tools/knowledge-local/tests/d1/main.rs`

Replace:

```rust
mod fixtures;
mod import;
```

with:

```rust
mod cli;
mod fixtures;
mod import;
```

## 5. Red

Not applicable in the usual sense: these are characterization tests of current behavior and must pass before the re-point. Each assertion compares an exact string or byte slice, so any change of a message, stream or exit status in tasks 02 and 03 fails them.

## 6. Implementation

None. No production file changes in this task.

## 7. Green + standards check

```bash
cd backend
export CARGO_TARGET_DIR=/private/tmp/mmk-p2-target CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0
cargo test -p knowledge-local --test d1 cli
cargo test -p knowledge-local --test d1 cli -- --ignored --test-threads=1
cargo fmt --all --check
cargo clippy -p knowledge-local --all-targets --locked -- -D warnings
```

Expected:
- First command: `state_directory_inside_the_checkout_is_refused ... ok`, `1 passed; 0 failed; 1 ignored`.
- Second command (needs `npm ci` in `backend/admin`): `import_and_preview_messages_are_unchanged ... ok`.
- fmt and clippy clean. If fmt reports a diff only in `tests/d1/cli.rs`, run `rustfmt --edition 2021 tools/knowledge-local/tests/d1/cli.rs` and re-check.

If any assertion fails on the current code, the table in section 1 is wrong: report the actual output, do not change production code.
