import assert from 'node:assert/strict';
import {chromium} from 'playwright-core';

const browser=await chromium.launch({channel:'chrome'});
try {
  for (const [question,expected] of [
    ['จะได้เงินล้านไหม',/เงินล้าน/],
    ['เงินที่หามาได้ทำไมเก็บไม่อยู่',/เก็บเงิน/],
    ['ช่วงนี้ burnout ควรเปลี่ยนงานดีไหม',/ลาออก/],
    ['จะได้เงินล้านไหม',null],
  ]) {
    const page=await browser.newPage({viewport:{width:360,height:800},reducedMotion:'reduce'});
    page.setDefaultTimeout(8500);
    let summaries=0;
    await page.route('**/*', async route=>{
      const req=route.request();
      const url=new URL(req.url());
      if(url.hostname==='challenges.cloudflare.com' && url.pathname.endsWith('api.js')){
        return route.fulfill({contentType:'application/javascript',body:"window.turnstile={render:(e,o)=>{o.callback('test');return '1'},remove:()=>{}};"});
      }
      if(url.hostname!=='127.0.0.1')return route.abort();
      if(url.pathname.endsWith('/summary') && req.method()==='POST'){
        summaries++;
        assert.equal(req.postDataJSON().question_text,question);
      }
      return route.continue();
    });
    await page.goto('http://127.0.0.1:3156/reading/');
    const button=name=>page.getByRole('button',{name,exact:true});
    await button(question).click();
    await button('ส่งคำถาม').click();
    const choice=page.getByRole('checkbox',{name:/ให้ AI สรุป/});
    assert.equal(await choice.isChecked(),false);
    if(expected)await choice.check();
    await button('ยืนยันและเปิดไพ่สามใบ').click();
    await button('หยุดสับไพ่').click();
    await page.getByRole('button',{name:/ดูครบทุกใบ/}).click();
    for (const card of (await page.locator('[data-deck-id]').all()).slice(0,3)) {
      await card.focus(); await page.keyboard.press('Enter');
      await page.getByRole('button',{name:/เลือกใบนี้/}).click();
    }
    await page.getByRole('button',{name:/เปิดไพ่ทั้งสามใบ/}).click();
    await button('อ่านคำทำนาย').click();
    assert.equal(summaries,0);
    await button('เปิดไพ่ใบที่สี่').click();
    await page.locator('.reading-fourth').waitFor();
    const note=page.locator('[aria-label="สรุปตามคำถาม"]');
    if(expected){
      await note.waitFor();
      assert.match(await note.innerText(),expected);
      assert.ok(await note.evaluate(el=>el.scrollWidth<=el.clientWidth));
      if(process.env.SHOTS)await note.screenshot({path:process.env.SHOTS+'/'+(question.includes('ล้าน')?'million':question.includes('burnout')?'work':'save')+'.png'});
    }else assert.equal(await note.count(),0);
    assert.equal(summaries,expected?1:0);
    assert.ok(await page.evaluate(q=>!JSON.stringify([localStorage,sessionStorage,location.href]).includes(q),question));
    await page.close();
    console.log('PASS',question, summaries);
  }
}finally{await browser.close()}
