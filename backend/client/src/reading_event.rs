use crate::middleware::security::RequestId;
use serde::Serialize;
use serde_json::{json, Value};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ReadingEvent {
    Inaccessible,
    TurnstileRefused,
    TurnstileError,
    IpLimit,
    BudgetExhausted,
    BillingUnverified,
    AdmissionFailure,
    ProviderTimeout,
    ProviderFailure,
}

impl ReadingEvent {
    fn operation(self) -> &'static str {
        match self {
            Self::Inaccessible => "saved_reading",
            _ => "intake",
        }
    }
}

pub fn emit_http(event: ReadingEvent, request_id: &RequestId) {
    write(json!({
        "operation": event.operation(),
        "outcome": event,
        "request_id": request_id.0,
    }));
}

pub(crate) fn write(fields: Value) {
    #[cfg(target_arch = "wasm32")]
    worker::console_log!("{}", fields);
    #[cfg(not(target_arch = "wasm32"))]
    println!("{fields}");
}
