# SPEC-FA01: Admin login and master-data editor (frontend-admin v1)

- **Status**: IMPLEMENTED locally 2026-11-30 (approved by the owner the same day); staging deploy pending (owner steps in section 5.5 and the README)
- **Depends on**: backend SPEC-001 (admin auth) and SPEC-002b (admin master-data API, contract `docs/api/admin/openapi.yaml` v0.3.0), both on staging.
- **Owner choices (2026-11-30)**: scope = login + edit all master data; stack = Next.js 16 static export on a Cloudflare Worker with static assets (same as `frontend-client`); process = this short spec, then build.

## 1. Goal

The owner and the reader log in and read, create, edit and delete the tarot master data from a browser, instead of editing seed JSON or running curl. Every change goes through the admin API, so validation, references and audit rows stay on the server. Customers see a change on the public site within 10 minutes (D05).

Out of scope for v1: overview numbers, reader scoring (3+1), competitor research, Content Studio, user management, key rotation, image upload (R2 is not enabled; card art files still ship with `frontend-client`).

## 2. Hosting and auth

| Item | Decision |
|---|---|
| App | `frontend-admin/`: Next.js 16, `output: "export"`, TypeScript strict, client-side data only. No server code, no secrets in the bundle. |
| Staging URL | Worker `mmk-frontend-admin` with static assets: `https://mmk-frontend-admin.maemorkratai.workers.dev`. Deployed by the owner (`npm run deploy:staging`, which builds with the staging API URL). |
| API base | Build-time `NEXT_PUBLIC_ADMIN_API_URL` (dev: `http://127.0.0.1:8787` from `make dev-admin`; staging: the admin staging Worker URL). |
| Same site | `workers.dev` is a public suffix, so `mmk-frontend-admin.maemorkratai.workers.dev` and `maemorkratai-backend-admin-staging.maemorkratai.workers.dev` are the same site. The refresh cookie (`SameSite=None; Secure; Path=/v1/auth`) is therefore first-party; no third-party-cookie problem in Safari or Chrome. Local dev on `127.0.0.1:3000` and `127.0.0.1:8787` is also same-site. |
| Backend change (only one) | Add `https://mmk-frontend-admin.maemorkratai.workers.dev` to `ALLOWED_ORIGINS` in `[env.staging.vars]` of `backend/admin/wrangler.toml` (keep the existing value). Owner redeploys admin. Dev already allows `http://127.0.0.1:3000` and `http://localhost:3000`, so `next dev` runs on port 3000. |
| Access token | Kept in memory only (never `localStorage`). Sent as `Authorization: Bearer`. |
| Session restore | On load, and on any 401 from an API call, the app calls `POST /v1/auth/refresh` once (`credentials: "include"`, `X-CSRF-Protection: 1`), then retries the call once. Concurrent 401s share one refresh. If refresh fails, go to `/login/`. |
| Login / logout | `POST /v1/auth/login` with `credentials: "include"`; logout calls `POST /v1/auth/logout` and clears memory. Show `/v1/me` email and role in the header. |
| Headers | `public/_headers`: `X-Robots-Tag: noindex`, `X-Frame-Options: DENY`, `Referrer-Policy: no-referrer`, a CSP whose `connect-src` is the API origin and whose `img-src` allows the `frontend-client` origin (card art previews). |

## 3. Screens (Thai UI copy)

| Route | Content | API |
|---|---|---|
| `/login/` | Email, password, error message in Thai (401, 403 inactive, 429). | login |
| `/` | Links to each section with record counts; daily `version` and `updated`. | the four admin GETs |
| `/cards/` | Table of 78 cards (sort order, id, name, keyword, art preview, missing texts). Edit panel: name, keyword, art path, sort order, one meaning (short) and one detail (long) field per love status. Create and delete. | `GET/POST/PUT/DELETE /v1/admin/cards` |
| `/card-art/` | Art entry per card (size, rendered size, sha256, bytes) with preview. | `/v1/admin/card-art` |
| `/daily/` | Metadata form (status, scope, schema version, fallback flag; shows server `version`/`updated`). Entry list and edit panel: name, arcana, reading mode, time horizon, orientation, content status, approved flag, variants, content texts, love text per status, sort order. | `/v1/admin/daily-cards`, `/v1/admin/daily-metadata` |
| `/reading-config/` | Tabs: categories, situations, suggestions, positions, love statuses. Each tab is a table plus edit panel, create and delete. | `/v1/admin/reading-config` and the five write groups |

