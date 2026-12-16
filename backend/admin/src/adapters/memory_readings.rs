//! In-memory adapter of the owner reading port for host tests (SPEC-003c p5). It applies the
//! same expiry, order, filter and page rules as the D1 statements, and records the trace-read
//! audit row in the audit list shared with `MemoryStore`. Its list clock is its own
//! (`set_now`, starting at 0, so nothing expires until a test sets it); the trace uses the
//! request time in `WriteCtx`, like the D1 adapter.

use crate::error::AppError;
use crate::knowledge::reading_model::{
    Cursor, ReadingFilter, ReadingId, ReadingPage, ReadingSummary, ReadingTrace, READING_PAGE_SIZE,
};
use crate::knowledge::reading_sql::{
    build_trace, page_from, trace_audit_event, READING_NOT_FOUND, READING_TTL_SECS,
};
use crate::knowledge::store::ReadingAdminStore;
use crate::master_data::write::{new_audit_id, WriteCtx};
use crate::ports::AuditEventInput;
use async_trait::async_trait;
use backend_engine_a::knowledge::ReleaseId;
use backend_engine_a::reading_records::{
    BaselineRecord, ExpansionRecord, Selection, StageText, TraceRecord,
};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

/// One saved reading as the client Worker stores it, without intake ID or verifier.
#[derive(Debug, Clone)]
pub struct MemoryReading {
    pub id: ReadingId,
    pub release_id: ReleaseId,
    pub selection: Selection,
    pub started_at: u64,
    pub baseline: BaselineRecord,
    pub baseline_trace: TraceRecord,
    pub expansion: Option<(ExpansionRecord, TraceRecord)>,
}

impl MemoryReading {
    fn expires_at(&self) -> u64 {
        self.started_at.saturating_add(READING_TTL_SECS)
    }

    fn needs_owner(&self) -> bool {
        self.baseline.result == StageText::NeedsOwner
            || self
                .expansion
                .as_ref()
                .is_some_and(|(record, _)| record.result == StageText::NeedsOwner)
    }

    fn summary(&self) -> ReadingSummary {
        ReadingSummary {
            reading_id: self.id.clone(),
            started_at: self.started_at,
            release_id: self.release_id.clone(),
            category: self.selection.category,
            question_type: self.selection.question_type,
            fourth_card_drawn: self.expansion.is_some(),
            needs_owner: self.needs_owner(),
        }
    }
}

#[derive(Default)]
pub struct MemoryReadings {
    readings: Mutex<Vec<MemoryReading>>,
    audit: Arc<Mutex<Vec<AuditEventInput>>>,
    fail_audit: AtomicBool,
    now_secs: AtomicU64,
}

impl MemoryReadings {
    pub fn with_audit(audit: Arc<Mutex<Vec<AuditEventInput>>>) -> Self {
        Self {
            audit,
            ..Self::default()
        }
    }

    pub fn insert(&self, reading: MemoryReading) {
        let mut readings = self.readings.lock().unwrap_or_else(|e| e.into_inner());
        readings.retain(|stored| stored.id != reading.id);
        readings.push(reading);
    }

    /// Customer deletion: the reading and its trace are gone, no tombstone is kept.
    pub fn remove(&self, id: &str) {
        self.readings
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|stored| stored.id != id);
    }

    /// The list clock (seconds).
    pub fn set_now(&self, now_secs: u64) {
        self.now_secs.store(now_secs, Ordering::SeqCst);
    }

    /// Makes every later trace read fail before its audit row is stored (503, no audit row).
    pub fn set_audit_failure(&self, fail: bool) {
        self.fail_audit.store(fail, Ordering::SeqCst);
    }
}

#[async_trait]
impl ReadingAdminStore for MemoryReadings {
    async fn quota(&self) -> Result<crate::knowledge::quota::Quota, AppError> {
        crate::knowledge::quota::Ledger::empty(self.now_secs.load(Ordering::SeqCst)).snapshot()
    }

    async fn list_readings(
        &self,
        filter: ReadingFilter,
        cursor: Option<Cursor>,
    ) -> Result<ReadingPage, AppError> {
        let now = self.now_secs.load(Ordering::SeqCst);
        let readings = self.readings.lock().unwrap_or_else(|e| e.into_inner());
        let mut matching: Vec<&MemoryReading> = readings
            .iter()
            .filter(|reading| reading.expires_at() > now)
            .filter(|reading| !filter.needs_owner_only || reading.needs_owner())
            .filter(|reading| {
                cursor.as_ref().is_none_or(|cursor| {
                    (reading.started_at, reading.id.as_str())
                        < (cursor.started_at, cursor.reading_id.as_str())
                })
            })
            .collect();
        matching.sort_by(|a, b| (b.started_at, b.id.as_str()).cmp(&(a.started_at, a.id.as_str())));
        Ok(page_from(
            matching
                .into_iter()
                .take(READING_PAGE_SIZE + 1)
                .map(MemoryReading::summary)
                .collect(),
        ))
    }

    async fn open_reading_trace(
        &self,
        ctx: &WriteCtx,
        id: &ReadingId,
    ) -> Result<ReadingTrace, AppError> {
        let reading = self
            .readings
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .find(|reading| &reading.id == id && reading.expires_at() > ctx.now_secs)
            .cloned()
            .ok_or_else(|| AppError::not_found(READING_NOT_FOUND))?;
        if self.fail_audit.load(Ordering::SeqCst) {
            return Err(AppError::service_unavailable("forced audit failure"));
        }
        self.audit
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(trace_audit_event(ctx, id, &new_audit_id()));
        Ok(build_trace(
            reading.id,
            reading.release_id,
            reading.selection,
            reading.baseline,
            reading.baseline_trace,
            reading.expansion,
        ))
    }
}
