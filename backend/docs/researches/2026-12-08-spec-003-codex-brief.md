# Brief for SPEC-003: 3+1 reading engine (hand-off to Codex, 2026-12-08)

Prepared by Claude Code for the agent that writes SPEC-003. It collects what is already known so the Spectre
interview starts from facts. **It decides nothing**: everything under "Open questions" belongs to the owner
(GEMINI.md, Spectre zero-assumption principle). Graduates `TODO-003`.

## How to start

1. Read `HANDOFF.md`, then this brief, then `../docs/context/09-reading-rules-v0.md`, `10-reading-master-data.md`
   and `11-phase-2-plan.md`, the two draft contracts (`../docs/api/client/readings.openapi.yaml`,
   `../docs/api/admin/knowledge.openapi.yaml`) and `../docs/reference/engine-a/README.md`.
2. Adopt Spectre (`.gb-sdlc/agents/spectre.md`) and run the 5-phase loop with the owner, in Thai.
   Propose the split below first; the parent spec stays short.
3. Log each owner choice as `docs/decisions/D17.md` onward and link it from the spec.
4. No backend code before the spec is `APPROVED` with `spectre_audit: PASSED`; then `/gb-plan`.
5. Agents never run `[CLOUD]` make targets, push or commit unless the owner asks.

## Already decided by the owner

| Decision | Date | Source |
|---|---|---|
| Engine A is rules only in Phase 2; no model writes the reading (Engine B is out of Phase 2) | 2026-11-19 | `11-phase-2-plan.md` |
| Free-text questions are in scope: the customer may type a question | 2026-12-08 | `HANDOFF.md` item 7e |
| Router candidate: Cloudflare `@cf/cloudflare/clef` with Thai instructions (free daily Workers AI allocation); Jev paused | 2026-12-08 | `HANDOFF.md` section 3, `../docs/reference/question-router/` |
| Start building before the reader's review returns; reader numbers arrive later as data | 2026-12-08 | owner, this session |
| Never commit reader answers, real card-score rows, audio or holdout data; never invent tarot meanings | standing | root `AGENTS.md` |

## What exists

| Piece | Where | State |
|---|---|---|
| Rules v0.2 | `../docs/context/09-reading-rules-v0.md` | Draft; waiting for the reader |
| Data model proposal | `../docs/context/10-reading-master-data.md` | Proposal (releases, card scores, overrides, weights, ladders, templates, intents, readings, traces, evaluation) |
| Reading API draft | `../docs/api/client/readings.openapi.yaml` v0.1.0-draft | Suggestion-list questions only, "no free text": **must change** for free text |
| Knowledge admin API draft | `../docs/api/admin/knowledge.openapi.yaml` | Draft |
| Reference Engine A + vectors | `../docs/reference/engine-a/` | `engine_a.py` (pure) and `vectors.json`, 1,211 synthetic vectors. The Rust port is done when all vectors pass |
| Router request | `../docs/reference/question-router/clef-request-th.json` | The tested Thai instructions; results in that folder's README |
| Workers AI from Rust | `worker` 0.8.7 (Cargo.lock): `env.ai("AI")?.run::<In, Out>(model, input)` in `src/ai.rs` | Not used yet; needs an `[ai] binding = "AI"` in `client/wrangler.toml` |
| Card scores, expected answers, evaluator | outside the repo: `~/AIVideoLocal/maemorkratai/knowledge-prep/2026-11-30-card-scores-v0/` | Reader data. Read for context if needed; never copy into the repo |
| Simulated release | outside the repo: `~/AIVideoLocal/maemorkratai/knowledge-prep/2026-12-08-simulated-review/sim-v0.2-card-scores.json` | Claude played the reader (312 rows confirmed, 4 changed). For **local** end-to-end runs only; never seed it to staging or prod, never commit it |

Simulated results (development cases, optimistic): weights A 8/12 verdict cases right, weights B 10/12;
advice cases name an action 26/28. Draft before the simulated edits: 9/12 and 11/12.

## Findings the spec must account for

1. **Exact arithmetic.** Binary floats put totals on the wrong side of a ladder bound (7 × weights A gives
   7.000000000000001). The reference now uses exact fractions; a float port fails 53 of 1,211 vectors.
   Integer storage of weights (whole numbers over one denominator) and integer comparison avoid the problem.
