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
    SqlStmt::new(
        APPLIED_PROBE_SQL,
        vec![SqlParam::Text(audit_id.to_string())],
    )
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
        other => Err(AppError::internal(format!(
            "applied probe returned {other}"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn literals_escape_quotes_and_render_null() {
        assert_eq!(
            SqlParam::Text("it's".to_string()).to_sql_literal(),
            "'it''s'"
        );
        assert_eq!(SqlParam::Int(-7).to_sql_literal(), "-7");
        assert_eq!(SqlParam::Null.to_sql_literal(), "NULL");
        assert_eq!(SqlParam::opt_text(None), SqlParam::Null);
        assert_eq!(
            SqlParam::opt_text(Some("a")),
            SqlParam::Text("a".to_string())
        );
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
