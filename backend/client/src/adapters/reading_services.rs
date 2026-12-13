use crate::ports::ClientPorts;
use crate::readings::intake::{
    AdmissionError, ClefError, ClefInput, ClefPort, ClefReservation, D1IntakeAdmission,
    GuardTurnstile, IntakeAdmission, IntakeService, KnownClefCharge, LimiterKey, NeuronBound,
    WorkerClef,
};
use crate::readings::lifecycle::ReadingService;
use crate::readings::store::{PurgeStream, SqlReadingStore};
use crate::routes::readings::ReadingServices;
use crate::security::turnstile::{TurnstileGuard, WorkerTurnstileTransport};
use async_trait::async_trait;
use serde_json::Value;
use std::net::IpAddr;
use std::sync::Arc;
use worker::Env;

const LIMITER_KEY_SECRET: &str = "READING_LIMITER_KEY";

struct UnavailableAdmission;

#[async_trait]
impl IntakeAdmission for UnavailableAdmission {
    async fn admit_ip(&self, _ip: IpAddr) -> Result<bool, AdmissionError> {
        Err(AdmissionError)
    }

    async fn reserve_clef(
        &self,
        _limit: NeuronBound,
    ) -> Result<Option<ClefReservation>, AdmissionError> {
        Err(AdmissionError)
    }

    async fn settle_clef(
        &self,
        _reservation: ClefReservation,
        _charge: KnownClefCharge,
    ) -> Result<(), AdmissionError> {
        Err(AdmissionError)
    }
}

struct UnavailableClef;

#[async_trait]
impl ClefPort for UnavailableClef {
    async fn invoke(&self, _input: ClefInput<'_>) -> Result<Value, ClefError> {
        Err(ClefError::Unavailable)
    }
}

pub fn from_env(env: &Env, ports: &ClientPorts) -> ReadingServices {
    let (Ok(db), Ok(admission_db)) = (env.d1("DB"), env.d1("DB")) else {
        return ReadingServices::default();
    };
    let store = Arc::new(SqlReadingStore::from_d1(db));
    let admission: Arc<dyn IntakeAdmission> = match env
        .secret(LIMITER_KEY_SECRET)
        .ok()
        .and_then(|v| LimiterKey::parse_hex(&v.to_string()))
    {
        Some(key) => Arc::new(D1IntakeAdmission::new(admission_db, key)),
        None => Arc::new(UnavailableAdmission),
    };
    let clef: Arc<dyn ClefPort> = match env.ai("AI") {
        Ok(ai) => Arc::new(WorkerClef::new(ai)),
        Err(_) => Arc::new(UnavailableClef),
    };
    let turnstile = Arc::new(GuardTurnstile::new(
        TurnstileGuard::new(Arc::new(WorkerTurnstileTransport)),
        ports.clone(),
    ));
    ReadingServices {
        intake: Some(Arc::new(IntakeService::new(
            store.clone(),
            admission,
            turnstile,
            clef,
            ports.clock.clone(),
        ))),
        lifecycle: Some(Arc::new(ReadingService::new(store))),
    }
}

pub async fn cleanup(env: &Env) {
    use crate::readings::retention::{drain, Summary};
    use wasm_bindgen::prelude::*;

    #[wasm_bindgen]
    extern "C" {
        #[wasm_bindgen(js_namespace = performance, js_name = now)]
        fn monotonic_millis() -> f64;
    }
    let service = env
        .d1("DB")
        .ok()
        .map(|db| ReadingService::new(Arc::new(SqlReadingStore::from_d1(db))));
    for stream in [PurgeStream::Readings, PurgeStream::Pending] {
        let summary = match &service {
            Some(service) => drain(stream, || service.cleanup(stream), monotonic_millis).await,
            None => Summary::unavailable(),
        };
        crate::reading_event::write(summary.fields(stream));
    }
}
