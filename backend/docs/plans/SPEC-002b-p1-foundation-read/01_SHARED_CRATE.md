---
model: sonnet
effort: medium
reason: "Mechanical move of SPEC-002a code into a new crate with an exact script and full new files; regression gates are existing tests."
---

# Task 01: Shared crate `backend-master-data` (D16) and client re-exports

- **Executor / Coder Rule**:
  1. ALWAYS read [00_OVERVIEW.md](./00_OVERVIEW.md) first before starting execution.
  2. Execute ONLY this single task. When done and verified, terminate so a fresh Executor / Coder agent handles the next task.
  3. Apply exact code below without assumption or improvisation. Order: harness, tests, red, implementation, green, standards check.
  4. A compile, clippy or rustfmt error in the supplied code is a plan defect: stop and report it. Never add `#[allow]`, never improvise a fix. `cargo fmt --all` reformatting the supplied code is expected (run it, sometimes twice).

All commands run from `backend/` with the lean environment:
```bash
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=4 PATH="$HOME/.cargo/bin:$PATH"
```

## 1. Action Items
- [ ] Create `master-data/Cargo.toml`, `master-data/src/{lib,order,parse}.rs` (full code below)
- [ ] Run the move script (section 5.2): it creates `master-data/src/rows.rs` and `master-data/src/sql.rs` from the current client files and rewrites `client/src/master_data.rs`
- [ ] Replace the top of `client/src/adapters/d1_master_data.rs` (above `#[cfg(test)]`), add `From<RowsError>` to `client/src/error.rs`, add the dependency to `client/Cargo.toml`, add the member to `Cargo.toml`
- [ ] Red, green (client regression set unchanged), standards check

## 2. Harness
None. The client tests (`cargo test -p backend-client`: 13 + 6 + 1 + 5 integration tests and the unit tests) are the regression harness and must not be edited.

## 3. Tests (new crate unit tests)

### File: `master-data/src/parse.rs` (test module at the end of the file; the full file is in section 5)
The test module is part of the full file in 5.1. It has 4 tests: `parse_rows_decodes_and_rejects`, `missing_daily_meta_is_its_own_error`, `wrong_set_count_names_both_numbers`, `display_texts_match_the_client_messages`.

### File: `master-data/src/order.rs` (test module at the end; full file in 5.1)
2 tests: `orders_by_sort_order_then_key`, `reading_and_daily_orders_differ`.

## 4. Red
```bash
cargo test -p backend-master-data
```
Expected before section 5: FAIL with `error: package ID specification `backend-master-data` did not match any packages`.

## 5. Implementation

### 5.1 New files

#### File: `master-data/Cargo.toml`
```toml
[package]
name = "backend-master-data"
version = "0.1.0"
edition = "2021"
rust-version = "1.85"
publish = false

[lib]
name = "backend_master_data"

[dependencies]
serde = { version = "1", features = ["derive"] }
serde_json = "1"
```

#### File: `master-data/src/lib.rs`
```rust
//! Master-data rows, read SQL and row parsers shared by the `client` and `admin` Workers
//! (D16). The crate has no `worker` dependency and no `#[event]` export, so both Workers
//! link it, and it compiles for the host and for wasm32.

pub mod order;
pub mod parse;
pub mod rows;
pub mod sql;
```

#### File: `master-data/src/order.rs`
```rust
//! Sort helpers shared by the public (client) and admin assembly code. Ties on the sort
//! order are broken by key or id (SPEC-002 section 4.3).

use crate::rows::LoveStatusRow;
use std::cmp::Ordering;

pub fn by_order_then_key(a_order: i64, a_key: &str, b_order: i64, b_key: &str) -> Ordering {
    a_order.cmp(&b_order).then_with(|| a_key.cmp(b_key))
}

pub fn in_reading_order(mut statuses: Vec<LoveStatusRow>) -> Vec<LoveStatusRow> {
    statuses.sort_by(|a, b| {
        by_order_then_key(a.reading_sort_order, &a.key, b.reading_sort_order, &b.key)
    });
    statuses
}

