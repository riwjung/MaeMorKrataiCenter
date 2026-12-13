---
model: sonnet
effort: medium
reason: "Mechanical merge of prepared YAML blocks by a supplied script plus one supplied test patch; merged result checked in a scratch copy (0.4.0, 35 paths, no dangling refs)."
---

# Task 06: Admin OpenAPI 0.4.0 and route surface

- **Executor / Coder Rule**:
  1. ALWAYS read [00_OVERVIEW.md](./00_OVERVIEW.md) first before starting execution.
  2. Execute ONLY this single task. When done and verified, terminate so a fresh Executor / Coder agent handles the next task.
  3. Apply exact code below without assumption or improvisation. Order: harness, tests, red, implementation, green, standards check.

Run this task after Task 04 and after all p4 route tasks: the surface test sends every documented path and method to the real router, so the ten release operations (p4) and the two reading operations (Task 04) must exist. D52 makes `docs/api/admin/openapi.yaml` the one admin contract; p4 assumption A9 leaves this file and `surface.rs` to p5.

What 0.4.0 adds:
- 12 operations: 10 under `/v1/admin/knowledge/releases` (tag `knowledge`) and 2 under `/v1/admin/readings` (tag `readings`).
- `ErrorEnvelope.details` (optional object) and the 409 code `RELEASE_NOT_READY`.
- Shared responses `KnowledgeBadRequest`, `KnowledgeConflict`, `UploadTooLarge`, `OwnerOnly`, `ReadingNotFound`, parameter `ReleaseIdPath`, and the schemas they use.
- p4 open question O2 answered here: an unknown `source` release is `400 VALIDATION_FAILED`; a never-published rollback target is `409 CONFLICT`; `details.state` carries the release state on a wrong-state conflict and `details.diagnostics` lists `{code, record, field}` for an invalid release, never values.

Paths below are relative to `mmk-platform/` unless they start with `backend/`.

## 1. Action Items
- [ ] Apply the surface test patch; run red.
- [ ] Write the five block files to a fresh temp folder; run the merge script from `mmk-platform/`.
- [ ] Mark `docs/api/admin/knowledge.openapi.yaml` as superseded.
- [ ] Validate the YAML; run green and standards.

## 2. Harness

`backend/admin/tests/spec_002b_integration/surface.rs` already loads `docs/api/admin/openapi.yaml`, compares its path and method set with `ROUTES`, and sends every route through the real router for the 401 and 405 checks. Only the table, the version check and the counts change.

## 3. Tests

### Patch: `backend/admin/tests/spec_002b_integration/surface.rs`

