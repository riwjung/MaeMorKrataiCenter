---
id: SPEC-003c
title: "Knowledge Release Admin API and Owner Trace Access"
status: COMPLETED
spectre_audit: PASSED
complexity: complex
created_at: "2026-12-12"
updated_at: "2026-12-12"
parent_spec: SPEC-003
sub_specs: []
---

# Specification: Knowledge Release Admin API and Owner Trace Access

## 1. Intent & High-Level Overview

Staff manage Engine A knowledge releases on staging and production through the authenticated admin Worker instead of the local `knowledge-local` CLI. An admin or owner uploads a complete release JSON, revises drafts, submits them for review and records the reader's confirmation. Only the owner publishes or rolls back. The owner can also list recent customer readings and open the saved calculation trace of one reading to explain its result.

This slice of TODO-003 enforces the release policy already fixed in SPEC-003a (D23, D25, D28, D34) and the trace boundary from SPEC-003b (D39). It is groundwork: no reader-confirmed release exists yet (D52). Delivery is the admin API and its OpenAPI contract. `frontend-admin` screens are out of scope.

## 2. Research & Spikes (Linked)

- [Codex brief](../researches/2026-12-08-spec-003-codex-brief.md), which first proposed the 003c slice.
- [Prior knowledge admin OpenAPI draft](../../../docs/api/admin/knowledge.openapi.yaml). It predates SPEC-003a and proposes per-row editing. It is reference material only (D52).
- [SPEC-003a Engine A and knowledge data](SPEC-003a-engine-a-knowledge-data.md) and [local release preview guide](../knowledges/features/local-release-preview.md): the stored release format, validator, review states, evidence model, publication and rollback primitives this API exposes.
- [SPEC-003b customer reading API](SPEC-003b-customer-reading-api.md) and [reading session store](../architectures/reading-session-store.md): the saved sessions and traces this API reads.

## 3. Key Decisions (Linked)

- [D52: SPEC-003c scope](../decisions/D52.md).
- [D53: Release upload, draft revisions and confirmation scope](../decisions/D53.md).
- [D54: Upload cap, draft deletion and trace access records](../decisions/D54.md).
- [D55: Rollback targets, readiness, release reads, reading list paging and the local CLI](../decisions/D55.md).
- [D56: Audit resolutions and complexity](../decisions/D56.md).
- [D57: SPEC-003c sign-off and complexity](../decisions/D57.md).
- [D58: Plan cut, shared types, confirmation groups and contract details](../decisions/D58.md).
- Inherited: [D23: Complete releases, owner publication and pinned readings](../decisions/D23.md), [D25: Review lock and reader confirmation](../decisions/D25.md), [D28: Atomic release changes and stale owner requests](../decisions/D28.md), [D29: Release import validation and identity](../decisions/D29.md), [D34: Confirmation follows the reviewed content](../decisions/D34.md), [D39: Question privacy and reading retention](../decisions/D39.md), [D12: Error handling](../decisions/D12.md), [D16: Admin CORS methods](../decisions/D16.md).

## 4. Behavioral Requirements (EARS Syntax)

### Operations and access

- THE SYSTEM SHALL expose these admin operations: list releases, read one release with its readiness report, download release content, upload a release, delete a draft, submit for review, reopen, record reader confirmation, publish, roll back, list recent readings and read one reading's trace.
- THE SYSTEM SHALL require an authenticated `admin` or `owner` for every release operation except publish and rollback, and SHALL require `owner` for publish, rollback, the recent-readings list and the trace view (D23, D39, D55).
- IF a request lacks valid authentication THE SYSTEM SHALL return `401`. IF the authenticated role is insufficient THE SYSTEM SHALL return `403` and change nothing.
- THE SYSTEM SHALL send `Cache-Control: no-store` on every response from these operations and SHALL use the existing admin error envelope, CORS and CSRF rules (D12, D16).

### Upload and draft revision

