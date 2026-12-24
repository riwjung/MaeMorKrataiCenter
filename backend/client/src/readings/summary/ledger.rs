//! One reservation per reading, inside the summary cap (proposal §2–3). The summary cap sits
//! beside the D41 Clef budget, never inside it: 8,000 + 1,500 stays within the 10,000 Free pool.

use crate::readings::store::ReadingId;
use async_trait::async_trait;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LedgerError;

#[derive(Debug, PartialEq, Eq)]
pub struct SummaryReservation {
    pub reading_id: ReadingId,
    pub utc_day: u32,
}

#[async_trait]
pub trait SummaryLedger: Send + Sync {
    /// `Ok(None)` when the reading already used its attempt, is gone or the day's cap is full.
    async fn reserve(
        &self,
        reading: &ReadingId,
        neurons: u32,
    ) -> Result<Option<SummaryReservation>, LedgerError>;
    /// Lower the hold to the reported charge. Unknown charges stay held for the day.
    async fn settle(
        &self,
        reservation: &SummaryReservation,
        neurons: u32,
    ) -> Result<(), LedgerError>;
}

pub mod sql {
    // Mirrors D41: the previous UTC day's pending holds count during the first five minutes.
    pub const RESERVE_SUMMARY: &str = "
WITH clock(day, seconds, now) AS (
    SELECT unixepoch('now') / 86400, unixepoch('now') % 86400, unixepoch('now')
)
INSERT INTO reading_summary_reservation(reading_id, utc_day, neurons, settled)
SELECT ?1, day, CAST(?2 AS INTEGER), 0 FROM clock
WHERE CAST(?2 AS INTEGER) BETWEEN 1 AND 1500
  AND EXISTS (SELECT 1 FROM reading_sessions WHERE reading_id = ?1 AND expires_at > now)
  AND (
    SELECT COALESCE(SUM(neurons), 0) FROM reading_summary_reservation
    WHERE utc_day >= day OR (settled = 0 AND utc_day = day - 1 AND seconds < 300)
  ) <= 1500 - CAST(?2 AS INTEGER)
ON CONFLICT(reading_id) DO NOTHING
RETURNING utc_day
";

    pub const SETTLE_SUMMARY: &str = "
UPDATE reading_summary_reservation
SET neurons = CAST(?3 AS INTEGER), settled = 1
WHERE reading_id = ?1 AND settled = 0
  AND utc_day = CAST(?2 AS INTEGER)
  AND CAST(?3 AS INTEGER) BETWEEN 0 AND neurons
";
}

#[cfg(target_arch = "wasm32")]
pub use d1::D1SummaryLedger;

#[cfg(target_arch = "wasm32")]
mod d1 {
    use super::*;
    use serde::Deserialize;
    use wasm_bindgen::JsValue;
    use worker::{send::SendFuture, D1Database};

    #[derive(Deserialize)]
    struct ReservationDay {
        utc_day: u32,
    }

    pub struct D1SummaryLedger(D1Database);

    impl D1SummaryLedger {
        pub fn new(db: D1Database) -> Self {
            Self(db)
        }
    }

    #[async_trait]
    impl SummaryLedger for D1SummaryLedger {
        async fn reserve(
            &self,
            reading: &ReadingId,
            neurons: u32,
        ) -> Result<Option<SummaryReservation>, LedgerError> {
            SendFuture::new(async {
                let rows = self
                    .0
                    .prepare(sql::RESERVE_SUMMARY)
                    .bind(&[
                        JsValue::from_str(reading.as_str()),
                        JsValue::from_f64(f64::from(neurons)),
                    ])
                    .map_err(|_| LedgerError)?
                    .all()
                    .await
                    .map_err(|_| LedgerError)?;
                if !rows.success() {
                    return Err(LedgerError);
                }
                let rows = rows.results::<ReservationDay>().map_err(|_| LedgerError)?;
                match rows.as_slice() {
                    [] => Ok(None),
                    [row] => Ok(Some(SummaryReservation {
                        reading_id: reading.clone(),
                        utc_day: row.utc_day,
                    })),
                    _ => Err(LedgerError),
                }
            })
            .await
        }

        async fn settle(
            &self,
            reservation: &SummaryReservation,
            neurons: u32,
        ) -> Result<(), LedgerError> {
            SendFuture::new(async {
                let result = self
                    .0
                    .prepare(sql::SETTLE_SUMMARY)
                    .bind(&[
                        JsValue::from_str(reservation.reading_id.as_str()),
                        JsValue::from_f64(f64::from(reservation.utc_day)),
                        JsValue::from_f64(f64::from(neurons)),
                    ])
                    .map_err(|_| LedgerError)?
                    .run()
                    .await
                    .map_err(|_| LedgerError)?;
                result.success().then_some(()).ok_or(LedgerError)
            })
            .await
        }
    }
}