Save the block below as `$B/surface.diff` (see section 5 for `$B`) and apply it from `mmk-platform/` with `git apply $B/surface.diff`.
```diff
--- a/backend/admin/tests/spec_002b_integration/surface.rs
+++ b/backend/admin/tests/spec_002b_integration/surface.rs
@@ -35,7 +35,7 @@
     public: bool,
 }
 
-/// Every path and method of `docs/api/admin/openapi.yaml` v0.3.0. `public` marks routes without a bearer token.
+/// Every path and method of `docs/api/admin/openapi.yaml` v0.4.0. `public` marks routes without a bearer token.
 const ROUTES: &[Route] = &[
     Route {
         path: "/health",
@@ -160,10 +160,66 @@
     Route {
         path: "/v1/admin/love-statuses/{key}",
         methods: &["DELETE", "PUT"],
+        public: false,
+    },
+    // SPEC-003c (contract v0.4.0): knowledge releases and the owner reading trace view.
+    Route {
+        path: "/v1/admin/knowledge/releases",
+        methods: &["GET"],
+        public: false,
+    },
+    Route {
+        path: "/v1/admin/knowledge/releases/{id}",
+        methods: &["DELETE", "GET", "PUT"],
+        public: false,
+    },
+    Route {
+        path: "/v1/admin/knowledge/releases/{id}/content",
+        methods: &["GET"],
+        public: false,
+    },
+    Route {
+        path: "/v1/admin/knowledge/releases/{id}/submit",
+        methods: &["POST"],
+        public: false,
+    },
+    Route {
+        path: "/v1/admin/knowledge/releases/{id}/reopen",
+        methods: &["POST"],
+        public: false,
+    },
+    Route {
+        path: "/v1/admin/knowledge/releases/{id}/confirmations",
+        methods: &["POST"],
+        public: false,
+    },
+    Route {
+        path: "/v1/admin/knowledge/releases/{id}/publish",
+        methods: &["POST"],
+        public: false,
+    },
+    Route {
+        path: "/v1/admin/knowledge/releases/{id}/rollback",
+        methods: &["POST"],
         public: false,
     },
+    Route {
+        path: "/v1/admin/readings",
+        methods: &["GET"],
+        public: false,
+    },
+    Route {
+        path: "/v1/admin/readings/{id}",
+        methods: &["GET"],
+        public: false,
+    },
 ];
 
+/// SPEC-003c paths: counted apart from the SPEC-002b master-data operations.
+fn is_spec_003c(path: &str) -> bool {
+    path.starts_with("/v1/admin/knowledge/") || path.starts_with("/v1/admin/readings")
+}
+
 const ALL_METHODS: [&str; 5] = ["GET", "POST", "PUT", "DELETE", "PATCH"];
 
 fn concrete(path: &str) -> String {
@@ -343,7 +399,7 @@
 }
 
 #[test]
-fn route_table_matches_contract_v0_3_0() {
+fn route_table_matches_contract_v0_4_0() {
     let path = concat!(
         env!("CARGO_MANIFEST_DIR"),
         "/../../docs/api/admin/openapi.yaml"
@@ -353,7 +409,7 @@
         return;
     };
     assert!(
-        yaml.contains("version: 0.3.0"),
+        yaml.contains("version: 0.4.0"),
         "the contract version changed: update ROUTES and this check"
     );
     let from_table: BTreeMap<String, BTreeSet<String>> = ROUTES
@@ -372,13 +428,27 @@
 fn route_table_has_29_master_data_operations() {
     let count: usize = ROUTES
         .iter()
-        .filter(|r| r.path.starts_with("/v1/admin/") && r.path != "/v1/admin/auth/keys/rotate")
+        .filter(|r| {
+            r.path.starts_with("/v1/admin/")
+                && r.path != "/v1/admin/auth/keys/rotate"
+                && !is_spec_003c(r.path)
+        })
         .map(|r| r.methods.len())
         .sum();
     assert_eq!(count, 29);
 }
 
 #[test]
+fn scenario_40_route_table_has_12_spec_003c_operations() {
+    let count: usize = ROUTES
+        .iter()
+        .filter(|r| is_spec_003c(r.path))
+        .map(|r| r.methods.len())
+        .sum();
+    assert_eq!(count, 12);
+}
+
+#[test]
 fn every_known_path_answers_405_with_allow_for_other_methods() {
     block_on(async {
         let h = harness().await;
```

## 4. Red
```bash
cd mmk-platform
B=$(mktemp -d)   # write surface.diff here first
git apply "$B/surface.diff"
cd backend
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=4 PATH="$HOME/.cargo/bin:$PATH"
cargo test --locked -p backend-admin --test spec_002b_integration route_table
```
Expected: FAIL, `route_table_matches_contract_v0_4_0` panics with `the contract version changed: update ROUTES and this check`. `route_table_has_29_master_data_operations` and `scenario_40_route_table_has_12_spec_003c_operations` pass.

## 5. Implementation

Write each block below to `$B` (the same temp folder) byte for byte, keeping leading spaces and ending each file with one newline. The blocks are already indented for their place in `openapi.yaml`.

### File: `$B/description.txt`
```text

    SPEC-003c (0.4.0) adds knowledge release management (`tag: knowledge`) and the owner
    reading trace view (`tag: readings`):
    - List, read (with readiness), download, upload, delete-draft, submit, reopen and
      confirm need role `admin` or `owner`; publish, rollback, the reading list and the
      trace view need `owner` (D23, D39, D55). 401 without a token, 403 for a lower role,
      nothing changes.
    - Upload is the only route with a 2,097,152-byte body cap; every other route keeps
      65,536 bytes (D54). Releases are validated whole before any write (D29).
    - Revisions and the active release guard every change (D28, D34). Every upload,
      delete, submit, reopen, confirmation, publish and rollback writes one
      `knowledge.release.<action>` audit event in the same atomic batch, with the release
      ID, resulting revision and actor, never release content (D56). Opening one reading's
      trace writes one `knowledge.reading.trace_read` event; listing readings writes none.
    - The error envelope may carry `details`: `current_revision`, `active`, `state`,
      `readiness` or `diagnostics`. Never release content or customer data. New 409 code
      `RELEASE_NOT_READY` for a failed readiness check (D58). An unknown `source` release is
      400 `VALIDATION_FAILED`; a never-published rollback target is 409 `CONFLICT`.
    - Published releases are kept forever and no operation edits or deletes one (D55).
      `knowledge-local` stays a local-D1 tool; staging and production use these routes.
```

