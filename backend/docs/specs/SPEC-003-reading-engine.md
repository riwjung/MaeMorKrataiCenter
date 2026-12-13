---
id: SPEC-003
title: "3+1 Reading Engine"
status: DRAFT
spectre_audit: PENDING
created_at: "2026-12-08"
updated_at: "2026-12-12"
parent_spec: ""
sub_specs: [SPEC-003a, SPEC-003b, SPEC-003c]
---

# Specification: 3+1 Reading Engine

## 1. Intent & High-Level Overview
Graduate the Engine A and knowledge-release work from TODO-003. Customers receive rule-based 3+1 readings; the reader controls knowledge data. Begin specification work before reader review returns, while keeping implementation approval and release-data readiness separate. This parent is a scope map, not an executable specification. Complexity is pending owner confirmation at sign-off.

## 2. Research & Spikes (Linked)
- [Codex brief and prior owner decisions](../researches/2026-12-08-spec-003-codex-brief.md)
- [Clef pricing research](../researches/2026-12-08-clef-routing-cost.md)
- [Phase 2 plan](../../../docs/context/11-phase-2-plan.md)

## 3. Key Decisions (Linked)
- [D17: Start with SPEC-003a](../decisions/D17.md)
- [D18: Provisional engine computation choices](../decisions/D18.md)
- [D19: Clef for all questions and manual routing fallback](../decisions/D19.md)
- [D20: Predefined question classification precedence](../decisions/D20.md)
- [D21: Baseline, expansion roles and text-based polarity](../decisions/D21.md)
- [D22: Missing data, advice conclusions and choice reframing](../decisions/D22.md)
- [D23: Release completeness, publication and reading pinning](../decisions/D23.md)
- [D24: Canonical categories, status-specific love text and overrides](../decisions/D24.md)
- [D25: Review lock and reader confirmation](../decisions/D25.md)
- [D26: Reader text required for publication](../decisions/D26.md)
- [D27: Relationship status coverage by release](../decisions/D27.md).
- [D28: Atomic release changes and stale owner requests](../decisions/D28.md).
- [D29: Local release import validation and identity](../decisions/D29.md).
- [D30: Launch question coverage by release](../decisions/D30.md).
- [D31: Answer assembly, verdict wording and advice targets](../decisions/D31.md).
- [D32: Local draft preview and first-release availability](../decisions/D32.md).
- [D33: Display names follow the release](../decisions/D33.md).
- [D34: Confirmation follows the reviewed content](../decisions/D34.md).
- [D35: SPEC-003a sign-off and complexity](../decisions/D35.md).
- [D36: Start SPEC-003b customer reading API](../decisions/D36.md).
- [D37: Customer confirmation and unavailable choices](../decisions/D37.md).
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
- [D52](../decisions/D52.md)–[D57](../decisions/D57.md): SPEC-003c scope, upload, deletion, trace access, readiness and audit resolutions.
- [D59](../decisions/D59.md): Owner confirmation of the AI-drafted release `gemini-draft-v0-3`, local and staging only.

## 4. Behavioral Requirements (EARS Syntax)
The child specifications define behavior for each slice. Engine A uses rules, and Phase 2 includes free-text intake. D19–D20 and D37–D42 cover routing, safety, usage and privacy. D43–D46 cover confirmation, release freshness, drawing, deletion and authorized replay. D47 and D49 define the customer options, input and HTTP contract. D48 and D50 define the Clef data boundary, staged activation and approved safety inputs.

- WHEN Clef classification conflicts with the configured category or question type of a predefined suggestion THE SYSTEM SHALL use the suggestion’s configured category and type (D20). The safety outcome still applies (D38).

## 5. Acceptance Criteria
SPEC-003a passed its audit and received owner approval under D35. SPEC-003b passed its Spectre audit and received owner approval under D51. SPEC-003c passed its Spectre audit and received owner approval under D57. Acceptance for the parent integration follows its own review.

## 6. Scope Boundaries
- **SPEC-003a (completed)**: [Engine A and knowledge data](SPEC-003a-engine-a-knowledge-data.md).
- **SPEC-003b (COMPLETED)**: [Customer reading API, router, reading storage and traces](SPEC-003b-customer-reading-api.md). Spectre and owner sign-off are recorded in the child spec and D51.
- **SPEC-003c (COMPLETED 2026-12-13, D57)**: [Knowledge release admin API and owner trace access](SPEC-003c-knowledge-admin-api.md). Decisions D52–D56.
- Frontend implementation is separate. Payments/accounts and Engine B remain deferred under the Phase 2 plan and TODO-004/005/002. Evaluation scope and human escalation resolution still need explicit boundaries; TODO-003 is broader than this first slice.

## 7. Spectre Auditor Review & Sign-Off Checklist
- **Auditor**: Spectre
- **Spectre Audit Verdict**: PENDING
- [ ] Zero assumptions verified
- [ ] Edge cases and cross-spec dependencies resolved
- [ ] EARS compliance
- [ ] GIVEN-WHEN-THEN acceptance testability
- [ ] Scope and deferred items reconciled
- [ ] Security pre-check
- **Auditor Sign-Off**: Not granted.
- **Human Sign-Off**: Pending for the parent scope map. D17 and D36 record the start of the 003a and 003b interviews.
