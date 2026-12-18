# frontend-client

Customer-facing tarot website for MaeMorKratai. The daily page uses master data with a bundled fallback. The 3+1 reading room uses the [client API](../docs/api/client/openapi.yaml) for intake, card draws and reading text.

User-facing copy and card content are in Thai on purpose. Code, comments and docs are in English.

## Run

Requires Node.js 20.9 or newer (24 LTS recommended).

```sh
npm ci
npm run dev        # http://127.0.0.1:3010/
npm run typecheck
npm run build      # static export to out/
```

## Local 3+1 reading

Serve the UI on an origin allowed by the local client Worker. From this directory:

```sh
npx next dev --hostname 127.0.0.1 --port 3000
```

Open `http://127.0.0.1:3000/reading/`. Loopback defaults to a reading Worker at `http://127.0.0.1:8788`. Set `NEXT_PUBLIC_READING_API` before dev/build for a different URL. Hosting the static export on the same allowed origin also works. The Worker needs the published release and intake policy in the D1 state that its Wrangler instance actually uses. See [local policy setup](../backend/docs/knowledges/features/reading-intake.md).

For a configured environment set `NEXT_PUBLIC_TURNSTILE_SITE_KEY` to the public widget key at build time. The corresponding validation secret belongs only on the Worker. Loopback uses the public Cloudflare test sitekey by default. See [Cloudflare test keys](https://developers.cloudflare.com/turnstile/troubleshooting/testing/).

For the offline-capable browser regression, serve the local export on port 3000 and run `npm run test:reading`. It uses synthetic HTTP and widget responses. Set `CHROME_PATH` for a different Chrome installation, or `READING_TEST_URL` for a different loopback page.

## Deploy

See [Cloudflare deployment](docs/cloudflare-deployment.md) for first-time account
setup, local preview, deployment and GitHub integration.

```sh
npm run test:cloudflare
npm run preview:cloudflare   # build and preview on http://127.0.0.1:8787/
npm run deploy:cloudflare    # build and deploy after wrangler login
```

Cloudflare serves the static export directly. A small Worker in `cloudflare/`
handles video byte ranges for Safari. The current Vercel site remains the fallback
until the Cloudflare deployment has been verified.

## Structure

| Path | Contents |
|---|---|
| `src/app/page.tsx` | `/`: daily single-card reading |
| `src/app/reading/` | `/reading`: server-drawn 3+1 reading |
| `src/lib/` | Card data (`cards.json`, `daily-cards.json`, `reading-cards.json`) and motion helpers |
| `public/cards/` | Card art (`v3/` is the current 78-card deck) |
| `public/scene/` | Animated MaeMorKratai room, loaded in an iframe, plus shuffle videos |
| `public/card-scenes/` | Illustrated scenes for the original five pilot cards |
| `docs/` | Design notes and card image sizes |

## Origin

Split from `MaeMorKratai/web/tarot` (commit `a1d6fef`) on 2026-11-14. Python QA/ingest scripts, launch reports and local `.env` files were left out.

## Reading context on the fourth card

The tab classifies a screened typed question with a small character n-gram nearest-neighbour model (84 synthetic Thai examples drafted with Gemini and edited locally), plus explicit cues for burnout. The narrow rewrite is an editable suggestion only. No input is sent automatically. The customer can remove the inferred topic at confirmation. Only a topic key travels to the reading component. No topic is added to API requests, storage, analytics or URLs.

The summary uses extractive selection from the three reading blocks and the expansion. Explicit advice targets take priority. Verdict blocks stay in engine order. A reviewed-in-code topic prompt frames the reading without changing scores or drawing cards. No live text generator or extra inference budget is used. Unmatched categories, abstention, missing results, opt-out and predefined questions use the original display.

Run `node --test scripts/test-insight.mjs`. On a local static export run `npm run test:reading` with READING_CASE unset, then set to `work` and `opt-out`. All use synthetic API responses.