### File: `$B/paths.yaml`
```yaml
  /v1/admin/knowledge/releases:
    get:
      summary: List knowledge releases and the active release
      operationId: listKnowledgeReleases
      tags: [knowledge]
      security:
        - BearerAuth: []
      responses:
        "200":
          description: "OK (`Cache-Control: no-store`)"
          content:
            application/json:
              schema:
                $ref: "#/components/schemas/ReleaseList"
        "401":
          $ref: "#/components/responses/Unauthorized"
        "403":
          $ref: "#/components/responses/Forbidden"
        "503":
          $ref: "#/components/responses/Unavailable"
  /v1/admin/knowledge/releases/{id}:
    parameters:
      - $ref: "#/components/parameters/ReleaseIdPath"
    get:
      summary: Read one release with its readiness report
      description: The readiness report uses the same check that publication enforces (D55).
      operationId: readKnowledgeRelease
      tags: [knowledge]
      security:
        - BearerAuth: []
      responses:
        "200":
          description: "OK (`Cache-Control: no-store`)"
          content:
            application/json:
              schema:
                $ref: "#/components/schemas/ReleaseView"
        "400":
          $ref: "#/components/responses/KnowledgeBadRequest"
        "401":
          $ref: "#/components/responses/Unauthorized"
        "403":
          $ref: "#/components/responses/Forbidden"
        "404":
          $ref: "#/components/responses/NotFound"
        "503":
          $ref: "#/components/responses/Unavailable"
    put:
      summary: Upload a complete release as a new draft or a draft revision
      description: >
        The body is the complete release JSON, at most 2,097,152 bytes (413 before parsing).
        It is validated whole before any write (D29); the release ID inside must equal the
        path ID. A new ID creates a `draft` at revision 1 (201) and must not send `revision`;
        `source` names a release whose confirmation evidence is copied for unchanged fields
        (D53). An existing `draft` needs `revision` equal to its current revision (200);
        evidence of changed fields is dropped (D34). `in_review` and `published` releases
        are rejected with 409. One `knowledge.release.upload` audit event.
      operationId: uploadKnowledgeRelease
      tags: [knowledge]
      security:
        - BearerAuth: []
      parameters:
        - name: revision
          in: query
          required: false
          description: Current revision of the existing draft. Forbidden for a new ID and with `source`.
          schema:
            $ref: "#/components/schemas/Revision"
        - name: source
          in: query
          required: false
          description: Existing release whose evidence is carried to unchanged fields. Only when creating.
          schema:
            $ref: "#/components/schemas/ReleaseId"
      requestBody:
        required: true
        content:
          application/json:
            schema:
              type: object
              description: Complete release JSON in the SPEC-003a format (see `knowledge.openapi.yaml` for history only).
      responses:
        "200":
          description: "Draft replaced (`Cache-Control: no-store`)"
          content:
            application/json:
              schema:
                $ref: "#/components/schemas/ReleaseRef"
        "201":
          description: "Draft created at revision 1 (`Cache-Control: no-store`)"
          content:
            application/json:
              schema:
                $ref: "#/components/schemas/ReleaseRef"
        "400":
          $ref: "#/components/responses/KnowledgeBadRequest"
        "401":
          $ref: "#/components/responses/Unauthorized"
        "403":
          $ref: "#/components/responses/Forbidden"
        "404":
          $ref: "#/components/responses/NotFound"
        "409":
          $ref: "#/components/responses/KnowledgeConflict"
        "413":
          $ref: "#/components/responses/UploadTooLarge"
        "503":
          $ref: "#/components/responses/Unavailable"
    delete:
      summary: Delete a draft and its confirmation evidence
      description: Only a `draft` at its current revision (D54, D56). One `knowledge.release.delete` audit event.
      operationId: deleteKnowledgeDraft
      tags: [knowledge]
      security:
        - BearerAuth: []
      parameters:
        - name: revision
          in: query
          required: true
          schema:
            $ref: "#/components/schemas/Revision"
      responses:
        "204":
          description: "Deleted (`Cache-Control: no-store`)"
        "400":
          $ref: "#/components/responses/KnowledgeBadRequest"
        "401":
          $ref: "#/components/responses/Unauthorized"
        "403":
          $ref: "#/components/responses/Forbidden"
        "404":
          $ref: "#/components/responses/NotFound"
        "409":
          $ref: "#/components/responses/KnowledgeConflict"
        "503":
          $ref: "#/components/responses/Unavailable"
  /v1/admin/knowledge/releases/{id}/content:
    parameters:
      - $ref: "#/components/parameters/ReleaseIdPath"
    get:
      summary: Download the complete stored release JSON
      operationId: downloadKnowledgeRelease
      tags: [knowledge]
      security:
        - BearerAuth: []
      responses:
        "200":
          description: "OK (`Cache-Control: no-store`)"
          content:
            application/json:
              schema:
                $ref: "#/components/schemas/ReleaseContent"
        "400":
          $ref: "#/components/responses/KnowledgeBadRequest"
        "401":
          $ref: "#/components/responses/Unauthorized"
        "403":
          $ref: "#/components/responses/Forbidden"
        "404":
          $ref: "#/components/responses/NotFound"
        "503":
          $ref: "#/components/responses/Unavailable"
  /v1/admin/knowledge/releases/{id}/submit:
    parameters:
      - $ref: "#/components/parameters/ReleaseIdPath"
    post:
      summary: Submit a draft for reader review
      description: "`draft` to `in_review`, revision + 1 (D25). One `knowledge.release.submit` audit event."
      operationId: submitKnowledgeRelease
      tags: [knowledge]
      security:
        - BearerAuth: []
      requestBody:
        required: true
        content:
          application/json:
            schema:
              $ref: "#/components/schemas/RevisionInput"
      responses:
        "200":
          description: "OK (`Cache-Control: no-store`)"
          content:
            application/json:
              schema:
                $ref: "#/components/schemas/ReleaseRef"
        "400":
          $ref: "#/components/responses/KnowledgeBadRequest"
        "401":
          $ref: "#/components/responses/Unauthorized"
        "403":
          $ref: "#/components/responses/Forbidden"
        "404":
          $ref: "#/components/responses/NotFound"
        "409":
          $ref: "#/components/responses/KnowledgeConflict"
        "413":
          $ref: "#/components/responses/PayloadTooLarge"
        "503":
          $ref: "#/components/responses/Unavailable"
  /v1/admin/knowledge/releases/{id}/reopen:
    parameters:
      - $ref: "#/components/parameters/ReleaseIdPath"
    post:
      summary: Reopen a release under review as a draft
      description: "`in_review` to `draft`, revision + 1 (D25). One `knowledge.release.reopen` audit event."
      operationId: reopenKnowledgeRelease
      tags: [knowledge]
      security:
        - BearerAuth: []
      requestBody:
        required: true
        content:
          application/json:
            schema:
              $ref: "#/components/schemas/RevisionInput"
      responses:
        "200":
          description: "OK (`Cache-Control: no-store`)"
          content:
            application/json:
              schema:
                $ref: "#/components/schemas/ReleaseRef"
        "400":
          $ref: "#/components/responses/KnowledgeBadRequest"
        "401":
          $ref: "#/components/responses/Unauthorized"
        "403":
          $ref: "#/components/responses/Forbidden"
        "404":
          $ref: "#/components/responses/NotFound"
        "409":
          $ref: "#/components/responses/KnowledgeConflict"
        "413":
          $ref: "#/components/responses/PayloadTooLarge"
        "503":
          $ref: "#/components/responses/Unavailable"
  /v1/admin/knowledge/releases/{id}/confirmations:
    parameters:
      - $ref: "#/components/parameters/ReleaseIdPath"
    post:
      summary: Record reader confirmation for selected records or groups
      description: >
        Only an `in_review` release at its current revision. Records the staff actor, the
        time, the review reference and the confirmed values for exactly the selected items,
        as one operation (D25, D34, D53). A group is a category (`love`, `work`, `money`,
        `life`: base rows with their texts, overrides, contexts and verdict texts) or `rules`
        (four-card weights, turn weights, level bounds). Card display names, status labels
        and templates are selected as records (D58). An unknown record or group records no
        evidence. One `knowledge.release.confirm` audit event.
      operationId: confirmKnowledgeRelease
      tags: [knowledge]
      security:
        - BearerAuth: []
      requestBody:
        required: true
        content:
          application/json:
            schema:
              $ref: "#/components/schemas/ConfirmInput"
      responses:
        "200":
          description: "OK (`Cache-Control: no-store`)"
          content:
            application/json:
              schema:
                $ref: "#/components/schemas/ConfirmOutput"
        "400":
          $ref: "#/components/responses/KnowledgeBadRequest"
        "401":
          $ref: "#/components/responses/Unauthorized"
        "403":
          $ref: "#/components/responses/Forbidden"
        "404":
          $ref: "#/components/responses/NotFound"
        "409":
          $ref: "#/components/responses/KnowledgeConflict"
        "413":
          $ref: "#/components/responses/PayloadTooLarge"
        "503":
          $ref: "#/components/responses/Unavailable"
  /v1/admin/knowledge/releases/{id}/publish:
    parameters:
      - $ref: "#/components/parameters/ReleaseIdPath"
    post:
      summary: Publish a reviewed release and make it active (owner)
      description: >
        Owner only. The release must be `in_review` at `revision`, `active` must equal the
        active release the owner reviewed, and the readiness check must pass. The switch is
        atomic; on any failure the active release is unchanged and new readings keep using it
        (D23, D28, D34). A failed readiness check is 409 `RELEASE_NOT_READY` with
        `details.readiness`. One `knowledge.release.publish` audit event.
      operationId: publishKnowledgeRelease
      tags: [knowledge]
      security:
        - BearerAuth: []
      requestBody:
        required: true
        content:
          application/json:
            schema:
              $ref: "#/components/schemas/PublishInput"
      responses:
        "200":
          description: "OK (`Cache-Control: no-store`)"
          content:
            application/json:
              schema:
                $ref: "#/components/schemas/ActiveResponse"
        "400":
          $ref: "#/components/responses/KnowledgeBadRequest"
        "401":
          $ref: "#/components/responses/Unauthorized"
        "403":
          $ref: "#/components/responses/OwnerOnly"
        "404":
          $ref: "#/components/responses/NotFound"
        "409":
          $ref: "#/components/responses/KnowledgeConflict"
        "413":
          $ref: "#/components/responses/PayloadTooLarge"
        "503":
          $ref: "#/components/responses/Unavailable"
  /v1/admin/knowledge/releases/{id}/rollback:
    parameters:
      - $ref: "#/components/parameters/ReleaseIdPath"
    post:
      summary: Make a previously published release active again (owner)
      description: >
        Owner only. The path release must have been published; `active` must equal the
        active release the owner reviewed (D28, D55). A never-published target is 409
        `CONFLICT`. Readings already started keep their pinned release. One
        `knowledge.release.rollback` audit event.
      operationId: rollbackKnowledgeRelease
      tags: [knowledge]
      security:
        - BearerAuth: []
      requestBody:
        required: true
        content:
          application/json:
            schema:
              $ref: "#/components/schemas/RollbackInput"
      responses:
        "200":
          description: "OK (`Cache-Control: no-store`)"
          content:
            application/json:
              schema:
                $ref: "#/components/schemas/ActiveResponse"
        "400":
          $ref: "#/components/responses/KnowledgeBadRequest"
        "401":
          $ref: "#/components/responses/Unauthorized"
        "403":
          $ref: "#/components/responses/OwnerOnly"
        "404":
          $ref: "#/components/responses/NotFound"
        "409":
          $ref: "#/components/responses/KnowledgeConflict"
        "413":
          $ref: "#/components/responses/PayloadTooLarge"
        "503":
          $ref: "#/components/responses/Unavailable"
  /v1/admin/readings:
    get:
      summary: List recent customer readings (owner)
      description: >
        Owner only. Unexpired readings newest first, at most 50 per page. `next_cursor` is
        present only when another page exists; pass it back unchanged with the same
        `needs_owner` value. A cursor reveals nothing beyond the listed fields; a malformed,
        tampered or foreign cursor is 400 `VALIDATION_FAILED` (D55). Listing writes no audit
        event (D54).
      operationId: listReadings
      tags: [readings]
      security:
        - BearerAuth: []
      parameters:
        - name: needs_owner
          in: query
          required: false
          description: "`true` lists only readings with a stage that ended in `needs_owner`."
          schema:
            type: string
            enum: ["true", "false"]
        - name: cursor
          in: query
          required: false
          schema:
            type: string
            pattern: "^[A-Za-z0-9_-]{86}$"
      responses:
        "200":
          description: "OK (`Cache-Control: no-store`)"
          content:
            application/json:
              schema:
                $ref: "#/components/schemas/ReadingList"
        "400":
          $ref: "#/components/responses/KnowledgeBadRequest"
        "401":
          $ref: "#/components/responses/Unauthorized"
        "403":
          $ref: "#/components/responses/OwnerOnly"
        "503":
          $ref: "#/components/responses/Unavailable"
  /v1/admin/readings/{id}:
    parameters:
      - name: id
        in: path
        required: true
        schema:
          type: string
          pattern: "^[A-Za-z0-9_-]{22}$"
    get:
      summary: Open one reading's calculation trace (owner, audited)
      description: >
        Owner only. Returns the release ID, selection, cards, stage results and the stored
        trace of each stage (D39). Writes one `knowledge.reading.trace_read` audit event
        (actor, time, reading ID; no trace content) in the same atomic batch; the trace is
        returned only if that event committed (D54). A reading that never existed, expired or
        was deleted is the same 404 (D56). Never returns the session credential, verifier,
        intake ID or a typed question.
      operationId: readReadingTrace
      tags: [readings]
      security:
        - BearerAuth: []
      responses:
        "200":
          description: "OK (`Cache-Control: no-store`)"
          content:
            application/json:
              schema:
                $ref: "#/components/schemas/ReadingTrace"
        "401":
          $ref: "#/components/responses/Unauthorized"
        "403":
          $ref: "#/components/responses/OwnerOnly"
        "404":
          $ref: "#/components/responses/ReadingNotFound"
        "503":
          $ref: "#/components/responses/Unavailable"
```

