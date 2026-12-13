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
