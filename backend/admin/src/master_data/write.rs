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
    pub fn new(
        actor_user_id: impl Into<String>,
        request_id: impl Into<String>,
        now_secs: u64,
    ) -> Self {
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
        format!(
            "master_data.{}.{}",
            self.entity.as_str(),
            self.action.as_str()
        )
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