### File: `$B/responses.yaml`
```yaml
    KnowledgeBadRequest:
      description: >
        Nothing changed. Code `VALIDATION_FAILED`: malformed path ID, query or body; an
        invalid release (`details.diagnostics` lists `{code, record, field}` per problem,
        never values); a body release ID that differs from the path; `revision` together
        with `source`; an unknown `source` release; an empty, control-character or over
        128-byte `review_ref`; a malformed reading-list cursor.
      content:
        application/json:
          schema:
            $ref: "#/components/schemas/ErrorEnvelope"
    KnowledgeConflict:
      description: >
        Nothing changed. Code `CONFLICT`: stale revision (`details.current_revision`), stale
        active release (`details.active`), wrong state (`details.state`), a never-published
        rollback target, or an unconfirmable selection. Code `RELEASE_NOT_READY`: the
        readiness check failed (`details.readiness`), the active release is unchanged.
      content:
        application/json:
          schema:
            $ref: "#/components/schemas/ErrorEnvelope"
    UploadTooLarge:
      description: Upload body exceeds 2,097,152 bytes; code `PAYLOAD_TOO_LARGE`, rejected before parsing; nothing changed
      content:
        application/json:
          schema:
            $ref: "#/components/schemas/ErrorEnvelope"
    OwnerOnly:
      description: Role below `owner` or inactive account; code `FORBIDDEN`; nothing changed and nothing audited
      content:
        application/json:
          schema:
            $ref: "#/components/schemas/ErrorEnvelope"
    ReadingNotFound:
      description: >
        Code `NOT_FOUND`, message `Reading not found.`: the same body for a reading that never
        existed, has expired, was deleted by the customer, or a malformed ID. No audit event.
      content:
        application/json:
          schema:
            $ref: "#/components/schemas/ErrorEnvelope"
  parameters:
    ReleaseIdPath:
      name: id
      in: path
      required: true
      schema:
        $ref: "#/components/schemas/ReleaseId"
```

