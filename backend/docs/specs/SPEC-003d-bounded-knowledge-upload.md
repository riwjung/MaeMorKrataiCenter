---
id: SPEC-003d
status: APPROVED
spectre_audit: PASSED
complexity: complex
---

# SPEC-003d — Bounded knowledge release uploads

**Status** Approved by the owner on 2026-12-14. [Decision D60](../decisions/D60.md)

## 1. Goal and scope

An admin or owner selects one release JSON of up to 2,097,152 bytes in the admin knowledge screen. The application sends parts, runs server validation in bounded steps and creates or replaces the draft after the complete file passes validation. The staging owner can then inspect readiness, submit, record confirmations and publish through the admin API. The first rollout is staging. D59 still governs the Gemini staging preview. [Staging measurements](../../HANDOFF.md) · [Feasibility and platform limits](../researches/2026-12-14-free-plan-release-upload.md) · [D59](../decisions/D59.md)

The design covers the admin path from file selection through publication, including the Free budget for reading readiness and recording confirmation for a full release. Public reading intake, the reading engine, production launch, support policy and billing decisions are outside this spec. The staging customer reading path has a separate runtime check because it loads the active release through its own Worker.

## 2. Approved approach

Use the existing admin Worker and D1. The browser drives bounded server steps. With the screen closed, processing pauses. The same actor can sign in, open the job and continue from the saved server checkpoint. During transfer the user may need to reselect the original file. After transfer and sealing, resuming requires only the existing job. The browser displays bytes sent, the validation or commit phase, an error with the affected field when available, and the link to the finished draft.

Keep incomplete bytes, checkpoints, diagnostics and candidate field digests private to the job. Only the normal reviewed release becomes visible to list, read, download and publish operations. Keep the existing raw JSON storage contract, 32 KiB BLOB layout, full-file SHA-256, revision, evidence and release states. The final transaction copies verified payload rows inside D1.

The defaults are one unfinished upload per actor, eight per environment and a 24-hour deadline from creation. The first implementation spike starts with 8 KiB transfer parts and a matching bounded work quantum. The final cap per call, diagnostic page size and work quantum are implementation limits chosen from staging measurements. The advertised total file cap stays at 2 MiB.

The original whole-file PUT remains part of the legacy contract during this rollout. The updated frontend uses the job API on Free. The rollout documentation must identify which API path has passed the Free gate. [Existing behavior](SPEC-003c-knowledge-admin-api.md) · [D53](../decisions/D53.md) · [D54](../decisions/D54.md)

## 3. API behavior

Paths below append to `/v1/admin/knowledge/uploads`. Final names and wire schemas belong in the admin OpenAPI before implementation.

| Operation | Contract |
|---|---|
| `POST /` | Start a job with the target release ID, declared byte length, SHA-256, and current revision or optional source according to the existing rules. A client idempotency key binds the request to the actor and this input. Identical retries return the same job. |
| `GET /` and `GET /{job}` | List the actor's jobs and read one job. Return status, deadline, accepted byte count, next part, checkpoint, bounded diagnostics and committed revision when present. |
| `PUT /{job}/parts/{index}` | Accept an authenticated raw byte slice at the next index. Verify its length against the declared file size and the server's part cap. Identical replay returns the saved progress during transfer and after sealing until commit or cancellation. A replay after commit returns the commit receipt, and a replay after cancellation returns a conflict. A replacement at an accepted index or a gap returns a conflict and the expected next index. |
| `POST /{job}/seal` | Require all bytes, freeze the part set and enter validation. A retry returns the existing state. |
| `POST /{job}/advance` | From the expected checkpoint, execute one bounded validation, preparation or commit step. Return progress, a terminal diagnostic or the committed release reference. A retry at a completed checkpoint returns current progress. |
| `DELETE /{job}` | Cancel an unfinished job with no change to a visible release. A committed job returns a conflict with the commit receipt. A replay of an accepted cancellation returns the cancelled state until expiry. Existing draft deletion rules apply once the release exists. |

All job routes use the existing envelope, role checks, CORS and `Cache-Control: no-store`. A missing, foreign or expired job returns the same `404`. Use the deployment's existing rate limits and define a bounded job admission rule. Authentication and role checks remain part of each measured request. The OpenAPI will document stale revision and source conflicts, replay, cancellation and validation failure. Provide a bounded readiness summary and paged issues for the new UI while keeping the existing full report contract. If the existing download path exceeds its budget, the new UI uses authenticated pages pinned to the committed revision and verifies the full SHA-256 before offering the file. A changed revision invalidates the partial download.

## 4. Behavioral requirements

