//! In-memory master data for host tests (SPEC-002b). Writes run on a cloned state that is
//! swapped in only on success, like an atomic D1 batch. Audit rows go into the shared
//! `MemoryStore.audit_events`. One trait impl delegates to the entity files.

pub mod card_art;
pub mod cards;
pub mod categories;
pub mod daily;
pub mod fixture;
pub mod love_statuses;
pub mod positions;
pub mod read;
pub mod situations;
pub mod suggestions;

use crate::error::AppError;
use crate::master_data::daily_version::bump_version;
use crate::master_data::model::{
    AdminDailyDocument, AdminReadingConfig, CardArtWrite, CardWrite, CategoryWrite, DailyCardWrite,
    DailyMetadata, DailyMetadataWrite, LoveStatusWrite, PositionWrite, SituationWrite,
    SuggestionCreate, SuggestionRecord,
};
use crate::master_data::store::MasterDataStore;
use crate::master_data::write::{new_audit_id, AuditSpec, WriteCtx};
use crate::ports::AuditEventInput;
use async_trait::async_trait;
use backend_master_data::rows::{
    CardArtRow, CardRow, CategoryRow, DailyCardRow, DailyMetaRow, LoveStatusRow, PositionRow,
    SituationRow, SuggestionRow,
};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// Typed copies of the 12 master tables. Child text rows live in the parent row's map
/// (`CardRow.meanings`, `CardRow.details`, `DailyCardRow.love_by_status`); `CardArtRow.sort_order`
/// is ignored here and taken from the card when read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MasterState {
    pub love_statuses: BTreeMap<String, LoveStatusRow>,
    pub cards: BTreeMap<String, CardRow>,
    pub card_art: BTreeMap<String, CardArtRow>,
    pub daily_meta: Option<DailyMetaRow>,
    pub daily_cards: BTreeMap<String, DailyCardRow>,
    pub categories: BTreeMap<String, CategoryRow>,
    pub situations: BTreeMap<String, SituationRow>,
    pub suggestions: BTreeMap<String, SuggestionRow>,
    pub positions: BTreeMap<String, PositionRow>,
}

impl MasterState {
    /// The daily `updated` / `version` bump, same rule as `DAILY_BUMP_SQL`.
    pub fn bump_daily(&mut self, today: &str) {
        if let Some(meta) = self.daily_meta.as_mut() {
            meta.version = bump_version(&meta.version, today);
            meta.updated = today.to_string();
        }
    }
}

pub struct MemoryMasterData {
    state: Mutex<MasterState>,
    audit: Arc<Mutex<Vec<AuditEventInput>>>,
    /// Scenario 25 on host: every write returns 503 and changes nothing.
    pub fail_audit: AtomicBool,
    /// Every read and write returns 503.
    pub db_down: AtomicBool,
}

impl Default for MemoryMasterData {
    fn default() -> Self {
        Self::with_state(MasterState::default(), Arc::default())
    }
}

impl MemoryMasterData {
    pub fn with_state(state: MasterState, audit: Arc<Mutex<Vec<AuditEventInput>>>) -> Self {
        Self {
            state: Mutex::new(state),
            audit,
            fail_audit: AtomicBool::new(false),
            db_down: AtomicBool::new(false),
        }
    }

    /// The fixed fixture of `fixture::state()` with its own audit sink.
    pub fn seeded() -> Self {
        Self::seeded_with_audit(Arc::default())
    }

    /// The fixture, writing audit rows into `audit` (`MemoryStore.audit_events`).
    pub fn seeded_with_audit(audit: Arc<Mutex<Vec<AuditEventInput>>>) -> Self {
        Self::with_state(fixture::state(), audit)
    }

    pub fn snapshot(&self) -> MasterState {
        self.state.lock().unwrap().clone()
    }

    pub fn replace_state(&self, state: MasterState) {
        *self.state.lock().unwrap() = state;
    }

    fn check_up(&self) -> Result<(), AppError> {
        if self.db_down.load(Ordering::SeqCst) {
            Err(AppError::service_unavailable("simulated D1 outage"))
        } else {
            Ok(())
        }
    }

    pub fn read<T>(&self, f: impl FnOnce(&MasterState) -> T) -> Result<T, AppError> {
        self.check_up()?;
        Ok(f(&self.state.lock().unwrap()))
    }

    /// Applies `f` to a clone of the state. On `Ok((value, audits))` the audit rows are
    /// pushed and the clone replaces the state; on `Err`, or when `fail_audit` is set,
    /// nothing changes.
    pub fn apply_write<T>(
        &self,
        ctx: &WriteCtx,
        f: impl FnOnce(&mut MasterState) -> Result<(T, Vec<AuditSpec>), AppError>,
    ) -> Result<T, AppError> {
        self.check_up()?;
        let mut state = self.state.lock().unwrap();
        let mut next = state.clone();
        let (value, audits) = f(&mut next)?;
        if self.fail_audit.load(Ordering::SeqCst) {
            return Err(AppError::service_unavailable(
                "simulated audit insert failure",
            ));
        }
        let mut audit = self.audit.lock().unwrap();
        for spec in &audits {
            audit.push(spec.to_event(ctx, new_audit_id()));
        }
        *state = next;
        Ok(value)
    }
}