- THE SYSTEM SHALL accept a release upload body of at most 2,097,152 bytes on the upload operation only. Every other admin route SHALL keep the 64 KB cap (D54).
- IF an upload body exceeds 2,097,152 bytes THE SYSTEM SHALL return `413` before parsing and change nothing.
- WHEN a release is uploaded THE SYSTEM SHALL validate the entire JSON with the SPEC-003a release validator before any write. IF validation fails THE SYSTEM SHALL reject the whole upload with the invalid record and field identified, and change nothing (D29).
- IF the release ID inside the uploaded JSON differs from the release ID the request targets THE SYSTEM SHALL reject the upload and change nothing.
- WHEN an upload targets a release ID that does not exist THE SYSTEM SHALL create it in the `draft` state at revision 1.
- WHEN an upload creating a new draft names a source release THE SYSTEM SHALL copy that source's confirmation evidence for every field whose value is identical to the source, keeping its original actor, time and review reference (D25, D53).
- IF a named source release does not exist THE SYSTEM SHALL reject the upload and change nothing.
- WHEN an upload targets an existing `draft` with the expected revision THE SYSTEM SHALL replace its content, increment its revision, keep evidence for unchanged fields and drop evidence for changed fields (D34, D53).
- IF an upload targets an existing draft with a revision that is not current THE SYSTEM SHALL return a conflict with the current revision and change nothing.
- IF an upload targets a release in the `in_review` or `published` state THE SYSTEM SHALL reject it and change nothing (D23, D25).

### Review, confirmation and deletion

- WHEN an admin or owner submits a `draft` at its current revision THE SYSTEM SHALL move it to `in_review` and increment its revision. WHEN an admin or owner reopens an `in_review` release at its current revision THE SYSTEM SHALL move it to `draft` and increment its revision (D25).
- WHEN an admin or owner records reader confirmation for selected records or categories of an `in_review` release at its current revision THE SYSTEM SHALL record the staff actor, the time, the supplied review reference and the confirmed values for exactly the selected items, as one operation (D25, D34, D53).
- THE SYSTEM SHALL accept as a confirmation selection individual records, a category group or the `rules` group. A category group covers that category's base rows with their texts, overrides, contexts and verdict texts. The `rules` group covers four-card weights, turn weights and level bounds. Card display names, status labels and templates are selected as individual records (D58).
- IF the confirmation request names a revision that is not current THE SYSTEM SHALL reject it, record no evidence, and return the current revision (D34).
- IF a confirmation targets a release that is not `in_review`, names an unknown record or category, or supplies an empty or over-long review reference THE SYSTEM SHALL reject it and record no evidence.
- THE SYSTEM SHALL exclude private reader answers and source audio from confirmation records. The review reference is a short label of at most 128 bytes (D25).
- WHEN an admin or owner deletes a `draft` at its current revision THE SYSTEM SHALL remove its content and confirmation evidence (D54).
- IF a delete targets an `in_review` or `published` release or names a stale revision THE SYSTEM SHALL reject it and change nothing (D56).

### Readiness, publication and rollback

- WHEN a release is read THE SYSTEM SHALL include a readiness report with counts of complete, missing and unconfirmed items and the list of missing or unconfirmed items, computed by the same check publication enforces (D55).
- WHEN the owner publishes an `in_review` release naming its current revision and the active release the owner reviewed, and the readiness check passes, THE SYSTEM SHALL mark it `published` and make it active for new readings in one atomic switch (D23, D28, D34).
- IF the readiness check fails THE SYSTEM SHALL reject publication with the readiness report and leave the active release unchanged (D23).
- IF the release revision or the active release changed since the owner's view THE SYSTEM SHALL reject the publish or rollback, report the current revision and active release, and leave the active release unchanged (D28, D34).
- WHEN the owner rolls back to any previously published release naming the active release the owner reviewed THE SYSTEM SHALL make the target active for new readings in one atomic switch (D23, D28, D55).
- IF a rollback target was never published THE SYSTEM SHALL reject it and leave the active release unchanged.
- WHILE a publish or rollback is incomplete THE SYSTEM SHALL keep serving new readings from the previously active release. Readings already started SHALL keep their pinned release (D23, D28).
- THE SYSTEM SHALL retain every published release indefinitely and SHALL NOT expose any operation that edits or deletes one (D23, D55).

