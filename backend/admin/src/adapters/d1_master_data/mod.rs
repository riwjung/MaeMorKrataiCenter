//! D1 adapter for admin master data (SPEC-002b). One trait impl delegates every method to a
//! free function in the entity file that owns it (battleground `05_STORE_store-impl-split`).
//! Writes follow the anchored-batch rule documented in `master_data::write`.

pub mod card_art;
pub mod cards;
pub mod categories;
pub mod daily;
pub mod error_map;
pub mod love_statuses;
pub mod positions;
pub mod read;
pub mod situations;
pub mod stmt;
pub mod suggestions;

use crate::adapters::d1_master_data::error_map::{classify_d1_error, WriteKind};
use crate::adapters::d1_master_data::stmt::{applied_probe_stmt, parse_applied, SqlParam, SqlStmt};
use crate::error::AppError;
use crate::master_data::model::{
    AdminDailyDocument, AdminReadingConfig, CardArtWrite, CardWrite, CategoryWrite, DailyCardWrite,
    DailyMetadata, DailyMetadataWrite, LoveStatusWrite, PositionWrite, SituationWrite,
    SuggestionCreate, SuggestionRecord,
};
use crate::master_data::store::MasterDataStore;
use crate::master_data::write::WriteCtx;
use async_trait::async_trait;
use serde::Deserialize;
use worker::d1::{D1PreparedStatement, D1Result, D1Type};
use worker::send::{SendFuture, SendWrapper};
use worker::D1Database;

pub struct D1MasterData {
    db: SendWrapper<D1Database>,
}

/// Per statement of a batch: rows changed (`meta.changes`) and the `row_json` strings of a
/// `SELECT ... AS row_json` statement (empty for writes).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WriteResultMeta {
    pub changes: u64,
    pub rows: Vec<String>,
}

#[derive(Deserialize)]
struct RowJson {
    #[serde(default)]
    row_json: Option<String>,
}

fn bind(db: &D1Database, stmt: &SqlStmt) -> Result<D1PreparedStatement, AppError> {
    let args: Vec<D1Type<'_>> = stmt
        .params
        .iter()
        .map(|param| match param {
            SqlParam::Text(text) => D1Type::Text(text),
            SqlParam::Int(n) => D1Type::Real(*n as f64),
            SqlParam::Null => D1Type::Null,
        })
        .collect();
    db.prepare(stmt.sql)
        .bind_refs(&args)
        .map_err(|e| AppError::internal(format!("D1 bind error: {e}")))
}

/// The SQLite message of a D1 error. `D1Error::cause()` is safe; formatting a bare
/// `D1Error` with `{}` throws in wasm (see the error-mapping debate).
fn d1_cause(err: &worker::Error) -> String {
    match err {
        worker::Error::D1(d1) => d1.cause(),
        other => other.to_string(),
    }
}

fn result_meta(result: &D1Result) -> Result<WriteResultMeta, AppError> {
    let changes = result
        .meta()
        .map_err(|e| AppError::internal(format!("D1 meta decode error: {e}")))?
        .and_then(|meta| meta.changes)
        .unwrap_or(0);
    let rows = result
        .results::<RowJson>()
        .map_err(|e| AppError::internal(format!("D1 result decode error: {e}")))?
        .into_iter()
        .filter_map(|row| row.row_json)
        .collect();
    Ok(WriteResultMeta {
        changes: u64::try_from(changes).unwrap_or(u64::MAX),
        rows,
    })
}

impl D1MasterData {
    pub fn new(db: D1Database) -> Self {
        Self {
            db: SendWrapper::new(db),
        }
    }

