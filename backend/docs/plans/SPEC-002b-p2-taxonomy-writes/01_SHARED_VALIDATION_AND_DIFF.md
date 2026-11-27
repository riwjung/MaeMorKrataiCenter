---
model: sonnet
effort: medium
reason: "Complete code supplied; five trait impls with unit tests, no I/O."
---

# Task 01: Taxonomy validation

- **Executor / Coder Rule**:
  1. ALWAYS read [00_OVERVIEW.md](./00_OVERVIEW.md) first before starting execution, and run its Preflight checks.
  2. Execute ONLY this single task. When done and verified, terminate so a fresh Executor / Coder agent handles the next task.
  3. Apply exact code below without assumption or improvisation. Order: harness, tests, red, implementation, green, standards check.
  4. A compile, clippy or rustfmt error in the supplied code is a **plan defect**. Stop and report it as a deviation (workflow 03). Never silence it with `#[allow]`, never improvise a fix. If the error is a p1 signature that differs from the p1 Interface Ledger (`model.rs`, `validate/text.rs`), report that instead of editing p1 files.

Lean environment for every command (from `backend/`):
```bash
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=4 PATH="$HOME/.cargo/bin:$PATH"
```

## 1. Action Items
- [ ] Preflight: confirm p1's `validate/taxonomy.rs` exists (the p1 stub holds one doc line). p2 adds no module and edits no p1 file; changed-field lists come from p1's `write::{all_fields, changed_fields}` (audit-time diff, alphabetical order), so there is no `taxonomy_diff` module.
- [ ] Append to `admin/src/master_data/validate/taxonomy.rs` (tests first, then the five `Validate` impls)
- [ ] Red, implement, green, standards check

## 2. Harness
None. The tests use only the model types and the `Validate` trait from p1.

## 3. Tests

### File: `admin/src/master_data/validate/taxonomy.rs` (append at the end of the file; add no `use` line at the top, because p3 appends to the same file)
```rust
#[cfg(test)]
mod core_taxonomy_tests {
    use crate::master_data::model::{
        CategoryWrite, PositionWrite, SituationWrite, SuggestionCreate, SuggestionRecord,
    };
    use crate::master_data::validate::Validate;

    fn category() -> CategoryWrite {
        CategoryWrite {
            key: "work".to_string(),
            label: "Work".to_string(),
            icon: "W".to_string(),
            hint: "Hint".to_string(),
            sort_order: 20,
        }
    }

    fn situation() -> SituationWrite {
        SituationWrite {
            key: "current_job".to_string(),
            category: Some("work".to_string()),
            label: "Job".to_string(),
            sort_order: 10,
        }
    }

    fn suggestion_create() -> SuggestionCreate {
        SuggestionCreate {
            category: Some("work".to_string()),
            text: "Question".to_string(),
            sort_order: 10,
        }
    }

    fn suggestion_record() -> SuggestionRecord {
        SuggestionRecord {
            id: "work-1".to_string(),
            category: Some("work".to_string()),
            text: "Question".to_string(),
            sort_order: 10,
        }
    }

    fn position() -> PositionWrite {
        PositionWrite {
            key: "past".to_string(),
            label: "Past".to_string(),
            sort_order: 10,
        }
    }

    #[test]
    fn category_rules() {
        assert!(category().validate().is_ok());

        let mut c = category();
        c.key = "Work".to_string();
        assert_eq!(c.validate().unwrap_err().field, "key");

        let mut c = category();
        c.label = "   ".to_string();
        assert_eq!(c.validate().unwrap_err().field, "label");

        let mut c = category();
        c.icon = String::new();
        assert_eq!(c.validate().unwrap_err().field, "icon");

        let mut c = category();
        c.hint = "x".repeat(201);
        assert_eq!(c.validate().unwrap_err().field, "hint");

        let mut c = category();
        c.label = "a\u{0007}b".to_string();
        assert_eq!(c.validate().unwrap_err().field, "label");

        let mut c = category();
        c.sort_order = 10_001;
        assert_eq!(c.validate().unwrap_err().field, "sort_order");

        let mut c = category();
        c.sort_order = -1;
        assert_eq!(c.validate().unwrap_err().field, "sort_order");
    }

    #[test]
    fn situation_rules_reject_love_and_accept_uncategorized() {
        assert!(situation().validate().is_ok());

        let mut s = situation();
        s.category = None;
        assert!(s.validate().is_ok());

        let mut s = situation();
        s.category = Some("love".to_string());
        assert_eq!(s.validate().unwrap_err().field, "category");

        let mut s = situation();
        s.category = Some("Bad Key".to_string());
        assert_eq!(s.validate().unwrap_err().field, "category");

        let mut s = situation();
        s.key = "1st".to_string();
        assert_eq!(s.validate().unwrap_err().field, "key");

        let mut s = situation();
        s.label = String::new();
        assert_eq!(s.validate().unwrap_err().field, "label");

        let mut s = situation();
        s.sort_order = 10_001;
        assert_eq!(s.validate().unwrap_err().field, "sort_order");
    }

    #[test]
    fn suggestion_create_rules_allow_love_and_null_category() {
        assert!(suggestion_create().validate().is_ok());

        let mut s = suggestion_create();
        s.category = Some("love".to_string());
        assert!(s.validate().is_ok());

        let mut s = suggestion_create();
        s.category = None;
        assert!(s.validate().is_ok());

        let mut s = suggestion_create();
        s.category = Some("Bad".to_string());
        assert_eq!(s.validate().unwrap_err().field, "category");

        let mut s = suggestion_create();
        s.text = String::new();
        assert_eq!(s.validate().unwrap_err().field, "text");

        let mut s = suggestion_create();
        s.text = "x".repeat(201);
        assert_eq!(s.validate().unwrap_err().field, "text");

        let mut s = suggestion_create();
        s.sort_order = 10_001;
        assert_eq!(s.validate().unwrap_err().field, "sort_order");
    }

    #[test]
    fn suggestion_record_id_rules() {
        assert!(suggestion_record().validate().is_ok());

        let mut s = suggestion_record();
        s.id = "3f2b8c1e-5d4a-4c1b-9e7a-0a1b2c3d4e5f".to_string();
        assert!(s.validate().is_ok());

        let mut s = suggestion_record();
        s.id = String::new();
        assert_eq!(s.validate().unwrap_err().field, "id");

        let mut s = suggestion_record();
        s.id = "x".repeat(65);
        assert_eq!(s.validate().unwrap_err().field, "id");

        let mut s = suggestion_record();
        s.id = "a\nb".to_string();
        assert_eq!(s.validate().unwrap_err().field, "id");

        let mut s = suggestion_record();
        s.text = "a\u{0007}b".to_string();
        assert_eq!(s.validate().unwrap_err().field, "text");
    }

    #[test]
    fn position_rules() {
        assert!(position().validate().is_ok());

        let mut p = position();
        p.key = "Past".to_string();
        assert_eq!(p.validate().unwrap_err().field, "key");

        let mut p = position();
        p.label = " ".to_string();
        assert_eq!(p.validate().unwrap_err().field, "label");

        let mut p = position();
        p.sort_order = 10_001;
        assert_eq!(p.validate().unwrap_err().field, "sort_order");
    }
}
```