pub fn in_daily_order(mut statuses: Vec<LoveStatusRow>) -> Vec<LoveStatusRow> {
    statuses
        .sort_by(|a, b| by_order_then_key(a.daily_sort_order, &a.key, b.daily_sort_order, &b.key));
    statuses
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status(key: &str, daily: i64, reading: i64) -> LoveStatusRow {
        LoveStatusRow {
            key: key.to_string(),
            daily_label: key.to_string(),
            reading_label: key.to_string(),
            daily_sort_order: daily,
            reading_sort_order: reading,
        }
    }

    #[test]
    fn orders_by_sort_order_then_key() {
        assert_eq!(by_order_then_key(1, "a", 2, "a"), Ordering::Less);
        assert_eq!(by_order_then_key(2, "a", 1, "z"), Ordering::Greater);
        assert_eq!(by_order_then_key(1, "b", 1, "a"), Ordering::Greater);
        assert_eq!(by_order_then_key(1, "a", 1, "a"), Ordering::Equal);
    }

    #[test]
    fn reading_and_daily_orders_differ() {
        let rows = vec![
            status("complicated", 2, 1),
            status("single", 0, 0),
            status("crush", 1, 2),
        ];
        let reading: Vec<String> = in_reading_order(rows.clone())
            .into_iter()
            .map(|s| s.key)
            .collect();
        let daily: Vec<String> = in_daily_order(rows).into_iter().map(|s| s.key).collect();
        assert_eq!(reading, ["single", "complicated", "crush"]);
        assert_eq!(daily, ["single", "crush", "complicated"]);
    }
}
```

#### File: `master-data/src/parse.rs`
```rust
//! Parses the `row_json` strings of the read batches in `crate::sql` into typed rows. Each
//! Worker maps `RowsError` to its own error type.

use crate::rows::{
    CardArtRow, CardRow, CategoryRow, DailyCardRow, DailyMetaRow, DailyRows, LoveStatusRow,
    PositionRow, ReadingCardRows, ReadingConfigRows, SituationRow, SuggestionRow,
};
use serde::de::DeserializeOwned;
use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RowsError {
    /// A `row_json` string does not match its row type.
    Decode(String),
    /// `daily_meta` has no row: the seed has not run.
    MissingDailyMeta,
    /// The batch returned a different number of result sets than it has statements.
    SetCount { expected: usize, got: usize },
}

impl fmt::Display for RowsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Decode(detail) => write!(f, "master-data row decode error: {detail}"),
            Self::MissingDailyMeta => f.write_str("daily_meta row missing; run the seed"),
            Self::SetCount { expected, got } => {
                write!(f, "expected {expected} D1 result sets, got {got}")
            }
        }
    }
}

pub fn parse_rows<T: DeserializeOwned>(rows: &[String]) -> Result<Vec<T>, RowsError> {
    rows.iter()
        .map(|row| serde_json::from_str(row).map_err(|e| RowsError::Decode(e.to_string())))
        .collect()
}

fn exact_sets<const N: usize>(sets: Vec<Vec<String>>) -> Result<[Vec<String>; N], RowsError> {
    let got = sets.len();
    sets.try_into()
        .map_err(|_| RowsError::SetCount { expected: N, got })
}

pub fn reading_cards_from_sets(sets: Vec<Vec<String>>) -> Result<ReadingCardRows, RowsError> {
    let [love_statuses, cards] = exact_sets::<2>(sets)?;
    Ok(ReadingCardRows {
        love_statuses: parse_rows::<LoveStatusRow>(&love_statuses)?,
        cards: parse_rows::<CardRow>(&cards)?,
    })
}

pub fn daily_from_sets(sets: Vec<Vec<String>>) -> Result<DailyRows, RowsError> {
    let [meta, love_statuses, cards] = exact_sets::<3>(sets)?;
    let meta = parse_rows::<DailyMetaRow>(&meta)?
        .into_iter()
        .next()
        .ok_or(RowsError::MissingDailyMeta)?;
    Ok(DailyRows {
        meta,
        love_statuses: parse_rows::<LoveStatusRow>(&love_statuses)?,
        cards: parse_rows::<DailyCardRow>(&cards)?,
    })
}

