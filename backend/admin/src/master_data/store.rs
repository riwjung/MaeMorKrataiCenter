//! The master-data port. The store, not the handler, decides `INVALID_REFERENCE`,
//! `CONFLICT` and `NOT_FOUND`, inside the same atomic write (Shared Contract 3.3). Handlers
//! only check that the path key equals the body key (`extract::ensure_path_key`).

use crate::error::AppError;
use crate::master_data::model::{
    AdminDailyDocument, AdminReadingConfig, CardArtWrite, CardWrite, CategoryWrite, DailyCardWrite,
    DailyMetadata, DailyMetadataWrite, LoveStatusWrite, PositionWrite, SituationWrite,
    SuggestionCreate, SuggestionRecord,
};
use crate::master_data::write::WriteCtx;
use async_trait::async_trait;

#[async_trait]
pub trait MasterDataStore: Send + Sync {
    async fn admin_cards(&self) -> Result<Vec<CardWrite>, AppError>;
    async fn admin_daily(&self) -> Result<AdminDailyDocument, AppError>;
    async fn admin_card_art(&self) -> Result<Vec<CardArtWrite>, AppError>;
    async fn admin_reading_config(&self) -> Result<AdminReadingConfig, AppError>;

    async fn create_card(&self, ctx: &WriteCtx, card: CardWrite) -> Result<CardWrite, AppError>;
    async fn update_card(
        &self,
        ctx: &WriteCtx,
        id: &str,
        card: CardWrite,
    ) -> Result<CardWrite, AppError>;
    async fn delete_card(&self, ctx: &WriteCtx, id: &str) -> Result<(), AppError>;

    async fn create_daily_card(
        &self,
        ctx: &WriteCtx,
        entry: DailyCardWrite,
    ) -> Result<DailyCardWrite, AppError>;
    async fn update_daily_card(
        &self,
        ctx: &WriteCtx,
        card_id: &str,
        entry: DailyCardWrite,
    ) -> Result<DailyCardWrite, AppError>;
    async fn delete_daily_card(&self, ctx: &WriteCtx, card_id: &str) -> Result<(), AppError>;
    async fn update_daily_metadata(
        &self,
        ctx: &WriteCtx,
        metadata: DailyMetadataWrite,
    ) -> Result<DailyMetadata, AppError>;

    async fn create_card_art(
        &self,
        ctx: &WriteCtx,
        art: CardArtWrite,
    ) -> Result<CardArtWrite, AppError>;
    async fn update_card_art(
        &self,
        ctx: &WriteCtx,
        card_id: &str,
        art: CardArtWrite,
    ) -> Result<CardArtWrite, AppError>;
    async fn delete_card_art(&self, ctx: &WriteCtx, card_id: &str) -> Result<(), AppError>;

    async fn create_category(
        &self,
        ctx: &WriteCtx,
        category: CategoryWrite,
    ) -> Result<CategoryWrite, AppError>;
    async fn update_category(
        &self,
        ctx: &WriteCtx,
        key: &str,
        category: CategoryWrite,
    ) -> Result<CategoryWrite, AppError>;
    async fn delete_category(&self, ctx: &WriteCtx, key: &str) -> Result<(), AppError>;

    async fn create_situation(
        &self,
        ctx: &WriteCtx,
        situation: SituationWrite,
    ) -> Result<SituationWrite, AppError>;
    async fn update_situation(
        &self,
        ctx: &WriteCtx,
        key: &str,
        situation: SituationWrite,
    ) -> Result<SituationWrite, AppError>;
    async fn delete_situation(&self, ctx: &WriteCtx, key: &str) -> Result<(), AppError>;

    async fn create_suggestion(
        &self,
        ctx: &WriteCtx,
        suggestion: SuggestionCreate,
    ) -> Result<SuggestionRecord, AppError>;
    async fn update_suggestion(
        &self,
        ctx: &WriteCtx,
        id: &str,
        suggestion: SuggestionRecord,
    ) -> Result<SuggestionRecord, AppError>;
    async fn delete_suggestion(&self, ctx: &WriteCtx, id: &str) -> Result<(), AppError>;

    async fn create_position(
        &self,
        ctx: &WriteCtx,
        position: PositionWrite,
    ) -> Result<PositionWrite, AppError>;
    async fn update_position(
        &self,
        ctx: &WriteCtx,
        key: &str,
        position: PositionWrite,
    ) -> Result<PositionWrite, AppError>;
    async fn delete_position(&self, ctx: &WriteCtx, key: &str) -> Result<(), AppError>;

    async fn create_love_status(
        &self,
        ctx: &WriteCtx,
        status: LoveStatusWrite,
    ) -> Result<LoveStatusWrite, AppError>;
    async fn update_love_status(
        &self,
        ctx: &WriteCtx,
        key: &str,
        status: LoveStatusWrite,
    ) -> Result<LoveStatusWrite, AppError>;
    async fn delete_love_status(&self, ctx: &WriteCtx, key: &str) -> Result<(), AppError>;
}

/// Body of an entity stub until its owner plan implements it. SPEC-002b-p5 checks with
/// `grep -rn "not_implemented(" admin/src/adapters` that no stub remains.
pub fn not_implemented(op: &str) -> AppError {
    AppError::internal(format!("{op} not implemented"))
}
