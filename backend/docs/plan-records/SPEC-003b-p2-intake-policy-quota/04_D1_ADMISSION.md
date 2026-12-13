---
model: sonnet
effort: medium
reason: "Apply exact Rust, tests and adapter changes for d1 admission."
---

# Task 04. D1 admission

Read [00_OVERVIEW.md](00_OVERVIEW.md) before changes. Execute this task in a single fresh executor session after plan audit. Apply the files below in order. Treat a deviation from the expected code or output as an audit correction.

Apply DDL-only migration 0005. Use the D1 writer and UTC database clock for each count-and-insert or reserve. The strict limit counts the rolling interval `(t - 600000ms, t]`. Unresolved Clef reservations count in every day; a settled reservation counts once for its verified UTC day.

## Harness

Run the ignored test using the existing D1Local harness and pinned admin Wrangler.

Create the implementation file `client/src/readings/intake/admission.rs` with only the following temporary contents to register the new tests before applying the implementation.

```rust
#[cfg(test)]
mod tests;
```

Append `mod admission;` to `client/src/readings/intake.rs` in this red phase. Create that file if it is absent. Replace the whole file with the cumulative implementation below after the red check.

Use the local D1 CLI for sequential SQL boundaries and settlement. P4 Task 04 sends overlapping intake requests through one running Worker to exercise admission contention under the real binding.

## Tests

### `client/src/readings/intake/admission/tests.rs`

```rust
use super::*;

#[test]
fn limiter_keys_canonicalize_mapped_ipv4_and_reject_missing_or_invalid_secret() {
    assert!(LimiterKey::parse_hex("").is_none());
    assert!(LimiterKey::parse_hex(&"00".repeat(32)).is_none());
    assert!(LimiterKey::parse_hex(&"xy".repeat(32)).is_none());
    let key = LimiterKey::parse_hex(&"11".repeat(32)).unwrap();
    let ip: IpAddr = "192.0.2.1".parse().unwrap();
    assert_eq!(
        key.for_ip(ip),
        key.for_ip("::ffff:192.0.2.1".parse().unwrap())
    );
    assert_ne!(key.for_ip(ip), key.for_ip("192.0.2.2".parse().unwrap()));
    assert_eq!(key.for_ip(ip).len(), 64);
}
```
### `client/tests/d1_readings_admission.rs`

