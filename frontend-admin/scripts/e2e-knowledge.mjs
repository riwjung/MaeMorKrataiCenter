import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';

const PAGE = '/knowledge-releases/';
const API = '/v1/admin/knowledge/releases';
const statuses = ['single', 'crush', 'talking', 'complicated', 'partnered', 'ex_partner'];
const templateKeys = ['past', 'present', 'future', 'amplify', 'cap', 'confirm', 'turn_after'];
const intents = {
  love: ['commitment', 'breakup', 'reconcile', 'contact', 'feelings'],
  work: ['outcome'],
  money: ['outcome'],
  life: ['outcome'],
};

// Synthetic text only. The card identifiers come from the admin API.
function launchRelease(release_id, cardIds, firstScore = 7) {
  const text = { keyword: 'K', meaning: 'M', advice: 'A' };
  const contexts = [];
  const verdicts = [];
  const base_rows = [];
  for (const [category, verdictIntents] of Object.entries(intents)) {
    for (const intent of ['direction', 'clarify']) contexts.push({ category, intent, mode: 'advice' });
    for (const intent of verdictIntents) {
      contexts.push({ category, intent, mode: 'verdict' });
      for (const level of [1, 2, 3, 4]) verdicts.push({ category, intent, level, text: 'Synthetic verdict' });
    }
    const texts = category === 'love' ? statuses.map((status_key) => ({ status_key, ...text })) : [text];
    for (const card_key of cardIds) {
      base_rows.push({ card_key, category, score: base_rows.length ? 7 : firstScore, texts });
    }
  }
  return {
    schema_version: 1, release_id, contexts, base_rows, verdicts,
    cards: cardIds.map((card_key) => ({ card_key, display_name: 'ชื่อไพ่สำหรับทดสอบ' })),
    statuses: statuses.map((status_key) => ({ status_key, label: 'Synthetic status' })),
    templates: templateKeys.map((key) => ({ key, text: '{card} - {meaning}[[ ({person_trait})]]' })),
    rules: {
      four_weights: { numerators: { past: 1, present: 2, future: 3, expansion: 4 }, denominator: 10 },
      turn_weights: { numerators: { past: 2, present: 3, future: 5 }, denominator: 10 },
      bounds: { low: { numerator: 4, denominator: 1 }, middle: { numerator: 11, denominator: 2 }, high: { numerator: 7, denominator: 1 } },
    },
  };
}

const button = (page, name) => page.getByRole('button', { name, exact: true });
const nav = (page, path) => page.locator('.topbar a[href="' + path + '"]');

async function wire(page, method, suffix, status, click) {
  const [reply] = await Promise.all([
    page.waitForResponse((r) => r.request().method() === method && new URL(r.url()).pathname === API + suffix, { timeout: 15000 }),
    click(),
  ]);
  if (reply.status() !== status) assert.fail(method + ' ' + suffix + ': ' + reply.status() + ' ' + await reply.text());
  return reply;
}

async function chooseFile(page, release, raw = JSON.stringify(release)) {
  await page.locator('#release-file').setInputFiles({
    name: release.release_id + '.json', mimeType: 'application/json', buffer: Buffer.from(raw),
  });
}

async function openList(page) {
  await nav(page, PAGE).click();
  await page.waitForURL((url) => url.pathname === PAGE && !url.search);
  await button(page, 'อัปโหลดชุดใหม่').waitFor();
}

async function openRelease(page, id) {
  await openList(page);
  await page.getByRole('link', { name: id, exact: true }).last().click();
  await page.getByRole('heading', { name: id, exact: true }).waitFor();
}

async function createDraft(page, release, source) {
  await openList(page);
  await button(page, 'อัปโหลดชุดใหม่').click();
  await page.getByLabel('รหัสชุดความรู้', { exact: true }).fill(release.release_id);
  if (source) await page.locator('#release-source').selectOption(source);
  const raw = '  ' + JSON.stringify(release) + '\n';
  await chooseFile(page, release, raw);
  const reply = await wire(page, 'PUT', '/' + release.release_id, 201, () => button(page, 'อัปโหลดเป็นร่าง').click());
  assert.equal(reply.request().postData(), raw);
  assert.equal(new URL(reply.url()).searchParams.get('source'), source ?? null);
  await page.getByRole('heading', { name: release.release_id, exact: true }).waitFor();
}

async function decide(page, id, buttonName, suffix, status = 200) {
  await button(page, buttonName).click();
  const dialog = page.getByRole('dialog');
  await dialog.getByText(id, { exact: true }).waitFor();
  if (suffix) await dialog.getByText('LOCAL', { exact: true }).waitFor();
  return wire(page, suffix ? 'POST' : 'DELETE', '/' + id + suffix, status, () => button(dialog, 'ยืนยัน' + buttonName).click());
}

