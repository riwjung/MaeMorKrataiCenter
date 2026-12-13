---
id: SPEC-003a
title: "Engine A Core and Knowledge Data"
status: COMPLETED
spectre_audit: PASSED
complexity: complex
created_at: "2026-12-08"
updated_at: "2026-12-10"
parent_spec: SPEC-003
sub_specs: []
---

# Specification: Engine A Core and Knowledge Data

## 1. Intent & High-Level Overview
Provide the later customer and admin APIs with a deterministic reading engine and versioned knowledge data. D17 selects this slice first from TODO-003. The owner approved this slice and its complex planning tier in D35.

## 2. Research & Spikes (Linked)
- [Codex brief](../researches/2026-12-08-spec-003-codex-brief.md)
- [Rules v0.2](../../../docs/context/09-reading-rules-v0.md)
- [Data-model proposal](../../../docs/context/10-reading-master-data.md)
- [Phase 2 plan](../../../docs/context/11-phase-2-plan.md)
- [Reference Engine A and vector contract](../../../docs/reference/engine-a/README.md)
- Draft integration inputs: [reading API](../../../docs/api/client/readings.openapi.yaml), [knowledge admin API](../../../docs/api/admin/knowledge.openapi.yaml). These drafts contain unresolved differences and are not approved requirements.

## 3. Key Decisions (Linked)
- [D17: Start with Engine A and knowledge data](../decisions/D17.md).
- [D18: Provisional B weights, generic configuration and reference bounds](../decisions/D18.md).
- [D19: Clef routing and fallback](../decisions/D19.md) belongs to 003b; it does not add network calls to this engine.
- [D20: Predefined question classification precedence](../decisions/D20.md) is a 003b integration decision; the core receives the resolved category/type.
- [D21: Baseline, expansion roles and text-based polarity](../decisions/D21.md).
- [D22: Missing data, advice conclusions and choice reframing](../decisions/D22.md).
- [D23: Complete releases, owner publication and pinned readings](../decisions/D23.md).
- [D24: Categories, love-status texts and whole-row overrides](../decisions/D24.md).
- [D25: Review lock and reader confirmation](../decisions/D25.md).
- [D26: Reader text required for publication](../decisions/D26.md).
- [D27: Relationship status coverage by release](../decisions/D27.md).
- [D28: Atomic release changes and stale owner requests](../decisions/D28.md).
- [D29: Local release import validation and identity](../decisions/D29.md).
- [D30: Launch question coverage by release](../decisions/D30.md).
- [D31: Answer assembly, verdict wording and advice targets](../decisions/D31.md).
- [D32: Local draft preview and first-release availability](../decisions/D32.md).
- [D33: Display names follow the release](../decisions/D33.md).
- [D34: Confirmation follows the reviewed content](../decisions/D34.md).
- [D35: SPEC-003a sign-off and complexity](../decisions/D35.md).

## 4. Behavioral Requirements (EARS Syntax)
### Core and integration boundary (D17)

- THE SPEC-003a DELIVERY SHALL include a pure Rust engine with host and wasm32 build support, shared D1 knowledge migration 0003, and a local loader and preview harness.
- THE ENGINE SHALL evaluate the provided card positions and resolved category, intent and applicable status using a single supplied release. Identical inputs SHALL produce the same result. The core SHALL operate without the Worker runtime, network calls or persistent state.
- THE RELEASE STORE SHALL keep the numerical rules, card and status metadata, enabled contexts, scores, whole-row overrides, templates, verdict texts and confirmation evidence tied to their applicable release. A published release SHALL be self-contained for Engine A evaluation.
- THE ENGINE SHALL use the release's declared category and intent pairs to validate the resolved context. Customer routing and recovery from unsupported input belong to 003b.