pub fn card_art_from_sets(sets: Vec<Vec<String>>) -> Result<Vec<CardArtRow>, RowsError> {
    let [art] = exact_sets::<1>(sets)?;
    parse_rows::<CardArtRow>(&art)
}

pub fn reading_config_from_sets(sets: Vec<Vec<String>>) -> Result<ReadingConfigRows, RowsError> {
    let [categories, situations, suggestions, positions, love_statuses] = exact_sets::<5>(sets)?;
    Ok(ReadingConfigRows {
        categories: parse_rows::<CategoryRow>(&categories)?,
        situations: parse_rows::<SituationRow>(&situations)?,
        suggestions: parse_rows::<SuggestionRow>(&suggestions)?,
        positions: parse_rows::<PositionRow>(&positions)?,
        love_statuses: parse_rows::<LoveStatusRow>(&love_statuses)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const STATUS_ROW: &str = r#"{"key":"single","daily_label":"a","reading_label":"b","daily_sort_order":0,"reading_sort_order":0}"#;

    #[test]
    fn parse_rows_decodes_and_rejects() {
        let rows = parse_rows::<LoveStatusRow>(&[STATUS_ROW.to_string()]).unwrap();
        assert_eq!(rows[0].key, "single");
        let err = parse_rows::<LoveStatusRow>(&[r#"{"key":1}"#.to_string()]).unwrap_err();
        assert!(matches!(err, RowsError::Decode(_)), "{err:?}");
    }

    #[test]
    fn missing_daily_meta_is_its_own_error() {
        let err = daily_from_sets(vec![vec![], vec![STATUS_ROW.to_string()], vec![]]).unwrap_err();
        assert_eq!(err, RowsError::MissingDailyMeta);
    }

    #[test]
    fn wrong_set_count_names_both_numbers() {
        let err = reading_cards_from_sets(vec![vec![]]).unwrap_err();
        assert_eq!(
            err,
            RowsError::SetCount {
                expected: 2,
                got: 1
            }
        );
        assert_eq!(
            card_art_from_sets(vec![]).unwrap_err(),
            RowsError::SetCount {
                expected: 1,
                got: 0
            }
        );
    }

    #[test]
    fn display_texts_match_the_client_messages() {
        assert_eq!(
            RowsError::MissingDailyMeta.to_string(),
            "daily_meta row missing; run the seed"
        );
        assert_eq!(
            RowsError::SetCount {
                expected: 5,
                got: 4
            }
            .to_string(),
            "expected 5 D1 result sets, got 4"
        );
        assert!(RowsError::Decode("x".to_string())
            .to_string()
            .starts_with("master-data row decode error: "));
    }
}
```

### 5.2 Move script (run once from `backend/`; it checks every anchor line and aborts on a mismatch)

Save as `$TMPDIR/move_master_data.py` (outside the repo) and run `python3 "$TMPDIR/move_master_data.py"`.
```python
import pathlib, sys

root = pathlib.Path(".")
md_path = root / "client/src/master_data.rs"
d1_path = root / "client/src/adapters/d1_master_data.rs"
md = md_path.read_text().split("\n")
d1 = d1_path.read_text().split("\n")


def expect(lines, number, text):
    if not lines[number - 1].startswith(text):
        sys.exit(f"anchor mismatch at line {number}: {lines[number - 1]!r} does not start with {text!r}")


# master_data.rs anchors (1-based line numbers at commit 9d0a360)
expect(md, 7, "use serde::de::{Error as _, Unexpected};")
expect(md, 11, "use std::collections::HashMap;")
expect(md, 13, "/// Category key whose situations")
expect(md, 15, "const MISSING_LOVE_TEXT_PREFIX")
expect(md, 155, "}")
expect(md, 157, "// ---- Responses (openapi.yaml v0.2.1)")
expect(md, 159, "/// JSON object that keeps insertion order")
expect(md, 171, "}")
expect(md, 173, "#[derive(Debug, Clone, PartialEq, Eq, Serialize)]")
expect(md, 293, "fn by_order_then_key(")
expect(md, 308, "}")
expect(md, 310, "/// One entry per current love-status key")
# d1_master_data.rs anchors
expect(d1, 16, "pub const LOVE_STATUSES_SQL")
expect(d1, 45, "];")

rows_header = [
    "//! Master-data rows (what a read port returns), the `sql_bool` boolean decoder and the",
    "//! ordered JSON map. Moved from `client/src/master_data.rs` by SPEC-002b-p1 (D16).",
    "",
    "use serde::de::{Error as _, Unexpected};",
    "use serde::ser::SerializeMap;",
    "use serde::{Deserialize, Deserializer, Serialize, Serializer};",
    "use std::collections::HashMap;",
    "",
]
body = md[12:155]  # lines 13..155
body[2] = "/// Prefix of the computed `missing_fields` entries of a daily card."
body.insert(3, 'pub const MISSING_LOVE_TEXT_PREFIX: &str = "content.love_by_status.";')
rows = rows_header + body + [""] + md[158:171] + [""]
(root / "master-data/src/rows.rs").write_text("\n".join(rows))

sql_header = [
    "//! Static read SQL for the master-data tables (battleground B1 of SPEC-002a). Every",
    "//! statement is a `SELECT` returning one TEXT column `row_json` built with `json_object`.",
    "//! Moved from `client/src/adapters/d1_master_data.rs` by SPEC-002b-p1 (D16).",
    "",
]
(root / "master-data/src/sql.rs").write_text("\n".join(sql_header + d1[15:45] + [""]))

new_imports = [
    "use backend_master_data::order::{by_order_then_key, in_daily_order, in_reading_order};",
    "use backend_master_data::rows::MISSING_LOVE_TEXT_PREFIX;",
    "pub use backend_master_data::rows::{",
    "    sql_bool, CardArtRow, CardRow, CategoryRow, DailyCardRow, DailyMetaRow, DailyRows,",
    "    LoveStatusRow, OrderedMap, PositionRow, ReadingCardRows, ReadingConfigRows, SituationRow,",
    "    SuggestionRow, TextMap, LOVE_CATEGORY,",
    "};",
    "use serde::Serialize;",
    "",
]
out = md[:6] + new_imports + md[156:157] + [""] + md[172:292] + md[309:]
md_path.write_text("\n".join(out))
print("moved rows.rs, sql.rs and rewrote client/src/master_data.rs")
```
After the script, check: `grep -n "^pub struct CardRow\|^pub fn sql_bool\|^pub struct OrderedMap\|MISSING_LOVE_TEXT_PREFIX" master-data/src/rows.rs` prints 4 lines, and `grep -c "pub const .*_SQL\|_BATCH" master-data/src/sql.rs` prints at least 13.

### 5.3 File: `client/src/adapters/d1_master_data.rs`
Replace every line above `#[cfg(test)]` (lines 1 to 127 at commit 9d0a360) with the block below. Keep the `#[cfg(test)] mod tests` module unchanged.
```rust
//! D1 side of the master-data port (battleground B1). The read SQL, the row types and the
//! row parsers live in the shared `backend-master-data` crate (D16). This module runs the
//! statements as one D1 batch and maps parse failures to `ClientError`. Nothing here writes.

use crate::error::ClientError;
use crate::master_data::{CardArtRow, DailyRows, ReadingCardRows, ReadingConfigRows};
use backend_master_data::parse;
pub use backend_master_data::sql::{
    CARDS_SQL, CARD_ART_BATCH, CARD_ART_SQL, CATEGORIES_SQL, DAILY_CARDS_BATCH, DAILY_CARDS_SQL,
    DAILY_META_SQL, LOVE_STATUSES_SQL, POSITIONS_SQL, READING_CARDS_BATCH, READING_CONFIG_BATCH,
    SITUATIONS_SQL, SUGGESTIONS_SQL,
};
use serde::de::DeserializeOwned;
use serde::Deserialize;
use worker::send::SendFuture;
use worker::D1Database;

#[derive(Deserialize)]
struct SqlRow {
    row_json: String,
}

/// Runs `statements` as one D1 batch and returns the `row_json` strings of each statement.
pub async fn query_row_sets(
    db: D1Database,
    statements: &'static [&'static str],
) -> Result<Vec<Vec<String>>, ClientError> {
    SendFuture::new(async move {
        let prepared = statements.iter().map(|&sql| db.prepare(sql)).collect();
        let results = db
            .batch(prepared)
            .await
            .map_err(|e| ClientError::service_unavailable(format!("D1 batch error: {e}")))?;
        results
            .iter()
            .map(|result| {
                result
                    .results::<SqlRow>()
                    .map(|rows| rows.into_iter().map(|row| row.row_json).collect())
                    .map_err(|e| ClientError::internal(format!("D1 result decode error: {e}")))
            })
            .collect()
    })
    .await
}

pub fn parse_rows<T: DeserializeOwned>(rows: &[String]) -> Result<Vec<T>, ClientError> {
    parse::parse_rows(rows).map_err(ClientError::from)
}

pub fn reading_cards_from_sets(sets: Vec<Vec<String>>) -> Result<ReadingCardRows, ClientError> {
    parse::reading_cards_from_sets(sets).map_err(ClientError::from)
}

pub fn daily_from_sets(sets: Vec<Vec<String>>) -> Result<DailyRows, ClientError> {
    parse::daily_from_sets(sets).map_err(ClientError::from)
}

pub fn card_art_from_sets(sets: Vec<Vec<String>>) -> Result<Vec<CardArtRow>, ClientError> {
    parse::card_art_from_sets(sets).map_err(ClientError::from)
}

pub fn reading_config_from_sets(sets: Vec<Vec<String>>) -> Result<ReadingConfigRows, ClientError> {
    parse::reading_config_from_sets(sets).map_err(ClientError::from)
}

```

### 5.4 File: `client/src/error.rs`
Append at the end of the file (after the last `}` of the last item, before a `#[cfg(test)]` module if one exists; if the file ends with a test module, insert this block directly above `#[cfg(test)]`):
```rust
/// Row-parse failures of the shared master-data crate keep the SPEC-002a statuses: a missing
/// `daily_meta` row is 503 (the seed has not run), any other parse problem is 500.
impl From<backend_master_data::parse::RowsError> for ClientError {
    fn from(err: backend_master_data::parse::RowsError) -> Self {
        match &err {
            backend_master_data::parse::RowsError::MissingDailyMeta => {
                Self::service_unavailable(err.to_string())
            }
            backend_master_data::parse::RowsError::Decode(_)
            | backend_master_data::parse::RowsError::SetCount { .. } => {
                Self::internal(err.to_string())
            }
        }
    }
}
```

### 5.5 File: `client/Cargo.toml`
In `[dependencies]`, add after the `async-trait` line:
```toml
backend-master-data = { path = "../master-data" }
```

### 5.6 File: `Cargo.toml` (workspace)
Replace the `members` line with:
```toml
members = ["master-data", "client", "admin", "tools/create-user", "tools/seed-build", "tools/d1-local"]
```

The first `cargo test` below updates `Cargo.lock` with the new path package; keep that change (CI uses `--locked`).

## 6. Green + standards check
```bash
cargo test -p backend-master-data
cargo test -p backend-client
make test-d1-read
make smoke-local
cargo fmt --all && cargo fmt --all && cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo clippy --workspace --exclude create-user --exclude seed-build --exclude d1-local --target wasm32-unknown-unknown --locked -- -D warnings
make check
```
Expected:
- `backend-master-data`: `test result: ok. 6 passed` (2 in `order`, 4 in `parse`).
- `backend-client`: every test that passed before passes (`spec_002a_scenarios` 13, `spec_002a_seed_scenarios` 6, `spec_001_scenarios` 5, unit tests unchanged in count); `d1_master_data_sql` shows `1 ignored`.
- `make test-d1-read`: `test result: ok. 1 passed`.
- `make smoke-local`: exit code 0, no `FAIL` line.
- fmt, both clippy runs and `make check` report no errors or warnings.
- `git diff --stat client/tests` is empty (the SPEC-002a tests were not touched).
