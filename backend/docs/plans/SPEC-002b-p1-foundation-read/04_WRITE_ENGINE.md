---
model: sonnet
effort: medium
reason: "Pure Rust modules (audit spec, changed-field diff, Bangkok date, SQL statement type, error classification) with complete code and unit tests."
---

# Task 04: Write engine, pure parts (audit, changed fields, daily bump, statements, error classification)

- **Executor / Coder Rule**:
  1. ALWAYS read [00_OVERVIEW.md](./00_OVERVIEW.md) first before starting execution.
  2. Execute ONLY this single task. When done and verified, terminate so a fresh Executor / Coder agent handles the next task.
  3. Apply exact code below without assumption or improvisation. Order: harness, tests, red, implementation, green, standards check.
  4. A compile, clippy or rustfmt error in the supplied code is a plan defect: stop and report it. Never add `#[allow]`, never improvise a fix.

Design source: [error-mapping debate](../../battlegrounds/SPEC-002b-p1-foundation-read/04_WRITE_ENGINE_error-mapping/debate.md) (anchored batch) and [changed-fields debate](../../battlegrounds/SPEC-002b-p1-foundation-read/04_WRITE_ENGINE_audit-changed-fields/debate.md).

Lean environment for every command (from `backend/`):
```bash
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=4 PATH="$HOME/.cargo/bin:$PATH"
```

## 1. Action Items
- [ ] `admin/src/master_data/mod.rs`: add `pub mod daily_version;` and `pub mod write;` (keep `model`, `validate`)
- [ ] `admin/src/adapters/mod.rs`: add `pub mod d1_master_data;`
- [ ] Create `admin/src/adapters/d1_master_data/mod.rs` (temporary content below; task 05 replaces it), `stmt.rs`, `error_map.rs`, `daily.rs`
- [ ] Create `admin/src/master_data/daily_version.rs`, `admin/src/master_data/write.rs`
- [ ] Red, implementation, green, standards check

## 2. Harness
None.

## 3. Tests
The test modules are part of the full files in section 5. Counts: `daily_version` 3, `write` 7, `stmt` 4, `error_map` 2, `daily` 1 (17 in total).

## 4. Red
Create each file with only its `#[cfg(test)] mod tests` block (plus the `use` lines the tests need), then:
```bash
cargo test -p backend-admin --lib master_data adapters::d1_master_data
```
Expected: FAIL to compile with `cannot find function `bangkok_date``, `cannot find type `AuditSpec``, `cannot find type `SqlStmt``, `cannot find function `classify_d1_error``, `cannot find function `daily_bump_stmt`` (E0425 / E0412).

## 5. Implementation

### File: `admin/src/adapters/d1_master_data/mod.rs` (temporary; task 05 replaces it)
```rust
//! D1 adapter for admin master data (SPEC-002b).

pub mod daily;
pub mod error_map;
pub mod stmt;
```