### Confirmed session constraints
- THE SYSTEM SHALL use rules for Engine A reading computation rather than model-generated readings (prior owner scope recorded in the brief).
- THE SPECIFICATION PROCESS SHALL keep backend implementation blocked until the spec is APPROVED and spectre_audit is PASSED (owner instruction).
- THE DEVELOPMENT WORKFLOW SHALL NOT copy any content from the external knowledge-prep directory into the repository (owner instruction).

### Confirmed computation choices (D18)
- THE SYSTEM SHALL use one generic numerical weight and ladder configuration per release for v1.
- THE INITIAL PROVISIONAL RELEASE CONFIGURATION SHALL use B weights: past/present/future/expansion = 10/20/30/40 percent and turn_after past/present/future = 20/30/50 percent.
- THE SYSTEM SHALL read weights and bounds from release data and compute exact totals without rounding before ladder comparisons.
- WHEN using the initial reference bounds THE SYSTEM SHALL select level 1 below 4, level 2 from 4 inclusive to 5.5 exclusive, level 3 from 5.5 through 7 inclusive, and level 4 above 7 before applying role adjustments.
- THE SYSTEM SHALL require reader confirmation and owner publication under D23 for any release using provisional configuration.

### Confirmed reading flow and role semantics (D21)
- WHEN producing a three-card baseline THE SYSTEM SHALL return the past, present and future readings without an overall conclusion and without using expansion-card information.
- WHEN producing the four-card follow-up THE SYSTEM SHALL preserve the baseline text already shown and provide the overall conclusion appropriate to the answer mode.
- WHEN the future and expansion scores lie strictly on opposite sides of 5 THE SYSTEM SHALL select turn_after before testing score differences.
- WHEN no strict crossing occurs THE SYSTEM SHALL select amplify for expansion-minus-future >= 2, cap for expansion-minus-future <= -2, and confirm otherwise; a score equal to 5 SHALL NOT constitute a crossing.
- WHEN calculating a verdict with turn_after THE SYSTEM SHALL select the level from the first-three weighted total using the release turn weights (initial B: 20/30/50) and describe the expansion's turn separately.
- WHEN calculating a verdict with another role THE SYSTEM SHALL select the level from the four-card weighted total, add one level for amplify capped at level 4, and apply no level shift for cap or confirm.
- WHEN the effective expansion row contains advice THE SYSTEM SHALL carry that advice independently of its expansion role.
- THE SYSTEM SHALL preserve higher-is-better score direction for negative intents and select intent-specific answer text without a second inversion of scores or ladder levels.

### Confirmed missing-data and advice behavior (D22)
- IF knowledge required for the requested answer is missing THE SYSTEM SHALL return needs_owner with missing-input diagnostics and SHALL NOT invent answer content or redraw cards.
- IF a follow-up cannot be answered due to missing required knowledge THE SYSTEM SHALL preserve the baseline already shown and mark the unavailable portion with the customer message "ข้อมูลสำหรับคำอ่านนี้ยังไม่พร้อม" without promising a human response.
- WHEN producing an advice-mode conclusion THE SYSTEM SHALL provide a concrete action from reader knowledge without displaying a numerical level or a yes/no verdict.
- WHEN an advice template omits an expansion target THE SYSTEM SHALL target the future card; WHEN it specifies a valid alternate position THE SYSTEM SHALL target that position.
- WHEN a customer submits a direct A/B comparison THE INTAKE SYSTEM SHALL request a customer reframing into a guidance question before drawing any cards (003b integration boundary).
- THE V1 SYSTEM SHALL NOT claim to decide between A and B using the generic advice flow.

