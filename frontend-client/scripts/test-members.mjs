import assert from 'node:assert/strict';
import { chromium } from 'playwright-core';
const origin='http://127.0.0.1:'+(process.env.PORT??3000);
const browser=await chromium.launch({channel:'chrome'});
const page=await browser.newPage({viewport:{width:360,height:800},hasTouch:true,isMobile:true});
page.setDefaultTimeout(7000);
let member=null;
const id='a'.repeat(22);
const now=Math.floor(Date.now()/1000);
const row={id,category:'money',question_type:'outcome',started_at:now,expires_at:now+2592000,expanded:true};
const cards=['three-of-wands','ace-of-cups','six-of-swords','five-of-swords'].map((card_key,i)=>({card_key,display_name:['3 ไม้','1 ถ้วย','6 ดาบ','5 ดาบ'][i],position:['past','present','future','expansion'][i]}));
const saved={...row,selection:{category:row.category,question_type:row.question_type,relationship_status:null},release_id:'test',baseline:{cards:cards.slice(0,3),result:{status:'answered',text_th:['ผลเดิมทั้งสามใบ']}},expansion:{card:cards[3],result:{status:'answered',text_th:['ผลไพ่ขยายเดิม']},advice_target:null}};
let deleted=false;
let offline=false;
const errors=[];
page.on('pageerror',e=>errors.push(e.message));
const btn=name=>page.getByRole('button',{name});
async function check(name){
 assert.ok(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth));
 if(process.env.SHOTS)await page.screenshot({path:process.env.SHOTS+'/'+name+'.png'});
}
try{
 await page.route('**/*', route => route.request().url().startsWith(origin + '/') ? route.continue() : route.abort());
 await page.route('**/v1/member/**',route=>{
  const r=route.request();
  const path=new URL(r.url()).pathname.slice('/v1/member/'.length);
  if(path==='session'&&offline)return route.fulfill({status:503});
  if(path==='session')return route.fulfill({json:{member,providers:['line','google']}});
  if(path==='login/line'&&r.method()==='POST'){
    member={id:'one',provider:'line',display_name:'นักอ่านทดสอบ'};
    return route.fulfill({status:303,headers:{location:origin+'/account/'}});
  }
  if(path==='logout'&&r.method()==='POST'){member=null;return route.fulfill({status:204})}
  if(!member)return route.fulfill({status:401});
  if(path==='history' && member.id==='two')return route.fulfill({json:{items:[],next_cursor:null}});
  if(path==='history')return route.fulfill({json:{items:deleted?[]:[row],next_cursor:null}});
  if(path==='history/'+id&&r.method()==='DELETE'){deleted=true;return route.fulfill({status:204})}
  if(path==='history/'+id&&!deleted)return route.fulfill({json:saved});
  errors.push(path);return route.abort();
 });
 await page.goto(origin+'/account/');
 await btn(/LINE/).waitFor();await check('login');
 await btn(/LINE/).click();
 await btn(/การเงิน/).waitFor();await check('shelf');
 await btn(/การเงิน/).click();
 await page.getByText('ผลไพ่ขยายเดิม').waitFor();
 await page.waitForLoadState('networkidle');
 await check('detail');
 const focus = () => page.evaluate(() => window.dispatchEvent(new Event('focus')));
 member={id:'two',provider:'google',display_name:'ผู้ใช้คนที่สอง'};
 await focus();
 await page.getByText('ยังไม่มีคำทำนายที่บันทึกไว้').waitFor();
 assert.equal(await page.getByText('ผลไพ่ขยายเดิม').count(),0);
 offline=true;
 await focus();
 await btn('ลองใหม่').waitFor();
 assert.equal(await page.getByText('ผู้ใช้คนที่สอง').count(),0);
 offline=false;
 member=null;
 await btn('ลองใหม่').click();
 await btn(/LINE/).click();
 await btn(/การเงิน/).click();
 await page.getByText('ผลไพ่ขยายเดิม').waitFor();
 await btn('ลบผลอ่านนี้').click();await btn('ยกเลิก').click();
 assert.equal(deleted,false);
 await btn('ลบผลอ่านนี้').click();await btn('ยืนยันลบ').click();
 await page.getByText('ลบผลอ่านแล้ว').waitFor();
 await btn('ออกจากระบบ').click();
 await btn(/Google/).waitFor();
 assert.equal(await page.getByText('ผลไพ่ขยายเดิม').count(),0);
 assert.deepEqual(errors,[]);
 console.log('PASS mobile login form, list, stored 3+1, account change, retry, deletion, sign-out');
}finally{await browser.close()}
