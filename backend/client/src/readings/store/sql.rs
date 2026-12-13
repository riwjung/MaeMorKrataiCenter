use super::{ReadingEntropy, SecureReadingEntropy, StoreError};
use crate::ports::Clock;
use async_trait::async_trait;
use serde::de::DeserializeOwned;
use serde::Deserialize;
use std::sync::Arc;
use worker::send::SendFuture;
use worker::{D1Database, D1SessionConstraint, D1Type};

#[derive(Clone)]
pub enum SqlParameter {
    Text(String),
    Integer(u64),
    Null,
}

impl From<&str> for SqlParameter {
    fn from(value: &str) -> Self {
        Self::Text(value.into())
    }
}

impl From<String> for SqlParameter {
    fn from(value: String) -> Self {
        Self::Text(value)
    }
}

impl From<u64> for SqlParameter {
    fn from(value: u64) -> Self {
        Self::Integer(value)
    }
}

pub struct SqlStatement {
    pub sql: &'static str,
    pub parameters: Vec<SqlParameter>,
}

impl SqlStatement {
    pub fn new(sql: &'static str, parameters: impl Into<Vec<SqlParameter>>) -> Self {
        Self {
            sql,
            parameters: parameters.into(),
        }
    }
}

#[async_trait]
pub trait ReadingSqlPort: Send + Sync {
    /// Execute one atomic batch against current primary state. Each query returns row_json TEXT.
    async fn batch(&self, statements: Vec<SqlStatement>) -> Result<Vec<Vec<String>>, StoreError>;
}

pub struct SqlReadingStore {
    db: Arc<dyn ReadingSqlPort>,
    pub(super) entropy: Arc<dyn ReadingEntropy>,
    test_clock: Option<Arc<dyn Clock>>,
}

impl SqlReadingStore {
    pub fn new(db: Arc<dyn ReadingSqlPort>) -> Self {
        Self {
            db,
            entropy: Arc::new(SecureReadingEntropy),
            test_clock: None,
        }
    }

    pub fn from_d1(db: D1Database) -> Self {
        Self::new(Arc::new(WorkerReadingSql(db)))
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn with_test_inputs(
        mut self,
        clock: Arc<dyn Clock>,
        entropy: Arc<dyn ReadingEntropy>,
    ) -> Self {
        self.test_clock = Some(clock);
        self.entropy = entropy;
        self
    }

    pub(super) fn now(&self) -> SqlParameter {
        self.test_clock
            .as_ref()
            .map_or(SqlParameter::Null, |clock| clock.now_secs().into())
    }

    pub(super) async fn run(
        &self,
        statements: Vec<SqlStatement>,
    ) -> Result<Vec<Vec<String>>, StoreError> {
        let expected = statements.len();
        let sets = self.db.batch(statements).await?;
        if sets.len() != expected {
            return Err(StoreError::Corrupt);
        }
        Ok(sets)
    }

    pub(super) async fn query<T: DeserializeOwned>(
        &self,
        statement: SqlStatement,
    ) -> Result<Vec<T>, StoreError> {
        let mut results = self.run(vec![statement]).await?;
        decode(results.pop().ok_or(StoreError::Corrupt)?)
    }
}

pub(super) fn decode<T: DeserializeOwned>(rows: Vec<String>) -> Result<Vec<T>, StoreError> {
    rows.iter()
        .map(|row| serde_json::from_str(row).map_err(|_| StoreError::Corrupt))
        .collect()
}

pub(super) fn one<T>(mut rows: Vec<T>) -> Result<Option<T>, StoreError> {
    if rows.len() > 1 {
        return Err(StoreError::Corrupt);
    }
    Ok(rows.pop())
}

pub(super) const MAX_INTEGER: u64 = 9_007_199_254_740_991;

struct WorkerReadingSql(D1Database);

#[derive(Deserialize)]
struct Row {
    row_json: String,
}

#[async_trait]
impl ReadingSqlPort for WorkerReadingSql {
    async fn batch(&self, statements: Vec<SqlStatement>) -> Result<Vec<Vec<String>>, StoreError> {
        SendFuture::new(async {
            let session = self
                .0
                .with_session_constraint(D1SessionConstraint::FirstPrimary)
                .map_err(|_| StoreError::Unavailable)?;
            let prepared = statements
                .iter()
                .map(|statement| {
                    let args = statement
                        .parameters
                        .iter()
                        .map(|argument| match argument {
                            SqlParameter::Null => Ok(D1Type::Null),
                            SqlParameter::Text(text) => Ok(D1Type::Text(text)),
                            SqlParameter::Integer(value) if *value <= MAX_INTEGER => {
                                Ok(D1Type::Real(*value as f64))
                            }
                            SqlParameter::Integer(_) => Err(StoreError::InvalidInput),
                        })
                        .collect::<Result<Vec<_>, _>>()?;
                    session
                        .prepare(statement.sql)
                        .bind_refs(&args)
                        .map_err(|_| StoreError::Unavailable)
                })
                .collect::<Result<Vec<_>, _>>()?;
            let results = session
                .batch(prepared)
                .await
                .map_err(|_| StoreError::Unavailable)?;
            results
                .iter()
                .map(|result| {
                    if !result.success() {
                        return Err(StoreError::Unavailable);
                    }
                    result
                        .results::<Row>()
                        .map(|rows| rows.into_iter().map(|row| row.row_json).collect())
                        .map_err(|_| StoreError::Corrupt)
                })
                .collect()
        })
        .await
    }
}