```rust
use backend_client::readings::intake::admission_sql as sql;
use d1_local::D1Local;
use uuid::Uuid;

fn bind(statement: &str, parameters: &[String]) -> String {
    let mut rendered = String::new();
    let mut rest = statement;
    while let Some((before, parameter)) = rest.split_once('?') {
        rendered.push_str(before);
        let digits = parameter.bytes().take_while(u8::is_ascii_digit).count();
        let position = parameter[..digits].parse::<usize>().unwrap();
        rendered.push_str(&parameters[position - 1]);
        rest = &parameter[digits..];
    }
    rendered.push_str(rest);
    rendered
}

fn ip_statement(key: &str) -> String {
    assert_eq!(key.len(), 64);
    assert!(key.bytes().all(|byte| byte.is_ascii_hexdigit()));
    bind(sql::ADMIT_IP, &[format!("'{key}'")])
}

fn reserve_statement(id: Uuid, units: u32) -> String {
    bind(sql::RESERVE_CLEF, &[format!("'{id}'"), units.to_string()])
}

fn settle_statement(id: Uuid, day: i64, units: u32) -> String {
    bind(
        sql::SETTLE_CLEF,
        &[format!("'{id}'"), day.to_string(), units.to_string()],
    )
}

#[test]
#[ignore = "requires the installed Wrangler and isolated local D1"]
fn enforces_last_slots_and_holds_unknown_cost_at_midnight() {
    let db = D1Local::migrated("customer_admission");
    let key = "1".repeat(64);
    let insert_ip = ip_statement(&key);
    db.exec(&format!("{};", insert_ip.trim()).repeat(14))
        .unwrap();

    db.exec(&insert_ip).unwrap();
    db.exec(&insert_ip).unwrap();
    assert_eq!(db.count("reading_ip_admission"), 15);
    db.exec(&insert_ip).unwrap();
    assert_eq!(db.count("reading_ip_admission"), 15);

    let exact = ip_statement(&"2".repeat(64)).replace("unixepoch('subsec') * 1000", "1000000");
    db.exec(&format!("{};", exact.trim()).repeat(15)).unwrap();
    db.exec(&exact.replace("1000000", "1599999")).unwrap();
    assert_eq!(db.count("reading_ip_admission"), 30);
    db.exec(&exact.replace("1000000", "1600000")).unwrap();
    assert_eq!(db.count("reading_ip_admission"), 31);
    db.exec(sql::PURGE_IP).unwrap();
    assert_eq!(db.count("reading_ip_admission"), 15);

    let first_id = Uuid::new_v4();
    let second_id = Uuid::new_v4();
    let first = reserve_statement(first_id, 5000);
    let second = reserve_statement(second_id, 5000);
    db.exec(&first).unwrap();
    db.exec(&second).unwrap();
    let rows = db.query("SELECT reservation_id, utc_day FROM reading_clef_reservation");
    assert_eq!(rows.len(), 1);
    let winner = rows[0]["reservation_id"].as_str().unwrap().parse().unwrap();
    let day = rows[0]["utc_day"].as_i64().unwrap();

    db.exec("UPDATE reading_clef_reservation SET utc_day = utc_day - 1")
        .unwrap();
    let blocked = reserve_statement(Uuid::new_v4(), 4000);
    db.exec(&blocked).unwrap();
    assert_eq!(db.count("reading_clef_reservation"), 1);
    db.exec(sql::PURGE_SETTLED_CLEF).unwrap();
    assert_eq!(db.count("reading_clef_reservation"), 1);
    db.exec(&settle_statement(winner, day + 1, 20)).unwrap();
    assert_eq!(
        db.query("SELECT settled FROM reading_clef_reservation")[0]["settled"],
        0
    );
    db.exec(&settle_statement(winner, day, 20)).unwrap();
    db.exec(&settle_statement(winner, day, 0)).unwrap();
    assert_eq!(
        db.query("SELECT neurons FROM reading_clef_reservation")[0]["neurons"],
        20
    );
    db.exec(&blocked).unwrap();
    assert_eq!(db.count("reading_clef_reservation"), 2);

    let exhausted = reserve_statement(Uuid::new_v4(), 3981);
    db.exec(&exhausted).unwrap();
    assert_eq!(db.count("reading_clef_reservation"), 2);
    db.exec("UPDATE reading_clef_reservation SET utc_day = utc_day - 1")
        .unwrap();
    db.exec(&exhausted).unwrap();
    assert_eq!(db.count("reading_clef_reservation"), 3);
}
```

## Red

```bash
cargo test -p backend-client --locked --test d1_readings_admission -- --ignored
```

Expected failure before implementation. The compiler reports E0432 for the missing `readings::intake::admission_sql` re-export.

## Implementation

### `client/src/readings/intake.rs`

```rust
mod policy;

pub use policy::{
    check_clearance, inspect_policy_install, install_approved_policy, policy_review_inputs,
    prepare_policy_install, BillingEvidence, Criteria, PolicyError, PolicyInstall, PolicyMode,
    PolicyReviewPlan, Profile, ScopeRules, SuggestionPolicy, SuggestionReviewPlan, ValidatedPolicy,
    CLEF_MODEL,
};
mod options;

pub use options::{
    build_options, reading_options, resolve, source_input, InputIssue, Question, ReadingOptions,
    RelationshipOption, SourceInput, SuggestionOption, UNAVAILABLE_MESSAGE,
};
mod safety;

pub use safety::{evaluate_safety, recommend, SafetyOutcome};
mod admission;

#[cfg(target_arch = "wasm32")]
pub use admission::D1IntakeAdmission;
pub use admission::{
    sql as admission_sql, AdmissionError, ClefReservation, IntakeAdmission, KnownClefCharge,
    LimiterKey, NeuronBound,
};
```
### `client/src/readings/intake/admission.rs`

