---
id: SPEC-003b
title: "Customer Reading API and Question Intake"
status: COMPLETED
spectre_audit: PASSED
complexity: complex
created_at: "2026-12-10"
updated_at: "2026-12-12"
parent_spec: SPEC-003
sub_specs: []
---

# Specification: Customer Reading API and Question Intake

## 1. Intent & High-Level Overview

Customers can start a 3+1 reading from a typed question or a predefined suggestion, open three cards, request the fourth card and resume the same reading. Clef classifies the question. Engine A produces the reading from published, reader-confirmed release data. This slice of TODO-003 uses the verified [Engine A and knowledge release invariants](SPEC-003a-engine-a-knowledge-data.md). D51 records owner approval and the `complex` planning tier.

## 2. Research & Spikes (Linked)

- [Codex brief](../researches/2026-12-08-spec-003-codex-brief.md) and [Clef routing cost spike](../researches/2026-12-08-clef-routing-cost.md).
- [Workers AI data usage for SPEC-003b](../researches/2026-12-10-spec-003b-clef-data-usage.md).
- [Thai question router reference](../../../docs/reference/question-router/README.md) and [prior readings OpenAPI draft](../../../docs/api/client/readings.openapi.yaml). The draft predates typed questions and the latest selection and release decisions.

## 3. Key Decisions (Linked)

- [D36: Start SPEC-003b](../decisions/D36.md) and [D37: Confirmation and unavailable choices](../decisions/D37.md).
- [D38: Safety stops and Clef unavailability](../decisions/D38.md).
- [D39: Question privacy and reading retention](../decisions/D39.md).
- [D40: Guest entry and reading session authority](../decisions/D40.md).
- [D41: Clef budget, intake rate and wait limit](../decisions/D41.md).
- [D42: Classification recommendations and safety review](../decisions/D42.md).
- [D43: Confirmation before the first draw](../decisions/D43.md).
- [D44: Draw order, repeated requests and missing knowledge](../decisions/D44.md).
- [D45: Reading expiration, deletion and concurrent operations](../decisions/D45.md).
- [D46: Bearer credential and authorized confirmation replay](../decisions/D46.md).
- [D47: Reading options and accepted question inputs](../decisions/D47.md).
- [D48: Clef payload privacy and typed-question launch gate](../decisions/D48.md).
- [D49: Customer reading contract and response semantics](../decisions/D49.md).
- [D50: Safety policy operation and staged activation](../decisions/D50.md).
- [D51: SPEC-003b sign-off and complexity](../decisions/D51.md).
- [D19: Clef and manual classification](../decisions/D19.md) and [D20: Predefined question metadata](../decisions/D20.md).
- [D21: Baseline and fourth-card conclusion](../decisions/D21.md), [D22: Missing knowledge and question reframing](../decisions/D22.md), [D23: Pinned releases](../decisions/D23.md) and [D31: Answer delivery](../decisions/D31.md).
- [D24: Relationship selection](../decisions/D24.md), [D27: Release-specific relationship options](../decisions/D27.md), [D30: Supported question pairs](../decisions/D30.md), [D32: Service availability](../decisions/D32.md) and [D33: Versioned display names](../decisions/D33.md).
- [D12: Client error handling](../decisions/D12.md) and [D28: Atomic release switches](../decisions/D28.md).

## 4. Behavioral Requirements (EARS Syntax)

### Question intake and selection

