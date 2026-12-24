use super::Profile;
use crate::ports::ClientPorts;
use crate::security::turnstile::TurnstileGuard;
use async_trait::async_trait;
use backend_engine_a::knowledge::{Category, Intent};
use serde::Serialize;
use serde_json::{json, Value};
use std::future::{poll_fn, Future};
use std::net::IpAddr;
use std::pin::pin;
use std::task::Poll;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TurnstileError {
    Rejected,
    Unavailable,
}

#[async_trait]
pub trait IntakeTurnstile: Send + Sync {
    async fn verify(&self, proof: Option<&str>, ip: IpAddr) -> Result<(), TurnstileError>;
}

pub struct GuardTurnstile {
    guard: TurnstileGuard,
    ports: ClientPorts,
}

impl GuardTurnstile {
    pub fn new(guard: TurnstileGuard, ports: ClientPorts) -> Self {
        Self { guard, ports }
    }
}

#[async_trait]
impl IntakeTurnstile for GuardTurnstile {
    async fn verify(&self, proof: Option<&str>, ip: IpAddr) -> Result<(), TurnstileError> {
        self.guard
            .verify_token(&self.ports, proof, Some(ip.to_canonical().to_string()))
            .await
            .map_err(|error| {
                if error.status == http::StatusCode::FORBIDDEN {
                    TurnstileError::Rejected
                } else {
                    TurnstileError::Unavailable
                }
            })
    }
}

#[derive(Serialize)]
pub struct ClefInput<'a> {
    model: &'static str,
    state: &'a str,
    questions: Value,
}

impl<'a> ClefInput<'a> {
    pub fn for_question(question: &'a str, profile: &Profile) -> Self {
        let categories = Category::ALL
            .iter()
            .map(|key| {
                (
                    key.as_str().to_owned(),
                    Value::String(key.as_str().to_owned()),
                )
            })
            .collect::<serde_json::Map<_, _>>();
        let intents = Intent::ALL
            .iter()
            .map(|key| {
                (
                    key.as_str().to_owned(),
                    Value::String(key.as_str().to_owned()),
                )
            })
            .collect::<serde_json::Map<_, _>>();
        Self {
            model: "clef",
            state: question,
            questions: json!({
                "self_harm": noul(&profile.self_harm.instruction),
                "out_of_scope": noul(&profile.out_of_scope.instruction),
                "direct_comparison": noul(&profile.direct_comparison.instruction),
                "multiple_questions": noul(&profile.multiple_questions.instruction),
                "category": choice(&profile.category_instruction, categories),
                "question_type": choice(&profile.question_type_instruction, intents),
            }),
        }
    }
}

fn noul(instructions: &str) -> Value {
    json!({"type":"noul", "instructions":instructions})
}

