// Run against a local static export with scripts/serve-out.mjs. No Worker or account needed.
import assert from 'node:assert/strict';
import { chromium } from 'playwright-core';

const app = 'http://127.0.0.1:' + (process.env.PORT ?? 3000);
const browser = await chromium.launch({ channel: 'chrome' });
try {
  const page = await browser.newPage({ viewport: { width: 390, height: 844 } });
  page.setDefaultTimeout(6000);
  let role = 'owner';
  let calls = 0;
  const snapshot = {
    as_of: 1797379201, mode: 'typed', policy: 'trial', limit: 8000,
    settled_today: 0, settled_count: 0, pending_today: 0, pending_count: 5, carried: 7155,
    per_call: 1431, remaining: 845, calls_available: 0, verified_usage: false,
    summary: {
      limit: 1500, per_call: 120, settled_today: 111, settled_count: 2, pending_today: 120,
      pending_count: 2, carried: 120, remaining: 1149, calls_available: 9,
    },
  };
  await page.route('**/v1/**', route => {
    const req = route.request();
    const headers = {
      'access-control-allow-origin': app, 'access-control-allow-credentials': 'true',
      'access-control-allow-methods': 'POST, GET, OPTIONS',
      'access-control-allow-headers': req.headers()['access-control-request-headers'] ?? '',
    };
    if (req.method() === 'OPTIONS') return route.fulfill({ headers, status: 204 });
    const path = new URL(req.url()).pathname;
    if (path === '/v1/auth/refresh') return route.fulfill({ headers, json: { access_token: 'fixture' } });
    if (path === '/v1/me') return route.fulfill({ headers, json: { role, email: 'test@example.test' } });
    assert.equal(path, '/v1/admin/ai-quota');
    assert.equal(req.method(), 'GET');
    calls++;
    if (calls === 2) return route.fulfill({ headers, status: 503, json: {} });
    return route.fulfill({ headers, json: snapshot });
  });
  await page.goto(app + '/ai-quota/');
  await page.getByText(/ขาดอีก 586/).waitFor();
  await page.getByText(/07:05 น. ระบบจะคืนยอดค้าง 7,155/).waitFor();
  await page.getByRole('heading', { name: 'สรุปเพิ่มได้อีก 9 ครั้ง' }).waitFor();
  await page.getByText(/เหลือ 1,149 จาก 1,500 Neurons · กันไว้ครั้งละ 120/).waitFor();
  await page.getByText(/ระบบจะคืนยอดค้าง 120 Neurons/).waitFor();
  await page.getByText(/สรุปคำตอบ: ยืนยันยอดวันนี้ 2 ครั้ง · รอสรุปยอดรวม 2 ครั้ง/).waitFor();
  assert.equal(await page.getByText(/สรุปได้เฉพาะคำถามที่พิมพ์เอง/).count(), 0);
  assert.equal(await page.getByRole('link', { name: 'โควตา AI' }).count(), 1);
  assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
  const refresh = page.getByRole('button', { name: 'รีเฟรช' });
  await refresh.click();
  await page.getByRole('status').filter({ hasText: 'โหลดข้อมูลไม่สำเร็จ' }).waitFor();
  assert.equal(await page.getByText(/ขาดอีก 586/).count(), 0);
  Object.assign(snapshot, { carried: 0, pending_count: 0, remaining: 8000, calls_available: 5 });
  Object.assign(snapshot.summary, { pending_today: 0, pending_count: 0, carried: 0, remaining: 50, calls_available: 0 });
  await page.setViewportSize({ width: 1440, height: 900 });
  await refresh.click();
  await page.getByText(/จองเพิ่มได้อีก 5 ครั้ง/).waitFor();
  assert.equal(await page.getByText(/ระบบจะคืนยอดค้าง/).count(), 0);
  await page.getByText(/ขาดอีก 70 Neurons จึงจะสรุปเพิ่มได้/).waitFor();
  assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
  Object.assign(snapshot, { mode: 'closed', policy: null, per_call: null, calls_available: 0 });
  await refresh.click();
  await page.getByText(/นโยบาย ยังไม่มี/).waitFor();
  await page.getByText(/สรุปได้เฉพาะคำถามที่พิมพ์เอง/).waitFor();
  assert.equal(await page.getByText(/จึงจะสรุปเพิ่มได้/).count(), 0);
  role = 'admin';
  await page.reload();
  await page.getByText(/เฉพาะเจ้าของเท่านั้น/).waitFor();
  assert.equal(await page.getByRole('link', { name: 'โควตา AI' }).count(), 0);
  assert.equal(calls, 4);
  console.log('Quota UI passed');
} finally {
  await browser.close();
}
