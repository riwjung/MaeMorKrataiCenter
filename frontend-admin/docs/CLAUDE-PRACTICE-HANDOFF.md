# MaeMorKratai practice room handoff for Claude

Start here. The owner wants help with the admin training room. Answer in Thai. The attached ZIP is an offline reference package with source excerpts, six screenshots from the mobile and desktop regression and one synthetic export. It contains no real reader submissions or credentials. If Claude cannot access the repo, read this Markdown and the JSON first.

## Access verified 2026-12-22

- Local project `~/AIVideoLocal/mmk-platform`, GitHub `riwjung/MaeMorKrataiCenter`, branch `feat/frontend-3plus1`, inspected at `c20e2ec`. The admin application is in `frontend-admin/`. The legacy customer tarot page in another repo does not own this screen.
- [Staging practice room](https://mmk-frontend-admin.maemorkratai.workers.dev/practice/) runs on Cloudflare Worker `mmk-frontend-admin`. HTTP 200 serves the app shell. A fresh Chrome profile went to [staging sign-in](https://mmk-frontend-admin.maemorkratai.workers.dev/login/). That is expected for a browser without an authenticated session. The cause of any specific Claude environment failure is unconfirmed.
- Have the owner sign in directly to the site as a staging Admin or Owner, then reopen /practice/. A customer account does not grant admin access. Never request a password, token, browser profile or cookie export. A separate Claude browser won't inherit a signed-in user's local notebook.
- For a login loop inspect only status codes and origin for the admin API refresh and profile requests. For a signed-in page with no cards inspect GET /v1/admin/cards. Use the correct site and account. Do not clear site data to troubleshoot.

## Where the work lives

The card catalog comes from the admin API. Practice rows stay in IndexedDB under the site's browser origin, database `mmk-practice-1:<API_URL>/<account_id>`, object store `rows`, key `id`. The browser profile, origin, API and account must match. There is no practice-history endpoint or server sync. The room does not invoke a model, update the published knowledge release or automatically train SPEC-006.

For actual rows, on the original device and browser profile open ห้องฝึกแม่หมอ → สมุดของฉัน → สำรองและย้ายเครื่อง → สำรองทั้งหมด. This downloads mmk-practice-<timestamp>.json containing drafts and examples. Keep a private untouched backup. Share only a redacted copy of selected fictional exercises if authorized. Never commit reader data or use it as training material without permission. The นำเข้าไฟล์ button validates the deck and format, skips existing IDs and resets imported revisions. Make a copy in the UI for an alternate version.

## Reading the export

Use src/lib/practice.ts as the authoritative validator. The root has format mmk-practice-1 and a rows array. Each row carries id, revision, updated (Unix milliseconds), step, slot, category, question, cards, dimensions, total, original, answer, ratings and complete.

- Category indices 0–3 mean money, work, love and life. Steps are prompt, card interpretation, scoring and final response.
- Cards are ordered past, present, future and expansion. Each has id, symbol, meaning and nullable score. The million-baht example uses Three of Wands, Ace of Cups, Six of Swords and Five of Swords. The second card is the Ace of Cups.
- Dimensions in order are potential, opportunity, action, obstacle and outcome (0–100). Higher obstacle means more difficulty. Total is entered independently. Never average the cards to recover it. A missing value is distinct from zero.
- Ratings in order are card fidelity, question relevance, natural language and reader voice. Each is 1–5 or null. A completed example requires a prompt, all four interpretations, all five dimensions, total and an answer. Completion alone does not authorize model use.
- synthetic-example.json is an automated test download. All fixture text and scores are test inputs. Exclude it from analysis of the reader's style. The SPEC-006 Thai model review files are a different dataset.

## Offline engineering checks

The ZIP preserves paths relative to frontend-admin and is not a full install. In a full checkout use Node 24, installed dependencies, Chrome and the local admin static export. Run the tests locally with API mocks.

```sh
cd ~/AIVideoLocal/mmk-platform/frontend-admin
node --test src/lib/practice.test.ts
(
  export PORT=3218
  node scripts/serve-out.mjs &
  pid=$!
  trap 'kill "$pid"' EXIT
  sleep 1
  node scripts/e2e-practice.mjs
)
```

Both unit tests and the Chrome regression passed locally. The latter covered the mobile form, draft resume, scores, backup, duplicate import, account separation and desktop rendering. These tests do not establish live authenticated access. Start at src/app/practice/page.tsx, editor.tsx, deck.tsx and src/lib/practice-store.ts. Ask the owner before any deployment or cloud data migration.