```rust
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
```
### `migrations/0005_reading_admission.sql`

```sql
CREATE TABLE reading_ip_admission (
    ip_key TEXT NOT NULL CHECK(length(ip_key) = 64),
    admitted_at_ms INTEGER NOT NULL CHECK(admitted_at_ms >= 0)
);

CREATE INDEX reading_ip_admission_lookup ON reading_ip_admission(ip_key, admitted_at_ms);
CREATE INDEX reading_ip_admission_expiry ON reading_ip_admission(admitted_at_ms);

CREATE TABLE reading_clef_reservation (
    reservation_id TEXT PRIMARY KEY NOT NULL CHECK(length(reservation_id) = 36),
    utc_day INTEGER NOT NULL CHECK(utc_day >= 0),
    neurons INTEGER NOT NULL CHECK(neurons BETWEEN 0 AND 8000),
    settled INTEGER NOT NULL CHECK(settled IN (0, 1)),
    CHECK(settled = 1 OR neurons > 0)
);

CREATE INDEX reading_clef_reservation_day ON reading_clef_reservation(utc_day);
CREATE INDEX reading_clef_reservation_pending ON reading_clef_reservation(settled) WHERE settled = 0;
```
### `client/src/readings/intake/admission/sql.rs`

```rust
pub const ADMIT_IP: &str = "
WITH clock(t) AS (SELECT CAST(unixepoch('subsec') * 1000 AS INTEGER))
INSERT INTO reading_ip_admission(ip_key, admitted_at_ms)
SELECT ?1, t FROM clock
WHERE (SELECT COUNT(*) FROM reading_ip_admission
       WHERE ip_key = ?1 AND admitted_at_ms > t - 600000) < 15
";

pub const PURGE_IP: &str = "
DELETE FROM reading_ip_admission
WHERE rowid IN (
    SELECT rowid FROM reading_ip_admission
    WHERE admitted_at_ms <= CAST(unixepoch('subsec') * 1000 AS INTEGER) - 600000
    ORDER BY admitted_at_ms LIMIT 128
)
";

pub const RESERVE_CLEF: &str = "
WITH clock(day) AS (SELECT unixepoch('now') / 86400)
INSERT INTO reading_clef_reservation(reservation_id, utc_day, neurons, settled)
SELECT ?1, day, CAST(?2 AS INTEGER), 0 FROM clock
WHERE CAST(?2 AS INTEGER) BETWEEN 1 AND 8000
  AND (
    SELECT COALESCE(SUM(neurons), 0) FROM reading_clef_reservation
    WHERE utc_day = day OR settled = 0
  ) <= 8000 - CAST(?2 AS INTEGER)
RETURNING utc_day
";

pub const SETTLE_CLEF: &str = "
UPDATE reading_clef_reservation
SET utc_day = CAST(?2 AS INTEGER), neurons = CAST(?3 AS INTEGER), settled = 1
WHERE reservation_id = ?1 AND settled = 0
  AND CAST(?2 AS INTEGER) BETWEEN utc_day AND unixepoch('now') / 86400
  AND CAST(?3 AS INTEGER) BETWEEN 0 AND neurons
";

pub const PURGE_SETTLED_CLEF: &str = "
DELETE FROM reading_clef_reservation
WHERE rowid IN (
    SELECT rowid FROM reading_clef_reservation
    WHERE settled = 1 AND utc_day < unixepoch('now') / 86400 - 1
    ORDER BY utc_day LIMIT 128
)
";
```

## Green

```bash
cargo test -p backend-client --locked --lib readings::intake::admission::tests
cargo test -p backend-client --locked --test d1_readings_admission -- --ignored
```

Expected 1 passing library tests and zero failures. Expect one passing ignored local-D1 test when run explicitly.

## Standards

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo clippy --workspace --exclude create-user --exclude seed-build --exclude d1-local --exclude knowledge-local --target wasm32-unknown-unknown --locked -- -D warnings
make check
```

Expect exit status zero for each command.
