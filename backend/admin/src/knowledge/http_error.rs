//! The one place where a knowledge store failure becomes an HTTP error (battleground
//! `01_ENVELOPE_CAP_ERRORS`, option B). The match is exhaustive with no wildcard arm, so a
//! new `StoreError` variant fails the build until it is mapped here. `details` carries
//! allow-listed facts only: revisions, the active pointer, readiness counts and diagnostic
//! locations. Never release content, field values or customer data.

use crate::error::AppError;
use crate::knowledge::store::KnowledgeError;
use backend_engine_a::knowledge::{Diagnostic, DiagnosticCode, PublicationReport};
use backend_knowledge_store::error::StoreError;
use backend_knowledge_store::release::{Active, ReleaseState};
use serde_json::{json, Value};

/// Wire name of a release state.
pub fn state_str(state: &ReleaseState) -> &'static str {
    match state {
        ReleaseState::Draft => "draft",
        ReleaseState::InReview => "in_review",
        ReleaseState::Published => "published",
    }
}

/// Wire name of a diagnostic code.
pub fn diagnostic_code(code: DiagnosticCode) -> &'static str {
    match code {
        DiagnosticCode::InvalidValue => "invalid_value",
        DiagnosticCode::DuplicateKey => "duplicate_key",
        DiagnosticCode::InvalidReference => "invalid_reference",
        DiagnosticCode::Missing => "missing",
        DiagnosticCode::Unconfirmed => "unconfirmed",
    }
}

/// `[{code, record, field}]`. Records and fields are schema paths; the validator never puts
/// submitted values into them.
pub fn diagnostics_json(diagnostics: &[Diagnostic]) -> Value {
    Value::Array(
        diagnostics
            .iter()
            .map(|d| json!({"code": diagnostic_code(d.code), "record": d.record, "field": d.field}))
            .collect(),
    )
}

/// `{complete, missing, unconfirmed, issues}`, used by the read response and by the
/// `RELEASE_NOT_READY` details, so both show the same report.
pub fn readiness_json(report: &PublicationReport) -> Value {
    json!({
        "complete": report.complete,
        "missing": report.missing,
        "unconfirmed": report.unconfirmed,
        "issues": diagnostics_json(&report.issues),
    })
}

/// `{release_id | null, generation}`.
pub fn active_json(active: &Active) -> Value {
    json!({
        "release_id": active.release_id.as_ref().map(|id| id.as_str().to_string()),
        "generation": active.generation,
    })
}

fn store_error(err: StoreError) -> AppError {
    match err {
        StoreError::MissingRelease => AppError::not_found("Release not found."),
        StoreError::ReleaseIdMismatch => {
            AppError::validation_failed("Field `release_id` must equal the release ID in the path.")
        }
        StoreError::MissingSource => AppError::validation_failed(
            "Query parameter `source` names a release that does not exist.",
        ),
        StoreError::InvalidKnowledge(diagnostics) => {
            AppError::validation_failed("Release JSON failed validation.")
                .with_details(json!({"diagnostics": diagnostics_json(&diagnostics)}))
        }
        StoreError::StaleRevision { current } => AppError::conflict("Revision is not current.")
            .with_details(json!({"current_revision": current})),
        StoreError::StaleActive {
            active,
            current_revision,
        } => AppError::conflict("The active release changed.").with_details(
            json!({"current_revision": current_revision, "active": active_json(&active)}),
        ),
        StoreError::WrongState(state) => {
            AppError::conflict("The release state does not allow this operation.")
                .with_details(json!({"state": state_str(&state)}))
        }
        StoreError::InvalidConfirmation => AppError::validation_failed(
            "The confirmation selection or review reference is empty, duplicated or invalid.",
        ),
        StoreError::UnconfirmableField => {
            AppError::conflict("A selected record or group is unknown or has no value to confirm.")
        }
        StoreError::NotReady(report) => {
            AppError::release_not_ready(json!({"readiness": readiness_json(&report)}))
        }
        StoreError::NeverPublished => {
            AppError::conflict("The rollback target was never published.")
        }
        StoreError::Corrupt => AppError::internal("knowledge release failed verification"),
    }
}

