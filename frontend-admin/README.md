# frontend-admin

Admin back office for MaeMorKratai (แม่หมอกระต่าย). v1 ([SPEC-FA01](docs/SPEC-FA01-master-data-editor.md)): log in and edit all tarot master data (cards, card art, daily cards and metadata, categories, situations, suggestions, positions, love statuses) through the admin API.

The [FA02 knowledge releases screen](docs/SPEC-FA02-knowledge-releases.md) at `/knowledge-releases/` uses the SPEC-003d job API for new and replacement drafts. Review, confirmation, publication and rollback still use SPEC-003c.

The browser sends the original JSON bytes in server-sized parts, then advances validation and draft creation. Pause stops after the current request. Reopen the screen as the same user within 24 hours of starting the job. If bytes remain, reselect the original file in the same browser profile. The browser keeps a SHA-256 fingerprint scoped to the API, user and job in local storage. If it is unavailable after reload, cancel the unfinished job and start again. Once all bytes are accepted, resume without a file. A completed upload creates a draft only.

Talks to the admin Worker ([`backend/admin`](../backend/admin)) only through the contract in [`docs/api/admin/openapi.yaml`](../docs/api/admin/openapi.yaml). Login uses the existing admin auth: the access JWT stays in memory, the refresh token is the API's HttpOnly cookie.

Later menus (overview numbers, reader scoring for 3+1, competitor research, Content Studio) wait for their APIs. Reference for the old version: `MaeMorKratai/services/social-center` in the old repo.

## Stack

Next.js 16 static export (`output: "export"`), React 19, TypeScript strict, no UI library. Served as a Cloudflare Worker with static assets (`wrangler.jsonc`, no Worker code). Read `node_modules/next/dist/docs/` before using Next APIs (Next 16 differs from older versions).

| Path | What |
|---|---|
| `src/lib/` | API client (token in memory, one shared refresh on 401, one retry), typed endpoints, contract validators, Thai error text, love-status map helpers. Unit tests `*.test.ts` run on Node's test runner. |
| `src/components/` | Auth provider and route guard, header, generic `RecordEditor` (table + edit panel, used by every section), field renderer. |
| `src/app/` | Pages: `/login/`, `/`, `/cards/`, `/card-art/`, `/daily/`, `/reading-config/`. |
| `scripts/write-headers.mjs` | Writes `public/_headers` at build time (CSP with the API origin in `connect-src`, noindex, no framing). |
| `scripts/e2e-local.sh` + `e2e-local.mjs` | Local end-to-end run in Chrome against the real admin Worker on local D1. |

## Commands

```sh
cd frontend-admin
npm ci
npm run dev          # http://127.0.0.1:3000 (an allowed dev origin of the admin Worker)
npm run typecheck
npm test             # unit tests (Node >= 22.18)
npm run build        # static export to out/, API = NEXT_PUBLIC_ADMIN_API_URL (default http://127.0.0.1:8787)
```

For `npm run dev`, start the admin Worker first: `cd ../backend && make migrate-local seed-local dev-admin`, and create a local owner once with `make create-user EMAIL=you@example.test ROLE=owner ENV=dev`.

## Local end-to-end check

```sh
npm run build        # local build (API http://127.0.0.1:8787)
npm run e2e:local
```

It sets aside `backend/admin/.wrangler/state` before migration and seeding, creates throwaway owner and admin accounts, and starts the local admin Worker (8787) and static app (3000). Chrome exercises sign-in, master-data edits, and the FA02 release workflow using synthetic data, including revision and activation conflicts. The script lists the audit events and restores the original D1 state on exit. Stop `make dev-admin` first (same port and state).

## Staging (owner steps; they change Cloudflare)

1. The admin Worker must allow this site's origin. `backend/admin/wrangler.toml` `[env.staging.vars] ALLOWED_ORIGINS` includes `https://mmk-frontend-admin.maemorkratai.workers.dev`; deploy it: `cd ../backend && make deploy-staging`.
2. Deploy this app: `npm run deploy:staging` (builds with the staging API URL, then `wrangler deploy`). First time: `npx wrangler login` if needed.
3. Open `https://mmk-frontend-admin.maemorkratai.workers.dev`, log in with the staging owner, make one reversible edit.

Both hosts are under `maemorkratai.workers.dev` (`workers.dev` is a public suffix), so the refresh cookie is same-site and works in Safari and Chrome. The refresh endpoint allows 10 calls per minute per IP; every full page load spends one, in-app navigation spends none.

Owners can open `/readings/` to filter and page through recent readings and inspect the stored calculation for each stage. Opening a trace is audited by the admin API.

## AI quota

Owners can open `/ai-quota/` to inspect the application budget through `GET /v1/admin/ai-quota`. Refresh reads a new snapshot without invoking Clef. Yesterday's outstanding reservations count until 00:05 UTC (07:05 Bangkok). Account-wide provider usage and rate limits are outside this estimate. A second card shows the SPEC-006 summary cap (1,500 Neurons, 120 held per call and settled to the reported charge). It reads holds only and cannot tell whether the client Worker has the summary flag on.

After a local `npm run build`, run `node scripts/serve-out.mjs` and then `node scripts/e2e-quota.mjs` in another terminal. Both accept the same optional PORT. The test uses Chrome and intercepts API requests with fixtures.

### Practice room

Admin and owner accounts can open `/practice/` to rehearse a fictional 3+1 spread. The room reads the card catalog. It neither writes master data nor contacts an AI service. An overall symbolic score is entered independently of the five dimensions. Higher obstacle scores indicate greater difficulty.

Drafts and examples are stored in IndexedDB per browser origin, API and account ID. This separation is for convenience. Anyone with access to the browser profile may be able to read the data. Use fictional, non-identifying prompts only. Export a JSON backup before clearing site data or changing devices. Import skips existing IDs. Make a copy to preserve an alternate version.

Run `node scripts/e2e-practice.mjs` against a local static export served by `node scripts/serve-out.mjs` after a staging build. The browser test mocks authentication and the catalog. Set `PRACTICE_CARDS` to an optional local JSON deck for visual checks.