#[async_trait]
impl MasterDataStore for MemoryMasterData {
    async fn admin_cards(&self) -> Result<Vec<CardWrite>, AppError> {
        read::admin_cards(self)
    }
    async fn admin_daily(&self) -> Result<AdminDailyDocument, AppError> {
        read::admin_daily(self)
    }
    async fn admin_card_art(&self) -> Result<Vec<CardArtWrite>, AppError> {
        read::admin_card_art(self)
    }
    async fn admin_reading_config(&self) -> Result<AdminReadingConfig, AppError> {
        read::admin_reading_config(self)
    }

    async fn create_card(&self, ctx: &WriteCtx, card: CardWrite) -> Result<CardWrite, AppError> {
        cards::create_card(self, ctx, card)
    }
    async fn update_card(
        &self,
        ctx: &WriteCtx,
        id: &str,
        card: CardWrite,
    ) -> Result<CardWrite, AppError> {
        cards::update_card(self, ctx, id, card)
    }
    async fn delete_card(&self, ctx: &WriteCtx, id: &str) -> Result<(), AppError> {
        cards::delete_card(self, ctx, id)
    }

    async fn create_daily_card(
        &self,
        ctx: &WriteCtx,
        entry: DailyCardWrite,
    ) -> Result<DailyCardWrite, AppError> {
        daily::create_daily_card(self, ctx, entry)
    }
    async fn update_daily_card(
        &self,
        ctx: &WriteCtx,
        card_id: &str,
        entry: DailyCardWrite,
    ) -> Result<DailyCardWrite, AppError> {
        daily::update_daily_card(self, ctx, card_id, entry)
    }
    async fn delete_daily_card(&self, ctx: &WriteCtx, card_id: &str) -> Result<(), AppError> {
        daily::delete_daily_card(self, ctx, card_id)
    }
    async fn update_daily_metadata(
        &self,
        ctx: &WriteCtx,
        metadata: DailyMetadataWrite,
    ) -> Result<DailyMetadata, AppError> {
        daily::update_daily_metadata(self, ctx, metadata)
    }

    async fn create_card_art(
        &self,
        ctx: &WriteCtx,
        art: CardArtWrite,
    ) -> Result<CardArtWrite, AppError> {
        card_art::create_card_art(self, ctx, art)
    }
    async fn update_card_art(
        &self,
        ctx: &WriteCtx,
        card_id: &str,
        art: CardArtWrite,
    ) -> Result<CardArtWrite, AppError> {
        card_art::update_card_art(self, ctx, card_id, art)
    }
    async fn delete_card_art(&self, ctx: &WriteCtx, card_id: &str) -> Result<(), AppError> {
        card_art::delete_card_art(self, ctx, card_id)
    }

    async fn create_category(
        &self,
        ctx: &WriteCtx,
        category: CategoryWrite,
    ) -> Result<CategoryWrite, AppError> {
        categories::create_category(self, ctx, category)
    }
    async fn update_category(
        &self,
        ctx: &WriteCtx,
        key: &str,
        category: CategoryWrite,
    ) -> Result<CategoryWrite, AppError> {
        categories::update_category(self, ctx, key, category)
    }
    async fn delete_category(&self, ctx: &WriteCtx, key: &str) -> Result<(), AppError> {
        categories::delete_category(self, ctx, key)
    }

    async fn create_situation(
        &self,
        ctx: &WriteCtx,
        situation: SituationWrite,
    ) -> Result<SituationWrite, AppError> {
        situations::create_situation(self, ctx, situation)
    }
    async fn update_situation(
        &self,
        ctx: &WriteCtx,
        key: &str,
        situation: SituationWrite,
    ) -> Result<SituationWrite, AppError> {
        situations::update_situation(self, ctx, key, situation)
    }
    async fn delete_situation(&self, ctx: &WriteCtx, key: &str) -> Result<(), AppError> {
        situations::delete_situation(self, ctx, key)
    }

    async fn create_suggestion(
        &self,
        ctx: &WriteCtx,
        suggestion: SuggestionCreate,
    ) -> Result<SuggestionRecord, AppError> {
        suggestions::create_suggestion(self, ctx, suggestion)
    }
    async fn update_suggestion(
        &self,
        ctx: &WriteCtx,
        id: &str,
        suggestion: SuggestionRecord,
    ) -> Result<SuggestionRecord, AppError> {
        suggestions::update_suggestion(self, ctx, id, suggestion)
    }
    async fn delete_suggestion(&self, ctx: &WriteCtx, id: &str) -> Result<(), AppError> {
        suggestions::delete_suggestion(self, ctx, id)
    }

    async fn create_position(
        &self,
        ctx: &WriteCtx,
        position: PositionWrite,
    ) -> Result<PositionWrite, AppError> {
        positions::create_position(self, ctx, position)
    }
    async fn update_position(
        &self,
        ctx: &WriteCtx,
        key: &str,
        position: PositionWrite,
    ) -> Result<PositionWrite, AppError> {
        positions::update_position(self, ctx, key, position)
    }
    async fn delete_position(&self, ctx: &WriteCtx, key: &str) -> Result<(), AppError> {
        positions::delete_position(self, ctx, key)
    }

