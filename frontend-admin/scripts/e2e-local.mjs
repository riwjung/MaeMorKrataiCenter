// End-to-end check of the admin app in a real Chrome, against a LOCAL admin Worker.
// It logs in, survives a reload, exercises every write group once through the UI (each edit is
// reverted, each created record is deleted), checks that no token is stored in the browser, and logs out.
//
// Usage (see README "Local end-to-end check"):
//   APP_URL=http://127.0.0.1:3000 E2E_EMAIL=... E2E_PASSWORD=... node scripts/e2e-local.mjs
// Never point it at staging or prod: it writes and deletes records.

import { mkdirSync } from 'node:fs';
import { chromium } from 'playwright-core';
import { exerciseReadings } from './e2e-readings.mjs';
import { exerciseKnowledge } from './e2e-knowledge.mjs';

const APP = (process.env.APP_URL ?? 'http://127.0.0.1:3000').replace(/\/+$/, '');
const EMAIL = process.env.E2E_EMAIL;
const PASSWORD = process.env.E2E_PASSWORD;
const SHOTS = process.env.SHOT_DIR ?? '';
const CHROME = process.env.CHROME_PATH ?? '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome';

if (!EMAIL || !PASSWORD) {
  console.error('E2E_EMAIL and E2E_PASSWORD are required');
  process.exit(2);
}
if (!/^http:\/\/(127\.0\.0\.1|localhost)(:\d+)?$/.test(APP)) {
  console.error(`refusing to run against ${APP}: local only`);
  process.exit(2);
}

let failures = 0;
const writes = [];
function check(name, ok, detail = '') {
  console.log(`${ok ? 'ok  ' : 'FAIL'} ${name}${detail ? `  (${detail})` : ''}`);
  if (!ok) failures += 1;
}

const browser = await chromium.launch({ executablePath: CHROME, headless: true });
const context = await browser.newContext({ viewport: { width: 1400, height: 900 }, locale: 'th-TH' });
const page = await context.newPage();
page.on('dialog', (d) => void d.accept());
page.on('pageerror', (e) => check('no page error', false, e.message));
page.on('console', (m) => {
  if (m.type() === 'error' && /Content Security Policy|Refused to/i.test(m.text())) check('no CSP violation', false, m.text().slice(0, 200));
});

const panel = page.locator('.panel');
const submit = panel.locator('form button[type=submit]');

async function shot(name) {
  if (!SHOTS) return;
  mkdirSync(SHOTS, { recursive: true });
  await page.screenshot({ path: `${SHOTS}/${name}.png`, fullPage: false });
}

/** Click a button and wait for the API write it triggers; returns the status. */
async function write(label, method, pathPart, action) {
  const [res] = await Promise.all([
    page.waitForResponse((r) => r.request().method() === method && r.url().includes(pathPart), { timeout: 15000 }),
    action(),
  ]);
  writes.push(`${method} ${pathPart}`);
  const expected = method === 'POST' ? 201 : method === 'DELETE' ? 204 : 200;
  check(label, res.status() === expected, `${method} ${new URL(res.url()).pathname} -> ${res.status()}`);
  await page.waitForResponse((r) => r.request().method() === 'GET' && r.url().includes('/v1/admin/'), { timeout: 15000 }).catch(() => {});
  return res;
}

/** Navigate like a user (client-side links and tabs), so the page is not reloaded and no refresh is spent. */
async function navigate(url) {
  const [path, query] = url.split('?');
  await page.locator(`.topbar nav a[href="${path}"]`).click();
  await page.waitForURL((u) => u.pathname === path);
  const tab = query ? new URLSearchParams(query).get('tab') : null;
  if (tab) {
    await page.locator(`[data-tab="${tab}"]`).click();
    await page.waitForURL((u) => u.searchParams.get('tab') === tab);
  }
}

