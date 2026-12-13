---
model: sonnet
effort: medium
reason: "Apply exact Rust, tests and adapter changes for turnstile and clef."
---

# Task 05. Turnstile and Clef

Read [00_OVERVIEW.md](00_OVERVIEW.md) before changes. Execute this task in a single fresh executor session after plan audit. Apply the files below in order. Treat a deviation from the expected code or output as an audit correction.

Use the existing server Turnstile guard and direct Workers AI binding. Serializing the Clef request produces only the question and reviewed model inputs. Build the direct binding payload as JSON objects, including the question map and nested criteria. Start a local two-second timer alongside the single AI promise. Keep its JavaScript timer handle opaque and cancel it on exit. Compare elapsed time again before using the result and discard late returns. [Clef request schema](https://developers.cloudflare.com/workers-ai/models/clef/)

## Harness

Use the existing memory ClientPorts plus a fake siteverify transport. Use a locally controlled timer and operation future to prove timeout locally. This test never invokes the Workers AI binding. P4 Task 04 exercises the adapter, nested JSON and runtime deadline using a temporary synthetic binding.

Create the implementation file `client/src/readings/intake/providers.rs` with only the following temporary contents to register the new tests before applying the implementation.

```rust
#[cfg(test)]
mod tests;
```

Append `mod providers;` to `client/src/readings/intake.rs` in this red phase. Create that file if it is absent. Replace the whole file with the cumulative implementation below after the red check.

## Tests

### `client/src/readings/intake/providers/tests.rs`

```rust
use super::*;
use crate::adapters::memory::MemoryClientStore;
use crate::config::Environment;
use crate::error::ClientError;
use crate::readings::intake::policy::tests::{draft, install};
use crate::readings::intake::ValidatedPolicy;
use crate::security::turnstile::{
    TurnstileSiteVerifyRequest, TurnstileSiteVerifyResponse, TurnstileTransport,
};
use std::cell::Cell;
use std::future::{pending, ready};
use std::sync::Arc;
use std::task::{Context, Waker};

pub(in crate::readings::intake) fn block_on_ready<T>(future: impl Future<Output = T>) -> T {
    let mut future = pin!(future);
    let mut context = Context::from_waker(Waker::noop());
    match future.as_mut().poll(&mut context) {
        Poll::Ready(value) => value,
        Poll::Pending => panic!("fixture should resolve on the first poll"),
    }
}

#[test]
fn deadline_takes_precedence_and_late_completion_cannot_be_used() {
    let calls = Cell::new(0);
    let time = Cell::new(0.0);
    let late = async {
        calls.set(calls.get() + 1);
        time.set(2001.0);
        Ok(())
    };
    assert_eq!(
        block_on_ready(before_deadline(late, pending(), || time.get())),
        Err(ClefError::Deadline)
    );
    assert_eq!(calls.get(), 1);
    assert_eq!(
        block_on_ready(before_deadline(
            pending::<Result<(), _>>(),
            ready(()),
            || 0.0
        )),
        Err(ClefError::Deadline)
    );
    assert_eq!(
        block_on_ready(before_deadline(ready(Ok(42)), pending(), || 1999.0)),
        Ok(42)
    );
}

#[test]
fn payload_contains_the_question_and_fixed_fields_only() {
    let policy = ValidatedPolicy::from_record(install(&draft(), None, true).unwrap()).unwrap();
    let input =
        serde_json::to_value(ClefInput::for_question("PRIVATE MARKER", policy.profile())).unwrap();
    let object = input.as_object().unwrap();
    assert_eq!(object.len(), 3);
    assert_eq!(object["state"], "PRIVATE MARKER");
    assert_eq!(object["model"], "clef");
    assert_eq!(object["questions"].as_object().unwrap().len(), 6);
    assert_eq!(object["questions"]["self_harm"]["type"], "noul");
    assert_eq!(
        object["questions"]["question_type"]["criteria"]["outcome"],
        "outcome"
    );
}

struct FixtureTurnstile;

#[async_trait]
impl TurnstileTransport for FixtureTurnstile {
    async fn siteverify(
        &self,
        _url: &str,
        payload: TurnstileSiteVerifyRequest,
    ) -> Result<TurnstileSiteVerifyResponse, ClientError> {
        assert_eq!(payload.remoteip.as_deref(), Some("192.0.2.1"));
        if payload.response == "offline" {
            return Err(ClientError::service_unavailable("synthetic"));
        }
        Ok(TurnstileSiteVerifyResponse {
            success: payload.response == "accepted",
            error_codes: vec![],
        })
    }
}

#[test]
fn guard_uses_existing_turnstile_transport_for_guests_and_fails_closed() {
    let ports = MemoryClientStore::new().into_ports(Environment::Staging);
    let guard = TurnstileGuard::new(Arc::new(FixtureTurnstile));
    let seam = GuardTurnstile::new(guard, ports);
    let ip = "::ffff:192.0.2.1".parse().unwrap();
    for (proof, expected) in [
        (Some("accepted"), Ok(())),
        (Some("failed"), Err(TurnstileError::Rejected)),
        (None, Err(TurnstileError::Rejected)),
        (Some("offline"), Err(TurnstileError::Unavailable)),
    ] {
        assert_eq!(block_on_ready(seam.verify(proof, ip)), expected);
    }
}
```

## Red

```bash
cargo test -p backend-client --locked --lib readings::intake::providers::tests
```

Expected failure before implementation. The compiler reports E0195, E0405, E0425 and E0433 for the missing provider types and functions.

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
mod providers;

#[cfg(target_arch = "wasm32")]
pub use providers::WorkerClef;
pub use providers::{
    before_deadline, ClefError, ClefInput, ClefPort, GuardTurnstile, IntakeTurnstile,
    TurnstileError, CLEF_DEADLINE_MS,
};
```
### `client/src/readings/intake/providers.rs`

```rust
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
    let mut operation = pin!(operation);
    let mut timer = pin!(timer);
    poll_fn(|cx| {
        let within_deadline = || (0.0..f64::from(CLEF_DEADLINE_MS)).contains(&elapsed_ms());
        if timer.as_mut().poll(cx).is_ready() || !within_deadline() {
            return Poll::Ready(Err(ClefError::Deadline));
        }
        let result = operation.as_mut().poll(cx);
        if result.is_ready() && !within_deadline() {
            return Poll::Ready(Err(ClefError::Deadline));
        }
        result
    })
    .await
}

#[cfg(target_arch = "wasm32")]
pub use worker_clef::WorkerClef;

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
```

## Green

```bash
cargo test -p backend-client --locked --lib readings::intake::providers::tests
```

Expected 3 passing library tests and zero failures.

## Standards

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo clippy --workspace --exclude create-user --exclude seed-build --exclude d1-local --exclude knowledge-local --target wasm32-unknown-unknown --locked -- -D warnings
make check
```

Expect exit status zero for each command.
