---
model: sonnet
effort: medium
reason: "One new pure module with complete code and unit tests; no I/O, no shared-file edits beyond one mod line."
---

# Task 02: Request and response bodies, query and path parsing, request validation

- **Executor / Coder Rule**:
  1. ALWAYS read [00_OVERVIEW.md](./00_OVERVIEW.md) first before starting execution, and run its Preflight.
  2. Execute ONLY this single task. When done and verified, terminate so a fresh Executor / Coder agent handles the next task.
  3. Apply exact code below without assumption or improvisation. Order: harness, tests, red, implementation, green, standards check.
  4. Never revert, stash, clean or reformat files outside this task's list.

Paths are relative to `backend/`. Use the lean cargo environment from task 01.

## 1. Action Items
- [ ] New `admin/src/knowledge/dto.rs` (tests first, then the code above them).
- [ ] `pub mod dto;` in `admin/src/knowledge/mod.rs` (or `admin/src/knowledge.rs`, whichever p3 created; task 01 used the same file).
- [ ] Red, implement, green, standards check.

## 2. Harness
None.

## 3. Tests (write first)
Create `admin/src/knowledge/dto.rs` containing only the `#[cfg(test)] mod tests { ... }` block of section 5 and add `pub mod dto;` directly before `pub mod http_error;` in the knowledge module file (sorted order, as rustfmt requires).

## 4. Red

```bash
cd backend && cargo test -p backend-admin --lib --locked -- knowledge::dto:: 2>&1 | tail -20
```

Expected: FAIL to compile with `unresolved imports` / `cannot find function `parse_release_id`` / `cannot find type `ConfirmInput`` errors from `knowledge/dto.rs`.

## 5. Implementation: full content of `admin/src/knowledge/dto.rs`

Validation rules (the 400 message names the field and rule, never the value, as `Violation::message` does):
- `revision`: 1 to 9,007,199,254,740,991 (`positive_safe_integer`). Revisions start at 1.
- `active.generation`: 0 to 9,007,199,254,740,991; `active.release_id` is `null` exactly when `generation` is 0 (`release_id_matches_generation`), else a valid release ID (`release_id`).
- `review_ref`: not blank after trimming (`not_blank`), at most 128 bytes (`max_128_bytes`), no control character (`control_character`).
- A confirmation names at least one record or group (`empty_selection`). Groups are `love`, `work`, `money`, `life`, `rules` (`unknown_group`). A record is 1 to 256 bytes without control characters (`record_key`); whether it exists is the store's decision (`InvalidConfirmation`, 400).
- Upload query: `revision` and `source` together are rejected (`revision_or_source`); unknown query parameters are rejected.