### Release reads

- WHEN an admin or owner lists releases THE SYSTEM SHALL return each release's ID, state, revision, payload size and digest, and identify the active release and its generation.
- WHEN an admin or owner downloads a release THE SYSTEM SHALL return its complete stored JSON together with its current revision and state (D55).
- IF a requested release does not exist THE SYSTEM SHALL return `404`.

### Owner reading list and trace view

- WHEN the owner lists recent readings THE SYSTEM SHALL return unexpired readings newest first, at most 50 per page, with an opaque cursor for the next page. Each entry SHALL contain only the reading ID, start time, release ID, category, question type, whether the fourth card was drawn and whether any stage ended in `needs_owner` (D54, D55).
- WHEN the owner requests the list filtered to `needs_owner` THE SYSTEM SHALL return only readings with a stage that ended in `needs_owner`.
- IF a cursor is malformed or was not issued by the system THE SYSTEM SHALL reject the request. The cursor SHALL reveal nothing beyond the fields the list already shows (D55).
- WHEN the owner opens one unexpired reading THE SYSTEM SHALL return its release ID, selection, cards, stage results and the stored trace for each stage (scores, row keys, role, weights, verdict totals and level, and diagnostics) (D39).
- WHEN the owner opens one reading's trace THE SYSTEM SHALL write one audit event with the actor, time and reading ID, without trace content. Listing readings SHALL NOT write audit events (D54).
- IF a reading does not exist, has expired or was deleted THE SYSTEM SHALL return the same `404` in each case and keep no record to distinguish them (D56).
- THE SYSTEM SHALL NOT expose the customer's session credential, its verifier, the intake identifier or any raw typed question through these operations (D39).

### Audit, CLI, contract and measurement

- WHEN an upload, delete, submit, reopen, confirmation, publish or rollback commits THE SYSTEM SHALL write one audit event in the same atomic operation, naming the action, release ID, resulting revision and actor, without release content (D56).
- IF an operation fails before commit THE SYSTEM SHALL leave no partial content, evidence, state change or audit event.
- THE `knowledge-local` CLI SHALL remain a local tool against local D1 only. Documentation SHALL state that staging and production knowledge changes use the admin API (D55).
- THE DELIVERY SHALL merge these operations into `../docs/api/admin/openapi.yaml` under a new minor version.
- THE DEPLOYMENT RUNBOOK SHALL state that real release data may be uploaded only after the upload validation CPU time and D1 write duration have been measured for a representative 2 MB body, and that the owner decides on Workers Paid if the measurement exceeds the Workers Free-plan per-request limit (D53).

## 5. Acceptance Criteria

### Access
- [ ] GIVEN no token WHEN any of the twelve operations is called THEN the response is `401` with `no-store`.
- [ ] GIVEN an `admin` token WHEN publish, rollback, the reading list or the trace view is called THEN the response is `403` and nothing changes.
- [ ] GIVEN a `user` token WHEN any release operation is called THEN the response is `403`.