- IF there is no active published release for a request to load options or start a new reading THE SYSTEM SHALL return “ระบบอ่านไพ่ยังไม่พร้อมให้บริการ” before calling Clef or drawing cards (D32).
- WHEN serving `GET /v1/reading-options` with an active release THE SYSTEM SHALL return its supported category and question type pairs, its relationship status keys and labels, and server-configured predefined suggestions eligible under those pairs (D30, D33, D47).
- THE SYSTEM SHALL require exactly one question source per submission, a predefined suggestion ID or typed question text. WHEN the source is a suggestion ID THE SYSTEM SHALL resolve its current text and metadata on the server (D20, D47).
- IF a typed question is empty after trimming leading and trailing whitespace or exceeds 300 Unicode code points after trimming THE SYSTEM SHALL request a correction before calling Clef, without truncating the question (D47, D49).
- WHEN a new typed or predefined question passes the intake prerequisites and the model budget permits a call THE SYSTEM SHALL submit it to Clef, subject to the deadline in D41 (D19, D32, D40, D41, D48, D50).
- WHEN classifying or confirming a predefined suggestion THE SYSTEM SHALL use the current server-configured category and type. Clef and customer selection shall not replace those values (D20, D37, D50).
- WHEN an eligible typed question receives Clef confidences of at least 0.85 for both values and the active release supports the pair THE SYSTEM SHALL prefill those values and require the customer to confirm or edit the category and question type before drawing (D37, D42).
- WHEN intake permits proceeding and a typed question lacks a qualifying recommendation THE SYSTEM SHALL offer manual category and question type selection before drawing (D19, D38, D42).
- IF the submitted suggestion was removed after the list was loaded THE SYSTEM SHALL request a new selection from the latest list before drawing. It shall preserve the distinction between a predefined suggestion and typed input (D37).
- IF the selected category and question type pair is unavailable in the current release THE SYSTEM SHALL show selectable pairs from that release and require a new selection before drawing. A customer using a predefined suggestion shall select an eligible suggestion to retain that source; a typed question can select a supported pair directly (D20, D30, D37, D47).
- WHEN a customer submits a direct A/B comparison THE SYSTEM SHALL ask the customer to reframe it as a request for guidance before drawing (D22).
- WHEN intake identifies multiple distinct questions in one typed submission THE SYSTEM SHALL ask the customer to choose or rewrite to one question before drawing (D47).
- IF a love question has no selected relationship status THE SYSTEM SHALL request a status from the active release before drawing. The option labels shall come from that release (D24, D27, D33).

### Safety outcomes

- WHEN a self-harm signal is detected THE SYSTEM SHALL stop before drawing and show a supportive message with verified support resources for Thailand. This outcome shall take precedence over other intake outcomes (D38).
- WHEN fixed rules or Clef flag a question as out of scope and the self-harm response does not apply THE SYSTEM SHALL stop before drawing and invite a new question within scope. The initial stops cover betting or lottery numbers, stock trading recommendations, medical diagnosis or treatment, legal advice and requests to curse someone (D38).
- IF Clef cannot provide a safety result THE SYSTEM SHALL pause typed questions before drawing. It shall allow only a current, server-identified predefined suggestion with prior safety approval for its exact text to proceed through the remaining intake checks (D19, D38).
- WHEN the safety result is equivocal THE SYSTEM SHALL stop before drawing (D42).
- WHEN a Clef response arrives within the D41 deadline THE SYSTEM SHALL validate the safety and classification fields independently against the expected types and approved values and bounds. WHEN a valid safety signal calls for a stop THE SYSTEM SHALL apply it, including in a partial response. IF usable safety data is incomplete and no valid signal requires a stop THE SYSTEM SHALL use the D38 unavailable-safety policy. WHEN safety permits proceeding and only classification is unusable THE SYSTEM SHALL offer manual classification for typed questions and use configured metadata for predefined suggestions (D20, D38, D41, D50).
- THE SYSTEM SHALL apply an owner-approved versioned configuration for safety criteria, support copy and resources, and the eligible predefined catalog with its reviewed text and configured classification. The configuration shall identify the subset of exact reviewed texts approved for fallback (D42, D48, D50).
- WHILE typed intake is awaiting verification THE SYSTEM SHALL support owner-authorized predefined-only activation after an active published release, approved safety rules and verified support resources are ready. It shall keep typed questions disabled until the D48 gate passes (D48, D50).
- THE SYSTEM SHALL enable typed questions for customers only after the owner reviews the Thai safety test set and criteria, verifies the Thai support message and resources, and the tests pass. Every case designated stop or equivocal shall prevent a draw. Ordinary cases shall be able to proceed when their other intake checks pass (D42, D48).
- WHEN the Clef model, instructions or safety criteria change THE SYSTEM SHALL require fresh verification for those inputs before enabling customer typed questions with the changed behavior (D48).
- THE SYSTEM SHALL recognize prior approval for fallback only from the owner and only for the current reviewed text. WHEN a predefined suggestion's text changes THE SYSTEM SHALL require fresh owner approval for fallback (D38, D42).
- WHILE an intake safety stop applies THE SYSTEM SHALL prevent any category or question type selection from clearing that stop (D38).

