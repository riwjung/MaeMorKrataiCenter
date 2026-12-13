# Handover: frontend work after SPEC-003 (2026-12-13)

For the next agent session (Codex) working on `frontend-client/` and `frontend-admin/`. Talk to the owner in Thai. Code, comments, commits and docs are in English; website copy stays in Thai.

## 1. Read first

1. `AGENTS.md` (repo rules) and `README.md`
2. `frontend-client/README.md`, `frontend-client/AGENTS.md` (Next.js 16: read `node_modules/next/dist/docs/` before using Next APIs), `frontend-client/docs/DESIGN.md`, `frontend-client/docs/cloudflare-deployment.md`
3. `frontend-admin/README.md`, `frontend-admin/docs/SPEC-FA01-master-data-editor.md`
4. Contracts, the only interface to the backend: `docs/api/client/openapi.yaml` (v0.3.0) and `docs/api/admin/openapi.yaml` (v0.4.0)
5. Backend state, only as needed: `backend/HANDOFF.md`

## 2. Where things stand

| Area | State |
|---|---|
| Backend SPEC-003a/b/c | Done and verified locally. On branch `feat/spec-003-reading-engine`, draft PR #8; backend CI green. **Not deployed to staging**, so staging still serves the older APIs. |
| Client API (v0.3.0) | New: `/v1/reading-options`, `/v1/readings/intake` (Turnstile), `/v1/readings`, `/v1/readings/{id}`, `/v1/readings/{id}/expansion`. Master-data GETs unchanged. |
| Admin API (v0.4.0) | New: `/v1/admin/knowledge/releases` (list, upload, content, submit, reopen, confirmations, publish, rollback, delete) and owner-only `/v1/admin/readings` (list, trace). |
| `frontend-client` | Daily reading `/` is live. `/reading` is still a demo (`src/lib/reading.ts`, `status: 'demo'`): browser shuffle, no 4th card, placeholder text. |
| `frontend-admin` | v1 (SPEC-FA01): login and master-data editor. No knowledge release or reading trace screens. Staging deploy still pending. |
| Cloudflare build `mmk-frontend-client` | Fails on PR #8 although the PR touches no frontend file; passes on `main`. The cause is unknown and the log is in the Cloudflare dashboard (owner login needed). |
| Knowledge data | No reader-reviewed release yet. Gemini has produced the full draft content for `gemini-draft-v0-3` (78 cards x 4 categories, 6 love statuses each, 6 status labels, 32 verdicts) in `~/AIVideoLocal/maemorkratai/knowledge-prep/2026-12-13-gemini-full-draft/gemini-out/`, outside the repo. **Not yet assembled into release JSON**: follow section 5 of `HANDOFF-GEMINI.md` in that folder (assemble, `knowledge-local import` and preview, sample readings, review sheet). D59 allows owner confirmation for local and staging only. |

## 3. Rules for this work

- Frontend and backend meet only through `docs/api/`. Never import backend code. If the contract is missing something, stop and tell the owner; do not change backend code from a frontend session.
- Never invent tarot meanings or reading text in the UI. All reading text comes from the API (the release). UI copy (buttons, errors, empty states) is fine.
- Never commit secrets, `.dev.vars`, `.env*`, real reader answers, audio, or anything from `~/AIVideoLocal/maemorkratai/knowledge-prep`.
- Ask before pushing, deploying, or spending money. Commit only when the owner asks.
- Work against local Workers (`make dev-client`, `make dev-admin` in `backend/`, local D1). No `--remote`, no `[CLOUD]` make targets.

## 4. Steps

### Step 0: Branch
`feat/spec-003-reading-engine` holds the contracts the frontend needs. Ask the owner whether to (a) branch `feat/frontend-3plus1` from it, the recommended option because it is stacked on PR #8, or (b) wait for PR #8 to merge into `main`. The owner may first commit the pending D59 docs (`backend/docs/decisions/D59.md`, `backend/HANDOFF.md`, `backend/docs/specs/SPEC-003-reading-engine.md`) on the backend branch.

### Step 1: Cloudflare build failure (small, investigative)
Ask the owner for the `mmk-frontend-client` build log on PR #8 (Cloudflare dashboard, Workers Builds). Likely causes are a preview-branch build setting or a root-directory problem, not this code. Fix only if the cause is in the repo. Otherwise write down the dashboard setting the owner should change.

### Step 2: Admin knowledge release screens (`frontend-admin`, recommended first feature)
The backend is ready and testable locally. The owner needs this screen to load and review the Gemini draft. Write a short spec first (`frontend-admin/docs/SPEC-FA02-knowledge-releases.md`) and get owner approval. The assembled `gemini-draft-v0-3` JSON (once built, see section 2) is the natural test upload; never copy it into the repo or into test fixtures. Scope from contract v0.4.0:
- Release list with state, revision and active marker; release detail with readiness report (`RELEASE_NOT_READY` details).
- Upload JSON as a new draft or a replacement draft. The cap is 2 MiB; show `details.diagnostics` paths such as `input/base_rows/0/score`. Optional `expected_revision` and source release go in query parameters.
- Submit and reopen. Confirm by group (`love`, `work`, `money`, `life`, `rules`) or record, with a `review_ref` field. Under D59, a Gemini draft uses `ai-draft-gemini-v0.3; owner-approved; reader review pending`.
- Publish and rollback (owner only); delete a draft; download the content.
- Handle 409 stale revision (`details.current_revision`, `details.active`) by offering a reload.
- Test with `npm run e2e:local` against `make dev-admin` (restores local D1).

### Step 3: Owner reading trace screens (`frontend-admin`)
Owner-only list (50 per page, signed `cursor`, `needs_owner` filter) and trace view per reading. Show a uniform "not found" for 404. Admin users get 403, so hide the menu for non-owners.

### Step 4: Customer 3+1 reading (`frontend-client`, largest)
Replace the `/reading` demo with the client API v0.3.0 flow. The server draws the cards and the 4th card stays locked until `/expansion`:
- Options from `/v1/reading-options`; question by suggestion ID or typed text (300 code points); relationship status for love.
- Turnstile on intake; handle quota, safety stop and "fresh submission" responses exactly as the contract describes.
- Create, then show the baseline (3 cards); the expansion (4th card) only after its call. Keep the existing GSAP and Three.js animation and drive it from API results, never from a browser shuffle.
- Keep the bundled demo only as an offline fallback if the owner wants it. Otherwise remove `createReading()` demo text.
- Local test: `make dev-client` with local D1, a synthetic safety policy (see `backend/docs/knowledges/features/reading-intake.md`) and a published local release. Use the Gemini draft once it exists, or a synthetic fixture.
Write `frontend-client/docs/SPEC-FC02-3plus1-reading.md` first and get owner approval.

### Step 5: Staging (owner approval required)
Order: backend `make deploy-staging`, then the upload measurement gate (`backend/docs/deployment.md`), then the frontend-admin staging deploy, then the frontend-client Worker pointed at the staging client API. Each deploy needs a separate owner approval.

## 5. Checks before handing back

- `frontend-client`: `npm run typecheck`, `npm run test:data`, `npm run test:cloudflare`, `npm run build`
- `frontend-admin`: `npm run typecheck && npm test && npm run build`, `npm run e2e:local`
- Manual run in the browser against local Workers for every changed flow. Record what was exercised.