### Confirmed release policy (D23)
- WHILE a release is a draft THE ADMIN SYSTEM SHALL permit admin and owner to edit it and submit it for review.
- WHEN publication or rollback is requested THE ADMIN SYSTEM SHALL require the owner role.
- IF any of the 312 base score rows (78 cards across four categories), required rules or required texts for an enabled question type is missing or lacks reader confirmation THE SYSTEM SHALL reject publication.
- WHILE a release has been published THE SYSTEM SHALL prohibit changes to its knowledge contents; revisions SHALL use a new draft copied from a release.
- THE SYSTEM SHALL select one active published release for new readings; WHEN a reading starts THE SYSTEM SHALL bind it to that release through its fourth-card follow-up.
- WHEN owner activates another approved release or rolls back to a previously approved published release THE SYSTEM SHALL use it for new readings without changing existing readings or their answers.
- Local development fixtures SHALL NOT constitute reader confirmation or satisfy the publication gate by virtue of being loaded.

### Confirmed knowledge structure (D24)
- THE V1 SYSTEM SHALL use the category keys love, work, money and life.
- WHEN selecting love reading text THE SYSTEM SHALL use the customer's selected relationship-status variant while sharing the numerical love score across statuses.
- IF a love reading has no selected relationship status THE INTAKE SYSTEM SHALL request that selection before drawing cards (003b boundary).
- WHEN an applicable card/category/intent override exists THE SYSTEM SHALL select that entire row, including its score and texts, without inheriting individual fields from the base row.
- WHEN no applicable override exists THE SYSTEM SHALL select the base card/category row.
- IF required content is absent from the selected override THE SYSTEM SHALL apply D22 needs_owner behavior rather than borrowing content from the base row.
- WHEN checking publication readiness THE SYSTEM SHALL include all required love-status text variants for the enabled contexts in addition to the 312 base scores.

### Confirmed review and confirmation rules (D25)

- WHEN an admin or owner submits a draft for review THE ADMIN SYSTEM SHALL enter in_review and lock knowledge edits.
- WHILE a release is in_review THE ADMIN SYSTEM SHALL reject knowledge edits until an admin or owner reopens it as a draft.
- WHEN an admin or owner records the reader's confirmation THE ADMIN SYSTEM SHALL record the staff actor, time and short review reference against the confirmed content. Confirmation records SHALL exclude private answers and source audio.
- WHEN confirmed knowledge changes THE SYSTEM SHALL require fresh reader confirmation for the changed item, including changes to scores, texts or shared rules.
- WHEN an unchanged item is copied into a new draft THE SYSTEM SHALL permit its original confirmation evidence to be retained. The new release SHALL go through review and owner publication under D23.

### Confirmed content requirements (D26)

- THE SYSTEM SHALL require a keyword and meaning for each effective card entry, and reader-provided action text wherever advice mode is enabled, selecting love texts by relationship status under D24.
- THE SYSTEM SHALL use shared templates for the past, present, future and expansion roles.
- WHEN validating a release THE SYSTEM SHALL require reader-confirmed verdict text for levels 1 through 4 for each enabled verdict intent.
- IF an optional condition or person trait is absent THE SYSTEM SHALL omit that phrase.
- WHEN rendering a turn_after explanation THE SYSTEM SHALL use the fourth card's condition if supplied. The baseline keeps the future card's own wording under D21.

### Relationship status coverage (D27)

- THE FIRST RELEASE SHALL support `single`, `crush`, `talking`, `complicated`, `partnered`, `ex_partner`.
- IF any of those six statuses or its required reader-confirmed texts is missing THE SYSTEM SHALL reject first-release publication.
- WHEN offering love statuses for a new reading THE SYSTEM SHALL use the active release’s supported keys.
- WHEN expanding an existing reading THE SYSTEM SHALL use the previously selected status and the texts in its pinned release.

### Publication and rollback (D28)

- WHEN an owner publishes or rolls back THE SYSTEM SHALL switch the full active release atomically for new readings.
- IF a requested change fails before activation THE SYSTEM SHALL continue serving the previously active release.
- IF the active release has changed since the owner reviewed it THE SYSTEM SHALL reject the stale publish or rollback, report the current active release, and require owner review before a fresh submission.

### Local release import (D29)