### Confirmation before the first draw

- WHEN screening permits a reading THE SYSTEM SHALL require customer confirmation of the effective category, question type and relationship status where applicable and an explicit request to draw the first three cards (D43).
- WHEN a customer edits only the selection and the unexpired screening result still applies to the same question THE SYSTEM SHALL reuse that result. WHEN the question text changes THE SYSTEM SHALL require a new submission through Turnstile and the applicable Clef path (D40, D43).
- WHEN ten minutes have elapsed since screening completed and the first draw has yet to start THE SYSTEM SHALL require a fresh screening submission before drawing (D43).
- IF the active release generation differs from the one presented for confirmation THE SYSTEM SHALL show the latest release's options and display names and require new confirmation before drawing. The refresh shall preserve the original screening deadline (D23, D28, D33, D43).
- IF the safety policy version or the predefined question text changes before the first draw THE SYSTEM SHALL invalidate the prior screening result and require fresh screening, even if the result is less than ten minutes old. A simultaneous release switch shall not allow reconfirmation under the stale screening result (D43, D50).
- WHEN committing a new reading THE SYSTEM SHALL guard the draw with the current activation generation, applicable safety policy, question validity and screening deadline. A stale confirmation shall produce no committed reading or disclosed cards under the stale inputs (D23, D28, D43, D44, D50).

### Reading continuity

- WHEN a reading starts THE SYSTEM SHALL bind it to its validated published release and use that release through expansion and subsequent reads (D23, D33).
- WHEN an eligible confirmation starts a reading THE SERVER SHALL use cryptographically secure randomness to draw three distinct cards from the 78-card deck and create one reading. WHEN the initiating browser repeats the same confirmation after a successful start THE SYSTEM SHALL return the existing reading and the original three cards (D44 and the Codex brief).
- WHEN the initiating browser replays a matching committed confirmation with valid session authority THE SYSTEM SHALL return the stored reading while it remains accessible, including after the screening result expires. IF an authorized replay alters the selections of an accessible reading's committed confirmation THE SYSTEM SHALL return `409` and preserve the reading (D43, D44, D45, D46).
- WHEN returning the first three cards THE SYSTEM SHALL deliver the Engine A baseline and reserve the overall conclusion for the fourth-card response (D21, D31).
- WHEN the customer first requests expansion of an eligible reading THE SERVER SHALL use cryptographically secure randomness to draw the fourth card from the 75 remaining cards, deliver the Engine A follow-up and keep any previously delivered baseline text intact. WHEN expansion requests repeat or overlap THE SYSTEM SHALL return the same committed fourth card and result (D21, D31, D44 and the Codex brief).
- WHEN saving the initial or expanded result THE SYSTEM SHALL commit the cards, output and associated trace as one operation. IF the operation fails before commit THE SYSTEM SHALL leave no partial new result accessible or reusable (D39, D44, D45).
- IF required knowledge is missing THE SYSTEM SHALL mark the unavailable part `needs_owner`, present “ข้อมูลสำหรับคำอ่านนี้ยังไม่พร้อม” for that part and keep the recorded cards and any baseline already delivered. WHILE the baseline is `needs_owner` THE SYSTEM SHALL prevent expansion of that reading (D22, D44).

### Privacy and retention