impl From<KnowledgeError> for AppError {
    fn from(err: KnowledgeError) -> Self {
        match err {
            KnowledgeError::Store(store) => store_error(store),
            KnowledgeError::Infra(app) => app,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::StatusCode;
    use backend_engine_a::knowledge::ReleaseId;

    fn map(err: StoreError) -> AppError {
        AppError::from(KnowledgeError::Store(err))
    }

    fn report() -> PublicationReport {
        PublicationReport {
            complete: 311,
            missing: 0,
            unconfirmed: 1,
            issues: vec![Diagnostic::new(
                DiagnosticCode::Unconfirmed,
                "base_rows/the-fool/work",
                "score",
            )],
        }
    }

    #[test]
    fn every_store_error_has_its_status_code_and_details() {
        let a: ReleaseId = "rel-a".parse().unwrap();
        let cases: Vec<(StoreError, StatusCode, &str, Option<Value>)> = vec![
            (
                StoreError::MissingRelease,
                StatusCode::NOT_FOUND,
                "NOT_FOUND",
                None,
            ),
            (
                StoreError::ReleaseIdMismatch,
                StatusCode::BAD_REQUEST,
                "VALIDATION_FAILED",
                None,
            ),
            (
                StoreError::MissingSource,
                StatusCode::BAD_REQUEST,
                "VALIDATION_FAILED",
                None,
            ),
            (
                StoreError::InvalidKnowledge(vec![Diagnostic::new(
                    DiagnosticCode::InvalidValue,
                    "base_rows/0/score",
                    "score",
                )]),
                StatusCode::BAD_REQUEST,
                "VALIDATION_FAILED",
                Some(
                    json!({"diagnostics":[{"code":"invalid_value","record":"base_rows/0/score","field":"score"}]}),
                ),
            ),
            (
                StoreError::StaleRevision { current: 4 },
                StatusCode::CONFLICT,
                "CONFLICT",
                Some(json!({"current_revision": 4})),
            ),
            (
                StoreError::StaleActive {
                    active: Active {
                        release_id: Some(a.clone()),
                        generation: 7,
                    },
                    current_revision: 3,
                },
                StatusCode::CONFLICT,
                "CONFLICT",
                Some(json!({"current_revision":3,"active":{"release_id":"rel-a","generation":7}})),
            ),
            (
                StoreError::StaleActive {
                    active: Active {
                        release_id: None,
                        generation: 0,
                    },
                    current_revision: 2,
                },
                StatusCode::CONFLICT,
                "CONFLICT",
                Some(json!({"current_revision":2,"active":{"release_id":null,"generation":0}})),
            ),
            (
                StoreError::WrongState(ReleaseState::InReview),
                StatusCode::CONFLICT,
                "CONFLICT",
                Some(json!({"state":"in_review"})),
            ),
            (
                StoreError::InvalidConfirmation,
                StatusCode::BAD_REQUEST,
                "VALIDATION_FAILED",
                None,
            ),
            (
                StoreError::UnconfirmableField,
                StatusCode::CONFLICT,
                "CONFLICT",
                None,
            ),
            (
                StoreError::NotReady(report()),
                StatusCode::CONFLICT,
                "RELEASE_NOT_READY",
                Some(
                    json!({"readiness":{"complete":311,"missing":0,"unconfirmed":1,"issues":[{"code":"unconfirmed","record":"base_rows/the-fool/work","field":"score"}]}}),
                ),
            ),
            (
                StoreError::NeverPublished,
                StatusCode::CONFLICT,
                "CONFLICT",
                None,
            ),
            (
                StoreError::Corrupt,
                StatusCode::INTERNAL_SERVER_ERROR,
                "INTERNAL_ERROR",
                None,
            ),
        ];
        for (err, status, code, details) in cases {
            let label = format!("{err:?}");
            let app = map(err);
            assert_eq!(app.status, status, "{label}");
            assert_eq!(app.code, code, "{label}");
            assert_eq!(app.details.map(|d| *d), details, "{label}");
        }
    }

    #[test]
    fn corrupt_store_keeps_its_cause_out_of_the_public_message() {
        let app = map(StoreError::Corrupt);
        assert!(app.internal_detail.is_some());
        assert!(!app.public_message.contains("verification"));
    }

    #[test]
    fn infra_errors_pass_through_unchanged() {
        let app = AppError::from(KnowledgeError::Infra(AppError::service_unavailable(
            "D1 down",
        )));
        assert_eq!(app.status, StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(app.code, "SERVICE_UNAVAILABLE");
        assert!(app.details.is_none());
    }

    #[test]
    fn wire_names_of_states() {
        assert_eq!(state_str(&ReleaseState::Draft), "draft");
        assert_eq!(state_str(&ReleaseState::InReview), "in_review");
        assert_eq!(state_str(&ReleaseState::Published), "published");
    }
}