- WHEN importing a release THE LOADER SHALL read the JSON from its local path and validate the entire file before writing to the local test database.
- IF the file contains invalid data THE LOADER SHALL identify the invalid input and reject the entire import.
- IF the release ID and data match an existing import THE LOADER SHALL report that the release is already loaded without creating a duplicate.
- IF the release ID exists with different data THE LOADER SHALL reject the import and require a new release ID.

### Launch question coverage (D30)

- THE SYSTEM SHALL record supported category and intent pairs in release data.
- THE FIRST RELEASE SHALL support direction and clarify in love, work, money and life. It SHALL support commitment, breakup, reconcile, contact and feelings as verdict intents in love, and outcome as a verdict intent in work, money and life.
- WHEN checking publication readiness THE SYSTEM SHALL validate the required rules and text for all enabled contexts under D23, D26 and D27.

### Answer assembly (D31)

- WHEN producing a reading THE ENGINE SHALL assemble the display text from the release templates and applicable reader-approved content. The reading API SHALL deliver the assembled text.
- WHEN rendering an outcome verdict THE ENGINE SHALL select the conclusion using the category and level. The first release SHALL contain four reader-approved outcome conclusions each for work, money and life.
- WHEN rendering advice expansion THE ENGINE SHALL target one baseline position. It SHALL use future by default and SHALL use past or present when specified by the template.

### Local preview and availability (D32)

- WHEN a release JSON passes structural and value validation THE LOCAL LOADER SHALL allow draft import even if publication content is incomplete.
- WHEN previewing a draft THE LOCAL TEST HARNESS SHALL use the explicitly selected release ID. IF required knowledge for the reading is missing THE HARNESS SHALL show the D22 unavailable-answer message.
- IF no published release is active THE CUSTOMER INTAKE SYSTEM SHALL show "ระบบอ่านไพ่ยังไม่พร้อมให้บริการ" before invoking Clef or drawing cards (003b boundary).

### Release display metadata (D33)

- THE SYSTEM SHALL store card display names and supported relationship-status labels by stable key in each release.
- WHEN rendering a reading THE ENGINE SHALL resolve display names from the pinned release. WHEN offering 3+1 relationship options THE INTAKE SYSTEM SHALL resolve labels from the active release (003b boundary).
- WHEN master data is renamed or deleted under SPEC-002b's rules THE SYSTEM SHALL preserve the card identities, names and status labels needed by published releases, including releases that can be rolled back to.

### Confirmation and reviewed revisions (D34)

- WHEN shared weights or bounds change THE SYSTEM SHALL require fresh reader confirmation for the changed rules and SHALL permit identical scores and text to retain their original confirmation evidence.
- IF the draft content has changed since the staff member's reviewed view THE ADMIN SYSTEM SHALL reject the confirmation, return the latest revision for review and record no confirmation for the stale request.
- WHEN saving confirmation THE SYSTEM SHALL check and record the matching reviewed revision as a single operation.
- WHEN publishing THE SYSTEM SHALL require the locked, complete and confirmed revision that the owner reviewed. THE SYSTEM SHALL validate and activate that same revision atomically. IF the draft changes before activation THE SYSTEM SHALL reject publication.

### Validation and parity

The checks below apply established requirements to the core and local loader. Transport responses and storage field layout belong to the relevant API specifications and implementation plan.