    async fn create_love_status(
        &self,
        ctx: &WriteCtx,
        status: LoveStatusWrite,
    ) -> Result<LoveStatusWrite, AppError> {
        love_statuses::create_love_status(self, ctx, status)
    }
    async fn update_love_status(
        &self,
        ctx: &WriteCtx,
        key: &str,
        status: LoveStatusWrite,
    ) -> Result<LoveStatusWrite, AppError> {
        love_statuses::update_love_status(self, ctx, key, status)
    }
    async fn delete_love_status(&self, ctx: &WriteCtx, key: &str) -> Result<(), AppError> {
        love_statuses::delete_love_status(self, ctx, key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::master_data::write::{Action, Entity};
    use axum::http::StatusCode;

    fn ctx() -> WriteCtx {
        WriteCtx::new("u-admin", "req-1", 1_795_194_000)
    }

    fn rename_past(state: &mut MasterState) -> Result<((), Vec<AuditSpec>), AppError> {
        state.positions.get_mut("past").unwrap().label = "Changed".to_string();
        state.bump_daily("2026-11-21");
        Ok((
            (),
            vec![AuditSpec {
                entity: Entity::Position,
                action: Action::Update,
                key: "past".to_string(),
                changed_fields: vec!["label".to_string()],
            }],
        ))
    }

    #[test]
    fn apply_write_swaps_state_and_pushes_audit() {
        let audit = Arc::default();
        let store = MemoryMasterData::seeded_with_audit(Arc::clone(&audit));
        store.apply_write(&ctx(), rename_past).unwrap();
        let state = store.snapshot();
        assert_eq!(state.positions["past"].label, "Changed");
        let meta = state.daily_meta.unwrap();
        assert_eq!(meta.version, "daily-v1-draft-2026-11-21");
        assert_eq!(meta.updated, "2026-11-21");
        let events = audit.lock().unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].event_type, "master_data.position.update");
        assert_eq!(events[0].actor_user_id.as_deref(), Some("u-admin"));
    }

    #[test]
    fn rejected_write_changes_nothing() {
        let audit: Arc<Mutex<Vec<AuditEventInput>>> = Arc::default();
        let store = MemoryMasterData::seeded_with_audit(Arc::clone(&audit));
        let before = store.snapshot();
        let err = store
            .apply_write(&ctx(), |state| -> Result<((), Vec<AuditSpec>), AppError> {
                state.positions.clear();
                Err(AppError::conflict("rejected"))
            })
            .unwrap_err();
        assert_eq!(err.status, StatusCode::CONFLICT);
        assert_eq!(store.snapshot(), before);
        assert!(audit.lock().unwrap().is_empty());
    }

    #[test]
    fn fail_audit_returns_503_and_changes_nothing() {
        let audit: Arc<Mutex<Vec<AuditEventInput>>> = Arc::default();
        let store = MemoryMasterData::seeded_with_audit(Arc::clone(&audit));
        store.fail_audit.store(true, Ordering::SeqCst);
        let before = store.snapshot();
        let err = store.apply_write(&ctx(), rename_past).unwrap_err();
        assert_eq!(err.status, StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(store.snapshot(), before);
        assert!(audit.lock().unwrap().is_empty());
    }

    #[test]
    fn db_down_fails_reads_and_writes() {
        let store = MemoryMasterData::seeded();
        store.db_down.store(true, Ordering::SeqCst);
        assert_eq!(
            store.read(|s| s.cards.len()).unwrap_err().status,
            StatusCode::SERVICE_UNAVAILABLE
        );
        assert_eq!(
            store.apply_write(&ctx(), rename_past).unwrap_err().status,
            StatusCode::SERVICE_UNAVAILABLE
        );
    }

    #[test]
    fn fixture_references_are_consistent() {
        let state = MemoryMasterData::seeded().snapshot();
        assert!(state.love_statuses.len() >= 3);
        for (id, art) in &state.card_art {
            assert_eq!(
                state.cards[id].art.as_deref(),
                Some(art.art.as_str()),
                "{id}"
            );
        }
        for card in state.cards.values() {
            for key in card.meanings.keys().chain(card.details.keys()) {
                assert!(state.love_statuses.contains_key(key), "{key}");
            }
        }
        for entry in state.daily_cards.values() {
            assert!(state.cards.contains_key(&entry.card_id));
            for key in entry.love_by_status.keys() {
                assert!(state.love_statuses.contains_key(key), "{key}");
            }
        }
        for situation in state.situations.values() {
            if let Some(category) = &situation.category {
                assert!(state.categories.contains_key(category));
            }
        }
        for suggestion in state.suggestions.values() {
            if let Some(category) = &suggestion.category {
                assert!(state.categories.contains_key(category));
            }
        }
        assert!(state.daily_meta.is_some());
    }
}