Edit panels use query strings (`/cards/?id=the-fool`), so the static export needs no dynamic routes. Keys and ids are read-only after create (immutable on the server).

## 4. Behavior rules

1. **Server is the source of truth.** After every successful write, refetch the section's GET. No optimistic updates.
2. **Client checks mirror the contract only to help typing**: ShortText 1–200, LongText 1–2,000 code points, no control characters except newline, Key `^[a-z][a-z0-9_]{0,39}$`, CardId `^[a-z0-9]+(-[a-z0-9]+)*$` max 64, art `^/cards/v3/[a-z0-9-]+\.webp$`, sort order 0–10,000. The server still decides.
3. **Errors** show the server `code` mapped to Thai text plus the `request_id`: `VALIDATION_FAILED`, `INVALID_REFERENCE`, `CONFLICT` (e.g. "card still has an art entry or a daily entry"), `NOT_FOUND`, `PAYLOAD_TOO_LARGE`, 401 (session ended), 403, 503 ("nothing was saved, try again").
4. **Deletes** need a confirm dialog that names the record. Deleting a category explains D10: its situations and suggestions become uncategorized.
5. **Unsaved changes** warn before leaving the panel or page.
6. **Love-status maps**: fields are generated from the current love statuses; an empty field is sent as `null` (no text).
7. Writes are last-write-wins (D06). The panel shows that someone else may have edited the record and offers a reload.
8. Text is rendered as plain text (React escaping), never as HTML.

## 5. Acceptance

1. `npm run typecheck`, `npm run lint` (if configured), `npm test` (node test runner: API client refresh/retry, error mapping, validators, love-map conversion) and `npm run build` pass.
2. Against the local admin Worker (`make migrate-local seed-local dev-admin`, owner created with `make create-user ENV=dev`): log in, reload the page and stay logged in (refresh cookie), edit one card keyword, create and delete a position, see each change in the admin GET and one audit row per write, log out and be sent to `/login/`.
3. Every write group (cards, card art, daily entry, daily metadata, categories, situations, suggestions, positions, love statuses) is exercised once in that local run.
4. No access token in `localStorage`, `sessionStorage` or cookies readable by JavaScript.
5. Staging (owner steps): add the origin, redeploy admin, deploy `mmk-frontend-admin`, log in, make one reversible edit.

## 6. Risks

- The bundle is public (workers.dev). It must hold no secrets; access is protected only by login and the API's RBAC.
- `next` 16 differs from older versions: read `node_modules/next/dist/docs/` before using Next APIs (same rule as `frontend-client`).
- Art files live in `frontend-client/public`; a new art path is only valid after that file is deployed there.

## 7. Results (2026-11-30, local)

- `npm run typecheck` clean; `npm test` 13 passed; `npm run build` exports 7 routes.
- `npm run e2e:local` (real admin Worker on local D1, Chrome, CSP from `_headers` applied): all checks passed. Login, wrong-password message, reload keeps the session, no token in `localStorage`, `sessionStorage` or `document.cookie`, card art previews load, one edit (reverted) or create + delete in all nine write groups through the UI: 18 writes, 18 `master_data.*` audit rows; invalid key blocked in the browser with no request sent; logout survives a reload. Local D1 restored afterwards.
- Found while testing: the refresh endpoint allows 10 calls per minute per IP and every full page load spends one. In-app navigation spends none; if a restore is refused (429 or network), the login page now says why instead of silently asking for a password.
- Backend change made: staging `ALLOWED_ORIGINS` now also lists `https://mmk-frontend-admin.maemorkratai.workers.dev` (not deployed yet).
- `wrangler deploy --dry-run` with the staging build: 90 asset files, no bindings.