- IF a supplied card score is outside the integer range 1 to 10, or a supplied reading rule has invalid positions, weights or bounds, THE LOADER SHALL reject the file before writing to the test database (D18/D21/D29 and rule 09).
- THE SYSTEM SHALL validate each supplied weight set against its three or four positions with non-negative exact weights summing to one. THE SYSTEM SHALL validate the three ordered exact bounds against the four-level partition under D18. A complete release requires both valid weight sets and the bounds.
- IF a release file contains duplicate identifiers or a supplied reference is invalid for its release THE LOADER SHALL identify the invalid entry. Absent content that can be completed in a draft is handled under D32.
- THE ENGINE SHALL treat templates and row text as plain data and substitute only the defined fields card name, keyword, meaning, condition, person trait, advice and verdict text. IF a supplied template contains an undefined field THE LOADER SHALL reject it. IF an optional field is absent THE ENGINE SHALL omit the corresponding phrase.
- WHEN required data is missing THE ENGINE SHALL return missing-input diagnostics keyed by release record and field. THE ENGINE SHALL exclude private source material from these diagnostics.
- IF a validated local import fails during storage THE LOADER SHALL roll back the entire import. A local test import SHALL never set the public active release.
- WHEN comparing full-spread engine outcomes in the parity suite THE SUITE SHALL verify every declared reference vector. WHEN returning the reference trace total THE ENGINE SHALL round that value to two decimals, half up. Level comparisons SHALL use the exact total.
- THE ENGINE SHALL provide the release ID and the applicable score and effective row keys, weights, role, total and level for tracing under rule 09. Trace persistence, administrator access and delivery belong to 003b and 003c.

### Reconciliation with upstream references

| Reference | Resolution for this spec |
| --- | --- |
| Four-card reference returns a single condition, preferring the future card | Verify that field in numerical parity. Separately verify D26 rendering of the expansion's own condition during a turn and D21 baseline preservation. |
| Admin data proposal uses basis points | Preserve exact fractions for both configs, including equal thirds in A. Exact weight and bound serialization belongs to planning. |
| Admin draft assumes inclusive lower bounds and separate numerical ladders | D18 uses a single numerical configuration per release. The low and middle boundary belong to the higher level, and the upper boundary belongs to level 3. Verdict text remains specific to the enabled context under D26 and D31. |
| Earlier rules use health and adjust totals for polarity | D24 uses life. D21 keeps scores and levels in the same direction and handles polarity through conclusion wording. |
| The router reference maps direct choice to advice | D22 expects a customer reframing before drawing in 003b. |