    /// Runs `stmts` as one `D1Database::batch` (atomic). A failed batch is classified by
    /// `classify_d1_error`; unclassified failures are 503.
    pub async fn run_write(
        &self,
        kind: WriteKind,
        stmts: Vec<SqlStmt>,
    ) -> Result<Vec<WriteResultMeta>, AppError> {
        let db: &D1Database = &self.db;
        SendFuture::new(async move {
            let prepared = stmts
                .iter()
                .map(|stmt| bind(db, stmt))
                .collect::<Result<Vec<_>, AppError>>()?;
            let results = db.batch(prepared).await.map_err(|e| {
                let cause = d1_cause(&e);
                classify_d1_error(&cause, kind).into_app_error(&cause)
            })?;
            results.iter().map(result_meta).collect()
        })
        .await
    }

    /// Runs an anchored batch and appends the applied probe. `Ok(true)`: data, audit row and
    /// any daily bump were written. `Ok(false)`: the main statement's precondition failed and
    /// nothing was written; the caller runs its diagnostic read to pick 404, 409 or 400.
    pub async fn run_guarded(
        &self,
        kind: WriteKind,
        audit_id: &str,
        mut stmts: Vec<SqlStmt>,
    ) -> Result<bool, AppError> {
        stmts.push(applied_probe_stmt(audit_id));
        let metas = self.run_write(kind, stmts).await?;
        let probe = metas
            .last()
            .ok_or_else(|| AppError::internal("D1 batch returned no results"))?;
        parse_applied(&probe.rows)
    }

    /// Runs read statements (with bound parameters) as one batch and returns the
    /// `row_json` strings of each statement. The pre-read primitive of p2, p3 and p4: each
    /// statement is a `SELECT json_object(...) AS row_json ...`.
    pub async fn query_rows(&self, stmts: Vec<SqlStmt>) -> Result<Vec<Vec<String>>, AppError> {
        let metas = self.run_write(WriteKind::Upsert, stmts).await?;
        Ok(metas.into_iter().map(|meta| meta.rows).collect())
    }

    /// `query_rows` for the parameterless read batches of `backend_master_data::sql`.
    pub async fn run_static_read(
        &self,
        statements: &'static [&'static str],
    ) -> Result<Vec<Vec<String>>, AppError> {
        self.query_rows(
            statements
                .iter()
                .map(|&sql| SqlStmt::new(sql, Vec::new()))
                .collect(),
        )
        .await
    }
}

#[async_trait]
impl MasterDataStore for D1MasterData {
    async fn admin_cards(&self) -> Result<Vec<CardWrite>, AppError> {
        read::admin_cards(self).await
    }
    async fn admin_daily(&self) -> Result<AdminDailyDocument, AppError> {
        read::admin_daily(self).await
    }
    async fn admin_card_art(&self) -> Result<Vec<CardArtWrite>, AppError> {
        read::admin_card_art(self).await
    }
    async fn admin_reading_config(&self) -> Result<AdminReadingConfig, AppError> {
        read::admin_reading_config(self).await
    }

    async fn create_card(&self, ctx: &WriteCtx, card: CardWrite) -> Result<CardWrite, AppError> {
        cards::create_card(self, ctx, card).await
    }
    async fn update_card(
        &self,
        ctx: &WriteCtx,
        id: &str,
        card: CardWrite,
    ) -> Result<CardWrite, AppError> {
        cards::update_card(self, ctx, id, card).await
    }
    async fn delete_card(&self, ctx: &WriteCtx, id: &str) -> Result<(), AppError> {
        cards::delete_card(self, ctx, id).await
    }

    async fn create_daily_card(
        &self,
        ctx: &WriteCtx,
        entry: DailyCardWrite,
    ) -> Result<DailyCardWrite, AppError> {
        daily::create_daily_card(self, ctx, entry).await
    }
    async fn update_daily_card(
        &self,
        ctx: &WriteCtx,
        card_id: &str,
        entry: DailyCardWrite,
    ) -> Result<DailyCardWrite, AppError> {
        daily::update_daily_card(self, ctx, card_id, entry).await
    }
    async fn delete_daily_card(&self, ctx: &WriteCtx, card_id: &str) -> Result<(), AppError> {
        daily::delete_daily_card(self, ctx, card_id).await
    }
    async fn update_daily_metadata(
        &self,
        ctx: &WriteCtx,
        metadata: DailyMetadataWrite,
    ) -> Result<DailyMetadata, AppError> {
        daily::update_daily_metadata(self, ctx, metadata).await
    }