async function editAndRevert(label, url, rowIndex, fieldId, change, pathPart) {
  await navigate(url);
  await page.locator('tbody tr').nth(rowIndex).click();
  const field = page.locator(`#${fieldId}`);
  await field.waitFor();
  const original = await field.inputValue();
  await field.fill(change(original));
  await write(`${label}: save`, 'PUT', pathPart, () => submit.click());
  await panel.locator('.ok').waitFor();
  check(`${label}: saved value shown`, (await field.inputValue()) === change(original));
  await field.fill(original);
  await write(`${label}: revert`, 'PUT', pathPart, () => submit.click());
  check(`${label}: reverted`, (await field.inputValue()) === original);
}

async function createAndDelete(label, url, fill, pathPart) {
  await navigate(url);
  await page.locator('.list-tools button').click();
  await fill();
  await write(`${label}: create`, 'POST', pathPart, () => submit.click());
  await panel.locator('.ok').waitFor();
  await write(`${label}: delete`, 'DELETE', pathPart, () => panel.locator('button.danger').click());
  await page.locator('.panel .muted').first().waitFor();
}

try {
  // 1. Anonymous visit goes to the login page.
  await page.goto(`${APP}/`);
  await page.waitForURL('**/login/');
  check('anonymous user is sent to /login/', page.url().endsWith('/login/'));

  // 2. Wrong password shows the Thai error.
  await page.fill('#email', EMAIL);
  await page.fill('#password', `${PASSWORD}x`);
  await page.click('button[type=submit]');
  await page.locator('.error').waitFor();
  check('wrong password shows Thai error', (await page.locator('.error').innerText()).includes('อีเมลหรือรหัสผ่านไม่ถูกต้อง'));

  const csp = (await page.request.get(`${APP}/login/`)).headers()['content-security-policy'] ?? '';
  check('pages are served with the CSP from _headers', csp.includes("connect-src 'self' http://127.0.0.1:8787"), csp.slice(0, 60));

  // 3. Log in.
  await page.fill('#password', PASSWORD);
  await page.click('button[type=submit]');
  await page.waitForURL(`${APP}/`);
  await page.getByText('ภาพรวมข้อมูลไพ่').waitFor();
  const tiles = await page.locator('.tile-value').allInnerTexts();
  check('overview shows 8 counts', tiles.length === 8, tiles.join(' '));
  await shot('01-overview');

  // 4. Reload keeps the session (refresh cookie), and nothing is stored in JS-readable storage.
  await page.reload();
  await page.getByText('ภาพรวมข้อมูลไพ่').waitFor({ timeout: 15000 });
  check('reload keeps the session', !page.url().includes('/login/'));
  const storage = await page.evaluate(() => ({ local: localStorage.length, session: sessionStorage.length, cookie: document.cookie }));
  check('no token in localStorage/sessionStorage/document.cookie', storage.local === 0 && storage.session === 0 && storage.cookie === '', JSON.stringify(storage));

  // 5. Edits (each reverted).
  await editAndRevert('card keyword', '/cards/', 0, 'f-keyword', (v) => `${v} e2e`, '/v1/admin/cards/');
  const artOk = await page
    .waitForFunction(() => {
      const img = document.querySelector('img.thumb');
      return img instanceof HTMLImageElement && img.complete && img.naturalWidth > 0;
    }, null, { timeout: 15000 })
    .then(() => true, () => false);
  check('card art preview loads from the frontend-client origin', artOk);
  await shot('02-cards');
  await editAndRevert('card art rendered width', '/card-art/', 0, 'f-renderedWidth', (v) => String(Number(v) + 1), '/v1/admin/card-art/');
  await editAndRevert('daily entry affirmation', '/daily/', 0, 'f-content-affirmation', (v) => `${v} e2e`, '/v1/admin/daily-cards/');
  await shot('03-daily');

  // Daily metadata.
  await navigate('/daily/');
  await page.locator('details.meta summary').click();
  const status = page.locator('#f-status');
  const originalStatus = await status.inputValue();
  await status.fill(`${originalStatus}-e2e`);
  await write('daily metadata: save', 'PUT', '/v1/admin/daily-metadata', () => page.getByRole('button', { name: 'บันทึกข้อมูลชุด' }).click());
  // Wait until the reloaded data is in the form (save button disabled again) before typing.
  const metaSaved = () =>
    page.waitForFunction(() => {
      const b = [...document.querySelectorAll('button')].find((x) => x.textContent?.includes('บันทึกข้อมูลชุด'));
      return b?.disabled === true;
    });
  await metaSaved();
  check('daily metadata: saved value shown', (await status.inputValue()) === `${originalStatus}-e2e`);
  await status.fill(originalStatus);
  await write('daily metadata: revert', 'PUT', '/v1/admin/daily-metadata', () => page.getByRole('button', { name: 'บันทึกข้อมูลชุด' }).click());
  await metaSaved();
  check('daily metadata: reverted', (await status.inputValue()) === originalStatus);

  // 6. Create and delete in every reading-config group.
  await createAndDelete(
    'category',
    '/reading-config/?tab=categories',
    async () => {
      await page.fill('#f-key', 'e2e_cat');
      await page.fill('#f-label', 'หมวดทดสอบ');
      await page.fill('#f-icon', '✦');
      await page.fill('#f-hint', 'สร้างโดย e2e');
    },
    '/v1/admin/categories',
  );
  await createAndDelete(
    'situation',
    '/reading-config/?tab=situations',
    async () => {
      await page.fill('#f-key', 'e2e_sit');
      await page.fill('#f-label', 'สถานการณ์ทดสอบ');
    },
    '/v1/admin/situations',
  );
  await createAndDelete(
    'suggestion',
    '/reading-config/?tab=suggestions',
    async () => {
      await page.fill('#f-text', 'คำถามทดสอบ e2e');
    },
    '/v1/admin/suggestions',
  );
  await createAndDelete(
    'position',
    '/reading-config/?tab=positions',
    async () => {
      await page.fill('#f-key', 'e2e_pos');
      await page.fill('#f-label', 'ตำแหน่งทดสอบ');
    },
    '/v1/admin/positions',
  );
  await createAndDelete(
    'love status',
    '/reading-config/?tab=love_statuses',
    async () => {
      await page.fill('#f-key', 'e2e_love');
      await page.fill('#f-daily_label', 'สถานะทดสอบ');
      await page.fill('#f-reading_label', 'สถานะทดสอบ');
    },
    '/v1/admin/love-statuses',
  );
  await navigate('/reading-config/?tab=categories');
  await page.locator('tbody tr').first().click();
  await shot('04-reading-config');

  // 7. Client-side validation blocks a bad value before any request.
  await navigate('/reading-config/?tab=positions');
  await page.locator('.list-tools button').click();
  await page.fill('#f-key', 'Bad Key');
  let sent = false;
  const onReq = (r) => {
    if (r.method() === 'POST' && r.url().includes('/v1/admin/positions')) sent = true;
  };
  page.on('request', onReq);
  await submit.click();
  await page.locator('.field-error').first().waitFor();
  page.off('request', onReq);
  check('invalid key is caught in the browser, nothing sent', !sent);

  await exerciseReadings(page, APP);
  await exerciseKnowledge({
    page, browser, app: APP, adminEmail: process.env.E2E_ADMIN_EMAIL, adminPassword: process.env.E2E_ADMIN_PASSWORD, check,
  });

  // Logout ends the session, also after a reload.
  await navigate('/');
  await page.getByRole('button', { name: 'ออกจากระบบ' }).click();
  await page.waitForURL('**/login/');
  await page.reload();
  await page.waitForTimeout(1500);
  check('after logout and reload the user stays on /login/', page.url().endsWith('/login/'));
} catch (e) {
  check('scenario finished', false, e instanceof Error ? e.message : String(e));
  await shot('99-failure').catch(() => {});
} finally {
  await browser.close();
}

console.log(`\n${writes.length} writes through the UI; ${failures === 0 ? 'all checks passed' : `${failures} FAILED`}`);
process.exit(failures === 0 ? 0 : 1);