## 5. Acceptance Criteria
The core, migration, local loader and preview cases are 003a acceptance. Cases involving customer intake, session persistence or HTTP role enforcement specify shared behavior for 003b and 003c. Verify the core and storage invariants in 003a and carry the corresponding end-to-end cases into the owning API spec.
- [ ] GIVEN the checked-in reference vectors WHEN the Rust parity suite runs THEN every declared vector is executed and its expected fields match; the suite fails if the actual count differs from the declared count (currently 1,211).
- [ ] GIVEN exact totals 4, 5.5 and 7 WHEN selecting the base ladder level before role adjustments THEN the levels are 2, 3 and 3 respectively, without floating-point drift (D18).
- [ ] GIVEN B weights and four scores of 7 WHEN a verdict with confirm role is computed THEN the exact total is 7 and the final level is 3.
- [ ] GIVEN a provisional B release WHEN inspecting its configuration THEN four-card weights are 10/20/30/40 percent and turn_after weights are 20/30/50 percent; parity tests still cover both A and B.
- [ ] GIVEN an approved rule change WHEN updating parity fixtures THEN the reference is changed first and vectors are regenerated, never hand-edited.
- [ ] GIVEN a valid three-card baseline WHEN it is produced THEN only past/present/future readings are shown and no overall conclusion is included; WHEN expansion is later supplied THEN those baseline texts remain unchanged (D21).
- [ ] GIVEN future/expansion scores 4/6 WHEN selecting a role THEN it is turn_after despite the +2 difference; GIVEN 5/7 THEN it is amplify; GIVEN 7/5 THEN it is cap (D21).
- [ ] GIVEN four scores 7/7/7/9 and B weights WHEN computing the verdict THEN total 7.8 selects base level 4 and amplify leaves the final level at 4 (D21).
- [ ] GIVEN scores 3/3/7/5 and B weights WHEN computing the verdict THEN total 5 selects level 2 and cap leaves the final level at 2 (D21).
- [ ] GIVEN scores 2/3/2/7 and B weights WHEN computing the verdict THEN turn_after uses exact total 2.3 from the first three scores and yields level 1 (D21).
- [ ] GIVEN the same valid numerical inputs for high-is-yes and high-is-no intents WHEN computing their verdict levels THEN scores, totals and levels are unchanged by polarity; answer assembly selects the appropriate intent-specific text (D21).
- [ ] GIVEN a drawn card without a required score WHEN the engine evaluates it THEN status is needs_owner with missing-input diagnostics and no fabricated answer or replacement draw (D22).
- [ ] GIVEN an existing baseline and a missing required follow-up text WHEN expansion is evaluated THEN baseline text remains unchanged and the unavailable portion shows "ข้อมูลสำหรับคำอ่านนี้ยังไม่พร้อม" without a promise of human response (D22).
- [ ] GIVEN reader advice text and no explicit expansion target WHEN an advice conclusion is assembled THEN it attaches the action to the future position and displays neither a numerical level nor a yes/no verdict (D22).
- [ ] GIVEN a template with a valid alternate expansion target WHEN advice is assembled THEN its action attaches to that target instead of future (D22/D31).
- Cross-spec intake criterion for 003b: GIVEN a direct A/B question WHEN intake processes it THEN it requests customer reframing before any draw and does not return a direct option selection (D22).
- [ ] GIVEN 311 of 312 required confirmed base score rows WHEN owner requests publication THEN publication is rejected and the active release remains unchanged (D23).
- [ ] GIVEN all 312 confirmed score rows but a missing or unconfirmed required text/rule WHEN owner requests publication THEN publication is rejected (D23).
- [ ] GIVEN a complete reviewed revision WHEN admin without the owner role requests publication or rollback THEN access is denied. The admin can edit drafts and submit them for review (D23).
- [ ] GIVEN an already published release WHEN an actor attempts to edit its knowledge contents THEN the change is rejected and revision requires a new draft (D23).
- [ ] GIVEN reading R started under release A WHEN owner activates B and R later expands THEN R uses A, its prior texts remain unchanged, and new readings use B (D23).
- [ ] GIVEN B is active and A is a previously approved published release WHEN owner rolls back to A THEN new readings use A and readings already pinned to B continue using B (D23).
- [ ] GIVEN one love score and distinct synthetic text variants for two enabled statuses WHEN otherwise identical readings are assembled for those statuses THEN their numerical result is unchanged and each uses only its selected status variant (D24).
- [ ] GIVEN a base row and an applicable complete override WHEN the card is evaluated THEN score and text come from the override; GIVEN no applicable override THEN they come from the base row (D24).
- [ ] GIVEN a complete base row and an applicable override lacking required text WHEN the reading is assembled THEN it returns needs_owner and does not fill that text from the base row (D24).
- [ ] GIVEN 312 confirmed scores but a required love-status text variant is absent WHEN publication is requested THEN readiness fails (D23/D24).
- Cross-spec intake criterion for 003b: GIVEN a love question without a selected relationship status WHEN intake runs THEN it requests a status before drawing (D24).
- [ ] GIVEN a release in_review WHEN an edit is attempted THEN it is rejected until an admin or owner reopens the release as draft (D25).
- [ ] GIVEN an admin or owner recording reader confirmation WHEN the record is saved THEN it identifies the recording actor, time, review reference and confirmed content (D25).
- [ ] GIVEN confirmed content WHEN it is changed THEN the prior confirmation cannot satisfy publication readiness for the changed item (D25).
- [ ] GIVEN an unchanged confirmed item WHEN copied with its original evidence into a new draft THEN its confirmation may be reused and the new release still requires review and owner publication (D25).
- [ ] GIVEN otherwise complete release data WHEN a keyword, meaning, required advice action, or one of the four texts for an enabled verdict intent is missing THEN publication fails (D23/D26).
- [ ] GIVEN all required content and empty optional condition and trait fields WHEN rendering the answer THEN the reading completes with those phrases omitted (D26).
- [ ] GIVEN future score 4 with condition F and expansion score 6 with a distinct condition X WHEN the turn_after follow-up is rendered THEN the baseline retains F and the turn explanation uses X. With an empty expansion condition the turn explanation omits the condition phrase (D21/D26).
- [ ] GIVEN an otherwise complete first release covering only five of the six statuses WHEN publication is requested THEN publication fails (D27).
- [ ] GIVEN a baseline started under A and a new status added to master data WHEN A is active THEN new readings offer only A's statuses. WHEN owner publishes B containing the new status and confirmed text THEN new readings offer it and the original baseline expands using its selected status and A's texts (D27).
- [ ] GIVEN active A and a valid target B WHEN a publish or rollback fails before activation THEN all new readings still select A and no part of B is active (D28).
- [ ] GIVEN two owner tabs observing active A WHEN the first changes A to B and the second submits a publish or rollback based on A THEN the second request is rejected, B is reported as active, and B continues serving new readings pending a freshly reviewed request (D28).
- [ ] GIVEN a release JSON with a score of 11 among valid rows WHEN the loader validates the file THEN it identifies the invalid score and writes none of that release (D29).
- [ ] GIVEN a local release already loaded WHEN importing the same ID with the same data THEN the loader reports it is already loaded and creates no duplicate (D29).
- [ ] GIVEN a local release already loaded WHEN importing the same ID with a changed score or text THEN the loader reports a conflict, preserves the stored release and requires a different ID (D29).
- [ ] GIVEN the first release WHEN checking its declared coverage THEN it has 8 advice pairs and 8 verdict pairs exactly as listed in D30.
- [ ] GIVEN otherwise complete launch data with missing advice text required for an enabled work context WHEN publication is requested THEN readiness fails (D23/D26/D30).
- [ ] GIVEN identical outcome verdict levels in work, money and life WHEN Engine A assembles the readings THEN each receives its own category's level text and the numerical levels agree (D18/D31).
- [ ] GIVEN otherwise complete first-release data with a missing outcome text for one category and level WHEN readiness is checked THEN publication fails even if another category supplies that level text (D23/D31).
- [ ] GIVEN the synthetic baseline template "{card} — {meaning}" and a row with display name "C1" and meaning "M1" WHEN Engine A renders the position THEN its display output is exactly "C1 — M1" (D31/D33).
- [ ] GIVEN an advice template using past or present WHEN assembling its expansion THEN the selected baseline position is used. GIVEN a template targeting the fourth card WHEN validating it THEN it is rejected (D31).
- [ ] GIVEN a tab observed A before two completed switches A → B → A WHEN that tab requests another switch THEN it receives the current A and must review again (D28).
- [ ] GIVEN structurally valid local JSON with missing publication content WHEN importing it THEN the loader stores a local draft. WHEN previewing it by its ID for a reading requiring missing content THEN the result is needs_owner and the D22 message is shown (D32).
- [ ] GIVEN a locally imported draft with incomplete content WHEN checking publication readiness THEN it fails readiness (D23/D32).
- Cross-spec availability criterion for 003b: GIVEN no active published release WHEN a customer requests a reading THEN intake displays "ระบบอ่านไพ่ยังไม่พร้อมให้บริการ" and records zero Clef calls and zero card draws (D32).
- [ ] GIVEN release A records a card and a relationship label WHEN master data changes the labels and B is published with the new labels THEN a session pinned to A still reads A's labels and a new session uses B's labels (D23/D33).
- [ ] GIVEN a published A and an otherwise permitted master-data deletion affecting one of A's stable keys WHEN the owner rolls back to A THEN its names and relationship options resolve from A (D28/D33).
- [ ] GIVEN a JSON file with a duplicate identifier or invalid supplied weight sum WHEN validating it THEN the loader reports the invalid entry before any writes (D18/D29/D32).
- [ ] GIVEN a confirmed draft with unchanged scores and text WHEN its weights or bounds change THEN only the changed rules need new reader confirmation and D23 still applies to the release publication (D25/D34).
- [ ] GIVEN a staff view of revision R and changed content at R+1 WHEN confirmation for R arrives THEN it is rejected with the latest revision and R+1 is not marked confirmed (D34).
- [ ] GIVEN an owner reviewed a complete locked revision and the draft was reopened and changed WHEN the earlier publication request reaches storage THEN it is rejected and the active release is unchanged (D25/D28/D34).
- [ ] GIVEN an incomplete baseline and required text missing WHEN the engine is called THEN it returns needs_owner with record and field diagnostics and no fabricated text (D22/D32).
- [ ] GIVEN a valid JSON release import WHEN persistence fails partway THEN no rows for that import survive. GIVEN a supplied template with an unknown field WHEN validating the file THEN no rows are written (D29/D32).
- [ ] GIVEN the existing local master data WHEN migration 0003 is applied THEN those records remain readable and the knowledge tables support the validated local import and preview (D17/D29/D32).