    async fn create_card_art(
        &self,
        ctx: &WriteCtx,
        art: CardArtWrite,
    ) -> Result<CardArtWrite, AppError> {
        card_art::create_card_art(self, ctx, art).await
    }
    async fn update_card_art(
        &self,
        ctx: &WriteCtx,
        card_id: &str,
        art: CardArtWrite,
    ) -> Result<CardArtWrite, AppError> {
        card_art::update_card_art(self, ctx, card_id, art).await
    }
    async fn delete_card_art(&self, ctx: &WriteCtx, card_id: &str) -> Result<(), AppError> {
        card_art::delete_card_art(self, ctx, card_id).await
    }

    async fn create_category(
        &self,
        ctx: &WriteCtx,
        category: CategoryWrite,
    ) -> Result<CategoryWrite, AppError> {
        categories::create_category(self, ctx, category).await
    }
    async fn update_category(
        &self,
        ctx: &WriteCtx,
        key: &str,
        category: CategoryWrite,
    ) -> Result<CategoryWrite, AppError> {
        categories::update_category(self, ctx, key, category).await
    }
    async fn delete_category(&self, ctx: &WriteCtx, key: &str) -> Result<(), AppError> {
        categories::delete_category(self, ctx, key).await
    }

    async fn create_situation(
        &self,
        ctx: &WriteCtx,
        situation: SituationWrite,
    ) -> Result<SituationWrite, AppError> {
        situations::create_situation(self, ctx, situation).await
    }
    async fn update_situation(
        &self,
        ctx: &WriteCtx,
        key: &str,
        situation: SituationWrite,
    ) -> Result<SituationWrite, AppError> {
        situations::update_situation(self, ctx, key, situation).await
    }
    async fn delete_situation(&self, ctx: &WriteCtx, key: &str) -> Result<(), AppError> {
        situations::delete_situation(self, ctx, key).await
    }

    async fn create_suggestion(
        &self,
        ctx: &WriteCtx,
        suggestion: SuggestionCreate,
    ) -> Result<SuggestionRecord, AppError> {
        suggestions::create_suggestion(self, ctx, suggestion).await
    }
    async fn update_suggestion(
        &self,
        ctx: &WriteCtx,
        id: &str,
        suggestion: SuggestionRecord,
    ) -> Result<SuggestionRecord, AppError> {
        suggestions::update_suggestion(self, ctx, id, suggestion).await
    }
    async fn delete_suggestion(&self, ctx: &WriteCtx, id: &str) -> Result<(), AppError> {
        suggestions::delete_suggestion(self, ctx, id).await
    }

    async fn create_position(
        &self,
        ctx: &WriteCtx,
        position: PositionWrite,
    ) -> Result<PositionWrite, AppError> {
        positions::create_position(self, ctx, position).await
    }
    async fn update_position(
        &self,
        ctx: &WriteCtx,
        key: &str,
        position: PositionWrite,
    ) -> Result<PositionWrite, AppError> {
        positions::update_position(self, ctx, key, position).await
    }
    async fn delete_position(&self, ctx: &WriteCtx, key: &str) -> Result<(), AppError> {
        positions::delete_position(self, ctx, key).await
    }

    async fn create_love_status(
        &self,
        ctx: &WriteCtx,
        status: LoveStatusWrite,
    ) -> Result<LoveStatusWrite, AppError> {
        love_statuses::create_love_status(self, ctx, status).await
    }
    async fn update_love_status(
        &self,
        ctx: &WriteCtx,
        key: &str,
        status: LoveStatusWrite,
    ) -> Result<LoveStatusWrite, AppError> {
        love_statuses::update_love_status(self, ctx, key, status).await
    }
    async fn delete_love_status(&self, ctx: &WriteCtx, key: &str) -> Result<(), AppError> {
        love_statuses::delete_love_status(self, ctx, key).await
    }
}
