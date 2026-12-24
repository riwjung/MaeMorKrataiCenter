use crate::error::ClientError;
use crate::middleware::security::{RequestId, ValidatedJson};
use crate::reading_event::{emit_http, ReadingEvent};
use crate::readings::intake::{
    IntakeAction, IntakeError, IntakeOutcome, IntakeReason, IntakeService, ReadingOptions,
    ScreenRequest,
};
use crate::readings::lifecycle::{
    ConfirmCommand, ConfirmOutcome, ExpandOutcome, ReadingService, SelectionProblem,
};
use crate::readings::store::{
    AuthorizedReading, Selection, SessionBearer, SessionProof, StageText,
};
use crate::readings::summary::{Skip, SummaryOutcome, SummaryRequest, SummaryService};
use axum::extract::{rejection::PathRejection, Path};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use backend_engine_a::evaluation::UNAVAILABLE_ANSWER;
use backend_engine_a::knowledge::ContextKey;
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;

#[derive(Clone, Default)]
pub struct ReadingServices {
    pub intake: Option<Arc<IntakeService>>,
    pub lifecycle: Option<Arc<ReadingService>>,
    /// SPEC-006. `None` unless `SUMMARY_ENABLED` and every dependency is configured.
    pub summary: Option<Arc<SummaryService>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IntakeBody {
    suggestion_id: Option<String>,
    question_text: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SummaryBody {
    question_text: String,
    summary_proof: String,
    consent: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConfirmBody {
    intake_id: String,
    release_generation: u64,
    selection: Selection,
}

fn failure(
    status: StatusCode,
    code: &'static str,
    message: &str,
    request_id: &RequestId,
) -> Response {
    ClientError {
        status,
        code,
        public_message: message.to_owned(),
        internal_detail: None,
    }
    .into_response_with_request_id(&request_id.0)
}

fn unavailable(request_id: &RequestId) -> Response {
    failure(
        StatusCode::SERVICE_UNAVAILABLE,
        "SERVICE_UNAVAILABLE",
        "ระบบอ่านไพ่ยังไม่พร้อมให้บริการ",
        request_id,
    )
}

fn inaccessible(request_id: &RequestId) -> Response {
    emit_http(ReadingEvent::Inaccessible, request_id);
    failure(StatusCode::NOT_FOUND, "NOT_FOUND", "ไม่พบคำอ่านนี้", request_id)
}

fn intake_failure(error: IntakeError, request_id: &RequestId) -> Response {
    match error {
        IntakeError::Unavailable => unavailable(request_id),
        IntakeError::TurnstileRejected => failure(
            StatusCode::FORBIDDEN,
            "TURNSTILE_FAILED",
            "กรุณายืนยันการตรวจสอบก่อนส่งคำถาม",
            request_id,
        ),
        IntakeError::RateLimited => failure(
            StatusCode::TOO_MANY_REQUESTS,
            "RATE_LIMITED",
            "ส่งคำถามถึงขีดจำกัดแล้ว กรุณาลองใหม่ภายหลัง",
            request_id,
        ),
    }
}

fn proof(headers: &HeaderMap) -> Option<SessionProof> {
    let mut values = headers.get_all(header::AUTHORIZATION).iter();
    let value = values.next()?.to_str().ok()?;
    if values.next().is_some() {
        return None;
    }
    let (scheme, secret) = value.split_once(' ')?;
    scheme.eq_ignore_ascii_case("bearer").then_some(())?;
    SessionBearer::parse(secret).map(|bearer| bearer.proof())
}

fn pair_json(pair: ContextKey) -> Value {
    json!({ "category": pair.category, "question_type": pair.intent })
}

fn options_json(options: ReadingOptions) -> Value {
    json!({
        "release_generation": options.release_generation,
        "supported_pairs": options.supported_pairs.into_iter().map(pair_json).collect::<Vec<_>>(),
        "relationship_statuses": options.relationship_statuses.into_iter().map(|status| json!({ "key": status.key, "label": status.label })).collect::<Vec<_>>(),
        "suggestions": options.suggestions.into_iter().map(|suggestion| json!({ "id": suggestion.id, "text": suggestion.text, "pair": pair_json(suggestion.pair) })).collect::<Vec<_>>(),
    })
}

fn intake_json(outcome: IntakeOutcome) -> Value {
    let action = match outcome.action {
        IntakeAction::Proceed => "proceed",
        IntakeAction::SelectAgain => "select_again",
        IntakeAction::Revise => "revise",
        IntakeAction::Stop => "stop",
    };
    let reason = match outcome.reason {
        IntakeReason::Ready => "ready",
        IntakeReason::SelectClassification => "select_classification",
        IntakeReason::SelectRelationshipStatus => "select_relationship_status",
        IntakeReason::ChooseSource => "choose_source",
        IntakeReason::CorrectText => "correct_text",
        IntakeReason::SuggestionUnavailable => "suggestion_unavailable",
        IntakeReason::ScreeningChanged => "screening_changed",
        IntakeReason::TypedDisabled => "typed_disabled",
        IntakeReason::SelfHarm => "self_harm",
        IntakeReason::OutOfScope => "out_of_scope",
        IntakeReason::Equivocal => "equivocal",
        IntakeReason::MultipleQuestions => "multiple_questions",
        IntakeReason::DirectComparison => "direct_comparison",
        IntakeReason::SafetyUnavailable => "safety_unavailable",
    };
    let summary_proof = outcome.summary_proof;
    let mut body = json!({
        "action": action,
        "reason": reason,
        "message": outcome.message,
        "options": outcome.options.map(options_json),
        "recommendation": outcome.recommendation.map(pair_json),
        "confirmation": outcome.confirmation.map(|grant| json!({
            "intake_id": grant.intake_id.as_str(),
            "bearer": grant.bearer.into_response_secret(),
            "expires_at": grant.expires_at,
        })),
    });
    if let Some(proof) = summary_proof {
        body["summary_proof"] = Value::String(proof);
    }
    body
}

fn stage_json(stage: StageText) -> Value {
    match stage {
        StageText::Ready(text) => json!({ "status": "answered", "text_th": text }),
        StageText::NeedsOwner => {
            json!({ "status": "needs_owner", "text_th": [UNAVAILABLE_ANSWER] })
        }
    }
}

fn reading_json(reading: AuthorizedReading) -> Value {
    json!({
        "id": reading.id.as_str(),
        "release_id": reading.release_id,
        "selection": reading.selection,
        "started_at": reading.started_at,
        "expires_at": reading.expires_at,
        "baseline": { "cards": reading.baseline.cards, "result": stage_json(reading.baseline.result) },
        "expansion": reading.expansion.map(|stage| json!({
            "card": stage.card,
            "result": stage_json(stage.result),
            "advice_target": stage.advice_target,
        })),
    })
}

fn reading_response(status: StatusCode, reading: AuthorizedReading) -> Response {
    let location =
        (status == StatusCode::CREATED).then(|| format!("/v1/readings/{}", reading.id.as_str()));
    let mut response = (status, Json(reading_json(reading))).into_response();
    if let Some(location) = location.and_then(|value| value.parse().ok()) {
        response.headers_mut().insert(header::LOCATION, location);
    }
    response
}

pub async fn options(
    Extension(services): Extension<ReadingServices>,
    Extension(id): Extension<RequestId>,
) -> Response {
    let Some(intake) = services.intake else {
        return unavailable(&id);
    };
    match intake.options().await {
        Ok(options) => Json(options_json(options)).into_response(),
        Err(error) => intake_failure(error, &id),
    }
}

pub async fn intake(
    Extension(services): Extension<ReadingServices>,
    Extension(id): Extension<RequestId>,
    headers: HeaderMap,
    ValidatedJson(body): ValidatedJson<IntakeBody>,
) -> Response {
    let Some(intake) = services.intake else {
        return unavailable(&id);
    };
    let Some(client_ip) = headers
        .get("cf-connecting-ip")
        .and_then(|value| value.to_str().ok())
        .and_then(|ip| ip.parse().ok())
    else {
        return unavailable(&id);
    };
    let turnstile_proof = headers
        .get("cf-turnstile-response")
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    match intake
        .screen_with_events(
            ScreenRequest {
                suggestion_id: body.suggestion_id,
                question_text: body.question_text,
                turnstile_proof,
                client_ip,
            },
            &|event| crate::reading_event::emit_http(event, &id),
        )
        .await
    {
        Ok(outcome) => Json(intake_json(outcome)).into_response(),
        Err(error) => intake_failure(error, &id),
    }
}

fn action(action: &str, reason: &str, options: Option<ReadingOptions>) -> Response {
    (
        StatusCode::CONFLICT,
        Json(json!({ "action": action, "reason": reason, "options": options.map(options_json) })),
    )
        .into_response()
}

pub async fn confirm(
    Extension(services): Extension<ReadingServices>,
    Extension(id): Extension<RequestId>,
    headers: HeaderMap,
    ValidatedJson(body): ValidatedJson<ConfirmBody>,
) -> Response {
    let Some(lifecycle) = services.lifecycle else {
        return unavailable(&id);
    };
    let Ok(intake_id) = body.intake_id.parse() else {
        return inaccessible(&id);
    };
    let proof = proof(&headers);
    let command = ConfirmCommand {
        intake_id,
        release_generation: body.release_generation,
        selection: body.selection,
    };
    match lifecycle.confirm(command, proof.as_ref()).await {
        Ok(ConfirmOutcome::Created(reading)) => reading_response(StatusCode::CREATED, reading),
        Ok(ConfirmOutcome::Replay(reading)) => reading_response(StatusCode::OK, reading),
        Ok(ConfirmOutcome::Reselect { problem, options }) => {
            let reason = match problem {
                SelectionProblem::Pair => "pair_unavailable",
                SelectionProblem::SuggestionPair => "suggestion_unavailable",
                SelectionProblem::RelationshipStatus => "select_relationship_status",
            };
            action("select_again", reason, Some(options))
        }
        Ok(ConfirmOutcome::Reconfirm(options)) => {
            action("reconfirm", "release_changed", Some(options))
        }
        Ok(ConfirmOutcome::Rescreen) => action("rescreen", "screening_changed", None),
        Ok(ConfirmOutcome::Inaccessible) => inaccessible(&id),
        Ok(ConfirmOutcome::SelectionConflict) => failure(
            StatusCode::CONFLICT,
            "CONFIRMATION_USED",
            "คำยืนยันนี้ถูกใช้ไปแล้ว",
            &id,
        ),
        Ok(ConfirmOutcome::Unavailable) | Err(_) => unavailable(&id),
    }
}

pub async fn retrieve(
    Extension(services): Extension<ReadingServices>,
    Extension(id): Extension<RequestId>,
    path: Result<Path<String>, PathRejection>,
    headers: HeaderMap,
) -> Response {
    let reading_id = path.ok().and_then(|Path(raw)| raw.parse().ok());
    let (Some(reading_id), Some(proof)) = (reading_id, proof(&headers)) else {
        return inaccessible(&id);
    };
    let Some(lifecycle) = services.lifecycle else {
        return unavailable(&id);
    };
    match lifecycle.retrieve(&reading_id, Some(&proof)).await {
        Ok(Some(reading)) => reading_response(StatusCode::OK, reading),
        Ok(None) => inaccessible(&id),
        Err(_) => unavailable(&id),
    }
}

pub async fn expand(
    Extension(services): Extension<ReadingServices>,
    Extension(id): Extension<RequestId>,
    path: Result<Path<String>, PathRejection>,
    headers: HeaderMap,
) -> Response {
    let reading_id = path.ok().and_then(|Path(raw)| raw.parse().ok());
    let (Some(reading_id), Some(proof)) = (reading_id, proof(&headers)) else {
        return inaccessible(&id);
    };
    let Some(lifecycle) = services.lifecycle else {
        return unavailable(&id);
    };
    match lifecycle.expand(&reading_id, Some(&proof)).await {
        Ok(ExpandOutcome::Ready(reading)) => reading_response(StatusCode::OK, reading),
        Ok(ExpandOutcome::BaselineNeedsOwner(_)) => failure(
            StatusCode::CONFLICT,
            "BASELINE_NEEDS_OWNER",
            UNAVAILABLE_ANSWER,
            &id,
        ),
        Ok(ExpandOutcome::Inaccessible) => inaccessible(&id),
        Err(_) => unavailable(&id),
    }
}

pub async fn remove(
    Extension(services): Extension<ReadingServices>,
    Extension(id): Extension<RequestId>,
    path: Result<Path<String>, PathRejection>,
    headers: HeaderMap,
) -> Response {
    let reading_id = path.ok().and_then(|Path(raw)| raw.parse().ok());
    let (Some(reading_id), Some(proof)) = (reading_id, proof(&headers)) else {
        return inaccessible(&id);
    };
    let Some(lifecycle) = services.lifecycle else {
        return unavailable(&id);
    };
    match lifecycle.delete(&reading_id, Some(&proof)).await {
        Ok(true) => StatusCode::NO_CONTENT.into_response(),
        Ok(false) => inaccessible(&id),
        Err(_) => unavailable(&id),
    }
}

fn skip_name(skip: Skip) -> &'static str {
    use crate::readings::summary::Rejection;
    match skip {
        Skip::Ineligible => "ineligible",
        Skip::NotReserved => "not_reserved",
        Skip::StoreFailure => "store_failure",
        Skip::ProviderFailure => "provider_failure",
        Skip::ProviderTimeout => "provider_timeout",
        Skip::Rejected(rejection) => match rejection {
            Rejection::Shape => "rejected_shape",
            Rejection::Length => "rejected_length",
            Rejection::Unsafe => "rejected_unsafe",
            Rejection::Guarantee => "rejected_guarantee",
            Rejection::Calendar => "rejected_calendar",
            Rejection::Card => "rejected_card",
            Rejection::Target => "rejected_target",
        },
    }
}

/// SPEC-006 §4. 200 with the checked summary, 204 when no summary can be shown, 404 for a
/// reading, proof or question that does not match. Never echoes or logs the question.
pub async fn summary(
    Extension(services): Extension<ReadingServices>,
    Extension(id): Extension<RequestId>,
    path: Result<Path<String>, PathRejection>,
    headers: HeaderMap,
    ValidatedJson(body): ValidatedJson<SummaryBody>,
) -> Response {
    let reading_id = path.ok().and_then(|Path(raw)| raw.parse().ok());
    let (Some(reading_id), Some(proof), true) = (reading_id, proof(&headers), body.consent) else {
        return inaccessible(&id);
    };
    let Some(service) = services.summary else {
        return StatusCode::NO_CONTENT.into_response();
    };
    let request = SummaryRequest {
        question_text: body.question_text,
        summary_proof: body.summary_proof,
    };
    match service.summarize(&reading_id, &proof, request).await {
        SummaryOutcome::Ready(summary) => {
            crate::reading_event::write(
                json!({"operation": "summary", "outcome": "shown", "request_id": id.0}),
            );
            Json(summary).into_response()
        }
        SummaryOutcome::Skipped(skip) => {
            crate::reading_event::write(
                json!({"operation": "summary", "outcome": skip_name(skip), "request_id": id.0}),
            );
            StatusCode::NO_CONTENT.into_response()
        }
        SummaryOutcome::Inaccessible => inaccessible(&id),
    }
}