```rust
//! Request and response bodies of the knowledge release routes (SPEC-003c, Shared Contract
//! 3.2). Inputs are parsed and checked here so a handler only passes typed, valid values to
//! `KnowledgeAdminStore`. Outputs project store results onto the wire shapes; they never
//! carry evidence actors, review references or field values.

use crate::error::AppError;
use crate::knowledge::http_error::{readiness_json, state_str};
use crate::knowledge::store::{ConfirmOutcome, ReleaseContent, ReleaseList, ReleaseRef, ReleaseView};
use crate::master_data::validate::{Validate, Violation};
use axum::extract::Query;
use axum::http::Uri;
use backend_engine_a::knowledge::{Category, ConfirmGroup, ConfirmSelection, ReleaseId};
use backend_knowledge_store::release::Active;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fmt::Write;

/// Largest integer a JSON client (JavaScript) represents exactly; D1 stores the same bound
/// (`knowledge_active.generation` CHECK in migration 0003).
pub const MAX_SAFE_INTEGER: u64 = 9_007_199_254_740_991;
pub const REVIEW_REF_MAX_BYTES: usize = 128;
pub const RECORD_KEY_MAX_BYTES: usize = 256;

fn violation(field: &'static str, rule: &'static str) -> Violation {
    Violation { field, rule }
}

fn check_revision(field: &'static str, revision: u64) -> Result<(), Violation> {
    if (1..=MAX_SAFE_INTEGER).contains(&revision) {
        Ok(())
    } else {
        Err(violation(field, "positive_safe_integer"))
    }
}

fn has_control(value: &str) -> bool {
    value.chars().any(char::is_control)
}

/// Path segment `{release_id}` as a `ReleaseId` (1 to 64 of `a-z 0-9 _ -`).
pub fn parse_release_id(raw: &str) -> Result<ReleaseId, AppError> {
    raw.parse::<ReleaseId>().map_err(|_| {
        AppError::validation_failed("Path parameter `release_id` violates rule `release_id`.")
    })
}

/// Query string as `T`; any parse failure or unknown parameter is 400 `VALIDATION_FAILED`.
pub fn parse_query<T: DeserializeOwned>(uri: &Uri) -> Result<T, AppError> {
    Query::<T>::try_from_uri(uri)
        .map(|Query(value)| value)
        .map_err(|_| AppError::validation_failed("Query parameters are not valid for this operation."))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UploadQuery {
    pub revision: Option<u64>,
    pub source: Option<String>,
}

/// `PUT /v1/admin/knowledge/releases/{id}?revision=n&source=S` after validation.
#[derive(Debug, PartialEq, Eq)]
pub struct UploadParams {
    pub expected_revision: Option<u64>,
    pub source: Option<ReleaseId>,
}

pub fn parse_upload_query(uri: &Uri) -> Result<UploadParams, AppError> {
    let query: UploadQuery = parse_query(uri)?;
    if query.revision.is_some() && query.source.is_some() {
        return Err(AppError::validation_failed(
            violation("source", "revision_or_source").message(),
        ));
    }
    if let Some(revision) = query.revision {
        check_revision("revision", revision)
            .map_err(|v| AppError::validation_failed(v.message()))?;
    }
    let source = match query.source {
        Some(raw) => Some(raw.parse::<ReleaseId>().map_err(|_| {
            AppError::validation_failed(violation("source", "release_id").message())
        })?),
        None => None,
    };
    Ok(UploadParams {
        expected_revision: query.revision,
        source,
    })
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeleteQuery {
    pub revision: u64,
}

/// `DELETE ...?revision=n`: the revision is required.
pub fn parse_delete_query(uri: &Uri) -> Result<u64, AppError> {
    let query: DeleteQuery = parse_query(uri)?;
    check_revision("revision", query.revision)
        .map_err(|v| AppError::validation_failed(v.message()))?;
    Ok(query.revision)
}

/// `{revision}` of submit and reopen.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RevisionInput {
    pub revision: u64,
}

impl Validate for RevisionInput {
    fn validate(&self) -> Result<(), Violation> {
        check_revision("revision", self.revision)
    }
}

/// `{release_id | null, generation}`: the active release the owner reviewed.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActiveInput {
    pub release_id: Option<String>,
    pub generation: u64,
}

impl Validate for ActiveInput {
    fn validate(&self) -> Result<(), Violation> {
        if self.generation > MAX_SAFE_INTEGER {
            return Err(violation("active.generation", "safe_integer"));
        }
        match (&self.release_id, self.generation) {
            (None, 0) => Ok(()),
            (Some(raw), generation) if generation > 0 => raw
                .parse::<ReleaseId>()
                .map(|_| ())
                .map_err(|_| violation("active.release_id", "release_id")),
            _ => Err(violation("active", "release_id_matches_generation")),
        }
    }
}

impl ActiveInput {
    /// Validates again and converts; the extractor already ran `validate`, so an error here
    /// only happens when a caller skips the extractor.
    pub fn to_active(&self) -> Result<Active, AppError> {
        self.validate()
            .map_err(|v| AppError::validation_failed(v.message()))?;
        let release_id = match &self.release_id {
            Some(raw) => Some(raw.parse::<ReleaseId>().map_err(|_| {
                AppError::validation_failed(violation("active.release_id", "release_id").message())
            })?),
            None => None,
        };
        Ok(Active {
            release_id,
            generation: self.generation,
        })
    }
}

/// `{revision, active}` of publish.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PublishInput {
    pub revision: u64,
    pub active: ActiveInput,
}

impl Validate for PublishInput {
    fn validate(&self) -> Result<(), Violation> {
        check_revision("revision", self.revision)?;
        self.active.validate()
    }
}

/// `{active}` of rollback; the path ID is the target.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RollbackInput {
    pub active: ActiveInput,
}

impl Validate for RollbackInput {
    fn validate(&self) -> Result<(), Violation> {
        self.active.validate()
    }
}

/// `{revision, review_ref, records?, groups?}` of confirmations (D53, D58).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConfirmInput {
    pub revision: u64,
    pub review_ref: String,
    #[serde(default)]
    pub records: Vec<String>,
    #[serde(default)]
    pub groups: Vec<String>,
}

fn group(name: &str) -> Option<ConfirmGroup> {
    match name {
        "love" => Some(ConfirmGroup::Category(Category::Love)),
        "work" => Some(ConfirmGroup::Category(Category::Work)),
        "money" => Some(ConfirmGroup::Category(Category::Money)),
        "life" => Some(ConfirmGroup::Category(Category::Life)),
        "rules" => Some(ConfirmGroup::Rules),
        _ => None,
    }
}

impl Validate for ConfirmInput {
    fn validate(&self) -> Result<(), Violation> {
        check_revision("revision", self.revision)?;
        if self.review_ref.trim().is_empty() {
            return Err(violation("review_ref", "not_blank"));
        }
        if self.review_ref.len() > REVIEW_REF_MAX_BYTES {
            return Err(violation("review_ref", "max_128_bytes"));
        }
        if has_control(&self.review_ref) {
            return Err(violation("review_ref", "control_character"));
        }
        if self.records.is_empty() && self.groups.is_empty() {
            return Err(violation("records", "empty_selection"));
        }
        if self.groups.iter().any(|name| group(name).is_none()) {
            return Err(violation("groups", "unknown_group"));
        }
        if self.records.iter().any(|record| {
            record.is_empty() || record.len() > RECORD_KEY_MAX_BYTES || has_control(record)
        }) {
            return Err(violation("records", "record_key"));
        }
        Ok(())
    }
}

impl ConfirmInput {
    /// Records first, then groups, in request order. Call after `validate` succeeded;
    /// an unknown group name is skipped here because `validate` already rejected it.
    pub fn selections(&self) -> Vec<ConfirmSelection> {
        self.records
            .iter()
            .cloned()
            .map(ConfirmSelection::Record)
            .chain(
                self.groups
                    .iter()
                    .filter_map(|name| group(name))
                    .map(ConfirmSelection::Group),
            )
            .collect()
    }
}

fn hex_lower(bytes: &[u8]) -> String {
    bytes
        .iter()
        .fold(String::with_capacity(bytes.len() * 2), |mut out, b| {
            let _ = write!(out, "{b:02x}");
            out
        })
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct ActiveOutput {
    pub release_id: Option<String>,
    pub generation: u64,
}

impl From<&Active> for ActiveOutput {
    fn from(active: &Active) -> Self {
        Self {
            release_id: active.release_id.as_ref().map(|id| id.as_str().to_string()),
            generation: active.generation,
        }
    }
}

/// `{active}` of publish and rollback.
#[derive(Debug, Serialize)]
pub struct ActiveResponse {
    pub active: ActiveOutput,
}

impl From<Active> for ActiveResponse {
    fn from(active: Active) -> Self {
        Self {
            active: ActiveOutput::from(&active),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct ReleaseSummaryOutput {
    pub release_id: String,
    pub state: &'static str,
    pub revision: u64,
    pub payload_bytes: usize,
    /// Lowercase hex SHA-256 of the stored payload.
    pub digest: String,
}

#[derive(Debug, Serialize)]
pub struct ReleaseListOutput {
    pub releases: Vec<ReleaseSummaryOutput>,
    pub active: ActiveOutput,
}

impl From<ReleaseList> for ReleaseListOutput {
    fn from(list: ReleaseList) -> Self {
        Self {
            releases: list
                .releases
                .iter()
                .map(|r| ReleaseSummaryOutput {
                    release_id: r.release_id.as_str().to_string(),
                    state: state_str(&r.state),
                    revision: r.revision,
                    payload_bytes: r.payload_bytes,
                    digest: hex_lower(&r.digest),
                })
                .collect(),
            active: ActiveOutput::from(&list.active),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct ReleaseReadOutput {
    pub release_id: String,
    pub state: &'static str,
    pub revision: u64,
    pub readiness: Value,
}

impl From<ReleaseView> for ReleaseReadOutput {
    fn from(view: ReleaseView) -> Self {
        Self {
            release_id: view.release_id.as_str().to_string(),
            state: state_str(&view.state),
            revision: view.revision,
            readiness: readiness_json(&view.readiness),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct ReleaseContentOutput {
    pub release_id: String,
    pub state: &'static str,
    pub revision: u64,
    pub release: Value,
}

impl TryFrom<ReleaseContent> for ReleaseContentOutput {
    type Error = AppError;

    /// The stored payload passed the digest check in the store; bytes that are not JSON
    /// mean corrupt storage, a 500 whose cause stays in the log.
    fn try_from(content: ReleaseContent) -> Result<Self, AppError> {
        let release: Value = serde_json::from_slice(&content.bytes)
            .map_err(|_| AppError::internal("stored release payload is not JSON"))?;
        Ok(Self {
            release_id: content.release_id.as_str().to_string(),
            state: state_str(&content.state),
            revision: content.revision,
            release,
        })
    }
}

/// `{release_id, state, revision}` of upload, submit and reopen.
#[derive(Debug, Serialize)]
pub struct ReleaseRefOutput {
    pub release_id: String,
    pub state: &'static str,
    pub revision: u64,
}

impl From<ReleaseRef> for ReleaseRefOutput {
    fn from(release: ReleaseRef) -> Self {
        Self {
            release_id: release.release_id.as_str().to_string(),
            state: state_str(&release.state),
            revision: release.revision,
        }
    }
}

/// `{release_id, revision, confirmed}` of confirmations.
#[derive(Debug, Serialize)]
pub struct ConfirmOutput {
    pub release_id: String,
    pub revision: u64,
    pub confirmed: u32,
}

impl From<ConfirmOutcome> for ConfirmOutput {
    fn from(outcome: ConfirmOutcome) -> Self {
        Self {
            release_id: outcome.release_id.as_str().to_string(),
            revision: outcome.revision,
            confirmed: outcome.confirmed,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::knowledge::store::ReleaseSummary;
    use axum::http::StatusCode;
    use backend_knowledge_store::release::ReleaseState;
    use serde_json::json;

    fn uri(raw: &str) -> Uri {
        raw.parse().unwrap()
    }

    fn id(raw: &str) -> ReleaseId {
        raw.parse().unwrap()
    }

    fn confirm(review_ref: &str, records: &[&str], groups: &[&str]) -> ConfirmInput {
        ConfirmInput {
            revision: 2,
            review_ref: review_ref.to_string(),
            records: records.iter().map(ToString::to_string).collect(),
            groups: groups.iter().map(ToString::to_string).collect(),
        }
    }

    #[test]
    fn release_ids_follow_the_stable_key_rule() {
        assert_eq!(parse_release_id("rel-2026_01").unwrap(), id("rel-2026_01"));
        for bad in ["", "UPPER", "has space", "a/b", &"x".repeat(65)] {
            let err = parse_release_id(bad).unwrap_err();
            assert_eq!(err.status, StatusCode::BAD_REQUEST, "{bad}");
            assert_eq!(err.code, "VALIDATION_FAILED");
            assert!(!err.public_message.contains("UPPER"));
        }
    }

    #[test]
    fn upload_query_accepts_nothing_revision_or_source() {
        let base = "/v1/admin/knowledge/releases/r1";
        assert_eq!(
            parse_upload_query(&uri(base)).unwrap(),
            UploadParams { expected_revision: None, source: None }
        );
        assert_eq!(
            parse_upload_query(&uri(&format!("{base}?revision=3"))).unwrap(),
            UploadParams { expected_revision: Some(3), source: None }
        );
        assert_eq!(
            parse_upload_query(&uri(&format!("{base}?source=rel-s"))).unwrap(),
            UploadParams { expected_revision: None, source: Some(id("rel-s")) }
        );
    }

    #[test]
    fn upload_query_rejects_bad_parameters() {
        let base = "/v1/admin/knowledge/releases/r1";
        for query in [
            "?revision=3&source=rel-s",
            "?revision=0",
            "?revision=-1",
            "?revision=abc",
            "?revision=9007199254740992",
            "?source=BAD",
            "?source=",
            "?foo=1",
        ] {
            let err = parse_upload_query(&uri(&format!("{base}{query}"))).unwrap_err();
            assert_eq!(err.code, "VALIDATION_FAILED", "{query}");
        }
    }

    #[test]
    fn delete_query_requires_a_revision() {
        let base = "/v1/admin/knowledge/releases/r1";
        assert_eq!(parse_delete_query(&uri(&format!("{base}?revision=4"))).unwrap(), 4);
        for query in ["", "?revision=0", "?revision=x", "?revision=1&source=a"] {
            let err = parse_delete_query(&uri(&format!("{base}{query}"))).unwrap_err();
            assert_eq!(err.code, "VALIDATION_FAILED", "{query}");
        }
    }

    #[test]
    fn revision_bodies_must_be_positive_safe_integers() {
        assert!(RevisionInput { revision: 1 }.validate().is_ok());
        assert_eq!(
            RevisionInput { revision: 0 }.validate().unwrap_err(),
            Violation { field: "revision", rule: "positive_safe_integer" }
        );
        assert!(RevisionInput { revision: MAX_SAFE_INTEGER + 1 }.validate().is_err());
    }

    #[test]
    fn active_input_pairs_release_id_and_generation() {
        let ok = [(None, 0), (Some("rel-a"), 1), (Some("rel-a"), MAX_SAFE_INTEGER)];
        for (release_id, generation) in ok {
            let input = ActiveInput { release_id: release_id.map(str::to_string), generation };
            assert!(input.validate().is_ok(), "{release_id:?} {generation}");
            let active = input.to_active().unwrap();
            assert_eq!(active.generation, generation);
            assert_eq!(active.release_id.map(|i| i.as_str().to_string()), release_id.map(str::to_string));
        }
        let bad = [
            (None, 1, "release_id_matches_generation"),
            (Some("rel-a"), 0, "release_id_matches_generation"),
            (Some("BAD"), 2, "release_id"),
            (None, MAX_SAFE_INTEGER + 1, "safe_integer"),
        ];
        for (release_id, generation, rule) in bad {
            let input = ActiveInput { release_id: release_id.map(str::to_string), generation };
            assert_eq!(input.validate().unwrap_err().rule, rule, "{release_id:?} {generation}");
            assert_eq!(input.to_active().unwrap_err().code, "VALIDATION_FAILED");
        }
    }

    #[test]
    fn publish_and_rollback_bodies_check_revision_and_active() {
        let active = || ActiveInput { release_id: None, generation: 0 };
        assert!(PublishInput { revision: 2, active: active() }.validate().is_ok());
        assert!(PublishInput { revision: 0, active: active() }.validate().is_err());
        assert!(RollbackInput { active: active() }.validate().is_ok());
        let stale_pair = ActiveInput { release_id: None, generation: 4 };
        assert!(RollbackInput { active: stale_pair }.validate().is_err());
    }

    #[test]
    fn scenario_19_review_ref_is_1_to_128_bytes_without_control_characters() {
        assert!(confirm(&"a".repeat(128), &[], &["love"]).validate().is_ok());
        let cases = [
            ("a".repeat(129), "max_128_bytes"),
            ("ก".repeat(43), "max_128_bytes"),
            (String::new(), "not_blank"),
            ("   ".to_string(), "not_blank"),
            ("session\u{7}3".to_string(), "control_character"),
            ("session\n3".to_string(), "control_character"),
        ];
        for (review_ref, rule) in cases {
            let err = confirm(&review_ref, &[], &["love"]).validate().unwrap_err();
            assert_eq!(err.field, "review_ref");
            assert_eq!(err.rule, rule, "{review_ref:?}");
        }
    }

    #[test]
    fn confirmation_selection_rules() {
        assert_eq!(
            confirm("s-3", &[], &[]).validate().unwrap_err(),
            Violation { field: "records", rule: "empty_selection" }
        );
        assert_eq!(
            confirm("s-3", &[], &["career"]).validate().unwrap_err(),
            Violation { field: "groups", rule: "unknown_group" }
        );
        assert_eq!(
            confirm("s-3", &["LOVE"], &[]).validate().map(|_| ()),
            Ok(()),
            "record existence is the store's decision"
        );
        for record in ["", "a\u{0}b"] {
            assert_eq!(
                confirm("s-3", &[record], &[]).validate().unwrap_err().rule,
                "record_key"
            );
        }
        let long = "r".repeat(RECORD_KEY_MAX_BYTES + 1);
        assert_eq!(confirm("s-3", &[long.as_str()], &[]).validate().unwrap_err().rule, "record_key");
    }

    #[test]
    fn selections_keep_records_then_groups_in_request_order() {
        let input = confirm(
            "s-3",
            &["cards/the-fool", "templates/past"],
            &["love", "work", "money", "life", "rules"],
        );
        assert!(input.validate().is_ok());
        assert_eq!(
            input.selections(),
            vec![
                ConfirmSelection::Record("cards/the-fool".to_string()),
                ConfirmSelection::Record("templates/past".to_string()),
                ConfirmSelection::Group(ConfirmGroup::Category(Category::Love)),
                ConfirmSelection::Group(ConfirmGroup::Category(Category::Work)),
                ConfirmSelection::Group(ConfirmGroup::Category(Category::Money)),
                ConfirmSelection::Group(ConfirmGroup::Category(Category::Life)),
                ConfirmSelection::Group(ConfirmGroup::Rules),
            ]
        );
    }

    #[test]
    fn confirm_body_rejects_unknown_members() {
        let parsed: Result<ConfirmInput, _> = serde_json::from_value(
            json!({"revision":2,"review_ref":"s","groups":["love"],"actor_id":"forged"}),
        );
        assert!(parsed.is_err(), "actor and time never come from the body");
    }

    #[test]
    fn list_output_has_hex_digest_and_active_pointer() {
        let list = ReleaseList {
            releases: vec![ReleaseSummary {
                release_id: id("rel-a"),
                state: ReleaseState::Published,
                revision: 3,
                payload_bytes: 1234,
                digest: [0xab; 32],
            }],
            active: Active { release_id: Some(id("rel-a")), generation: 1 },
        };
        let json = serde_json::to_value(ReleaseListOutput::from(list)).unwrap();
        assert_eq!(
            json,
            json!({
                "releases":[{"release_id":"rel-a","state":"published","revision":3,"payload_bytes":1234,"digest":"ab".repeat(32)}],
                "active":{"release_id":"rel-a","generation":1}
            })
        );
        let empty = ReleaseList { releases: vec![], active: Active { release_id: None, generation: 0 } };
        assert_eq!(
            serde_json::to_value(ReleaseListOutput::from(empty)).unwrap(),
            json!({"releases":[],"active":{"release_id":null,"generation":0}})
        );
    }

    #[test]
    fn content_output_embeds_the_stored_json_or_fails_closed() {
        let ok = ReleaseContent {
            release_id: id("rel-a"),
            state: ReleaseState::Draft,
            revision: 1,
            bytes: br#"{"schema_version":1,"release_id":"rel-a"}"#.to_vec(),
        };
        let json = serde_json::to_value(ReleaseContentOutput::try_from(ok).unwrap()).unwrap();
        assert_eq!(json["release"]["release_id"], "rel-a");
        assert_eq!(json["state"], "draft");
        assert_eq!(json["revision"], 1);
        let corrupt = ReleaseContent {
            release_id: id("rel-a"),
            state: ReleaseState::Draft,
            revision: 1,
            bytes: b"\xff not json".to_vec(),
        };
        let err = ReleaseContentOutput::try_from(corrupt).unwrap_err();
        assert_eq!(err.status, StatusCode::INTERNAL_SERVER_ERROR);
    }
}
```

`Violation` derives `PartialEq`, `Eq` and `Debug` (repo `master_data/validate/mod.rs`), so `assert_eq!` on it compiles. `ReleaseList`, `ReleaseSummary`, `ReleaseView`, `ReleaseContent`, `ReleaseRef` and `ConfirmOutcome` are p3's port types with the public fields listed in `00_OVERVIEW.md` request R2; `ConfirmSelection` and `ConfirmGroup` must derive `PartialEq` and `Debug` (Shared Contract types from p1; if they do not, stop and report).

## 6. Green + Standards Check

```bash
cd backend && cargo test -p backend-admin --lib --locked -- knowledge::dto:: 2>&1 | tail -25
cargo fmt --all && cargo fmt --all --check
cargo clippy -p backend-admin --all-targets --locked -- -D warnings
cargo clippy -p backend-admin --target wasm32-unknown-unknown --locked -- -D warnings
```

Expected: 13 tests in `knowledge::dto::tests` pass; fmt check clean; both clippy runs clean. `dead_code` may warn on wasm32 for output types not yet used by handlers only if they are private; every item here is `pub`, so no warning is expected.
