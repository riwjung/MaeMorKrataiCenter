// Browser regression for a committed draw whose response is lost. All API responses are synthetic.
import assert from 'node:assert/strict';
import {chromium} from 'playwright-core';

const app = new URL(process.env.READING_TEST_URL || 'http://127.0.0.1:3000/reading/');
if (!['127.0.0.1','localhost'].includes(app.hostname)) throw new Error('Serve the local static export first.');
const optOut = process.env.READING_CASE === 'opt-out';
const work = optOut || process.env.READING_CASE === 'work';
const question = work ? 'ช่วงนี้ burnout ควรเปลี่ยนงานดีไหม' : 'ควรเปลี่ยนงานดีไหม';
const revised = work ? 'ช่วงนี้รู้สึก burnout อยากย้ายงาน จะดีไหมคะ' : 'คำถามทดสอบ';
const pair = {category:work ? 'work' : 'love', question_type:'direction'};
const options = {
  release_generation:1, supported_pairs:[pair], suggestions:[],
  relationship_statuses:[{key:'single', label:'โสด'}],
};
const grant = {intake_id:'i'.repeat(22), bearer:'b'.repeat(43), expires_at:Math.floor(Date.now()/1000) + 600};
const reading = {
  id:'r'.repeat(22), release_id:'synthetic', started_at:1, expires_at:2000000000,
  selection:{...pair, relationship_status:work ? null : 'single'},
  baseline:{
    cards:['past','present','future'].map(position => ({position, card_key:position, display_name:'ไพ่ ' + position})),
    result:{status:'answered', text_th:['ผลทดสอบจาก API','ข้อมูลปัจจุบัน','ข้อมูลอนาคต']},
  },
  expansion:null,
};
const browser = await chromium.launch({executablePath:process.env.CHROME_PATH || '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome'});
try {
  const page = await browser.newPage({reducedMotion:'reduce', viewport:{width:390,height:844}});
  let firstDraw;
  let confirms = 0;
  let expansions = 0;
  let intakes = 0;
  let saves = 0;
  let signedIn = false;
  await page.route('**/*', async route => {
    const req = route.request();
    const url = new URL(req.url());
    if (url.hostname === 'challenges.cloudflare.com' && url.pathname.endsWith('/api.js')) {
      return route.fulfill({contentType:'application/javascript', body:
        "window.turnstile={render:(el,o)=>{o.callback('widget-fixture');return '1'},remove:()=>{}};"});
    }
    if (!['localhost','127.0.0.1'].includes(url.hostname)) return route.abort();
    if (!url.pathname.startsWith('/v1/')) return route.continue();
    const json = (status, body) => route.fulfill({status, json:body, headers:{'Access-Control-Allow-Origin':app.origin}});
    if (url.pathname === '/v1/member/session') return json(200,{providers:['line'],member:signedIn ? {id:'reader',provider:'line',display_name:'ทดสอบ'} : null});
    if (url.pathname === '/v1/member/history/'+reading.id) {
      assert.equal(req.method(),'POST');
      assert.equal(req.headers().authorization,'Bearer '+grant.bearer);
      assert.deepEqual(req.postDataJSON(),{member_id:'reader'});
      saves++;
      return route.fulfill({status:204});
    }
    if (url.pathname === '/v1/reading-options') return json(200,options);
    if (url.pathname === '/v1/readings/intake') {
      intakes++;
      assert.equal(req.headers()['cf-turnstile-response'],'widget-fixture');
      if (intakes === 1) {
        assert.deepEqual(req.postDataJSON(), {question_text:question});
        return json(200,{action:'stop',reason:'equivocal',message:'ยังไม่สามารถประเมินคำถามนี้ได้ชัดเจน'});
      }
      assert.deepEqual(req.postDataJSON(), {question_text:revised});
      return json(200,{action:'select_again', reason:'select_relationship_status', message:'เลือกสถานะ', options, recommendation:pair, confirmation:grant});
    }
    assert.ok(!req.postData()?.includes('burnout'));
    assert.equal(req.headers().authorization,'Bearer ' + grant.bearer);
    if (url.pathname === '/v1/readings') {
      confirms++;
      if (confirms === 1) return json(409,{action:'reconfirm',reason:'release_changed',options:{...options,release_generation:2}});
      assert.equal(req.postDataJSON().release_generation,2);
      if (confirms === 2) { firstDraw = req.postData(); return route.abort(); }
      assert.equal(req.postData(),firstDraw);
      return json(200,reading);
    }
    assert.equal(url.pathname, '/v1/readings/' + reading.id + '/expansion');
    expansions++;
    return json(200,{...reading, expansion:{
      card:{position:'expansion', card_key:'four', display_name:'ใบที่สี่สำหรับทดสอบ'},
      result:{status:'answered',text_th:['ผลไพ่ขยายจาก API','คำแนะนำตามตำราทดสอบ']}, advice_target:'future',
    }});
  });
  await page.goto(app.href);
  const button = name => page.getByRole('button',{name,exact:true});
  await page.getByRole('textbox').fill(question);
  await button('ส่งคำถาม').click();
  await page.getByText(work ? 'ลองแก้เป็น' : 'ลองถามถึงผลของทางเลือกเดียว',{exact:false}).waitFor();
  assert.equal(await button('ยืนยันและเปิดไพ่สามใบ').count(),0);
  assert.equal(confirms,0);
  await button('แก้คำถามเดิม').click();
  assert.equal(await page.getByRole('textbox').inputValue(),question);
  assert.equal(intakes,1);
  if (work) await button('ใช้ประโยคนี้').click();
  else await page.getByRole('textbox').fill(revised);
  assert.equal(await page.getByRole('textbox').inputValue(), revised);
  assert.equal(intakes, 1);
  await button('ส่งคำถาม').click();
  const confirm = button('ยืนยันและเปิดไพ่สามใบ');
  if (work) {
    const opt = page.getByRole('checkbox');
    await opt.waitFor();
    assert.ok(await opt.isChecked());
    await opt.uncheck();
    if (!optOut) await opt.check();
  } else {
    assert.ok(await confirm.isDisabled());
    await page.getByLabel('สถานะความสัมพันธ์').selectOption('single');
  }
  await confirm.click();
  await page.getByText('ตำรามีการเปลี่ยนแปลง', {exact:false}).waitFor();
  await page.getByLabel('หมวดและประเภทคำถาม').selectOption(pair.category + '/direction');
  if (!work) await page.getByLabel('สถานะความสัมพันธ์').selectOption('single');
  await confirm.click();
  await button('ลองรับไพ่ชุดเดิมอีกครั้ง').click();
  await button('หยุดสับไพ่').click();
  await page.getByRole('button',{name:/ดูครบทุกใบ/}).click();
  for (const card of (await page.locator('[data-deck-id]').all()).slice(0,3)) {
    await card.focus(); await page.keyboard.press('Enter');
    await page.getByRole('button',{name:/เลือกใบนี้/}).click();
  }
  await page.getByRole('button',{name:/เปิดไพ่ทั้งสามใบ/}).click();
  await button('อ่านคำทำนาย').click();
  await page.getByText('ผลทดสอบจาก API',{exact:true}).waitFor();
  assert.equal(await page.locator('.reading-insight').count(),0);
  assert.equal(expansions,0);
  await button('เปิดไพ่ใบที่สี่').click();
  await page.getByText('ผลไพ่ขยายจาก API',{exact:true}).waitFor();
  assert.equal(await page.locator('.reading-insight').count(),work && !optOut ? 1 : 0);
  assert.equal(await page.getByText('คำแนะนำตามตำราทดสอบ',{exact:true}).count(),1);
  if (work && !optOut) {
    const note = page.locator('.reading-insight');
    assert.match(await note.innerText(), /หมดไฟ/);
    assert.match(await note.innerText(), /ข้อมูลอนาคต/);
    assert.ok(await note.evaluate(el => el.scrollWidth <= el.clientWidth));
  }
  assert.equal(saves,0);
  if(process.env.TEST_MEMBERS==='1'){
    const signIn = page.getByRole('link', {name:'เข้าสู่ระบบ ↗'});
    await signIn.waitFor();
    assert.equal(await signIn.getAttribute('target'), '_blank');
    assert.equal(await signIn.getAttribute('href'), '/account/');
    signedIn = true;
    await button('ตรวจสอบบัญชีอีกครั้ง').click();
    const save = button('บันทึกในสมุดคำทำนาย');
    await save.waitFor();
    assert.equal(saves, 0);
    await save.click();
    await page.getByText('บันทึกในสมุดคำทำนายแล้ว').waitFor();
    assert.equal(saves,1);
  }
  assert.deepEqual([intakes, confirms, expansions],[2,3,1]);
  console.log('PASS new generation, replay with identical authorization and body, keyboard reveal and explicit expansion');
} finally { await browser.close(); }