### File: `$B/details.yaml`
```yaml
        details:
          type: object
          description: >
            Optional typed detail (0.4.0): `current_revision` (integer), `active` (`Active`),
            `state` (`ReleaseState`), `readiness` (`Readiness`) or `diagnostics`
            (`Diagnostic[]`). Omitted when empty. Never release content or customer data.
```

### File: `$B/schemas.yaml`
```yaml
    ReleaseId:
      type: string
      pattern: "^[a-z0-9_-]{1,64}$"
    Revision:
      type: integer
      minimum: 1
      maximum: 9007199254740991
    ReleaseState:
      type: string
      enum: [draft, in_review, published]
    Active:
      type: object
      required: [release_id, generation]
      additionalProperties: false
      properties:
        release_id:
          oneOf:
            - $ref: "#/components/schemas/ReleaseId"
            - type: "null"
        generation:
          type: integer
          minimum: 0
    ReleaseSummary:
      type: object
      required: [release_id, state, revision, payload_bytes, digest]
      properties:
        release_id:
          $ref: "#/components/schemas/ReleaseId"
        state:
          $ref: "#/components/schemas/ReleaseState"
        revision:
          $ref: "#/components/schemas/Revision"
        payload_bytes:
          type: integer
        digest:
          type: string
          description: SHA-256 of the stored release bytes, hex.
    ReleaseList:
      type: object
      required: [releases, active]
      properties:
        releases:
          type: array
          items:
            $ref: "#/components/schemas/ReleaseSummary"
        active:
          $ref: "#/components/schemas/Active"
    Readiness:
      type: object
      required: [complete, missing, unconfirmed, issues]
      properties:
        complete:
          type: integer
        missing:
          type: integer
        unconfirmed:
          type: integer
        issues:
          type: array
          items:
            $ref: "#/components/schemas/Diagnostic"
    Diagnostic:
      type: object
      required: [code, record, field]
      properties:
        code:
          type: string
        record:
          type: string
        field:
          type: string
    ReleaseView:
      type: object
      required: [release_id, state, revision, readiness]
      properties:
        release_id:
          $ref: "#/components/schemas/ReleaseId"
        state:
          $ref: "#/components/schemas/ReleaseState"
        revision:
          $ref: "#/components/schemas/Revision"
        readiness:
          $ref: "#/components/schemas/Readiness"
    ReleaseContent:
      type: object
      required: [release_id, state, revision, release]
      properties:
        release_id:
          $ref: "#/components/schemas/ReleaseId"
        state:
          $ref: "#/components/schemas/ReleaseState"
        revision:
          $ref: "#/components/schemas/Revision"
        release:
          type: object
          description: The complete stored release JSON.
    ReleaseRef:
      type: object
      required: [release_id, state, revision]
      properties:
        release_id:
          $ref: "#/components/schemas/ReleaseId"
        state:
          $ref: "#/components/schemas/ReleaseState"
        revision:
          $ref: "#/components/schemas/Revision"
    RevisionInput:
      type: object
      required: [revision]
      additionalProperties: false
      properties:
        revision:
          $ref: "#/components/schemas/Revision"
    ConfirmInput:
      type: object
      required: [revision, review_ref]
      additionalProperties: false
      description: At least one of `records` and `groups` is non-empty.
      properties:
        revision:
          $ref: "#/components/schemas/Revision"
        review_ref:
          type: string
          minLength: 1
          description: Short label, at most 128 bytes, no control characters. No reader answers or audio (D25).
        records:
          type: array
          items:
            type: string
        groups:
          type: array
          items:
            type: string
            enum: [love, work, money, life, rules]
    ConfirmOutput:
      type: object
      required: [release_id, revision, confirmed]
      properties:
        release_id:
          $ref: "#/components/schemas/ReleaseId"
        revision:
          $ref: "#/components/schemas/Revision"
        confirmed:
          type: integer
          minimum: 0
    PublishInput:
      type: object
      required: [revision, active]
      additionalProperties: false
      properties:
        revision:
          $ref: "#/components/schemas/Revision"
        active:
          $ref: "#/components/schemas/Active"
    RollbackInput:
      type: object
      required: [active]
      additionalProperties: false
      properties:
        active:
          $ref: "#/components/schemas/Active"
    ActiveResponse:
      type: object
      required: [active]
      properties:
        active:
          $ref: "#/components/schemas/Active"
    ReadingSummary:
      type: object
      required:
        [reading_id, started_at, release_id, category, question_type, fourth_card_drawn, needs_owner]
      additionalProperties: false
      properties:
        reading_id:
          type: string
        started_at:
          type: integer
          description: Unix seconds.
        release_id:
          $ref: "#/components/schemas/ReleaseId"
        category:
          type: string
          enum: [love, work, money, life]
        question_type:
          type: string
        fourth_card_drawn:
          type: boolean
        needs_owner:
          type: boolean
    ReadingList:
      type: object
      required: [readings]
      properties:
        readings:
          type: array
          maxItems: 50
          items:
            $ref: "#/components/schemas/ReadingSummary"
        next_cursor:
          type: string
          description: Opaque; present only when another page exists.
    ReadingCard:
      type: object
      required: [card_key, position, display_name]
      properties:
        card_key:
          type: string
        position:
          type: string
          enum: [past, present, future, expansion]
        display_name:
          type: string
    StageResult:
      type: object
      required: [state]
      properties:
        state:
          type: string
          enum: [ready, needs_owner]
        blocks:
          type: array
          items:
            type: string
    StageTrace:
      type: object
      required: [stage, result, trace]
      properties:
        stage:
          type: integer
          enum: [1, 2]
        result:
          $ref: "#/components/schemas/StageResult"
        advice_target:
          type: string
          enum: [past, present, future]
        trace:
          type: object
          required: [scores, row_keys, role, weights, verdict, diagnostics]
          description: >
            The stored Engine A trace: scores, row keys, expansion role, weights, verdict
            totals and level, and diagnostics (`{record, field}`).
    ReadingTrace:
      type: object
      required: [reading_id, release_id, selection, cards, stages]
      properties:
        reading_id:
          type: string
        release_id:
          $ref: "#/components/schemas/ReleaseId"
        selection:
          type: object
          required: [category, question_type, relationship_status]
          properties:
            category:
              type: string
            question_type:
              type: string
            relationship_status:
              type: [string, "null"]
        cards:
          type: array
          minItems: 3
          maxItems: 4
          items:
            $ref: "#/components/schemas/ReadingCard"
        stages:
          type: array
          minItems: 1
          maxItems: 2
          items:
            $ref: "#/components/schemas/StageTrace"
```