- THE SYSTEM SHALL use raw typed question text transiently for safety screening and classification. Project-owned persisted data, logs, traces and reading retrieval responses shall exclude the raw text (D39).
- WHEN sending a question to Clef THE SYSTEM SHALL use the direct Workers AI binding and send only the question, fixed instructions and decision schema and fields required to invoke the model. The payload shall exclude caller IP, session identifiers and credentials. The application shall exclude question-bearing payloads from logs and content caches (D48).
- WHEN recording a reading trace THE SYSTEM SHALL retain only the calculation data needed to explain the Engine A result. Access shall be limited to the system owner through the SPEC-003c boundary (D39).
- WHEN 30 days have elapsed since the start of a reading THE SYSTEM SHALL immediately end access and automatically delete its result and trace. IF expiration cleanup fails THE SYSTEM SHALL retry deletion while the reading remains inaccessible (D39, D45).
- WHEN a customer with authority over an unexpired reading session requests deletion THE SYSTEM SHALL delete its result and trace and then return `204` (D39, D45).
- IF a delete commits before a concurrent expansion THE SYSTEM SHALL prevent that expansion from committing. IF the expansion commits first THE SYSTEM SHALL remove its saved result together with the rest of the reading and its trace. WHILE a reading is deleted THE SYSTEM SHALL prevent replay of its original requests from recreating it (D44, D45).

### Guest access and reading authority

- WHEN a guest submits a new question THE SYSTEM SHALL permit entry without a customer account and require successful server-side Turnstile verification before calling Clef or drawing cards (D40).
- WHEN a customer retrieves a reading, requests its fourth card or requests deletion THE SYSTEM SHALL require proof of session authority using a secret credential separate from the reading ID (D39, D40).
- THE CUSTOMER API SHALL receive the credential through the `Authorization: Bearer` header for confirmation and authorized reading operations (D46).
- THE SYSTEM SHALL treat the credential as a secret. It shall use secure randomness to issue it, protect its stored verifier, and exclude it from URLs, logs and traces. The client API shall apply the configured origin policy to authorized requests (D39, D40, D46 and the backend security guardrails).
- IF the reading ID is unknown, authority is missing or invalid, or the reading is expired or deleted THE SYSTEM SHALL return the same `404` and public message on retrieval, expansion and deletion (D40, D45).
- WHEN the initiating browser presents the valid session credential for one of those three operations THE SYSTEM SHALL authorize it without requiring another Turnstile challenge, subject to the reading's state and lifetime (D39, D40).
- WHEN offering a pre-draw confirmation THE SYSTEM SHALL provide its session credential to the initiating browser before the first draw, for use in the draw request and later authorized operations (D40, D46).

### Intake and model usage

- THE SYSTEM SHALL limit Clef usage for this feature to 8,000 Neurons in each daily window starting at 00:00 UTC (D41).
- WHEN admitting a Clef call THE SYSTEM SHALL account for calls already admitted within the current daily window, including concurrent calls. IF the available budget cannot be established or cannot cover the call THE SYSTEM SHALL use the unavailable-safety policy before dispatch (D38, D41).
- IF the feature budget cannot admit another Clef call or the provider stops accepting requests THE SYSTEM SHALL apply the D38 policy for an unavailable safety result (D41).
- THE SYSTEM SHALL admit at most 15 new question submissions per IP in a ten-minute window. The new-question limit shall exclude retrieval and fourth-card requests (D41).
- WHEN dispatching a Clef call THE SYSTEM SHALL wait up to two seconds for the result and make at most one call in the routing attempt. If no usable safety result arrives within the deadline, the system shall apply D38 (D41).

### Customer HTTP contract

| Route | Operation |
| --- | --- |
| `GET /v1/reading-options` | Load active-release options and eligible suggestions. |
| `POST /v1/readings/intake` | Screen a question and return the next action. |
| `POST /v1/readings` | Confirm the choices and create or replay the baseline reading. |
| `GET /v1/readings/{id}` | Retrieve the authorized reading. |
| `POST /v1/readings/{id}/expansion` | Commit or retrieve its fourth-card result. |
| `DELETE /v1/readings/{id}` | Delete the authorized reading. |

