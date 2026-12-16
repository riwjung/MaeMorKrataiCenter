//! Owner view of the application's D1 admission ledger. Keep the inclusion predicate
//! aligned with client/readings/intake/admission/sql.rs (D41).
use crate::adapters::d1_master_data::stmt::SqlStmt;
use crate::error::AppError;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

const LIMIT: u64 = 8_000;

pub fn statement() -> SqlStmt {
    SqlStmt::new(
        "WITH clock AS (SELECT unixepoch() AS now, unixepoch()/86400 AS day),
         active AS (SELECT a.version,v.digest,v.material
             FROM reading_policy_activations a LEFT JOIN reading_policy_versions v USING(version)
             ORDER BY a.generation DESC LIMIT 1)
         SELECT json_object(
             'as_of',now, 'version',version,'digest',digest,'material',material,
             'settled_today',coalesce(sum(neurons) FILTER (WHERE settled=1),0),
             'pending_today',coalesce(sum(neurons) FILTER (WHERE settled=0 AND utc_day=day),0),
             'carried',coalesce(sum(neurons) FILTER (WHERE settled=0 AND utc_day<>day),0),
             'pending_count',count(*) FILTER (WHERE settled=0),
             'settled_count',count(*) FILTER (WHERE settled=1)
         ) AS row_json FROM clock LEFT JOIN active ON 1
         LEFT JOIN reading_clef_reservation ON utc_day >= day
             OR (settled=0 AND utc_day=day-1 AND now % 86400 < 300)",
        vec![],
    )
}

#[derive(Deserialize, Default)]
pub struct Ledger {
    pub as_of: u64,
    version: Option<String>,
    digest: Option<String>,
    material: Option<String>,
    settled_today: u64,
    pending_today: u64,
    carried: u64,
    pending_count: u64,
    settled_count: u64,
}

#[derive(Deserialize)]
struct Material {
    version: String,
    mode: String,
    billing_evidence: Option<Billing>,
}

#[derive(Deserialize)]
struct Billing {
    max_billable_input_tokens: u32,
    max_billable_neurons_per_million_tokens: u32,
    additional_neurons_per_call: u32,
    verified_usage: Option<serde_json::Value>,
}

#[derive(Serialize)]
pub struct Quota {
    pub as_of: u64,
    pub policy: Option<String>,
    pub mode: String,
    pub limit: u64,
    pub settled_today: u64,
    pub pending_today: u64,
    pub carried: u64,
    pub pending_count: u64,
    pub settled_count: u64,
    pub remaining: u64,
    pub per_call: Option<u64>,
    pub calls_available: u64,
    pub verified_usage: bool,
}

fn unavailable() -> AppError {
    AppError::service_unavailable("Quota snapshot unavailable")
}

pub fn parse(rows: &[String]) -> Result<Quota, AppError> {
    let [row] = rows else {
        return Err(unavailable());
    };
    let ledger: Ledger = serde_json::from_str(row).map_err(|_| unavailable())?;
    ledger.snapshot()
}

impl Ledger {
    pub fn empty(as_of: u64) -> Self {
        Self {
            as_of,
            ..Self::default()
        }
    }
    pub fn snapshot(self) -> Result<Quota, AppError> {
        let (mode, billing) = match (&self.version, self.digest, self.material) {
            (None, None, None) => ("closed".to_owned(), None),
            (Some(version), Some(digest), Some(material)) => {
                let bytes = URL_SAFE_NO_PAD
                    .decode(material)
                    .map_err(|_| unavailable())?;
                if URL_SAFE_NO_PAD.encode(Sha256::digest(&bytes)) != digest {
                    return Err(unavailable());
                }
                let data: Material = serde_json::from_slice(&bytes).map_err(|_| unavailable())?;
                if data.version != *version
                    || !matches!(data.mode.as_str(), "closed" | "typed" | "predefined_only")
                {
                    return Err(unavailable());
                }
                (data.mode, data.billing_evidence)
            }
            _ => return Err(unavailable()),
        };
        let per_call = billing
            .as_ref()
            .map(|b| {
                let n = (u64::from(b.max_billable_input_tokens)
                    * u64::from(b.max_billable_neurons_per_million_tokens))
                .div_ceil(1_000_000)
                    + u64::from(b.additional_neurons_per_call);
                if !(1..=LIMIT).contains(&n) {
                    return Err(unavailable());
                }
                Ok(n)
            })
            .transpose()?;
        let remaining = LIMIT
            .saturating_sub(self.settled_today)
            .saturating_sub(self.pending_today)
            .saturating_sub(self.carried);
        Ok(Quota {
            as_of: self.as_of,
            policy: self.version,
            limit: LIMIT,
            settled_today: self.settled_today,
            pending_today: self.pending_today,
            carried: self.carried,
            pending_count: self.pending_count,
            settled_count: self.settled_count,
            remaining,
            per_call,
            calls_available: if mode == "closed" {
                0
            } else {
                per_call.map_or(0, |cost| remaining / cost)
            },
            verified_usage: billing.is_some_and(|b| b.verified_usage.is_some()),
            mode,
        })
    }
}