### File: `admin/src/master_data/daily_version.rs`
```rust
//! The daily `updated` / `version` bump (SPEC-002b section 6). Asia/Bangkok is UTC+7 with
//! no daylight saving time. The D1 adapter applies the same rule in SQL
//! (`adapters::d1_master_data::daily::DAILY_BUMP_SQL`); the memory adapter uses
//! `bump_version`. `tests/d1_write/engine.rs` asserts both agree on real local D1.

const BANGKOK_OFFSET_SECS: u64 = 7 * 3600;

/// `YYYY-MM-DD` in Asia/Bangkok for a Unix time in seconds.
pub fn bangkok_date(now_secs: u64) -> String {
    let days = (now_secs + BANGKOK_OFFSET_SECS) / 86_400;
    let (year, month, day) = civil_from_days(i64::try_from(days).unwrap_or(i64::MAX / 2));
    format!("{year:04}-{month:02}-{day:02}")
}

/// Days since 1970-01-01 to a proleptic Gregorian date (H. Hinnant, `civil_from_days`).
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month as u32, day as u32)
}

fn is_date_shape(bytes: &[u8]) -> bool {
    bytes.len() == 10
        && bytes.iter().enumerate().all(|(i, b)| {
            if i == 4 || i == 7 {
                *b == b'-'
            } else {
                b.is_ascii_digit()
            }
        })
}

/// Replaces a trailing `-YYYY-MM-DD` with `-<today>`, or appends `-<today>`. Same match as
/// the SQL `GLOB '*-[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'`.
pub fn bump_version(version: &str, today: &str) -> String {
    let bytes = version.as_bytes();
    let n = bytes.len();
    if n >= 11 && bytes[n - 11] == b'-' && is_date_shape(&bytes[n - 10..]) {
        format!("{}{today}", &version[..n - 10])
    } else {
        format!("{version}-{today}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bangkok_date_switches_at_17_00_utc() {
        assert_eq!(bangkok_date(1_795_194_000), "2026-11-21"); // 2026-11-20T17:00:00Z
        assert_eq!(bangkok_date(1_795_193_999), "2026-11-20");
        assert_eq!(bangkok_date(1_792_454_400), "2026-10-20");
        assert_eq!(bangkok_date(0), "1970-01-01");
        assert_eq!(bangkok_date(1_709_164_800), "2024-02-29");
    }

    #[test]
    fn bump_version_matches_the_spec_examples() {
        assert_eq!(
            bump_version("daily-v1-draft-2026-10-20", "2026-11-21"),
            "daily-v1-draft-2026-11-21"
        );
        assert_eq!(bump_version("daily-v1", "2026-11-21"), "daily-v1-2026-11-21");
    }

    #[test]
    fn bump_version_edge_cases_match_the_sql_glob() {
        assert_eq!(bump_version("2026-10-20", "2026-11-21"), "2026-10-20-2026-11-21");
        assert_eq!(bump_version("", "2026-11-21"), "-2026-11-21");
        assert_eq!(bump_version("x-2026-10-2", "2026-11-21"), "x-2026-10-2-2026-11-21");
        assert_eq!(bump_version("-2026-10-20", "2026-11-21"), "-2026-11-21");
        assert_eq!(bump_version("ร่าง-2026-10-20", "2026-11-21"), "ร่าง-2026-11-21");
    }
}
```