- WHEN intake produces a processed business outcome THE SYSTEM SHALL return `200` and identify whether the client can proceed, must select again, must revise the question, or must stop (D49).
- WHEN the first draw commits THE SYSTEM SHALL return `201` with the created reading. WHEN a matching, authorized replay returns an accessible saved reading THE SYSTEM SHALL return `200` (D44, D46, D49).
- THE SYSTEM SHALL deliver customer reading copy as plain Thai text and set `Cache-Control: no-store` on all responses from the six customer reading endpoints. Access to traces remains governed by D39 (D49).
- THE SYSTEM SHALL use the shared client error envelope and D12 routing semantics for unknown routes and unsupported methods. The implementation shall update the shared client OpenAPI contract to v0.3.0 as described in the Codex brief (D12, D49).

## 5. Acceptance Criteria

- [ ] GIVEN Clef returns a usable category and type for a typed question WHEN the customer has yet to confirm or edit that selection THEN the recommendations are displayed and zero cards are drawn.
- [ ] GIVEN an eligible typed question has a supported Clef pair WHEN both confidences are exactly 0.85 THEN the values are prefilled pending confirmation. WHEN either value is below 0.85 THEN the system offers manual selection without prefilling.
- [ ] GIVEN a predefined suggestion was removed after the page loaded WHEN the customer submits its old selection THEN the system prompts for a fresh selection from the current list and zero cards are drawn.
- [ ] GIVEN the requested pair is absent from the current release WHEN the system presents replacement options THEN every offered pair is supported by that release and zero cards are drawn until the customer selects again.
- [ ] GIVEN a current predefined suggestion and a conflicting Clef classification WHEN classification resolves THEN the system uses the configured category and type and still applies the safety decision.
- [ ] GIVEN a predefined suggestion's configured pair becomes unavailable WHEN a customer tries to confirm it with a different pair THEN the system requests a current eligible selection and no cards are drawn for the relabeled suggestion.
- [ ] GIVEN no published active release WHEN the customer requests a reading THEN the system returns the D32 message with zero Clef calls and zero card draws.
- [ ] GIVEN an active release and configured suggestions WHEN a customer loads reading options THEN the release provides the supported pairs and relationship labels, and every returned suggestion has a pair supported by that release.
- [ ] GIVEN an intake submission carries both a suggestion ID and typed text WHEN it is validated THEN the customer is asked to choose one source and no Clef call or draw occurs.
- [ ] GIVEN a typed question is empty after trimming or exceeds the 300-character limit WHEN it is submitted THEN the customer is asked to correct the input and no Clef call occurs.
- [ ] GIVEN intake identifies several distinct questions in a submission WHEN it returns an outcome THEN the outcome requests one question and zero cards have been drawn.
- [ ] GIVEN nonempty typed input at exactly 300 Unicode code points after trimming WHEN it is validated THEN the length check permits it. GIVEN 301 code points WHEN it is validated THEN the system requests a correction and invokes Clef zero times.
- [ ] GIVEN a direct A/B request WHEN intake identifies it THEN it requires a guidance question from the customer before any draw.
- [ ] GIVEN a love question without a selected status WHEN intake reaches relationship selection THEN the active release supplies the allowed keys and labels and zero cards are drawn.
- [ ] GIVEN a question has both a detected self-harm signal and an out-of-scope signal WHEN intake evaluates it THEN the system shows the verified support response and draws zero cards.
- [ ] GIVEN only one of the fixed rules and Clef flags an out-of-scope question WHEN intake evaluates it THEN the system invites a new question and draws zero cards, including after a classification change.
- [ ] GIVEN Clef is unavailable WHEN a customer submits typed text or a predefined suggestion without approval for its current text THEN zero cards are drawn. WHEN the customer submits a current predefined suggestion approved for its exact text and the remaining intake checks pass THEN the reading can start.
- [ ] GIVEN a usable safety result permits a reading and the classification is uncertain WHEN the customer chooses a supported category and question type THEN manual selection can complete the classification without discarding the safety result.
- [ ] GIVEN an equivocal safety result WHEN the customer confirms or changes their classification THEN the safety stop still prevents any draw.
- [ ] GIVEN a partial Clef result WHEN any usable safety field signals a stop THEN the stop is applied despite missing fields. WHEN safety alone is incomplete without a valid stop THEN the unavailable-safety fallback applies. WHEN only classification is unusable and safety permits proceeding THEN manual or server-configured classification is available according to the question source.
- [ ] GIVEN Thai safety verification has yet to cover the required clear, equivocal and ordinary cases WHEN rollout requests customer typed intake THEN the launch gate keeps it disabled.
- [ ] GIVEN a proposed typed-question rollout WHEN its owner-reviewed test set, criteria and verified Thai support resources are complete THEN the launch gate permits activation only if every designated stop or equivocal case blocks drawing and each ordinary case can proceed when other checks pass. Changing the model, instructions or safety criteria requires a new passing verification.
- [ ] GIVEN a typed question request with caller IP, session metadata and credentials WHEN the adapter sends the Clef request THEN only the question and fixed model instructions and schema reach the model, and question-bearing payloads are absent from application logs and caches.
- [ ] GIVEN Clef is unavailable and an owner-approved suggestion's text has since changed WHEN it is submitted THEN its prior approval cannot enable a draw. A fresh owner approval for the current text restores eligibility for the fallback.
- [ ] GIVEN an active release, a valid approved safety configuration and verified help resources WHEN a predefined-only rollout is chosen before typed verification passes THEN an approved predefined suggestion remains eligible and a typed question cannot draw. A suggestion approved for normal intake requires separate fallback approval to proceed during Clef unavailability.
- [ ] GIVEN the active release exists but approved safety rules or verified help resources are unavailable WHEN an operator requests predefined-only activation THEN the activation remains unavailable and a customer cannot draw.
- [ ] GIVEN a cleared question WHEN the customer changes only an eligible selection while the screening result remains valid THEN confirmation can reuse the result without another Clef call. WHEN the customer changes the question text THEN a new submission requires Turnstile and applicable Clef processing.
- [ ] GIVEN screening completed ten minutes ago and no draw has begun WHEN the customer tries to open the first three cards THEN the system requires fresh screening and draws zero cards.
- [ ] GIVEN the customer reviewed options for the active release WHEN publish or rollback changes the active generation before the first draw THEN the system presents the latest options and requires confirmation again, even if their labels match. The previous confirmation draws zero cards and keeps its original screening deadline.
- [ ] GIVEN an unconsumed screening result is less than ten minutes old WHEN its safety policy version or current predefined text changes before confirmation THEN fresh screening is required and zero cards are drawn under the stale result.
- [ ] GIVEN screening is awaiting confirmation WHEN both safety policy and release generation change before the first draw commits THEN the request requires fresh screening and does not commit a reading against the stale inputs.
- [ ] GIVEN a baseline pinned to release A and an active switch to release B WHEN the existing reading is expanded or read again THEN it continues to use A's values and names and preserves the original baseline.
- [ ] GIVEN a baseline pinned to A and a relationship option added only to the live master data WHEN A is active THEN the options API omits the new option. WHEN B containing the new option and its approved label becomes active THEN options and new readings use B while the existing reading expands with its selected status and A's text.
- [ ] GIVEN a reading is pinned to B and the live master data no longer has a stable key used by published A WHEN the owner rolls back to A THEN new reading options and draws use A's stored values and names, and the reading pinned to B still uses B.
- [ ] GIVEN a valid baseline WHEN it is returned THEN it has three card readings and no overall conclusion. WHEN the fourth card is opened THEN the follow-up contains the Engine A conclusion.
- [ ] GIVEN a screened and confirmed question WHEN the initiating browser sends simultaneous starts or retries a committed start after a lost response THEN the authorized requests converge on one reading and the same three distinct cards.
- [ ] GIVEN a committed and accessible reading and its valid credential WHEN the initial response was lost and the screening lifetime has since ended THEN a matching replay returns the existing reading and cards. A confirmation with no prior committed reading still requires fresh screening at that boundary.
- [ ] GIVEN a valid start or expansion fails while persisting its result WHEN the request retries THEN the failed operation has left no partial new cards, answer or trace, and the retry can produce one complete outcome.
- [ ] GIVEN an accessible reading and valid bearer authority WHEN a replay changes the selected category, question type or relationship status of the committed confirmation THEN the API returns `409`, the original reading remains retrievable and no new reading is created.
- [ ] GIVEN a completed baseline with three distinct cards WHEN expansion has yet to be requested THEN there is no recorded fourth card. WHEN the customer submits authorized overlapping or repeated expansion requests THEN all successful responses use the same fourth card from the remaining 75 and the same saved result.
- [ ] GIVEN the baseline is `needs_owner` WHEN expansion is requested THEN no fourth card is drawn and the three recorded cards are kept.
- [ ] GIVEN an existing baseline and missing knowledge for the fourth-card result WHEN expansion completes with `needs_owner` THEN the original baseline and recorded cards are preserved and the unavailable portion shows the D22 message. Retrying returns the same saved outcome.
- [ ] GIVEN a typed question containing a distinctive test marker WHEN intake completes and the customer retrieves the result THEN the result is available and the marker is absent from persisted data, logs, the trace and the retrieval response.
- [ ] GIVEN a stored trace WHEN the customer retrieves the result THEN calculation details remain outside the customer response. Owner-only trace access is verified at the 003c endpoint boundary.
- [ ] GIVEN a reading reaches its 30-day deadline WHEN a customer requests it THEN it is inaccessible immediately. The cleanup deletes its result and trace, or retries on failure with access still closed.
- [ ] GIVEN an unexpired reading WHEN a customer with session authority requests early deletion THEN its result and trace are removed. A request without session authority leaves both intact.
- [ ] GIVEN a reading that can be deleted WHEN its authorized deletion completes THEN the response is `204`. WHEN an unknown ID, invalid authority, an expired reading or a previously deleted reading is used on any of the reading operations THEN the response uses the same `404` and public message.
- [ ] GIVEN concurrent authorized expansion and deletion WHEN deletion commits first THEN expansion cannot commit. WHEN expansion commits first THEN deletion removes both stages and the trace. After deletion a replay of the original confirmation or expansion cannot restore the reading.
- [ ] GIVEN a guest with no account and valid Turnstile verification WHEN they submit a new question THEN intake can proceed to the remaining checks.
- [ ] GIVEN missing or invalid Turnstile proof WHEN a customer submits a new question THEN zero Clef calls and zero card draws occur.
- [ ] GIVEN a valid reading ID and a missing or incorrect session credential WHEN a request tries to retrieve, expand or delete the reading THEN it discloses no reading content and leaves the reading unchanged.
- [ ] GIVEN an eligible reading and its valid session credential WHEN the initiating browser retrieves, expands or deletes it without a fresh Turnstile challenge THEN the authorized operation can proceed.
- [ ] GIVEN the current daily budget cannot admit another Clef call WHEN a customer submits a question THEN zero Clef calls are made and the D38 outcome applies. The next daily budget window begins at 00:00 UTC.
- [ ] GIVEN 15 admitted new questions from one IP within a ten-minute window WHEN a sixteenth is submitted within that window THEN it is rate limited before Clef or any draw. Reading retrieval and fourth-card requests do not consume that limit.
- [ ] GIVEN a remaining model budget insufficient for two concurrent calls WHEN both requests are evaluated for admission THEN their combined accounted usage cannot exceed the daily limit. A request whose budget cannot be established invokes Clef zero times.
- [ ] GIVEN Clef fails or delivers its first usable safety result after the two-second deadline WHEN intake handles the attempt THEN the D38 outcome applies with one Clef invocation and no automatic retry.
- [ ] GIVEN a processed screening outcome WHEN the client checks the intake response THEN the status is `200` and the next action is usable without inferring it from a message. GIVEN a newly committed start and its matching replay WHEN the client checks both responses THEN the statuses are `201` and `200` and both identify the same reading.
- [ ] GIVEN any of the six customer reading endpoints WHEN a success or error response is sent THEN it uses `Cache-Control: no-store`. Customer reading copy is plain Thai text and the customer API exposes no trace.
- [ ] GIVEN the reading endpoints have been added WHEN a client uses an unsupported method on a known path or requests an unknown path THEN the existing client router contract produces the respective `405` with `Allow` or `404` with the shared error envelope. Existing public master-data cache behavior still follows its approved contract.