### Upload
- [ ] GIVEN a valid release JSON of 1.5 MB WHEN an admin uploads it under a new ID THEN a `draft` at revision 1 exists and its download returns JSON equivalent to the upload with revision 1.
- [ ] GIVEN a 2,097,153-byte body WHEN uploaded THEN the response is `413` and no release row exists.
- [ ] GIVEN a 70 KB body on any other admin write route WHEN sent THEN the response is `413`.
- [ ] GIVEN JSON with one invalid score value WHEN uploaded THEN the response identifies that record and field and no release row or chunk exists.
- [ ] GIVEN a body whose release ID differs from the target ID WHEN uploaded THEN it is rejected and nothing changes.
- [ ] GIVEN draft R at revision 3 with confirmed fields A and B WHEN re-uploaded with expected revision 3 and only B changed THEN R is at revision 4, A keeps its evidence and B has none.
- [ ] GIVEN draft R at revision 4 WHEN a second tab uploads with expected revision 3 THEN the response is a conflict reporting revision 4 and R is unchanged.
- [ ] GIVEN published S with confirmed fields WHEN a new draft T is uploaded naming source S THEN T's fields identical to S carry S's actor, time and review reference, and changed fields carry no evidence.
- [ ] GIVEN source ID X that does not exist WHEN a draft names it THEN the upload is rejected and nothing changes.
- [ ] GIVEN R in `in_review` or `published` WHEN an upload targets R THEN it is rejected and R is unchanged.

### Review, confirmation and deletion
- [ ] GIVEN draft R at revision n WHEN submitted with n THEN R is `in_review` at n+1. WHEN reopened with n+1 THEN R is `draft` at n+2.
- [ ] GIVEN `in_review` R at revision n WHEN an admin confirms category `love` with review reference "session-3" and revision n THEN evidence exists for exactly the `love` items, naming that admin, the time and "session-3".
- [ ] GIVEN `in_review` R changed to revision n+1 by reopen, upload and submit WHEN a confirmation names revision n THEN it is rejected with revision n+1 and no evidence is recorded.
- [ ] GIVEN draft R WHEN a confirmation targets R THEN it is rejected.
- [ ] GIVEN `in_review` R WHEN the `rules` group is confirmed THEN evidence exists for the four-card weights, turn weights and bounds only, and no category record gains evidence.
- [ ] GIVEN a 129-byte review reference WHEN confirmation is recorded THEN it is rejected.
- [ ] GIVEN draft R at revision n WHEN an admin deletes it with n THEN R, its chunks and its evidence are gone and listing omits it.
- [ ] GIVEN `in_review` or published R WHEN deletion is requested THEN it is rejected and R remains.

### Readiness, publication and rollback
- [ ] GIVEN R with 311 of 312 confirmed base score rows WHEN read THEN the readiness report lists the missing row, and WHEN the owner publishes THEN publication is rejected with the same item and the active release is unchanged.
- [ ] GIVEN complete, confirmed `in_review` R and active A at generation g WHEN the owner publishes R naming its revision and A at g THEN R is `published`, active at generation g+1, and a reading started under A keeps A for its fourth card.
- [ ] GIVEN no active release WHEN the owner publishes complete, confirmed R naming no active release THEN R becomes active at generation 1.
- [ ] GIVEN two owner tabs that both viewed active A at g WHEN tab 1 publishes R and tab 2 then publishes Q naming A at g THEN tab 2 is rejected with R at g+1 reported, and R stays active.
- [ ] GIVEN published A and B with B active WHEN the owner rolls back to A naming B THEN A is active for new readings and readings pinned to B are unchanged.
- [ ] GIVEN draft R WHEN the owner rolls back to R THEN it is rejected and the active release is unchanged.
- [ ] GIVEN a publish whose atomic switch fails before commit WHEN a new reading starts THEN it uses the previously active release and R is still `in_review`.
- [ ] GIVEN any published release WHEN an edit or delete is attempted THEN no operation succeeds.

### Reading list and trace
- [ ] GIVEN 120 unexpired readings WHEN the owner lists them THEN pages of 50, 50 and 20 are returned newest first with a cursor on the first two pages only.
- [ ] GIVEN readings where two ended a stage in `needs_owner` WHEN the owner filters by `needs_owner` THEN exactly those two are returned.
- [ ] GIVEN a list entry WHEN inspected THEN it holds only the seven listed fields and no cards, scores, answer text or credentials.
- [ ] GIVEN a tampered cursor WHEN used THEN the request is rejected.
- [ ] GIVEN an unexpired reading with both stages WHEN the owner opens it THEN both stage traces are returned and one audit event names the owner and the reading ID without trace content.
- [ ] GIVEN a reading created from a typed question containing a distinctive marker WHEN the owner lists it and opens its trace THEN the marker appears in neither response nor in the audit event.
- [ ] GIVEN a reading ID that never existed, an expired reading and a customer-deleted reading WHEN the owner opens each THEN all three return the same `404`.
- [ ] GIVEN the owner lists readings WHEN the request completes THEN no audit event is written.