### File: `admin/src/master_data/write.rs`
```rust
//! Write context, audit rows and changed-field names for admin master-data writes.
//!
//! Anchored batch (battleground `04_WRITE_ENGINE_error-mapping`), the rule for every D1
//! write in `adapters::d1_master_data`:
//! 1. The main statement changes exactly one row when the write is valid and none
//!    otherwise; rules that are not constraints go into its `WHERE`.
//! 2. The next statement is `audit_stmt` (`... WHERE changes() = 1`).
//! 3. Every later statement ends its `WHERE` with
//!    `EXISTS (SELECT 1 FROM audit_events WHERE id = ?N)` bound to the same audit id.
//! 4. `D1MasterData::run_guarded` appends the applied probe and reports whether the audit
//!    row, and therefore the whole write, exists.

use crate::adapters::d1_master_data::stmt::{SqlParam, SqlStmt};
use crate::master_data::daily_version::bangkok_date;
use crate::ports::AuditEventInput;
use serde::Serialize;
use serde_json::Value;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WriteCtx {
    pub actor_user_id: String,
    pub request_id: String,
    pub now_secs: u64,
    /// Asia/Bangkok date `YYYY-MM-DD` of `now_secs`, computed once per request.
    pub today: String,
}

impl WriteCtx {
    pub fn new(actor_user_id: impl Into<String>, request_id: impl Into<String>, now_secs: u64) -> Self {
        Self {
            actor_user_id: actor_user_id.into(),
            request_id: request_id.into(),
            now_secs,
            today: bangkok_date(now_secs),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Entity {
    Card,
    DailyCard,
    DailyMetadata,
    CardArt,
    Category,
    Situation,
    Suggestion,
    Position,
    LoveStatus,
}

impl Entity {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Card => "card",
            Self::DailyCard => "daily_card",
            Self::DailyMetadata => "daily_metadata",
            Self::CardArt => "card_art",
            Self::Category => "category",
            Self::Situation => "situation",
            Self::Suggestion => "suggestion",
            Self::Position => "position",
            Self::LoveStatus => "love_status",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Create,
    Update,
    Delete,
}

impl Action {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Create => "create",
            Self::Update => "update",
            Self::Delete => "delete",
        }
    }
}

/// One audit row. `key` is the record key (`1` for daily metadata). `changed_fields` holds
/// field names only, never values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditSpec {
    pub entity: Entity,
    pub action: Action,
    pub key: String,
    pub changed_fields: Vec<String>,
}

#[derive(Serialize)]
struct AuditMetadata<'a> {
    entity: &'static str,
    key: &'a str,
    action: &'static str,
    changed_fields: &'a [String],
}

impl AuditSpec {
    pub fn event_type(&self) -> String {
        format!("master_data.{}.{}", self.entity.as_str(), self.action.as_str())
    }

    /// `{"entity":..,"key":..,"action":..,"changed_fields":[..]}` in this key order.
    pub fn metadata_json(&self) -> String {
        serde_json::to_string(&AuditMetadata {
            entity: self.entity.as_str(),
            key: &self.key,
            action: self.action.as_str(),
            changed_fields: &self.changed_fields,
        })
        .unwrap_or_else(|_| "{}".to_string())
    }

    /// The row the memory adapter pushes and the D1 adapter inserts.
    pub fn to_event(&self, ctx: &WriteCtx, id: String) -> AuditEventInput {
        AuditEventInput {
            id,
            actor_user_id: Some(ctx.actor_user_id.clone()),
            event_type: self.event_type(),
            target_id: Some(self.key.clone()),
            metadata_json: self.metadata_json(),
            created_at: ctx.now_secs,
        }
    }
}

pub fn new_audit_id() -> String {
    Uuid::new_v4().to_string()
}

/// Inserts the audit row only when the statement before it changed exactly one row.
pub const AUDIT_AFTER_MAIN_SQL: &str = "INSERT INTO audit_events (id, actor_user_id, event_type, target_id, metadata_json, created_at) SELECT ?1, ?2, ?3, ?4, ?5, ?6 WHERE changes() = 1";

/// The audit statement of an anchored batch; it must directly follow the main statement.
pub fn audit_stmt(ctx: &WriteCtx, spec: &AuditSpec, audit_id: &str) -> SqlStmt {
    let event = spec.to_event(ctx, audit_id.to_string());
    SqlStmt::new(
        AUDIT_AFTER_MAIN_SQL,
        vec![
            SqlParam::Text(event.id),
            SqlParam::Text(ctx.actor_user_id.clone()),
            SqlParam::Text(event.event_type),
            SqlParam::Text(spec.key.clone()),
            SqlParam::Text(event.metadata_json),
            SqlParam::Int(i64::try_from(ctx.now_secs).unwrap_or(i64::MAX)),
        ],
    )
}

fn to_value<T: Serialize>(record: &T) -> Value {
    serde_json::to_value(record).unwrap_or(Value::Null)
}

fn join(path: &str, key: &str) -> String {
    if path.is_empty() {
        key.to_string()
    } else {
        format!("{path}.{key}")
    }
}

fn skipped(path: &str, key: &str, ignore: &[&str]) -> bool {
    path.is_empty() && ignore.contains(&key)
}

/// Every leaf field name of a record (create audit). Objects recurse with dotted names;
/// an empty object is one leaf. `ignore` lists top-level fields to leave out.
pub fn all_fields<T: Serialize>(record: &T, ignore: &[&str]) -> Vec<String> {
    let mut out = Vec::new();
    leaves("", &to_value(record), ignore, &mut out);
    out
}

fn leaves(path: &str, value: &Value, ignore: &[&str], out: &mut Vec<String>) {
    match value {
        Value::Object(map) if !map.is_empty() => {
            for (key, child) in map {
                if !skipped(path, key, ignore) {
                    leaves(&join(path, key), child, ignore, out);
                }
            }
        }
        _ => out.push(path.to_string()),
    }
}

/// Field names whose values differ between the stored record and the new one (update
/// audit). Objects recurse; a key missing on one side counts as `null`, so an omitted
/// love-status key equals `null`. Order: alphabetical per object (serde_json map order).
pub fn changed_fields<T: Serialize>(stored: &T, new: &T, ignore: &[&str]) -> Vec<String> {
    let mut out = Vec::new();
    diff("", &to_value(stored), &to_value(new), ignore, &mut out);
    out
}

fn diff(path: &str, stored: &Value, new: &Value, ignore: &[&str], out: &mut Vec<String>) {
    match (stored, new) {
        (Value::Object(old), Value::Object(next)) => {
            let mut keys: Vec<&String> = old.keys().chain(next.keys()).collect();
            keys.sort();
            keys.dedup();
            for key in keys {
                if skipped(path, key, ignore) {
                    continue;
                }
                let before = old.get(key).unwrap_or(&Value::Null);
                let after = next.get(key).unwrap_or(&Value::Null);
                diff(&join(path, key), before, after, ignore, out);
            }
        }
        _ if stored != new => out.push(path.to_string()),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn ctx() -> WriteCtx {
        WriteCtx::new("u-admin", "req-1", 1_795_194_000)
    }

    fn card_update(fields: &[&str]) -> AuditSpec {
        AuditSpec {
            entity: Entity::Card,
            action: Action::Update,
            key: "the-fool".to_string(),
            changed_fields: fields.iter().map(|f| f.to_string()).collect(),
        }
    }

    #[test]
    fn write_ctx_computes_the_bangkok_date() {
        assert_eq!(ctx().today, "2026-11-21");
    }

    #[test]
    fn event_types_and_metadata_use_the_contract_names() {
        let spec = card_update(&["keyword"]);
        assert_eq!(spec.event_type(), "master_data.card.update");
        assert_eq!(
            spec.metadata_json(),
            r#"{"entity":"card","key":"the-fool","action":"update","changed_fields":["keyword"]}"#
        );
        let names: Vec<String> = [
            Entity::Card,
            Entity::DailyCard,
            Entity::DailyMetadata,
            Entity::CardArt,
            Entity::Category,
            Entity::Situation,
            Entity::Suggestion,
            Entity::Position,
            Entity::LoveStatus,
        ]
        .iter()
        .map(|e| e.as_str().to_string())
        .collect();
        assert_eq!(
            names,
            [
                "card",
                "daily_card",
                "daily_metadata",
                "card_art",
                "category",
                "situation",
                "suggestion",
                "position",
                "love_status"
            ]
        );
        assert_eq!(Action::Delete.as_str(), "delete");
    }

    #[test]
    fn to_event_carries_actor_key_and_time() {
        let event = card_update(&[]).to_event(&ctx(), "id-1".to_string());
        assert_eq!(event.id, "id-1");
        assert_eq!(event.actor_user_id.as_deref(), Some("u-admin"));
        assert_eq!(event.target_id.as_deref(), Some("the-fool"));
        assert_eq!(event.created_at, 1_795_194_000);
        assert!(event.metadata_json.ends_with(r#""changed_fields":[]}"#));
    }

    #[test]
    fn audit_stmt_binds_six_parameters_in_column_order() {
        let stmt = audit_stmt(&ctx(), &card_update(&["keyword"]), "aud-1");
        assert_eq!(stmt.sql, AUDIT_AFTER_MAIN_SQL);
        assert!(stmt.sql.ends_with("WHERE changes() = 1"));
        assert_eq!(
            stmt.params,
            vec![
                SqlParam::Text("aud-1".to_string()),
                SqlParam::Text("u-admin".to_string()),
                SqlParam::Text("master_data.card.update".to_string()),
                SqlParam::Text("the-fool".to_string()),
                SqlParam::Text(card_update(&["keyword"]).metadata_json()),
                SqlParam::Int(1_795_194_000),
            ]
        );
        assert_eq!(new_audit_id().len(), 36);
        assert_ne!(new_audit_id(), new_audit_id());
    }

    #[test]
    fn changed_fields_report_dotted_paths_and_treat_missing_as_null() {
        let stored = json!({
            "card_id": "the-fool", "sort_order": 5,
            "content": {"theme": "a", "love_by_status": {"single": "s", "crush": null}},
            "missing_fields": ["content.love_by_status.crush"]
        });
        let new = json!({
            "card_id": "the-fool", "sort_order": 5,
            "content": {"theme": "b", "love_by_status": {"single": "t"}}
        });
        assert_eq!(
            changed_fields(&stored, &new, &["missing_fields"]),
            ["content.love_by_status.single", "content.theme"]
        );
        assert!(changed_fields(&stored, &stored, &["missing_fields"]).is_empty());
        assert_eq!(changed_fields(&stored, &new, &[]).len(), 3);
    }

    #[test]
    fn changed_fields_never_contain_values() {
        let stored = json!({"name": "secret-old", "meanings": {"single": "old text"}});
        let new = json!({"name": "secret-new", "meanings": {"single": "new text"}});
        let joined = changed_fields(&stored, &new, &[]).join(",");
        assert_eq!(joined, "meanings.single,name");
        assert!(!joined.contains("secret") && !joined.contains("text"));
    }

    #[test]
    fn all_fields_lists_every_leaf_including_nulls_and_empty_maps() {
        let record = json!({
            "id": "the-fool", "art": null, "details": {},
            "meanings": {"single": "s", "crush": null}, "missing_fields": ["x"]
        });
        assert_eq!(
            all_fields(&record, &["missing_fields"]),
            ["art", "details", "id", "meanings.crush", "meanings.single"]
        );
    }
}
```

