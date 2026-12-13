---
model: sonnet
effort: medium
reason: "Exact edits to one engine-a module plus a new test file."
---

# Task 01: Engine A publication report (readiness counts)

- **Executor / Coder Rule**:
  1. ALWAYS read [00_OVERVIEW.md](./00_OVERVIEW.md) first before starting execution.
  2. Execute ONLY this single task. When done and verified, terminate so a fresh Executor / Coder agent handles the next task.
  3. Apply exact code below without assumption or improvisation. Order: harness, tests, red, implementation, green, standards check.
  4. Work in `backend/`. Run every command from `backend/` after `export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=4 PATH="$HOME/.cargo/bin:$PATH"`.
  5. The working tree holds uncommitted work of other plans. Never revert, stash, clean or reformat files this task does not list. Do not commit.

## 1. Action Items
- [ ] Create `engine-a/tests/readiness_report.rs`
- [ ] Update `engine-a/src/knowledge/readiness.rs` and `engine-a/src/knowledge.rs`
- [ ] Run red, implement, run green, run the standards check

`publication_report` is the one readiness check used by release reads and by publication (D55). `publication_issues` keeps its behavior and now returns `publication_report(..).issues`, so existing callers (`knowledge-local`, the client Worker) do not change.

Counting rules: `complete` is the number of required fields whose current value has valid evidence. `missing` and `unconfirmed` are the numbers of issues with code `Missing` and `Unconfirmed` after sort and dedup (structural issues such as `cards/deck_size` count as missing). Issues with other codes appear only in `issues`. The release is ready when `issues` is empty.

## 2. Harness

None. The test file builds small synthetic releases inline.

## 3. Tests

### File: `engine-a/tests/readiness_report.rs` 

```rust
use backend_engine_a::knowledge::{
    parse_release_json, publication_issues, publication_report, DiagnosticCode, Evidence, FieldKey,
    ReleaseSnapshot,
};

const RULES_ONLY: &str = r#"{
    "schema_version": 1,
    "release_id": "rules-only",
    "rules": {
        "four_weights":{"numerators":{"past":10,"present":20,"future":30,"expansion":40},"denominator":100},
        "turn_weights":{"numerators":{"past":1,"present":1,"future":1},"denominator":3},
        "bounds":{"low":{"numerator":8,"denominator":2},"middle":{"numerator":11,"denominator":2},"high":{"numerator":7,"denominator":1}}
    }
}"#;

fn rules_field(field: &str) -> FieldKey {
    FieldKey {
        record: "rules".into(),
        field: field.into(),
    }
}

fn evidence(snapshot: &ReleaseSnapshot, field: FieldKey) -> Evidence {
    Evidence {
        value_digest: snapshot.field_digest(&field).unwrap(),
        field,
        actor_id: "staff-1".into(),
        confirmed_at_unix_ms: 1,
        review_ref: "session-1".into(),
    }
}

fn count(report: &backend_engine_a::knowledge::PublicationReport, code: DiagnosticCode) -> u32 {
    u32::try_from(
        report
            .issues
            .iter()
            .filter(|issue| issue.code == code)
            .count(),
    )
    .unwrap()
}

#[test]
fn report_issues_equal_publication_issues_and_counts_match_codes() {
    let snapshot = parse_release_json(br#"{"schema_version":1,"release_id":"empty"}"#).unwrap();
    for first in [false, true] {
        let report = publication_report(&snapshot, &[], first);
        assert_eq!(report.issues, publication_issues(&snapshot, &[], first));
        assert!(!report.is_ready());
        assert_eq!(report.complete, 0);
        assert_eq!(report.missing, count(&report, DiagnosticCode::Missing));
        assert_eq!(
            report.unconfirmed,
            count(&report, DiagnosticCode::Unconfirmed)
        );
        assert!(report.missing > 0);
    }
}

#[test]
fn confirmed_rules_count_as_complete_and_unconfirmed_rules_are_listed() {
    let snapshot = parse_release_json(RULES_ONLY.as_bytes()).unwrap();
    let unconfirmed = publication_report(&snapshot, &[], false);
    assert_eq!(unconfirmed.complete, 0);
    assert_eq!(unconfirmed.unconfirmed, 3);
    for field in ["four_weights", "turn_weights", "bounds"] {
        assert!(unconfirmed
            .issues
            .iter()
            .any(|issue| issue.code == DiagnosticCode::Unconfirmed
                && issue.record == "rules"
                && issue.field == field));
    }

    let proof: Vec<_> = ["four_weights", "turn_weights", "bounds"]
        .into_iter()
        .map(|field| evidence(&snapshot, rules_field(field)))
        .collect();
    let confirmed = publication_report(&snapshot, &proof, false);
    assert_eq!(confirmed.complete, 3);
    assert_eq!(confirmed.unconfirmed, 0);
    assert_eq!(
        confirmed.missing,
        count(&confirmed, DiagnosticCode::Missing)
    );
    assert_eq!(
        confirmed.issues,
        publication_issues(&snapshot, &proof, false)
    );
}

#[test]
fn evidence_for_another_value_is_not_complete() {
    let snapshot = parse_release_json(RULES_ONLY.as_bytes()).unwrap();
    let mut stale = evidence(&snapshot, rules_field("bounds"));
    stale.value_digest = [7; 32];
    let blank_ref = Evidence {
        review_ref: " ".into(),
        ..evidence(&snapshot, rules_field("four_weights"))
    };
    let report = publication_report(&snapshot, &[stale, blank_ref], false);
    assert_eq!(report.complete, 0);
    assert_eq!(report.unconfirmed, 3);
}
```

