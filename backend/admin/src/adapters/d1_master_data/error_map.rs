//! Backstop classification of a failed write batch. Anchored batches reject invalid writes
//! without an error; a constraint error reaching here means a guard was missing, and it
//! still maps to 409 or 400, never 5xx. The text is `D1Error::cause()`, for example
//! `UNIQUE constraint failed: categories.key: SQLITE_CONSTRAINT (extended: SQLITE_CONSTRAINT_PRIMARYKEY)`
//! (spike on wrangler 4.168). Any other error, including a failed audit insert, is 503.

use crate::error::AppError;

/// What the failed batch was doing: the same FOREIGN KEY text means a missing reference on
/// create or update and a still-referenced record on delete.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WriteKind {
    Upsert,
    Delete,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WriteFailure {
    Duplicate,
    MissingReference,
    ReferencedDelete,
    Other,
}

pub fn classify_d1_error(cause: &str, kind: WriteKind) -> WriteFailure {
    if cause.contains("UNIQUE constraint failed") {
        WriteFailure::Duplicate
    } else if cause.contains("FOREIGN KEY constraint failed") {
        match kind {
            WriteKind::Upsert => WriteFailure::MissingReference,
            WriteKind::Delete => WriteFailure::ReferencedDelete,
        }
    } else {
        WriteFailure::Other
    }
}

impl WriteFailure {
    /// `detail` goes to the Worker log only (503), never to the response body.
    pub fn into_app_error(self, detail: &str) -> AppError {
        match self {
            Self::Duplicate => AppError::conflict("A record with this key already exists."),
            Self::MissingReference => AppError::invalid_reference(
                "A referenced card, category or love status does not exist.",
            ),
            Self::ReferencedDelete => {
                AppError::conflict("The record is still referenced; delete its dependents first.")
            }
            Self::Other => {
                AppError::service_unavailable(format!("D1 write batch failed: {detail}"))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::StatusCode;

    const UNIQUE: &str = "UNIQUE constraint failed: categories.key: SQLITE_CONSTRAINT (extended: SQLITE_CONSTRAINT_PRIMARYKEY)";
    const FOREIGN: &str =
        "FOREIGN KEY constraint failed: SQLITE_CONSTRAINT (extended: SQLITE_CONSTRAINT_FOREIGNKEY)";
    const TRIGGER: &str =
        "forced audit failure: SQLITE_CONSTRAINT (extended: SQLITE_CONSTRAINT_TRIGGER)";

    #[test]
    fn spike_texts_classify() {
        assert_eq!(
            classify_d1_error(UNIQUE, WriteKind::Upsert),
            WriteFailure::Duplicate
        );
        assert_eq!(
            classify_d1_error(FOREIGN, WriteKind::Upsert),
            WriteFailure::MissingReference
        );
        assert_eq!(
            classify_d1_error(FOREIGN, WriteKind::Delete),
            WriteFailure::ReferencedDelete
        );
        assert_eq!(
            classify_d1_error(TRIGGER, WriteKind::Upsert),
            WriteFailure::Other
        );
        assert_eq!(
            classify_d1_error("D1_ERROR: Network connection lost.", WriteKind::Delete),
            WriteFailure::Other
        );
    }

    #[test]
    fn failures_map_to_contract_codes_without_leaking_detail() {
        let cases = [
            (WriteFailure::Duplicate, StatusCode::CONFLICT, "CONFLICT"),
            (
                WriteFailure::MissingReference,
                StatusCode::BAD_REQUEST,
                "INVALID_REFERENCE",
            ),
            (
                WriteFailure::ReferencedDelete,
                StatusCode::CONFLICT,
                "CONFLICT",
            ),
            (
                WriteFailure::Other,
                StatusCode::SERVICE_UNAVAILABLE,
                "SERVICE_UNAVAILABLE",
            ),
        ];
        for (failure, status, code) in cases {
            let err = failure.into_app_error(UNIQUE);
            assert_eq!(err.status, status);
            assert_eq!(err.code, code);
            assert!(!err.public_message.contains("SQLITE"));
        }
    }
}