### File: `$B/apply_openapi.py`
```python
"""SPEC-003c p5 task 06: merge the 12 SPEC-003c operations into docs/api/admin/openapi.yaml 0.4.0.
Usage (from mmk-platform/): python3 -I apply_openapi.py <dir with the four block files>"""
import pathlib, sys

blocks = pathlib.Path(sys.argv[1])
path = pathlib.Path("docs/api/admin/openapi.yaml")
text = path.read_text()

def once(old, new):
    global text
    if text.count(old) != 1:
        sys.exit(f"anchor not found exactly once: {old!r}")
    text = text.replace(old, new)

once("  version: 0.3.0\n", "  version: 0.4.0\n")
anchor = "    - Shared schemas are referenced from `../client/openapi.yaml`.\n"
once(anchor, anchor + (blocks / "description.txt").read_text())
once("\ncomponents:\n  responses:\n", "\n" + (blocks / "paths.yaml").read_text() + "components:\n  responses:\n")
once("  securitySchemes:\n", (blocks / "responses.yaml").read_text() + "  securitySchemes:\n")
envelope = "        code:\n          type: string\n        message:\n          type: string\n"
once("    ErrorEnvelope:\n      type: object\n      required: [request_id, code, message]\n      properties:\n        request_id:\n          type: string\n" + envelope,
     "    ErrorEnvelope:\n      type: object\n      required: [request_id, code, message]\n      properties:\n        request_id:\n          type: string\n" + envelope + (blocks / "details.yaml").read_text())
if not text.endswith("\n"):
    text += "\n"
text += (blocks / "schemas.yaml").read_text()
path.write_text(text)
print("openapi.yaml updated to 0.4.0")
```