fn choice(instructions: &str, criteria: serde_json::Map<String, Value>) -> Value {
    json!({"type":"choice", "instructions":instructions, "criteria":criteria})
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ClefError {
    Unavailable,
    Deadline,
}

#[async_trait]
pub trait ClefPort: Send + Sync {
    async fn invoke(&self, input: ClefInput<'_>) -> Result<Value, ClefError>;
}

pub const CLEF_DEADLINE_MS: u32 = 2000;

pub async fn before_deadline<T>(
    operation: impl Future<Output = Result<T, ClefError>>,
    timer: impl Future<Output = ()>,
    elapsed_ms: impl Fn() -> f64,
) -> Result<T, ClefError> {
    within_deadline(
        CLEF_DEADLINE_MS,
        ClefError::Deadline,
        operation,
        timer,
        elapsed_ms,
    )
    .await
}

/// Resolve `operation` only if it finishes inside `deadline_ms` by both the timer and the
/// monotonic clock; otherwise return `late`. A result that arrives after the deadline is dropped.
pub async fn within_deadline<T, E: Copy>(
    deadline_ms: u32,
    late: E,
    operation: impl Future<Output = Result<T, E>>,
    timer: impl Future<Output = ()>,
    elapsed_ms: impl Fn() -> f64,
) -> Result<T, E> {
    let mut operation = pin!(operation);
    let mut timer = pin!(timer);
    poll_fn(|cx| {
        let in_time = || (0.0..f64::from(deadline_ms)).contains(&elapsed_ms());
        if timer.as_mut().poll(cx).is_ready() || !in_time() {
            return Poll::Ready(Err(late));
        }
        let result = operation.as_mut().poll(cx);
        if result.is_ready() && !in_time() {
            return Poll::Ready(Err(late));
        }
        result
    })
    .await
}

#[cfg(target_arch = "wasm32")]
pub use worker_clef::{WorkerClef, WorkerSummaryModel};

#[cfg(target_arch = "wasm32")]
mod worker_clef {
    use super::*;
    use crate::readings::intake::CLEF_MODEL;
    use wasm_bindgen::prelude::{wasm_bindgen, JsValue};
    use wasm_bindgen::JsCast;
    use worker::js_sys::{Function, Promise, JSON};
    use worker::send::SendFuture;
    use worker::wasm_bindgen_futures::JsFuture;
    use worker::Ai;

    #[wasm_bindgen]
    extern "C" {
        #[wasm_bindgen(typescript_type = "Ai")]
        type AiBinding;

        #[wasm_bindgen(method, structural, catch, js_name = run)]
        fn run_json(this: &AiBinding, model: &str, input: &JsValue) -> Result<Promise, JsValue>;

        #[wasm_bindgen(js_namespace = performance, js_name = now)]
        fn monotonic_millis() -> f64;

        #[wasm_bindgen(js_name = setTimeout)]
        fn set_timeout(callback: &Function, milliseconds: u32) -> JsValue;

        #[wasm_bindgen(js_name = clearTimeout)]
        fn clear_timeout(handle: &JsValue);
    }

    // Preserve the runtime's timer handle across the wasm boundary.
    struct CancelTimer(JsValue);

    impl Drop for CancelTimer {
        fn drop(&mut self) {
            clear_timeout(&self.0);
        }
    }

    pub struct WorkerSummaryModel(Ai);

    impl WorkerSummaryModel {
        pub fn new(binding: Ai) -> Self {
            Self(binding)
        }
    }

    #[async_trait]
    impl crate::readings::summary::SummaryModel for WorkerSummaryModel {
        async fn run(&self, input: Value) -> Result<Value, crate::readings::summary::ModelError> {
            use crate::readings::summary::{ModelError, SUMMARY_DEADLINE_MS, SUMMARY_MODEL};
            SendFuture::new(async move {
                let start = monotonic_millis();
                let model = async {
                    let json =
                        serde_json::to_string(&input).map_err(|_| ModelError::Unavailable)?;
                    let payload = JSON::parse(&json).map_err(|_| ModelError::Unavailable)?;
                    let binding: &AiBinding = self.0.as_ref().unchecked_ref();
                    let promise = binding
                        .run_json(SUMMARY_MODEL, &payload)
                        .map_err(|_| ModelError::Unavailable)?;
                    let output = JsFuture::from(promise)
                        .await
                        .map_err(|_| ModelError::Unavailable)?;
                    let json = JSON::stringify(&output)
                        .ok()
                        .and_then(|value| value.as_string())
                        .ok_or(ModelError::Unavailable)?;
                    serde_json::from_str(&json).map_err(|_| ModelError::Unavailable)
                };
                let mut handle = JsValue::UNDEFINED;
                let timer = Promise::new(&mut |resolve, _| {
                    handle = set_timeout(&resolve, SUMMARY_DEADLINE_MS);
                });
                let _cancel_timer = CancelTimer(handle);
                within_deadline(
                    SUMMARY_DEADLINE_MS,
                    ModelError::Deadline,
                    model,
                    async {
                        let _ = JsFuture::from(timer).await;
                    },
                    || monotonic_millis() - start,
                )
                .await
            })
            .await
        }
    }

    pub struct WorkerClef(Ai);

    impl WorkerClef {
        pub fn new(binding: Ai) -> Self {
            Self(binding)
        }
    }

    #[async_trait]
    impl ClefPort for WorkerClef {
        async fn invoke(&self, input: ClefInput<'_>) -> Result<Value, ClefError> {
            SendFuture::new(async move {
                let start = monotonic_millis();
                let model = async {
                    // Clef expects JSON objects, including the nested questions and criteria.
                    let json = serde_json::to_string(&input).map_err(|_| ClefError::Unavailable)?;
                    let payload = JSON::parse(&json).map_err(|_| ClefError::Unavailable)?;
                    let binding: &AiBinding = self.0.as_ref().unchecked_ref();
                    let promise = binding
                        .run_json(CLEF_MODEL, &payload)
                        .map_err(|_| ClefError::Unavailable)?;
                    let output = JsFuture::from(promise)
                        .await
                        .map_err(|_| ClefError::Unavailable)?;
                    let json = JSON::stringify(&output)
                        .ok()
                        .and_then(|value| value.as_string())
                        .ok_or(ClefError::Unavailable)?;
                    serde_json::from_str(&json).map_err(|_| ClefError::Unavailable)
                };
                let mut handle = JsValue::UNDEFINED;
                let timer = Promise::new(&mut |resolve, _| {
                    handle = set_timeout(&resolve, CLEF_DEADLINE_MS);
                });
                let _cancel_timer = CancelTimer(handle);
                before_deadline(
                    model,
                    async {
                        let _ = JsFuture::from(timer).await;
                    },
                    || monotonic_millis() - start,
                )
                .await
            })
            .await
        }
    }
}

#[cfg(test)]
pub(super) mod tests;
