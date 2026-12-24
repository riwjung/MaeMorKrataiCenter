// Run against scripts/serve-out.mjs. All API calls are mocked.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { chromium } from 'playwright-core';
const app = process.env.PRACTICE_ORIGIN ?? 'http://127.0.0.1:' + (process.env.PORT ?? 3000);
const deck = process.env.PRACTICE_CARDS
  ? JSON.parse(readFileSync(process.env.PRACTICE_CARDS, 'utf8'))
  : ['three-of-wands', 'ace-of-cups', 'six-of-swords', 'five-of-swords', 'ace-of-swords'].map((id) => ({
      id,
      name: id,
      keyword: '',
      art: null,
    }));
const browser = await chromium.launch({ channel: 'chrome' });
const page = await browser.newPage({ viewport: { width: 360, height: 800 }, isMobile: true, hasTouch: true });
page.setDefaultTimeout(7500);
const errors = [];
page.on('pageerror', (e) => errors.push(e.message));
let role = 'admin';
const btn = (name) => page.getByRole('button', { name, exact: typeof name === 'string' });
async function check(name) {
  assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth), name);
  if (process.env.PRACTICE_SHOTS)
    await page.screenshot({ path: process.env.PRACTICE_SHOTS + '/' + name + '.png' });
}
try {
  await page.route('**/v1/**', (route) => {
    const r = route.request();
    const headers = {
      'access-control-allow-origin': app,
      'access-control-allow-credentials': 'true',
      'access-control-allow-methods': 'GET, POST, OPTIONS',
      'access-control-allow-headers': r.headers()['access-control-request-headers'] ?? '',
    };
    if (r.method() === 'OPTIONS') return route.fulfill({ headers, status: 204 });
    const path = new URL(r.url()).pathname;
    if (path === '/v1/auth/refresh') return route.fulfill({ headers, json: { access_token: 'mock' } });
    if (path === '/v1/me')
      return route.fulfill({ headers, json: { role, id: role, email: role + '@example.test' } });
    if (path === '/v1/admin/cards' && r.method() === 'GET') return route.fulfill({ headers, json: deck });
    errors.push(path);
    return route.abort();
  });
  await page.goto(app + '/practice/');
  const example = btn(/ลองโจทย์/);
  await example.waitFor();
  await page.waitForLoadState('networkidle');
  await check('room');
  await example.click();
  await btn('ปัจจุบัน 1 ถ้วย').click();
  await page.getByLabel('ค้นหาไพ่').fill('1 ดาบ');
  await btn(/1 ดาบ$/).click();
  await btn('ปัจจุบัน 1 ดาบ').click();
  await page.getByLabel('ค้นหาไพ่').fill('1 ถ้วย');
  await btn(/1 ถ้วย$/).click();
  await check('spread');
  await btn('เริ่มอ่านไพ่').click();
  const reading = page.getByLabel('อ่านโยงกับคำถามอย่างไร');
  await reading.fill('fixture 0');
  await page.getByText(/บันทึกในเครื่องแล้ว/).waitFor();
  await page.reload();
  await btn(/ทำต่อ/).click();
  assert.equal(await reading.inputValue(), 'fixture 0');
  await check('read');
  await btn('ขยายภาพไพ่').click();
  await btn('ปิดภาพ').click();
  for (let i = 0; i < 4; i++) {
    await reading.fill('fixture ' + i);
    await btn(i < 3 ? /ใบถัดไป/ : 'ให้คะแนน 5 มิติ').click();
  }
  for (const [i, n] of [90, 80, 55, 75, 60, 62].entries())
    await page.getByRole('spinbutton').nth(i).fill(String(n));
  await check('scores');
  await btn('เขียนคำตอบต่อ').click();
  await page.getByLabel('คำตอบฉบับแม่หมอ').fill('fixture example');
  await page.getByText(/ให้คะแนนข้อความตัวอย่างจาก AI/).click();
  await page.getByLabel(/วางคำตอบตัวอย่าง/).fill('fixture');
  await btn('ตรงคำถาม 4').click();
  await btn('เก็บเป็นต้นแบบ').click();
  await page.getByText(/62\/100/).waitFor();
  await check('complete');
  await btn('‹ ห้องฝึก').click();
  const downloaded = page.waitForEvent('download');
  await btn('สำรองทั้งหมด').click();
  const path = await (await downloaded).path();
  const row = JSON.parse(readFileSync(path, 'utf8')).rows[0];
  assert.equal(row.ratings[1], 4);
  assert.equal(row.complete, true);
  role = 'owner';
  await page.reload();
  await example.waitFor();
  assert.equal(await btn(/ดูต้นแบบ/).count(), 0);
  for (const n of [1, 0]) {
    await page
      .locator('input[type=file]')
      .setInputFiles({ name: 'backup.json', mimeType: 'application/json', buffer: readFileSync(path) });
    await page.getByText('เพิ่ม ' + n + ' งาน', { exact: false }).waitFor();
  }
  await page.setViewportSize({ width: 1280, height: 900 });
  await btn(/ดูต้นแบบ/).click();
  await btn('ทำสำเนาเพื่อแก้ไข').click();
  await check('duplicate');
  await btn('พักไว้ก่อน').click();
  await page.getByText('ต้นแบบ 1 · ร่าง 1').waitFor();
  assert.deepEqual(errors, []);
  console.log('Practice passed: mobile, draft resume, scores, backup, account isolation, desktop');
} catch (e) {
  console.error((await page.locator('body').innerText()).slice(0, 400), errors);
  throw e;
} finally {
  await browser.close();
}