### File: `admin/src/adapters/d1_master_data/stmt.rs`
```rust
//! Statement type of the admin write engine. All SQL is a static `&'static str` with
//! numbered `?N` parameters; values are never formatted into SQL that reaches D1.
//! Integers are bound as `D1Type::Real` like the rest of the admin adapter, so SQL must not
//! emit a bound integer through `json_object` or `typeof` (it would print `5.0`).

use crate::error::AppError;
use serde::Deserialize;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SqlParam {
    Text(String),
    Int(i64),
    Null,
}

impl SqlParam {
    pub fn opt_text(value: Option<&str>) -> Self {
        value.map_or(Self::Null, |text| Self::Text(text.to_string()))
    }

    /// SQL literal of the value. Used only by the local-D1 test harness
    /// (`tests/d1_write/support.rs`), which renders a batch into one SQL script.
    pub fn to_sql_literal(&self) -> String {
        match self {
            Self::Text(text) => format!("'{}'", text.replace('\'', "''")),
            Self::Int(n) => n.to_string(),
            Self::Null => "NULL".to_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SqlStmt {
    pub sql: &'static str,
    pub params: Vec<SqlParam>,
}

impl SqlStmt {
    pub fn new(sql: &'static str, params: Vec<SqlParam>) -> Self {
        Self { sql, params }
    }

    /// The statement with every `?N` replaced by the literal of parameter N. Test harness
    /// only; production code binds parameters.
    pub fn to_literal_sql(&self) -> String {
        let mut out = String::with_capacity(self.sql.len() + 32);
        let mut chars = self.sql.chars().peekable();
        while let Some(c) = chars.next() {
            if c != '?' {
                out.push(c);
                continue;
            }
            let mut digits = String::new();
            while let Some(d) = chars.peek().copied().filter(char::is_ascii_digit) {
                digits.push(d);
                chars.next();
            }
            let param = digits
                .parse::<usize>()
                .ok()
                .and_then(|n| n.checked_sub(1))
                .and_then(|i| self.params.get(i));
            match param {
                Some(param) => out.push_str(&param.to_sql_literal()),
                None => {
                    out.push('?');
                    out.push_str(&digits);
                }
            }
        }
        out
    }
}

/// Last statement of every anchored batch: reports whether the audit row exists.
pub const APPLIED_PROBE_SQL: &str =
    "SELECT json_object('applied', EXISTS (SELECT 1 FROM audit_events WHERE id = ?1)) AS row_json";

pub fn applied_probe_stmt(audit_id: &str) -> SqlStmt {
    SqlStmt::new(APPLIED_PROBE_SQL, vec![SqlParam::Text(audit_id.to_string())])
}

#[derive(Deserialize)]
struct Applied {
    applied: i64,
}

/// Parses the `row_json` rows of the applied probe: `{"applied":1}` or `{"applied":0}`.
pub fn parse_applied(rows: &[String]) -> Result<bool, AppError> {
    let row = rows
        .first()
        .ok_or_else(|| AppError::internal("applied probe returned no row"))?;
    let parsed: Applied = serde_json::from_str(row)
        .map_err(|e| AppError::internal(format!("applied probe decode error: {e}")))?;
    match parsed.applied {
        0 => Ok(false),
        1 => Ok(true),
        other => Err(AppError::internal(format!("applied probe returned {other}"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn literals_escape_quotes_and_render_null() {
        assert_eq!(SqlParam::Text("it's".to_string()).to_sql_literal(), "'it''s'");
        assert_eq!(SqlParam::Int(-7).to_sql_literal(), "-7");
        assert_eq!(SqlParam::Null.to_sql_literal(), "NULL");
        assert_eq!(SqlParam::opt_text(None), SqlParam::Null);
        assert_eq!(SqlParam::opt_text(Some("a")), SqlParam::Text("a".to_string()));
    }

    #[test]
    fn literal_sql_replaces_numbered_parameters() {
        let params = (1..=10).map(SqlParam::Int).collect();
        let stmt = SqlStmt::new("SELECT ?1, ?10, ?2 WHERE x = ?11", params);
        assert_eq!(stmt.to_literal_sql(), "SELECT 1, 10, 2 WHERE x = ?11");
    }

    #[test]
    fn literal_sql_keeps_injected_text_inside_one_literal() {
        let stmt = SqlStmt::new(
            "UPDATE positions SET label = ?1 WHERE \"key\" = ?2",
            vec![
                SqlParam::Text("x'; DROP TABLE cards; --".to_string()),
                SqlParam::Text("past".to_string()),
            ],
        );
        assert_eq!(
            stmt.to_literal_sql(),
            "UPDATE positions SET label = 'x''; DROP TABLE cards; --' WHERE \"key\" = 'past'"
        );
    }

    #[test]
    fn applied_probe_round_trip() {
        let stmt = applied_probe_stmt("aud-1");
        assert_eq!(stmt.params, vec![SqlParam::Text("aud-1".to_string())]);
        assert!(parse_applied(&[r#"{"applied":1}"#.to_string()]).unwrap());
        assert!(!parse_applied(&[r#"{"applied":0}"#.to_string()]).unwrap());
        assert!(parse_applied(&[]).is_err());
        assert!(parse_applied(&[r#"{"applied":2}"#.to_string()]).is_err());
    }
}
```

### File: `admin/src/adapters/d1_master_data/error_map.rs`
```rust
//! Backstop classification of a failed write batch. Anchored batches reject invalid writes
//! without an error; a constraint error reaching here means a guard was missing, and it
//! still maps to 409 or 400, never 5xx. The text is `D1Error::cause()`, for example
//! `UNIQUE constraint failed: categories.key: SQLITE_CONSTRAINT (extended: SQLITE_CONSTRAINT_PRIMARYKEY)`
//! (spike on wrangler 4.168). Any other error, including a failed audit insert, is 503.

use crate::error::AppError;

/// What the failed batch was doing: the same FOREIGN KEY text means a missing reference on
/// create or update and a still-referenced record on delete.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WriteKind {
    Upsert,
    Delete,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WriteFailure {
    Duplicate,
    MissingReference,
    ReferencedDelete,
    Other,
}

pub fn classify_d1_error(cause: &str, kind: WriteKind) -> WriteFailure {
    if cause.contains("UNIQUE constraint failed") {
        WriteFailure::Duplicate
    } else if cause.contains("FOREIGN KEY constraint failed") {
        match kind {
            WriteKind::Upsert => WriteFailure::MissingReference,
            WriteKind::Delete => WriteFailure::ReferencedDelete,
        }
    } else {
        WriteFailure::Other
    }
}

impl WriteFailure {
    /// `detail` goes to the Worker log only (503), never to the response body.
    pub fn into_app_error(self, detail: &str) -> AppError {
        match self {
            Self::Duplicate => AppError::conflict("A record with this key already exists."),
            Self::MissingReference => {
                AppError::invalid_reference("A referenced card, category or love status does not exist.")
            }
            Self::ReferencedDelete => {
                AppError::conflict("The record is still referenced; delete its dependents first.")
            }
            Self::Other => AppError::service_unavailable(format!("D1 write batch failed: {detail}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::StatusCode;

    const UNIQUE: &str = "UNIQUE constraint failed: categories.key: SQLITE_CONSTRAINT (extended: SQLITE_CONSTRAINT_PRIMARYKEY)";
    const FOREIGN: &str =
        "FOREIGN KEY constraint failed: SQLITE_CONSTRAINT (extended: SQLITE_CONSTRAINT_FOREIGNKEY)";
    const TRIGGER: &str =
        "forced audit failure: SQLITE_CONSTRAINT (extended: SQLITE_CONSTRAINT_TRIGGER)";

    #[test]
    fn spike_texts_classify() {
        assert_eq!(classify_d1_error(UNIQUE, WriteKind::Upsert), WriteFailure::Duplicate);
        assert_eq!(
            classify_d1_error(FOREIGN, WriteKind::Upsert),
            WriteFailure::MissingReference
        );
        assert_eq!(
            classify_d1_error(FOREIGN, WriteKind::Delete),
            WriteFailure::ReferencedDelete
        );
        assert_eq!(classify_d1_error(TRIGGER, WriteKind::Upsert), WriteFailure::Other);
        assert_eq!(classify_d1_error("D1_ERROR: Network connection lost.", WriteKind::Delete), WriteFailure::Other);
    }

    #[test]
    fn failures_map_to_contract_codes_without_leaking_detail() {
        let cases = [
            (WriteFailure::Duplicate, StatusCode::CONFLICT, "CONFLICT"),
            (WriteFailure::MissingReference, StatusCode::BAD_REQUEST, "INVALID_REFERENCE"),
            (WriteFailure::ReferencedDelete, StatusCode::CONFLICT, "CONFLICT"),
            (WriteFailure::Other, StatusCode::SERVICE_UNAVAILABLE, "SERVICE_UNAVAILABLE"),
        ];
        for (failure, status, code) in cases {
            let err = failure.into_app_error(UNIQUE);
            assert_eq!(err.status, status);
            assert_eq!(err.code, code);
            assert!(!err.public_message.contains("SQLITE"));
        }
    }
}
```

### File: `admin/src/adapters/d1_master_data/daily.rs`
```rust
//! Daily entries and daily metadata (SPEC-002b-p4 adds the entity code below the bump).
//! The bump is shared with love-status writes (SPEC-002b-p3), so SPEC-002b-p1 owns it.

use crate::adapters::d1_master_data::stmt::{SqlParam, SqlStmt};

/// Sets daily `updated` to `?1` and the trailing `-YYYY-MM-DD` of `version` to `-?1`
/// (appended when missing). Anchored on the audit id `?2`, so it runs only when the write
/// it belongs to was applied. Same rule as `master_data::daily_version::bump_version`.
pub const DAILY_BUMP_SQL: &str = "UPDATE daily_meta SET updated = ?1, version = CASE WHEN version GLOB '*-[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]' THEN substr(version, 1, length(version) - 10) || ?1 ELSE version || '-' || ?1 END WHERE id = 1 AND EXISTS (SELECT 1 FROM audit_events WHERE id = ?2)";

/// Last data statement of every daily-entry, daily-metadata and love-status batch.
pub fn daily_bump_stmt(today: &str, audit_id: &str) -> SqlStmt {
    SqlStmt::new(
        DAILY_BUMP_SQL,
        vec![
            SqlParam::Text(today.to_string()),
            SqlParam::Text(audit_id.to_string()),
        ],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bump_binds_today_and_is_anchored_on_the_audit_id() {
        let stmt = daily_bump_stmt("2026-11-21", "aud-1");
        assert_eq!(stmt.sql, DAILY_BUMP_SQL);
        assert!(stmt.sql.ends_with("EXISTS (SELECT 1 FROM audit_events WHERE id = ?2)"));
        assert_eq!(
            stmt.params,
            vec![
                SqlParam::Text("2026-11-21".to_string()),
                SqlParam::Text("aud-1".to_string())
            ]
        );
    }
}
```

## 6. Green + standards check
```bash
cargo test -p backend-admin --lib
cargo fmt --all && cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo clippy --workspace --exclude create-user --exclude seed-build --exclude d1-local --target wasm32-unknown-unknown --locked -- -D warnings
make check
```
Expected: the 17 new tests pass with the earlier admin unit tests; fmt, clippy and `make check` clean. The real-D1 checks of `AUDIT_AFTER_MAIN_SQL`, `APPLIED_PROBE_SQL` and `DAILY_BUMP_SQL` are in task 07.