## 6. Scope Boundaries

- **Customer scope** — Intake and safety, customer access, baseline and fourth-card operations, session retrieval, release pinning, customer-side persistence and trace recording, and the client API contract.
- **Related scope** — Core calculation and release invariants are in 003a. Knowledge administration, publication operations and admin trace access belong to 003c. Frontend implementation, customer accounts, payments, Engine B and an evaluation service remain deferred. See [TODO-003](../../TODO.md#todo-003-31-reading-engine-sessions-knowledge-releases--eval).
- **Client handoff** — An inline Cloudflare processing notice is optional. If shown, it explains the screening and classification purpose. The flow requires no per-submission acknowledgment (D48).
- **Launch evidence** — The actual safety thresholds, reviewed Thai cases, owner-approved suggestion catalog and verified Thai support copy and resources go through the D48 and D50 gates. An approved specification or an approved implementation does not by itself enable customer traffic or authorize live model calls.
- **Planning details** — Storage format and transaction mechanism, quota accounting and limiter representation, credential verifier format, precise OpenAPI schema and cleanup scheduling belong to planning within the behavioral limits above. The local suite uses synthetic inputs and substitutes for Clef and Turnstile. Live inference requires separate owner authorization.

## 7. Spectre Auditor Review & Sign-Off Checklist

- **Auditor** — Spectre
- **Spectre Audit Verdict** — PASSED
- [x] **Decision traceability** — D36–D50 and the inherited engine and client decisions cover the behavioral scope. The prior HTTP contract and model reference are research inputs. §6 assigns the remaining implementation details and the separate launch evidence.
- [x] **Failure modes and concurrency** — §4 and §5 resolve partial Clef results, unsafe and unavailable outcomes, two expiry boundaries, simultaneous policy and release changes, committed replay, failed persistence, deletion versus expansion and concurrent budget admission.
- [x] **EARS behavioral syntax** — 59 requirements across intake, safety, confirmation, reading, authority, privacy, model usage and the HTTP contract. The API surface contains six operations.
- [x] **Acceptance testability** — 59 distinct GIVEN-WHEN-THEN scenarios specify observable API outcomes, no-draw conditions, persisted state, call counts and launch checks. Execution evidence belongs to implementation verification.
- [x] **Scope and deferred work** — The customer lifecycle stays in 003b with the verified 003a release invariants. Owner trace access and operational knowledge publication stay in 003c. TODO-003 tracks evaluation and manual resolution.
- [x] **Security and OWASP pre-check** — Authorize each read and mutation, protect bearer credentials, minimize the provider payload, bind confirmation to current reviewed inputs, control state commits, enforce quotas, and keep responses, traces and logs within their privacy boundaries. Review concrete code, dependencies and Worker behavior during verification.
- **Auditor Sign-Off** — Spectre (PASSED on 2026-12-11).
- **Confirmed complexity** — `complex`. The customer Worker combines safety-gated provider calls, quota admission, persistent authorization and replay, and race-sensitive release and reading transitions (D51).
- **Human Sign-Off** — Owner (APPROVED on 2026-12-11, D51).

## 8. Implementation verification

Local re-verification passed on 2026-12-12 after p5 remediation. The report records closure of all four findings and the separate prerequisites for staging and customer activation. All five executed plans are archived. [Re-verification report](../plan-records/SPEC-003b/SPEC-003b-REVERIFICATION-REPORT.md)