export async function exerciseKnowledge({ page, browser, app, adminEmail, adminPassword, check }) {
  assert.ok(adminEmail && adminPassword, 'throwaway admin credentials are required');
  const idA = 'fa02-synthetic-a';
  const idB = 'fa02-synthetic-b';
  const idC = 'fa02-synthetic-c';
  const idD = 'fa02-synthetic-delete';
  const [cardsResponse] = await Promise.all([
    page.waitForResponse((r) => r.request().method() === 'GET' && new URL(r.url()).pathname === '/v1/admin/cards'),
    nav(page, '/cards/').click(),
  ]);
  const cardIds = (await cardsResponse.json()).map((card) => card.id);
  assert.equal(cardIds.length, 78);
  const launchA = launchRelease(idA, cardIds);

  await openList(page);
  await button(page, 'อัปโหลดชุดใหม่').click();
  await page.locator('#release-id').fill(idA);
  await chooseFile(page, launchRelease(idA, cardIds, 11));
  await wire(page, 'PUT', '/' + idA, 400, () => button(page, 'อัปโหลดเป็นร่าง').click());
  await page.getByRole('alert').getByText('input/base_rows/0/score', { exact: true }).waitFor();
  check('knowledge: invalid API upload shows the record path', true);

  await nav(page, '/').click();
  await page.waitForURL(app + '/');
  await createDraft(page, launchA);
  const [download] = await Promise.all([page.waitForEvent('download'), button(page, 'ดาวน์โหลด JSON').click()]);
  assert.equal(download.suggestedFilename(), idA + '.json');
  const content = JSON.parse(await readFile(await download.path(), 'utf8'));
  assert.equal(content.release_id, idA);
  assert.equal(content.base_rows.length, launchA.base_rows.length);
  assert.equal(content.release, undefined);
  await page.reload();
  await page.getByRole('heading', { name: idA, exact: true }).waitFor();
  await button(page, 'ส่งตรวจ').waitFor();
  check('knowledge: upload, download and reload the same detail URL', true);

  const adminContext = await browser.newContext();
  const otherOwner = await page.context().newPage();
  try {
    const admin = await adminContext.newPage();
    await admin.goto(app + PAGE);
    await admin.waitForURL('**/login/');
    await admin.fill('#email', adminEmail);
    await admin.fill('#password', adminPassword);
    await admin.click('button[type=submit]');
    await admin.waitForURL(app + '/');
    assert.equal(await nav(admin, '/readings/').count(), 0);
    await admin.goto(app + '/readings/');
    await admin.getByText('เฉพาะเจ้าของเท่านั้นที่ดูที่มาคำทำนายได้').waitFor();
    await openRelease(admin, idA);
    await chooseFile(admin, launchRelease(idA, cardIds, 6));
    const replacement = await wire(admin, 'PUT', '/' + idA, 200, () => button(admin, 'แทนที่ร่างด้วยไฟล์นี้').click());
    assert.equal(new URL(replacement.url()).searchParams.get('revision'), '1');
    await admin.getByText('ฉบับที่ 2 · ร่าง', { exact: true }).waitFor();

    await wire(page, 'POST', '/' + idA + '/submit', 409, () => button(page, 'ส่งตรวจ').click());
    await page.getByRole('alert').getByText('ฉบับล่าสุด: 2', { exact: true }).waitFor();
    assert.equal(await button(page, 'ส่งตรวจ').isDisabled(), true);
    await button(page, 'โหลดข้อมูลล่าสุด').click();
    await page.getByText('ฉบับที่ 2 · ร่าง', { exact: true }).waitFor();
    await wire(page, 'POST', '/' + idA + '/submit', 200, () => button(page, 'ส่งตรวจ').click());
    await wire(page, 'POST', '/' + idA + '/reopen', 200, () => button(page, 'เปิดเป็นร่างอีกครั้ง').click());
    await wire(page, 'POST', '/' + idA + '/submit', 200, () => button(page, 'ส่งตรวจ').click());
    await page.getByText('ฉบับที่ 5 · อยู่ระหว่างตรวจ', { exact: true }).waitFor();
    check('knowledge: admin replaces a draft and stale revision requires reload', true);

    await admin.reload();
    await admin.getByText('ฉบับที่ 5 · อยู่ระหว่างตรวจ', { exact: true }).waitFor();
    await admin.getByRole('group', { name: 'ยืนยันรายการในฉบับนี้' }).waitFor();
    assert.equal(await button(admin, 'เผยแพร่ชุดนี้').count(), 0);

    const notReady = await decide(page, idA, 'เผยแพร่ชุดนี้', '/publish', 409);
    assert.equal((await notReady.json()).code, 'RELEASE_NOT_READY');
    await page.getByRole('alert').getByText('รอยืนยัน', { exact: true }).first().waitFor();

    await page.locator('#pending-record').selectOption('cards/the-fool');
    await button(page, 'เพิ่มรหัส').click();
    assert.equal(await page.locator('#confirm-records').inputValue(), 'cards/the-fool');
    await page.locator('#review-ref').fill('FA02 synthetic record review');
    const one = await wire(page, 'POST', '/' + idA + '/confirmations', 200, () => button(page, 'บันทึกการยืนยัน').click());
    assert.equal((await one.json()).confirmed, 1);
    await page.getByText('บันทึกการยืนยันแล้ว (1 ช่อง)', { exact: true }).waitFor();

    const singleRecords = [
      ...cardIds.map((id) => 'cards/' + id).filter((id) => id !== 'cards/the-fool'),
      ...statuses.map((id) => 'statuses/' + id),
      ...templateKeys.map((id) => 'templates/' + id),
    ];
    await page.locator('#confirm-records').fill(singleRecords.join('\n'));
    await page.locator('#review-ref').fill('FA02 synthetic group review');
    for (const label of ['ความรัก', 'การงาน', 'การเงิน', 'ภาพรวมชีวิต', 'กติกาการอ่านไพ่']) {
      await page.getByRole('checkbox', { name: label, exact: true }).check();
    }
    await wire(page, 'POST', '/' + idA + '/confirmations', 200, () => button(page, 'บันทึกการยืนยัน').click());
    await page.getByRole('status').filter({ hasText: 'บันทึกการยืนยันแล้ว' }).waitFor();
    const first = await decide(page, idA, 'เผยแพร่ชุดนี้', '/publish');
    assert.deepEqual((await first.json()).active, { release_id: idA, generation: 1 });
    check('knowledge: owner sees readiness errors, confirms one record and groups, and publishes', true);

    await createDraft(page, launchRelease(idB, cardIds, 6), idA);
    await createDraft(page, launchRelease(idC, cardIds, 6), idA);
    await wire(page, 'POST', '/' + idC + '/submit', 200, () => button(page, 'ส่งตรวจ').click());
    await otherOwner.goto(app + PAGE + '?id=' + idC);
    await button(otherOwner, 'เผยแพร่ชุดนี้').waitFor();
    await openRelease(page, idB);
    await wire(page, 'POST', '/' + idB + '/submit', 200, () => button(page, 'ส่งตรวจ').click());
    await button(page, 'เผยแพร่ชุดนี้').waitFor();
    const concurrent = await decide(otherOwner, idC, 'เผยแพร่ชุดนี้', '/publish');
    assert.equal((await concurrent.json()).active.release_id, idC);
    const stale = await decide(page, idB, 'เผยแพร่ชุดนี้', '/publish', 409);
    assert.equal((await stale.json()).details.active.release_id, idC);
    await page.getByRole('alert').getByText('ชุดที่ใช้งานล่าสุด: ' + idC, { exact: true }).waitFor();
    await button(page, 'โหลดข้อมูลล่าสุด').click();
    const second = await decide(page, idB, 'เผยแพร่ชุดนี้', '/publish');
    assert.deepEqual((await second.json()).active, { release_id: idB, generation: 3 });
    check('knowledge: using a source preserves evidence and stale activation requires reload', true);

    await openRelease(admin, idA);
    await admin.getByText('เผยแพร่แล้ว', { exact: false }).last().waitFor();
    assert.equal(await button(admin, 'กลับไปใช้ชุดนี้').count(), 0);
    await openRelease(page, idA);
    const rolledBack = await decide(page, idA, 'กลับไปใช้ชุดนี้', '/rollback');
    assert.deepEqual((await rolledBack.json()).active, { release_id: idA, generation: 4 });
    check('knowledge: only the owner can publish and roll back from the UI', true);

    await createDraft(page, { schema_version: 1, release_id: idD });
    await decide(page, idD, 'ลบร่าง', '', 204);
    await page.waitForURL((url) => url.pathname === PAGE && !url.search);
    await button(page, 'อัปโหลดชุดใหม่').waitFor();
    assert.equal(await page.getByRole('link', { name: idD, exact: true }).count(), 0);
    check('knowledge: deletion names the draft and removes it from the list', true);
  } finally {
    await otherOwner.close();
    await adminContext.close();
  }
}