- WHEN an authenticated admin or owner starts an upload THE SYSTEM SHALL bind the job to that actor, the environment, the file size, the expected digest and the intended release. It SHALL capture the replacement revision or the named source version needed for the final guard.
- IF the file exceeds the total cap, a part exceeds its cap, the next part has the wrong length, or the completed SHA-256 differs from the declaration THE SYSTEM SHALL reject the invalid input. It SHALL leave the visible release and its audit history unchanged.
- WHEN the last part has been accepted and sealed THE SYSTEM SHALL validate the stored bytes on the server in bounded steps. The validator SHALL preserve the acceptance rules and field diagnostics of SPEC-003a, including raw UTF-8 and JSON syntax, duplicate keys, unsupported shapes, invalid references and release ID equality. Field evidence SHALL use the existing field-digest algorithm. The implementation SHALL share validation rules with the complete-file verifier and prove parity before rollout.
- WHEN a UTF-8 sequence, JSON escape, token or row spans two work steps THE SYSTEM SHALL carry enough bounded state to continue validation. Each step SHALL limit bytes and parser or record operations. Persist versioned validation and hash progress with a monotonic checkpoint. Resume only from a server-written checkpoint. Detect changed or incompatible checkpoints and fail closed. Detect truncated and trailing input at end of file. Complete cross-record and forward-reference checks before entering the commit phase.
- WHEN a validated job is ready to commit THE SYSTEM SHALL execute a single guarded D1 transaction. It SHALL check job ownership, state, checkpoint, deadline and the intended release or source state, including digest and evidence generation when copying evidence. It SHALL create revision 1 or increment the current draft revision once, copy only qualifying evidence with its original provenance, persist the validated raw bytes and add one upload audit event. It SHALL store the result used for retry in that same transaction. The Worker SHALL perform the final copy without reading the whole release into memory or binding it again as a request parameter.
- IF two requests advance the same job, or a second job targets the same release revision THE SYSTEM SHALL apply at most one step or commit for the current checkpoint or revision. WHEN cancellation or expiry races a commit THE SYSTEM SHALL resolve it in the transaction. Report the winning outcome consistently.
- WHEN an actor is disabled or loses the required role THE SYSTEM SHALL reject further access and writes with the existing auth rules. WHEN an unfinished or failed job expires THE SYSTEM SHALL exclude it from access and clear its bytes and scratch state using bounded cleanup. Cleanup SHALL preserve committed release data and existing audit history. Keep a compact commit receipt through the job's original deadline to support retries. The actor must start a new job if the deadline elapses before completion.
- WHEN the admin reads readiness, confirms evidence or publishes a full release THE SYSTEM SHALL avoid a new unbounded decode or full-file validation in the request. Use server-validated field digests, readiness data and indexed state tied to release identity, digest and evidence generation. Confirmation and publication SHALL agree with the existing shared readiness check and role, revision and activation rules. Generate bounded verification data for legacy releases when needed. Invalidate or rebuild that data when the inputs change. Only the publication route moves the active release, and existing readings retain their pinned release.
- THE SYSTEM SHALL keep temporary bytes and validation state out of response bodies and logs except for authenticated download of a committed release and schema-only diagnostics. THE SYSTEM SHALL never trust browser-supplied validation results, evidence digests or actor identities.

## 5. Verification and release gates

| Scenario | Expected result |
|---|---|
| Valid synthetic Thai fixtures at 838,840 bytes and 2 MiB | New draft appears only after validation. SHA-256 and downloaded JSON match the original. The 2 MiB plus one byte fixture fails. Repeat with a maximally dense valid fixture so byte limits cannot hide a record-count or verification bottleneck. |
| Split Thai code point, escaped quote, nested object, long valid record, and malformed end of file | Matches the complete verifier on acceptance, diagnostic record and field. No draft for invalid input. Corpus includes unknown and duplicate fields and references defined after their use. |
| Lost response during create, part write, seal, advance or commit | Retry reconciles from server state. No double write, extra revision or duplicate upload audit event. |
| Browser reload, wrong reselected file, re-login, foreign actor, revoked account, and expiry | Same authorized actor resumes at the checkpoint. Mismatched reselected file and unauthorized requests make no progress. Cleanup removes abandoned bytes. |
| Replace a draft with both changed and unchanged evidence, or create from a source | Existing evidence behavior and provenance match SPEC-003c. A concurrent replacement, source change or state transition returns a conflict. |
| Inject failure between payload copy and audit; race commit against cancellation | No partial release, missing audit or second commit. Already valid released content remains readable. |
| Full release review and publication on staging | Readiness reports missing and unconfirmed fields, stored confirmations retain the staff actor, and the owner can activate only a fully ready release. Active guard conflicts leave the previous activation in place. |
| Free-plan staging gate across cold, warm, resumed and retry paths | Capture Worker CPU for every operation in the synthetic scenarios above, including auth checks, status, validation, cleanup, confirmation, readiness and final commit. Every measured operation must use at most 10 ms CPU, with zero CPU-limit failures. Record the largest observed CPU and D1 final write span. A success response alone is insufficient. If the supported file size or a required operation misses its budget, keep Gemini local and adjust the design before real data is transferred. |

Before releasing real Gemini content, verify the complete admin journey with synthetic releases. Then perform the authorized staging upload through the admin API and use `ai-draft-gemini-v0.3; owner-approved; reader review pending` for D59 confirmation. Verify the published release ID in the staging active pointer.

## 6. Design audit

- The design preserves role checks, provenance, whole-file validity, byte identity, legacy data, transactional audit and concurrency guards. The owner's selection of Free and approval of browser-driven processing, quota defaults and the job deadline are recorded in D60. Audit review resolved the replay outcome for committed and cancelled jobs. Performance feasibility remains a measured rollout gate.
- The SQLite spike exercised byte preservation and one transaction. The Free-plan feasibility of authentication, parser checkpoints, incremental readiness and final commit still requires an instrumented staging spike using synthetic inputs.
- Use two implementation plans. First, prove a bounded release upload and atomic commit. Second, bound readiness and confirmation and integrate the admin UI through publication. The staging launch gate applies to both. Keep customer runtime verification separate.
