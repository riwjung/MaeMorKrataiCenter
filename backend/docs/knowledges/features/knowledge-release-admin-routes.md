# Knowledge release admin routes

The HTTP surface of the admin Worker over the knowledge release store. Plan: `SPEC-003c-p4-admin-release-routes`. The store behind it is described in [knowledge-admin-store.md](knowledge-admin-store.md). The operator guide, the OpenAPI 0.4.0 merge, the runbook gate and the acceptance traceability table belong to plan p5 and are not written here.

## 1. Overview

The admin Worker serves ten release operations under `/v1/admin/knowledge/releases` (SPEC-003c, D52 to D58). The code is in `admin/src/knowledge/release_routes.rs` (handlers and router), `dto.rs` (parsing, validation and response shapes) and `http_error.rs` (the one mapping from the store's errors to the admin error envelope).

Every handler runs in the same order: the role extractor (`RequireAdmin` or `RequireOwner`), the path release ID, the query, the JSON body, then one `KnowledgeAdminStore` call. The store validates the whole release and owns every state, revision and active-pointer rule; a handler never decides one. Handlers set no `Cache-Control` header. The security middleware adds `no-store` to every response.

The actor and the time of a write come from the token and the `Clock` port through `write_ctx`, never from the body. Bodies of the JSON routes reject unknown members.

## 2. Routes

`admin` means a token with the admin or owner role. Publish and rollback accept only `owner`.

| Method | Path | Role | Request | Success |
| :--- | :--- | :--- | :--- | :--- |
| GET | `/v1/admin/knowledge/releases` | admin | none | 200 `{releases: [{release_id, state, revision, payload_bytes, digest}], active: {release_id, generation}}`, `digest` is 64 lower-case hex characters |
| GET | `/v1/admin/knowledge/releases/{release_id}` | admin | none | 200 `{release_id, state, revision, readiness: {complete, missing, unconfirmed, issues}}` |
| GET | `/v1/admin/knowledge/releases/{release_id}/content` | admin | none | 200 `{release_id, state, revision, release}`, `release` is the stored JSON |
| PUT | `/v1/admin/knowledge/releases/{release_id}` | admin | release JSON as the body; query `revision` or `source` | 201 when the release is new, 200 when it replaces a draft; `{release_id, state, revision}` |
| DELETE | `/v1/admin/knowledge/releases/{release_id}?revision=N` | admin | query `revision` | 204, empty body |
| POST | `.../{release_id}/submit` | admin | `{revision}` | 200 `{release_id, state, revision}` |
| POST | `.../{release_id}/reopen` | admin | `{revision}` | 200 `{release_id, state, revision}` |
| POST | `.../{release_id}/confirmations` | admin | `{revision, review_ref, records?, groups?}` | 200 `{release_id, revision, confirmed}` |
| POST | `.../{release_id}/publish` | owner | `{revision, active: {release_id, generation}}` | 200 `{active: {release_id, generation}}` |
| POST | `.../{release_id}/rollback` | owner | `{active: {release_id, generation}}` | 200 `{active: {release_id, generation}}` |

`state` is one of `draft`, `in_review` and `published`. Upload keeps the revision of a new draft at 1 and adds 1 on a replace. Submit and reopen add 1. Confirmation keeps the revision and reports in `confirmed` how many fields gained evidence. A download fails with 500 if the stored bytes are not JSON, because the store has already checked the digest. Any other method on these paths gets the envelope's 405.

## 3. Request rules

- **Release ID.** 1 to 64 characters from `a-z`, `0-9`, `_` and `-`. A bad path ID is 400 `VALIDATION_FAILED` before the store is called.
- **Revision.** An integer from 1 to 9,007,199,254,740,991 (2^53 - 1), in a query or a body.
- **Upload query.** Only `revision` and `source` are known; any other parameter is rejected. `revision` and `source` cannot be combined. `source` must be a valid release ID and names the release the new draft is copied from.
- **Delete query.** `revision` is required and is the only parameter.
- **Active pair.** `release_id` is null exactly when `generation` is 0; a non-null `release_id` needs a generation of at least 1 and must be a valid release ID. `generation` is at most 2^53 - 1. Publish and rollback send the pair the owner last saw.
- **Review reference.** `review_ref` is 1 to 128 bytes, not blank and without control characters.
- **Selection.** A confirmation needs at least one entry in `records` or `groups`. A record key is 1 to 256 bytes without control characters. The groups are `love`, `work`, `money`, `life` and `rules`; the first four select a card category and `rules` selects the three rule fields.

Query strings are parsed inside the handler, so a bad query is the admin envelope's 400 `VALIDATION_FAILED`, not axum's plain-text rejection.

## 4. Errors

The envelope is `{code, message, request_id, details?}`. `details` is a plain object, omitted when absent, and carries only revisions, the active pointer, the release state, readiness counts and diagnostic locations. It never carries release content or values. `http_error.rs` maps `StoreError` with one exhaustive `match` and no wildcard arm.

| Store error | Status | Code | `details` |
| :--- | :--- | :--- | :--- |
| `MissingRelease` | 404 | `NOT_FOUND` | none |
| `ReleaseIdMismatch` | 400 | `VALIDATION_FAILED` | none |
| `MissingSource` | 400 | `VALIDATION_FAILED` | none |
| `InvalidKnowledge` | 400 | `VALIDATION_FAILED` | `{diagnostics: [{code, record, field}]}` |
| `StaleRevision` | 409 | `CONFLICT` | `{current_revision}` |
| `StaleActive` | 409 | `CONFLICT` | `{current_revision, active: {release_id, generation}}` |
| `WrongState` | 409 | `CONFLICT` | `{state}` |
| `InvalidConfirmation` | 400 | `VALIDATION_FAILED` | none |
| `UnconfirmableField` | 409 | `CONFLICT` | none |
| `NotReady` | 409 | `RELEASE_NOT_READY` | `{readiness: {complete, missing, unconfirmed, issues: [{code, record, field}]}}` |
| `NeverPublished` | 409 | `CONFLICT` | none |
| `Corrupt` | 500 | `INTERNAL_ERROR` | none |

Diagnostic `code` is one of `invalid_value`, `duplicate_key`, `invalid_reference`, `missing` and `unconfirmed`. The `record` is a path in the input, for example `input/base_rows/0/score`, or a record key for readiness issues. In `StaleActive`, `active.release_id` is null when nothing has been published. The `Corrupt` message is generic; the cause is kept in the error's internal detail and is not sent to the client. A `KnowledgeError::Infra` failure keeps the adapter's own 500 or 503 and carries no `details`.

Internally `AppError.details` is `Option<Box<Value>>`, which keeps `AppError` at 104 bytes so `Result<_, AppError>` passes `clippy::result_large_err` on 64-bit hosts. The wire format is unchanged: a plain `details` object.

## 5. Upload cap

`middleware::security::body_cap(&AppConfig, &Method, &str)` returns 2,097,152 bytes for `PUT /v1/admin/knowledge/releases/{id}` with exactly one non-empty segment after `releases/`, and 65,536 bytes for every other route and method. Both checks run before routing: first on `Content-Length`, then on the buffered body. The 413 carries the CORS headers for an allowed origin and the security headers. The upload cap is the constant `config::MAX_UPLOAD_BYTES` copied into `AppConfig.max_upload_bytes`; it is not an environment variable.

Under `wrangler dev` (workerd) the 2,097,153-byte PUT gets its 413 from the `Content-Length` check, but workerd often closes the connection while curl is still streaming, so the status or body can be lost. The smoke script retries that one call up to 8 times until a full 413 with a body arrives. The cap itself behaves as specified.

## 6. Tests

- `admin/tests/spec_003c_releases/` runs on the host with the memory adapters. Test names follow `scenario_<N>_...` from SPEC-003c section 5. `access.rs` covers scenarios 1 to 3, `surface.rs` scenarios 5 and 6 plus CORS, 405, `no-store` and the query rules, `upload.rs` scenarios 4, 7, 8 and 10 to 13, `review.rs` scenarios 14 to 21, and `publication.rs` scenarios 22 to 27 and 29.
- Unit tests sit in `admin/src/error.rs` (envelope and `RELEASE_NOT_READY`), `middleware/security.rs` (`body_cap`), `knowledge/dto.rs` (parsing and output shapes) and `knowledge/http_error.rs` (every store error).
- The knowledge block of `make smoke-admin-local` (`scripts/smoke-admin-master-data.sh`) drives the real Worker with local D1: the upload cap, revisions, review states, owner-only publication and one audit row per successful write.

Plan p4 proves scenarios 1 to 8, 10 to 27 and 29 at the HTTP boundary. Plan p3's real-D1 suite proves the store side of scenarios 9 and 28 and of audit checks 38 and 39.

## 7. Linked decisions

D12, D16, D23, D25, D28, D29, D34, D52, D53, D54, D55, D56 and D58.
