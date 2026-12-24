//! D1 adapter of the owner reading port (SPEC-003c p5). Statements and decoding live in
//! `knowledge::reading_sql`; this file only runs them, one D1 batch per call. The list uses
//! the database clock; the trace uses the request time in `WriteCtx`, the audit row's time.

use crate::adapters::d1_master_data::D1MasterData;
use crate::error::AppError;
use crate::knowledge::reading_model::{
    Cursor, ReadingFilter, ReadingId, ReadingPage, ReadingTrace,
};
use crate::knowledge::reading_sql::{
    list_stmt, parse_list, parse_trace, trace_stmts, READING_NOT_FOUND,
};
use crate::knowledge::store::ReadingAdminStore;
use crate::master_data::write::{new_audit_id, WriteCtx};
use async_trait::async_trait;
use worker::D1Database;

pub struct D1Readings {
    db: D1MasterData,
}

impl D1Readings {
    pub fn new(db: D1Database) -> Self {
        Self {
            db: D1MasterData::new(db),
        }
    }
}

#[async_trait]
impl ReadingAdminStore for D1Readings {
    async fn quota(&self) -> Result<crate::knowledge::quota::Quota, AppError> {
        use crate::knowledge::quota;
        let sets = self.db.query_rows(vec![quota::statement()]).await?;
        let rows = sets
            .first()
            .ok_or_else(|| AppError::internal("missing quota result"))?;
        quota::parse(rows)
    }

    async fn list_readings(
        &self,
        filter: ReadingFilter,
        cursor: Option<Cursor>,
    ) -> Result<ReadingPage, AppError> {
        let sets = self
            .db
            .query_rows(vec![list_stmt(filter, cursor.as_ref(), None)])
            .await?;
        let rows = sets
            .first()
            .ok_or_else(|| AppError::internal("reading list returned no result set"))?;
        parse_list(rows)
    }

    async fn open_reading_trace(
        &self,
        ctx: &WriteCtx,
        id: &ReadingId,
    ) -> Result<ReadingTrace, AppError> {
        let audit_id = new_audit_id();
        let sets = self.db.query_rows(trace_stmts(ctx, id, &audit_id)).await?;
        parse_trace(&sets)?.ok_or_else(|| AppError::not_found(READING_NOT_FOUND))
    }
}
