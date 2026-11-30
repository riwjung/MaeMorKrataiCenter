// Writes public/_headers for Cloudflare static assets from the build-time env.
// The CSP allows network calls only to the admin API and images only from the card-art origin.
import { writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

function origin(name, fallback) {
  const raw = process.env[name] ?? fallback;
  try {
    return new URL(raw).origin;
  } catch {
    throw new Error(`${name} must be an absolute URL, got ${JSON.stringify(raw)}`);
  }
}

const api = origin('NEXT_PUBLIC_ADMIN_API_URL', 'http://127.0.0.1:8787');
const art = origin('NEXT_PUBLIC_CARD_ART_ORIGIN', 'https://mmk-frontend-client.maemorkratai.workers.dev');

// Next's static export inlines its bootstrap scripts, so script-src needs 'unsafe-inline'
// (no nonces without a server). No third-party script origin is allowed.
const csp = [
  "default-src 'self'",
  "script-src 'self' 'unsafe-inline'",
  "style-src 'self' 'unsafe-inline'",
  `img-src 'self' data: ${art}`,
  `connect-src 'self' ${api}`,
  "font-src 'self'",
  "object-src 'none'",
  "base-uri 'none'",
  "form-action 'self'",
  "frame-ancestors 'none'",
].join('; ');

const body = `/*
  Content-Security-Policy: ${csp}
  X-Frame-Options: DENY
  X-Content-Type-Options: nosniff
  Referrer-Policy: no-referrer
  X-Robots-Tag: noindex, nofollow
  Permissions-Policy: camera=(), microphone=(), geolocation=()
`;

const out = fileURLToPath(new URL('../public/_headers', import.meta.url));
writeFileSync(out, body);
console.log(`wrote public/_headers (api ${api}, art ${art})`);
