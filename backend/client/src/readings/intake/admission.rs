use async_trait::async_trait;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::net::IpAddr;
use uuid::Uuid;

use super::BillingEvidence;

#[doc(hidden)]
pub mod sql;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AdmissionError;

pub struct NeuronBound(u32);

impl NeuronBound {
    pub fn reviewed(evidence: &BillingEvidence) -> Option<Self> {
        let units = u32::try_from(evidence.reservation_neurons()).ok()?;
        (1..=8000).contains(&units).then_some(Self(units))
    }

    pub fn neurons(&self) -> u32 {
        self.0
    }
}

pub struct ClefReservation {
    id: Uuid,
    utc_day: u32,
}

impl ClefReservation {
    pub fn for_id(id: Uuid, utc_day: u32) -> Self {
        Self { id, utc_day }
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn utc_day(&self) -> u32 {
        self.utc_day
    }
}

pub struct KnownClefCharge {
    pub utc_day: u32,
    pub neurons: u32,
}

impl KnownClefCharge {
    pub fn from_report(
        evidence: &BillingEvidence,
        report: &Value,
        reservation: &ClefReservation,
        dispatch_secs: u64,
        completed_secs: u64,
    ) -> Option<Self> {
        let (utc_day, neurons) = evidence.reported_charge(
            report,
            reservation.utc_day(),
            dispatch_secs,
            completed_secs,
        )?;
        Some(Self { utc_day, neurons })
    }
}

#[async_trait]
pub trait IntakeAdmission: Send + Sync {
    async fn admit_ip(&self, ip: IpAddr) -> Result<bool, AdmissionError>;
    async fn reserve_clef(
        &self,
        upper_bound: NeuronBound,
    ) -> Result<Option<ClefReservation>, AdmissionError>;
    async fn settle_clef(
        &self,
        reservation: ClefReservation,
        charge: KnownClefCharge,
    ) -> Result<(), AdmissionError>;
}

pub struct LimiterKey([u8; 32]);

impl LimiterKey {
    pub fn parse_hex(value: &str) -> Option<Self> {
        let bytes = value.as_bytes();
        if bytes.len() != 64 || !value.is_ascii() {
            return None;
        }
        let mut key = [0; 32];
        for (pair, output) in bytes.chunks_exact(2).zip(&mut key) {
            let pair = std::str::from_utf8(pair).ok()?;
            *output = u8::from_str_radix(pair, 16).ok()?;
        }
        (key != [0; 32]).then_some(Self(key))
    }

    pub fn for_ip(&self, ip: IpAddr) -> String {
        let mut hash = Sha256::new();
        hash.update(b"reading-ip-limit-v1\0");
        hash.update(self.0);
        match ip.to_canonical() {
            IpAddr::V4(ip) => {
                hash.update([4]);
                hash.update(ip.octets());
            }
            IpAddr::V6(ip) => {
                hash.update([6]);
                hash.update(ip.octets());
            }
        }
        format!("{:x}", hash.finalize())
    }
}

#[cfg(target_arch = "wasm32")]
pub use d1::D1IntakeAdmission;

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

    pub struct D1IntakeAdmission {
        db: D1Database,
        limiter_key: LimiterKey,
    }

    impl D1IntakeAdmission {
        pub fn new(db: D1Database, limiter_key: LimiterKey) -> Self {
            Self { db, limiter_key }
        }
    }

    #[async_trait]
    impl IntakeAdmission for D1IntakeAdmission {
        async fn admit_ip(&self, ip: IpAddr) -> Result<bool, AdmissionError> {
            SendFuture::new(async {
                let insert = self
                    .db
                    .prepare(sql::ADMIT_IP)
                    .bind(&[JsValue::from_str(&self.limiter_key.for_ip(ip))])
                    .map_err(|_| AdmissionError)?;
                let results = self
                    .db
                    .batch(vec![insert, self.db.prepare(sql::PURGE_IP)])
                    .await
                    .map_err(|_| AdmissionError)?;
                if results.len() != 2 || results.iter().any(|r| !r.success()) {
                    return Err(AdmissionError);
                }
                match results[0]
                    .meta()
                    .map_err(|_| AdmissionError)?
                    .and_then(|m| m.changes)
                {
                    Some(0) => Ok(false),
                    Some(1) => Ok(true),
                    _ => Err(AdmissionError),
                }
            })
            .await
        }

        async fn reserve_clef(
            &self,
            upper_bound: NeuronBound,
        ) -> Result<Option<ClefReservation>, AdmissionError> {
            SendFuture::new(async {
                let id = Uuid::new_v4();
                let insert = self
                    .db
                    .prepare(sql::RESERVE_CLEF)
                    .bind(&[
                        JsValue::from_str(&id.to_string()),
                        JsValue::from_f64(f64::from(upper_bound.neurons())),
                    ])
                    .map_err(|_| AdmissionError)?;
                let results = self
                    .db
                    .batch(vec![insert, self.db.prepare(sql::PURGE_SETTLED_CLEF)])
                    .await
                    .map_err(|_| AdmissionError)?;
                if results.len() != 2 || results.iter().any(|r| !r.success()) {
                    return Err(AdmissionError);
                }
                let rows = results[0]
                    .results::<ReservationDay>()
                    .map_err(|_| AdmissionError)?;
                match rows.as_slice() {
                    [] => Ok(None),
                    [row] => Ok(Some(ClefReservation::for_id(id, row.utc_day))),
                    _ => Err(AdmissionError),
                }
            })
            .await
        }

        async fn settle_clef(
            &self,
            reservation: ClefReservation,
            charge: KnownClefCharge,
        ) -> Result<(), AdmissionError> {
            SendFuture::new(async {
                let result = self
                    .db
                    .prepare(sql::SETTLE_CLEF)
                    .bind(&[
                        JsValue::from_str(&reservation.id().to_string()),
                        JsValue::from_f64(f64::from(charge.utc_day)),
                        JsValue::from_f64(f64::from(charge.neurons)),
                    ])
                    .map_err(|_| AdmissionError)?
                    .run()
                    .await
                    .map_err(|_| AdmissionError)?;
                if !result.success() {
                    return Err(AdmissionError);
                }
                Ok(())
            })
            .await
        }
    }
}

#[cfg(test)]
mod tests;
