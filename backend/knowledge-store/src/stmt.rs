//! Statement model. Every SQL text is a `&'static str` with numbered `?N` parameters, so values
//! never become SQL text on the Worker path. Integer parameters appear in SQL only inside
//! `CAST(?N AS INTEGER)`, because the admin adapter binds integers as reals.

use crate::hex;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Param {
    Text(String),
    Int(i64),
    Blob(Vec<u8>),
    /// Bind binary data as hex text to a SQL `unhex()` parameter.
    HexBlob(Vec<u8>),
    Null,
}

impl Param {
    /// SQL literal of the value for host harnesses that run a script. Text becomes a cast hex
    /// blob, so quotes, semicolons and NUL bytes stay data.
    pub fn to_sql_literal(&self) -> String {
        match self {
            Self::Text(text) => format!("CAST(X'{}' AS TEXT)", hex::encode(text.as_bytes())),
            Self::Int(number) => number.to_string(),
            Self::Blob(bytes) => format!("X'{}'", hex::encode(bytes)),
            Self::HexBlob(bytes) => format!("'{}'", hex::encode(bytes)),
            Self::Null => "NULL".to_owned(),
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Stmt {
    pub sql: &'static str,
    pub params: Vec<Param>,
}

impl Stmt {
    pub fn new(sql: &'static str, params: Vec<Param>) -> Self {
        Self { sql, params }
    }

    /// Highest `?N` marker outside SQL string literals, or 0 when there is none.
    pub fn max_placeholder(&self) -> usize {
        let mut highest = 0;
        scan(self.sql, |token| {
            if let Token::Marker(index) = token {
                highest = highest.max(index);
            }
        });
        highest
    }

    /// The statement with each `?N` outside string literals replaced by the literal of
    /// parameter N. A marker without a parameter renders as `NULL`; planner tests assert
    /// `max_placeholder() == params.len()` for every statement they build.
    pub fn to_literal_sql(&self) -> String {
        let mut out = String::with_capacity(self.sql.len() + 64);
        scan(self.sql, |token| match token {
            Token::Text(text) => out.push_str(text),
            Token::Marker(index) => match index.checked_sub(1).and_then(|i| self.params.get(i)) {
                Some(param) => out.push_str(&param.to_sql_literal()),
                None => out.push_str("NULL"),
            },
        });
        out
    }
}

enum Token<'a> {
    Text(&'a str),
    Marker(usize),
}

fn scan<'a>(sql: &'a str, mut emit: impl FnMut(Token<'a>)) {
    let bytes = sql.as_bytes();
    let mut start = 0;
    let mut pos = 0;
    let mut quoted = false;
    while pos < bytes.len() {
        match bytes[pos] {
            b'\'' => {
                quoted = !quoted;
                pos += 1;
            }
            b'?' if !quoted => {
                let digits = bytes[pos + 1..]
                    .iter()
                    .take_while(|byte| byte.is_ascii_digit())
                    .count();
                let number = sql[pos + 1..pos + 1 + digits].parse::<usize>();
                match number {
                    Ok(index) if index > 0 => {
                        emit(Token::Text(&sql[start..pos]));
                        emit(Token::Marker(index));
                        pos += 1 + digits;
                        start = pos;
                    }
                    _ => pos += 1 + digits,
                }
            }
            _ => pos += 1,
        }
    }
    emit(Token::Text(&sql[start..]));
}