## 6. Scope Boundaries
- **Active scope**: Engine A core and knowledge data.
- **Deliverables**: pure Rust crate, migration 0003 and local release loading and preview. The implementation plan assigns exact storage layout, payload encoding, bounded input sizes and test-fixture layout.
- **Later slices**: Customer endpoints, router, customer access/privacy and reading persistence in 003b; admin endpoints and operational publication actions in 003c. Both API specifications inherit the shared release invariants. Draft HTTP contracts are inputs for those specifications.
- **Deferred**: Frontend implementation, payments, accounts, Engine B, timing, reversed cards and card-pair rules under the Phase 2 plan and TODO-002/004/005. Direct A/B comparison, evaluation service and manual escalation resolution are tracked in [TODO-003](../../TODO.md).

## 7. Spectre Auditor Review & Sign-Off Checklist

- **Auditor**: Spectre
- **Spectre Audit Verdict**: PASSED
- [x] **Decision traceability** — D17–D34 link the owner choices to the core, release invariants and later API boundaries. §4 reconciles the older draft contracts and reference behavior.
- [x] **Edge cases** — Checked invalid and partial imports, missing knowledge, missing first release, unchanged replay and changed IDs, stale confirmation, concurrent publication and rollback after live metadata changes.
- [x] **EARS syntax** — §4 states the trigger or state and the required behavior. Concrete integration responsibilities are assigned to 003b and 003c.
- [x] **Testability** — §5 records 60 acceptance cases with observable results. The Python reference passed seven tests and reproduced all 1,211 unique checked-in vectors in memory. These checks verify the reference and fixtures ahead of implementation.
- [x] **Scope** — The pure core, migration, local loader and preview are 003a. Customer intake and session storage are 003b. Admin transport and workflows are 003c. Deferred evaluation and manual resolution remain tracked in TODO-003.
- [x] **Security pre-check** — Release selection is owner-only, confirmation binds to the reviewed revision, templates are plain data, and local test inputs and private source material stay outside public activation. API authentication and trace visibility remain explicit downstream checks.
- **Auditor Sign-Off**: Spectre (PASSED on 2026-12-09).
- **Confirmed complexity**: complex, for the exact arithmetic port, shared D1 migration and release concurrency invariants (D35).
- **Human Sign-Off**: Owner (APPROVED on 2026-12-09, D35).

## 8. Implementation verification

`/gb-verify` passed on 2026-12-10 after p4 remediation. The verification report maps the 60 acceptance criteria, results for the local engine and knowledge lifecycle, downstream API obligations, and the OWASP disposition. All four plans are archived. [Verification report](../plan-records/SPEC-003a/SPEC-003a-REVERIFICATION-REPORT.md)