Run it from `mmk-platform/`:
```bash
cd mmk-platform
python3 -I "$B/apply_openapi.py" "$B"
```
Expected output: `openapi.yaml updated to 0.4.0`. The script edits only `docs/api/admin/openapi.yaml`; each anchor must match exactly once or it exits without writing. If an anchor is missing, stop and report: someone changed the 0.3.0 file since planning.

### Edit: `docs/api/admin/knowledge.openapi.yaml`

Replace the two lines
```text
    **Draft** for Phase 2 plan item 6. Kept apart from `openapi.yaml` v0.3.0, which backend
    tests pin (`surface.rs`); it moves there (v0.4.0) when SPEC-003 is approved.
```
with
```text
    **Superseded.** Kept as history only (D52). The admin contract for knowledge releases and
    the owner reading trace view is `openapi.yaml` v0.4.0; do not implement from this draft.
```

## 6. Green + Standards Check
```bash
cd mmk-platform
ruby -ryaml -e 'd = YAML.load_file("docs/api/admin/openapi.yaml"); raise "version" unless d["info"]["version"] == "0.4.0"; raise "paths" unless d["paths"].size == 35; refs = File.read("docs/api/admin/openapi.yaml").scan(%r{\$ref: "#/components/(\w+)/(\w+)"}).uniq; missing = refs.reject { |k, n| d["components"][k]&.key?(n) }; raise "missing #{missing}" unless missing.empty?; puts "openapi ok"'
cd backend
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=4 PATH="$HOME/.cargo/bin:$PATH"
cargo test --locked -p backend-admin --test spec_002b_integration
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
rm -rf "$B"
```
Expected: `openapi ok`; every `spec_002b_integration` test passes, including `route_table_matches_contract_v0_4_0`, `scenario_40_route_table_has_12_spec_003c_operations` and the 401 and 405 checks over the new routes; fmt and clippy are clean. `../client/openapi.yaml` refs (`$ref: "../client/…"`) are not checked by the script and are unchanged.