### Audit, contract and documentation
- [ ] GIVEN each of the seven write operations WHEN it commits THEN exactly one audit event names the action, release ID, resulting revision and actor, with no release content.
- [ ] GIVEN a write that fails before commit WHEN the database is inspected THEN there is no partial content, evidence, state change or audit event.
- [ ] GIVEN the merged admin contract WHEN validated THEN it includes all twelve operations with valid internal references under a new minor version.
- [ ] GIVEN the knowledge operator documentation WHEN read THEN it states that `knowledge-local` targets local D1 only and that cloud changes use the admin API.
- [ ] GIVEN the deployment runbook WHEN read THEN it states the 2 MB upload measurement prerequisite and the Workers Paid decision.

## 6. Scope Boundaries

- **In Scope**: The twelve admin operations above on the admin Worker against the shared D1, their audit events, the route-specific upload cap, the merged admin OpenAPI contract, local tests with synthetic releases and readings, and operator documentation.
- **Out of Scope**:
  - Per-row editing of scores, rules and texts for the reader scoring page (candidate SPEC-003d, D52).
  - `frontend-admin` screens (D52).
  - A workflow for resolving `needs_owner` readings and the evaluation service (TODO-003).
  - Customer-facing changes; SPEC-003b is complete.
  - Staging or production deployment, the CPU measurement run, and loading any real reader data. Each needs separate owner authorization.
  - An audit retention job.
- **Modular Split**: None proposed. Parent: [SPEC-003](SPEC-003-reading-engine.md).

## 7. Spectre Auditor Review & Sign-Off Checklist

- **Auditor**: Spectre (`.gb-sdlc/agents/spectre.md`)
- **Spectre Audit Verdict**: PASSED
- [x] **Zero Assumptions Verified** — D52–D56 record every owner choice. The four points the draft first stated without a decision (write audit, uniform not-found, draft-only deletion, complexity) were resolved in D56. Inherited behavior cites D12, D16, D23, D25, D28, D29, D34 and D39.
- [x] **Interrogation Audit** — Stale tabs on upload, delete, confirmation, publish and rollback; the first publication with no active release; failed atomic switches; oversized and invalid bodies; mismatched release IDs; unknown source releases; tampered cursors; expired and deleted readings; role boundaries for admin, owner and user.
- [x] **EARS Behavioral Syntax** — Each requirement states its trigger, state or error condition and the required behavior. The measurement gate is stated as a runbook requirement.
- [x] **Acceptance Testability** — 42 GIVEN-WHEN-THEN scenarios with concrete sizes, revisions, generations, counts and status codes. All are testable locally with synthetic releases and readings.
- [x] **Scope Watchdog & Split-Spec Check** — One admin surface over existing SPEC-003a primitives and SPEC-003b data. Per-row editing (candidate SPEC-003d), screens, `needs_owner` resolution, evaluation, deployment and audit retention are excluded. No split needed.
- [x] **Security Pre-Check** — Owner-only publication, rollback and trace access; route-specific body cap; whole-body validation before any write; revision and active-release guards; audited writes and trace reads without content; no credentials, intake IDs or raw questions exposed; uniform `404`; `no-store` on every response.
- **Auditor Sign-Off**: Spectre (`PASSED` on 2026-12-12)
- **Human Sign-Off**: Owner (`APPROVED` on 2026-12-12, D57). Planning amendment D58 (confirmation groups) chosen by the owner on 2026-12-12.