## 4. Red (run before implementing)
```bash
cargo test -p backend-admin --lib taxonomy
```
Expected: FAIL to compile. For `validate/taxonomy.rs`: `error[E0599]: no method named validate found for struct CategoryWrite` (the trait is implemented for none of the five types). No test runs.

## 5. Implementation

### File: `admin/src/master_data/validate/taxonomy.rs` (append this block ABOVE the `#[cfg(test)] mod core_taxonomy_tests` block, at the end of the existing file content; no `use` lines, all paths are written out)
```rust
fn taxonomy_optional_key(
    field: &'static str,
    value: Option<&str>,
) -> Result<(), super::Violation> {
    match value {
        Some(key) => super::text::key(field, key),
        None => Ok(()),
    }
}

fn taxonomy_suggestion_body(
    category: Option<&str>,
    text: &str,
    sort_order: i64,
) -> Result<(), super::Violation> {
    taxonomy_optional_key("category", category)?;
    super::text::short_text("text", text)?;
    super::text::sort_order("sort_order", sort_order)
}

impl super::Validate for crate::master_data::model::CategoryWrite {
    fn validate(&self) -> Result<(), super::Violation> {
        super::text::key("key", &self.key)?;
        super::text::short_text("label", &self.label)?;
        super::text::short_text("icon", &self.icon)?;
        super::text::short_text("hint", &self.hint)?;
        super::text::sort_order("sort_order", self.sort_order)
    }
}

impl super::Validate for crate::master_data::model::SituationWrite {
    fn validate(&self) -> Result<(), super::Violation> {
        super::text::key("key", &self.key)?;
        taxonomy_optional_key("category", self.category.as_deref())?;
        if self.category.as_deref() == Some("love") {
            return Err(super::Violation {
                field: "category",
                rule: "must not be love, love situations come from love statuses",
            });
        }
        super::text::short_text("label", &self.label)?;
        super::text::sort_order("sort_order", self.sort_order)
    }
}

impl super::Validate for crate::master_data::model::SuggestionCreate {
    fn validate(&self) -> Result<(), super::Violation> {
        taxonomy_suggestion_body(self.category.as_deref(), &self.text, self.sort_order)
    }
}

impl super::Validate for crate::master_data::model::SuggestionRecord {
    fn validate(&self) -> Result<(), super::Violation> {
        let length = self.id.chars().count();
        if length == 0
            || length > super::text::SUGGESTION_ID_MAX
            || self.id.chars().any(char::is_control)
        {
            return Err(super::Violation {
                field: "id",
                rule: "1 to 64 characters, no control characters",
            });
        }
        taxonomy_suggestion_body(self.category.as_deref(), &self.text, self.sort_order)
    }
}

impl super::Validate for crate::master_data::model::PositionWrite {
    fn validate(&self) -> Result<(), super::Violation> {
        super::text::key("key", &self.key)?;
        super::text::short_text("label", &self.label)?;
        super::text::sort_order("sort_order", self.sort_order)
    }
}
```

## 6. Green + Standards Check
```bash
cargo test -p backend-admin --lib taxonomy
cargo fmt --all
cargo fmt --all --check
cargo clippy -p backend-admin --all-targets --locked -- -D warnings
! grep -n "allow(" admin/src/master_data/validate/taxonomy.rs
```
Expected: the five new tests pass (the filter `taxonomy` also runs p1's own tests whose path contains `taxonomy`, if any, and they pass too). The five new test names are `category_rules`, `situation_rules_reject_love_and_accept_uncategorized`, `suggestion_create_rules_allow_love_and_null_category`, `suggestion_record_id_rules`, `position_rules`. Run `cargo fmt --all` twice if the first run changes files, then `--check` must print nothing. Clippy reports no warnings. The grep prints nothing.