## 4. Red

```bash
cargo test -p backend-engine-a --test readiness_report
```
Expected: FAIL to compile with `error[E0432]: unresolved imports` naming `backend_engine_a::knowledge::publication_report` (and `PublicationReport` in the helper signature as `error[E0433]`/`E0412`).

## 5. Implementation

### Edit 1: `engine-a/src/knowledge/readiness.rs`, function head

Replace this exact text:

```rust
pub fn publication_issues(
    snapshot: &ReleaseSnapshot,
    evidence: &[Evidence],
    first_publication: bool,
) -> Vec<Diagnostic> {
    let mut issues = Vec::new();
```

with:

```rust
/// Counts and items of the publication readiness check. `complete` counts required fields
/// whose current value has valid evidence; `missing` and `unconfirmed` count the issues with
/// those codes. The release is ready when `issues` is empty.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct PublicationReport {
    pub complete: u32,
    pub missing: u32,
    pub unconfirmed: u32,
    pub issues: Vec<Diagnostic>,
}

impl PublicationReport {
    pub fn is_ready(&self) -> bool {
        self.issues.is_empty()
    }
}

pub fn publication_issues(
    snapshot: &ReleaseSnapshot,
    evidence: &[Evidence],
    first_publication: bool,
) -> Vec<Diagnostic> {
    publication_report(snapshot, evidence, first_publication).issues
}

pub fn publication_report(
    snapshot: &ReleaseSnapshot,
    evidence: &[Evidence],
    first_publication: bool,
) -> PublicationReport {
    let mut issues = Vec::new();
```

### Edit 2: `engine-a/src/knowledge/readiness.rs`, function tail

Replace this exact text (the end of the file):

```rust
    for field in required {
        let code = if snapshot.field_digest(&field).is_none() {
            DiagnosticCode::Missing
        } else if confirmed.contains(&field) {
            continue;
        } else {
            DiagnosticCode::Unconfirmed
        };
        issues.push(Diagnostic::new(code, field.record, field.field));
    }
    issues.sort_unstable();
    issues.dedup();
    issues
}
```

with:

```rust
    let mut complete: u32 = 0;
    for field in required {
        let code = if snapshot.field_digest(&field).is_none() {
            DiagnosticCode::Missing
        } else if confirmed.contains(&field) {
            complete = complete.saturating_add(1);
            continue;
        } else {
            DiagnosticCode::Unconfirmed
        };
        issues.push(Diagnostic::new(code, field.record, field.field));
    }
    issues.sort_unstable();
    issues.dedup();
    let count = |code: DiagnosticCode| {
        u32::try_from(issues.iter().filter(|issue| issue.code == code).count()).unwrap_or(u32::MAX)
    };
    PublicationReport {
        complete,
        missing: count(DiagnosticCode::Missing),
        unconfirmed: count(DiagnosticCode::Unconfirmed),
        issues,
    }
}
```

### Edit 3: `engine-a/src/knowledge.rs`

Replace the line

```rust
pub use readiness::publication_issues;
```

with

```rust
pub use readiness::{publication_issues, publication_report, PublicationReport};
```

## 6. Green + Standards Check

```bash
cargo test -p backend-engine-a --test readiness_report
cargo test -p backend-engine-a --locked
cargo fmt --all --check
cargo clippy -p backend-engine-a --all-targets --locked -- -D warnings
cargo clippy -p backend-engine-a --target wasm32-unknown-unknown --locked -- -D warnings
```
Expected: `test result: ok. 3 passed` for `readiness_report`; every existing engine-a test still passes (including `scenario_42_full_launch_has_312_confirmed_base_scores_and_the_16_exact_contexts`); fmt and both clippy runs report nothing. If `cargo fmt --all --check` reports files outside this task, run `cargo fmt -p backend-engine-a` only and do not touch other crates.
