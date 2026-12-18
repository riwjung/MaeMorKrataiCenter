// Empty list and missing detail exercise the local Worker. Synthetic contract responses
// exercise pagination and populated stages without creating customer sessions.
import assert from 'node:assert/strict';

export async function exerciseReadings(page, app) {
  const nav = page.getByRole('navigation').getByRole('link', { name: 'ที่มาคำทำนาย', exact: true });
  await nav.click();
  await page.getByText('ยังไม่มีคำทำนายในรายการนี้').waitFor();
  const route = app + '/readings/';
  const id = 'a'.repeat(22);
  const [missing] = await Promise.all([
    page.waitForResponse(r => new URL(r.url()).pathname === '/v1/admin/readings/' + id),
    page.goto(route + '?id=' + id),
  ]);
  assert.equal(missing.status(), 404);
  await page.getByText('ไม่พบคำทำนายนี้').waitFor();

  const cursor = 'x'.repeat(86);
  const row = { reading_id: id, started_at: 10, release_id: 'synthetic', category: 'work',
    question_type: 'direction', fourth_card_drawn: true, needs_owner: true };
  const trace = { scores: [5, 6, 7], row_keys: ['synthetic-row'], role: null, weights: null, verdict: null, diagnostics: [] };
  const pattern = /\/v1\/admin\/readings(?:[/?]|$)/;
  await page.route(pattern, async intercepted => {
    const target = new URL(intercepted.request().url());
    let body;
    if (target.pathname.endsWith('/' + id)) {
      body = { reading_id: id, release_id: row.release_id, selection: { category: 'work', question_type: 'direction', relationship_status: null },
        cards: ['past', 'present', 'future', 'expansion'].map(position => ({ position, card_key: position, display_name: 'ไพ่ทดสอบ' })),
        stages: [
          { stage: 1, result: { state: 'ready', blocks: ['ผลทดสอบสามใบ'] }, trace },
          { stage: 2, result: { state: 'needs_owner' }, trace: { ...trace, diagnostics: [{ record: 'synthetic-expansion', field: 'text' }] } },
        ] };
    } else {
      const filtered = target.searchParams.get('needs_owner') === 'true';
      if (target.searchParams.has('cursor')) {
        assert.equal(target.searchParams.get('cursor'), cursor);
        assert.ok(filtered);
      }
      body = { readings: [row], ...(filtered && !target.searchParams.has('cursor') ? { next_cursor: cursor } : {}) };
    }
    await intercepted.fulfill({ json: body });
  });
  try {
    await page.getByRole('link', { name: 'กลับไปรายการคำทำนาย' }).click();
    await page.getByRole('link', { name: 'เฉพาะที่รอเจ้าของตรวจ' }).click();
    await page.getByRole('link', { name: 'หน้าถัดไป' }).click();
    await page.getByRole('link', { name: id }).click();
    await page.getByText('ผลทดสอบสามใบ').waitFor();
    await page.getByText('synthetic-expansion').waitFor();
    await page.getByRole('link', { name: 'กลับไปรายการคำทำนาย' }).click();
    await page.getByRole('link', { name: 'กลับหน้าแรก' }).waitFor();
    assert.equal(new URL(page.url()).searchParams.get('cursor'), cursor);
    await page.getByRole('link', { name: 'ทั้งหมด', exact: true }).click();
    await page.getByRole('link', { name: id }).waitFor();
    await page.waitForURL(route);
  } finally {
    await page.unroute(pattern);
  }
  console.log('ok   owner readings: local list and 404, synthetic cursor, filter and both trace stages');
}