2. **Totals land exactly on bounds often.** Scores are integers and weights are tenths, so whether a bound is
   inclusive changes real answers (moving the ladder by 0.5 changes the development score by up to 2 of 12). Ladder
   bounds, weights and turn weights must be release data, not code constants.
3. **Weights are undecided** (A 0.2/0.2/0.2/0.4 vs B 0.1/0.2/0.3/0.4 with turn 0.2/0.3/0.5). The release
   must carry them so the reader's choice is a data change.
4. **One edited score can flip an answer** (the simulated Four of Swords edit turned case 04 from cap to
   amplify). Every reading needs the release id and a trace (`10` already proposes `trace_json`).
5. **Love texts depend on the love status.** Many love rows read "โสด: … · คุยกัน: … · มีแฟน: …". Answer
   assembly needs the customer's situation, or the data model stores one text per status.
6. **The reference has one generic ladder and one weight set**, while `10` proposes ladders per category ×
   intent and weights optionally per intent. The spec picks one; the vectors cover only the generic form.
7. **Router limits.** Category confidence does not separate misses; prompt injection is not flagged (harmless
   while no model writes text); the free allocation can run out mid-day (error 4006).

## Proposed split (for the owner to accept or change)

- **SPEC-003a, Engine A core and knowledge data.** A pure Rust crate (no `worker` dependency, builds for
  wasm32 and host) ported from `engine_a.py`, tested against `vectors.json`; migration `0003` for releases,
  card scores, overrides, weights, ladders, intents (and templates if in scope); a local-only seed path from
  a release JSON file, so the simulated release can run on a developer machine.
- **SPEC-003b, customer reading API.** `POST /v1/readings` (server-side CSPRNG draw of three cards),
  `POST /v1/readings/{id}/expansion`, `GET /v1/readings/{id}`; free-text intake through the router with fixed
  safety rules; storage of readings and traces; contract merged into `../docs/api/client/openapi.yaml` as v0.3.0.
- **SPEC-003c, knowledge admin API.** Release create / publish / lock, card-score and override edits, trace
  reads; contract merged into `../docs/api/admin/openapi.yaml`. Feeds the later reader scoring page
  (`frontend-admin`, plan item 9).

## Open questions for the Spectre interview

Engine and data
- Weights: keep A as the default until the reader decides, or B? Bound inclusivity as in 09 (level 3 up to and including 7.0)?
- Ladders and weights per category × intent (as `10` proposes) or one generic set for v1?
- Release lifecycle: who publishes, can a published release change, which release does the client read, how is a release rolled back?
- A missing score at runtime (`needs_owner`): what does the customer see, and does the reading count?

Free text
- Is the question text stored? If yes: how long, who can read it (reader, owner), and is it shown in traces? (Personal data; the draft promised none.)
- Router failure, timeout or used-up allocation: fall back to the customer picking category and question type?
- When is the model "unsure" (thresholds), and what does the customer see then?
- Self-harm flag high: stop the reading and show help resources (hotline number still to verify), or show both?
- Out of scope (lottery numbers, stock picks, medical, legal, curses): refusal text, and who owns the keyword list?
- Is the router also used for suggestion-list questions, or only for typed ones?

Access and abuse
- Who may start a reading in Phase 2 (anonymous with Turnstile, as the draft says)? Staging still has the always-pass Turnstile test secret (`HANDOFF.md` item 5).
- Rate limits per IP and per day, given the free Workers AI allocation is shared with nothing else today.
- Reading ids: UUIDv4 as the draft says; can anyone with the id read it, and for how long?

Text
- Answer assembly: which texts are needed for v1 (positions, role phrases, ladder answers per intent)? The breakup and generic ladder texts are Claude drafts and need the reader.

## Done when (for the Engine A port)

`cargo test` runs every vector in `../docs/reference/engine-a/vectors.json` and all pass; a test fails if
the file has fewer vectors than its `count`. If the rules change, `engine_a.py` changes first and the vectors
are regenerated (`python3 make_vectors.py`), never edited by hand.
